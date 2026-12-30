//! Write intent before touching external state. Only reconcile the operation
//! named here, with the original account, generation and empty baseline.
use super::*;
pub(super) const PENDING: &str = "pending";

pub(super) fn begin(base: &Path, op: &str, target: &str) -> io::Result<()> {
    write_new(
        &base.join(PENDING),
        format!("{op} {target}").as_bytes(),
        true,
    )
}
pub(super) fn finish(base: &Path) -> io::Result<()> {
    fs::remove_file(base.join(PENDING))
}

fn account_delta(users: &[String], actual: &[String], target: &str, grant: bool) -> bool {
    let mut expected = users.to_vec();
    expected.retain(|s| s != target);
    if grant {
        expected.push(target.to_owned());
        expected.sort();
    }
    users == actual || expected == actual
}

impl Record {
    // This intent is written only after removing the key and verifying
    // absence of both trust entries. Re-check every surviving file.
    pub(super) fn discard_retired(&mut self, base: &Path, i: usize) -> io::Result<()> {
        let g = &self.generations[i];
        require(g.package == "-", "Refuse to discard a staged package")?;
        let dir = base.join(&g.id);
        if dir.try_exists()? {
            let lock = sdk::lock_dir(&dir, true)?;
            let mut files = vec![];
            for (name, hash) in [
                (INF, digest(&inf(&self.group)?)?),
                (DLL, INPUTS[2].1.into()),
                (CERT, g.cert.clone()),
                (CAT, g.cat.clone()),
            ] {
                let path = dir.join(name);
                if path.try_exists()? {
                    if name == DLL {
                        check_file(&path, FILES[2].1, true)?;
                    } else {
                        require(digest(&read(&path)?)? == hash, "Modified retired file")?;
                    }
                    files.push(path);
                }
            }
            count(&dir, files.len())?;
            for file in files {
                fs::remove_file(file)?;
            }
            drop(lock);
            fs::remove_dir(dir)?;
        }
        self.generations.remove(i);
        self.save(base)?;
        finish(base)
    }
    pub(super) fn reconcile(
        &mut self,
        base: &Path,
        action: &str,
        confirm: &mut Confirm<'_>,
    ) -> io::Result<()> {
        let path = base.join(PENDING);
        if !path.try_exists()? {
            return Ok(());
        }
        let data = String::from_utf8(read(&path)?).map_err(io::Error::other)?;
        let (op, target) = data
            .split_once(' ')
            .ok_or_else(|| io::Error::other("Unreadable pending operation"))?;
        require(
            win::group()?.as_ref() == Some(&self.group),
            "Group changed during maintenance",
        )?;
        let users = win::members(&self.group)?;
        if matches!(op, "grant" | "revoke") && record::sid(target) {
            require(
                account_delta(&self.users, &users, target, op == "grant"),
                "Unrelated group changes",
            )?;
            self.users = users;
        } else {
            require(
                users == self.users && record::guid(target),
                "Unknown pending target",
            )?;
            let index = self.generations.iter().position(|g| g.id == target);
            if op == "discard" {
                if let Some(i) = index {
                    return self.discard_retired(base, i);
                }
                require(
                    !base.join(target).try_exists()?,
                    "Unrecognized retired directory",
                )?;
                return finish(base);
            }
            if op == "make" && index.is_none() {
                require(
                    self.generations.len() < 2
                        && matches!(action, "repair" | "renew" | "uninstall"),
                    "Use repair to resume signing",
                )?;
                confirm(
                    &format!(
                        "Finish interrupted signing with the recorded machine key identity for recovery?\n{target}"
                    ),
                    "RESUME",
                )?;
                return self.sign(base, target.into(), true);
            }
            let i = index.ok_or_else(|| io::Error::other("Missing generation"))?;
            let g = &mut self.generations[i];
            let der = g.validate(base, &self.group)?;
            match op {
                "make" => {}
                "stage" | "unstage" => {
                    let name = g.invoke(base, DEVICE, &["resolve"])?;
                    require(name == "-" || record::oem(&name), "Unexpected package")?;
                    require(
                        if op == "stage" {
                            g.package == "-" || name == g.package
                        } else {
                            name == "-" || name == g.package
                        },
                        "OEM identity changed",
                    )?;
                    g.package = name;
                }
                store => {
                    let bit = STORES
                        .iter()
                        .position(|s| *s == store)
                        .ok_or_else(|| io::Error::other("Unknown pending operation"))?;
                    if win::trusted(&der, store)? {
                        require(
                            op != "TrustedPublisher" || g.stores & 1 == 1,
                            "Unexpected trust order",
                        )?;
                        g.stores |= 1 << bit;
                    }
                }
            }
        }
        self.save(base)?;
        finish(base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_reconcile_the_requested_membership() {
        let one = vec!["a".into()];
        let two = vec!["a".into(), "b".into()];
        assert!(account_delta(&one, &one, "b", true));
        assert!(account_delta(&one, &two, "b", true));
        assert!(account_delta(&two, &one, "b", false));
        assert!(!account_delta(&one, &two, "c", true));
        assert!(!account_delta(&two, &one, "a", false));
    }
}
