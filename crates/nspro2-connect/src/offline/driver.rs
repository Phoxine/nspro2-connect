//! One explicitly elevated GUI or CLI process owns each operation. Recovery keeps
//! both certificates and the previous signed package until a separate decision.
mod record;
mod recovery;
use super::*;
use crate::virtual_gamepad::{identity as win, preflight};
use record::{Generation, Record};
use std::{
    io::IsTerminal,
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    process::Command,
    time::Duration,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

type Confirm<'a> = dyn FnMut(&str, &str) -> io::Result<()> + 'a;

const SIGN: &str = "sign.exe";
const DEVICE: &str = "device.exe";
const HELPERS: [(&str, &[u8]); 2] = [
    (SIGN, include_bytes!(concat!(env!("OUT_DIR"), "/sign.exe"))),
    (
        DEVICE,
        include_bytes!(concat!(env!("OUT_DIR"), "/device.exe")),
    ),
];
const STORES: [&str; 2] = ["Root", "TrustedPublisher"];
const CERT: &str = "signer.cer";
const INF: &str = "WinUHidDriver.inf";
const DLL: &str = "WinUHidDriver.dll";
const CAT: &str = "WinUHidDriver.cat";
const EXPIRY: &str = "expires.txt";
const FINAL: &str = "uninstall";
const REBOOT: i32 = windows_sys::Win32::Foundation::ERROR_SUCCESS_REBOOT_REQUIRED as i32;

pub fn expiry() -> Option<u64> {
    let root = install_dir().ok()?;
    let app = root.parent()?;
    let _lock = sdk::lock_dir(app, false).ok()?;
    let mut text = String::new();
    sdk::lock_file(&app.join(EXPIRY), false)
        .ok()?
        .take(32)
        .read_to_string(&mut text)
        .ok()?;
    text.parse().ok()
}

fn inf(group: &str) -> io::Result<Vec<u8>> {
    const TEMPLATE: &str = "S-1-5-21-407260007-407260008-407260009-1707";
    let words: Vec<_> = FILES[3]
        .1
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    let text = String::from_utf16(&words).map_err(io::Error::other)?;
    require(
        record::sid(group) && text.matches(TEMPLATE).count() == 1,
        "Invalid group or INF template",
    )?;
    Ok(text
        .replace(TEMPLATE, group)
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect())
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut data = vec![];
    sdk::lock_file(path, true)?
        .take(65537)
        .read_to_end(&mut data)?;
    require(
        !data.is_empty() && data.len() <= 65536,
        "Invalid certificate or catalog size",
    )?;
    Ok(data)
}

fn digest(bytes: &[u8]) -> io::Result<String> {
    bundle_manifest::digest(bytes).ok_or_else(|| io::Error::other("SHA-256 failed"))
}

fn input(question: &str) -> io::Result<String> {
    print!("{question} > ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

fn confirm(message: &str, word: &str) -> io::Result<()> {
    require(
        input(&format!("{message}\nType {word} to continue"))? == word,
        "Cancelled. Keep any pending records for repair or uninstall.",
    )
}

fn helper(base: &Path, folder: &Path, name: &str, args: &[&str]) -> io::Result<String> {
    let exe = base.join(name);
    let _folder = sdk::lock_dir(folder, true)?;
    let mut file = sdk::lock_file(&exe, true)?;
    let expected = HELPERS.iter().find(|h| h.0 == name).unwrap().1;
    let mut data = vec![];
    (&mut file)
        .take(expected.len() as u64 + 1)
        .read_to_end(&mut data)?;
    require(data == expected, "Maintenance tool mismatch")?;
    let result = Command::new(exe)
        .args(args)
        .current_dir(folder)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if name == DEVICE && result.status.code() == Some(2) {
        return Err(io::Error::from_raw_os_error(REBOOT));
    }
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "{name} {}: {} {}",
            args[0],
            String::from_utf8_lossy(&result.stderr),
            String::from_utf8_lossy(&result.stdout)
        )));
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_string())
}

fn empty(base: &Path) -> io::Result<()> {
    helper(base, base, DEVICE, &["empty"]).map(drop)
}

impl Generation {
    fn invoke(&self, base: &Path, name: &str, args: &[&str]) -> io::Result<String> {
        helper(base, &base.join(&self.id), name, args)
    }
    fn device(&self, base: &Path, action: &str) -> io::Result<()> {
        self.invoke(base, DEVICE, &[action, &self.id, &self.package])
            .map(drop)
    }
    fn validate(&self, base: &Path, group: &str) -> io::Result<Vec<u8>> {
        let dir = base.join(&self.id);
        let _lock = sdk::lock_dir(&dir, true)?;
        count(&dir, 4)?;
        check_file(&dir.join(INF), &inf(group)?, true)?;
        check_file(&dir.join(DLL), FILES[2].1, true)?;
        let der = read(&dir.join(CERT))?;
        require(
            digest(&der)? == self.cert && digest(&read(&dir.join(CAT))?)? == self.cat,
            "Signed package changed",
        )?;
        println!(
            "{}   {}   certificate {}   expires (Unix UTC) {}",
            self.id,
            self.package,
            win::thumbprint(&der)?,
            win::expiry(&der)?
        );
        Ok(der)
    }
}

impl Record {
    fn check(&self, base: &Path) -> io::Result<()> {
        require(
            win::group()?.as_ref() == Some(&self.group) && win::members(&self.group)? == self.users,
            "Group identity or membership changed outside maintenance",
        )?;
        count(base, 3 + self.generations.len())?;
        let mut staged = false;
        for g in &self.generations {
            g.validate(base, &self.group)?;
            if g.package != "-" {
                g.invoke(base, DEVICE, &["verify", &g.package])?;
                staged = true;
            }
        }
        if !staged {
            empty(base)?;
        }
        Ok(())
    }

    fn access(&mut self, base: &Path, user: &str, add: bool) -> io::Result<()> {
        require(record::sid(user), "Expected Windows user SID")?;
        recovery::begin(base, if add { "grant" } else { "revoke" }, user)?;
        win::member(&self.group, user, add)?;
        self.users.retain(|s| s != user);
        if add {
            self.users.push(user.into());
            self.users.sort();
        }
        self.save(base)?;
        recovery::finish(base)?;
        require(
            win::members(&self.group)? == self.users,
            "Unexpected group membership",
        )?;
        println!("Sign out and back in to refresh access for {user}.");
        Ok(())
    }

    fn prepare(&mut self, base: &Path) -> io::Result<()> {
        require(
            self.generations.len() < 2,
            "Finish or roll back the pending renewal first",
        )?;
        let id = win::new_id()?;
        recovery::begin(base, "make", &id)?;
        self.sign(base, id, false)
    }

    fn sign(&mut self, base: &Path, id: String, resume: bool) -> io::Result<()> {
        let dir = base.join(&id);
        if !resume || !dir.try_exists()? {
            sdk::create_dir(&dir, true)?;
        }
        let _dir = sdk::lock_dir(&dir, true)?;
        for (name, data) in [(INF, inf(&self.group)?.as_slice()), (DLL, FILES[2].1)] {
            let file = dir.join(name);
            if resume && file.try_exists()? {
                check_file(&file, data, true)?;
            } else {
                write_new(&file, data, true)?;
            }
        }
        if !resume || !dir.join(CAT).try_exists()? {
            helper(
                base,
                &dir,
                SIGN,
                &[if resume { "resume" } else { "make" }, &id],
            )?;
        }
        count(&dir, 4)?;
        helper(base, &dir, SIGN, &["before", &id])?;
        let der = read(&dir.join(CERT))?;
        for store in STORES {
            require(
                !win::trusted(&der, store)?,
                "Pre-existing trust. Stop for manual review.",
            )?;
        }
        self.generations.push(Generation {
            id,
            cert: digest(&der)?,
            cat: digest(&read(&dir.join(CAT))?)?,
            stores: 0,
            package: "-".into(),
        });
        self.save(base)?;
        recovery::finish(base)
    }

    fn authorize(&mut self, base: &Path, i: usize, confirm: &mut Confirm<'_>) -> io::Result<u64> {
        let g = &self.generations[i];
        let der = g.validate(base, &self.group)?;
        if g.stores == 0 {
            g.invoke(base, SIGN, &["before", &g.id])?;
        }
        for (bit, store) in STORES.iter().enumerate() {
            let present = win::trusted(&der, store)?;
            let owned = self.generations[i].stores & (1 << bit) != 0;
            require(
                owned || !present,
                "Unrecorded certificate trust. Preserve existing trust.",
            )?;
            if !present {
                let impact = if bit == 0 {
                    "trust as a local machine root for code signing"
                } else {
                    "trust software signed by this publisher for all users"
                };
                confirm(
                    &format!(
                        "Add this certificate ({impact})?\nLocalMachine\\{store}\n{}",
                        win::thumbprint(&der)?
                    ),
                    "ADD",
                )?;
                recovery::begin(base, store, &self.generations[i].id)?;
                win::trust(&der, store, true)?;
                self.generations[i].stores |= 1 << bit;
                self.save(base)?;
                recovery::finish(base)?;
            }
        }
        let g = &self.generations[i];
        g.invoke(base, SIGN, &["after", &g.id])?;
        win::expiry(&der)
    }

    fn detach(&mut self, base: &Path, i: usize) -> io::Result<()> {
        let g = &self.generations[i];
        if g.package != "-" {
            g.device(base, "remove")?;
            recovery::begin(base, "unstage", &g.id)?;
            g.invoke(base, DEVICE, &["unstage", &g.package])?;
            self.generations[i].package = "-".into();
            self.save(base)?;
            recovery::finish(base)?;
        }
        empty(base)
    }

    fn activate(&mut self, base: &Path, i: usize, confirm: &mut Confirm<'_>) -> io::Result<()> {
        let expiry = self.authorize(base, i, confirm)?;
        for j in 0..self.generations.len() {
            if i != j && self.generations[j].package != "-" {
                self.detach(base, j)?;
            }
        }
        let g = &self.generations[i];
        if g.package == "-" {
            recovery::begin(base, "stage", &g.id)?;
            let name = g.invoke(base, DEVICE, &["stage"])?;
            require(record::oem(&name), "Missing assigned OEM INF")?;
            self.generations[i].package = name;
            self.save(base)?;
            recovery::finish(base)?;
        }
        let g = &self.generations[i];
        g.device(base, "create")?;
        g.device(base, "bind")?;
        for _ in 0..15 {
            if g.device(base, "check").is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        g.device(base, "check")?;
        let path = base.parent().unwrap().join(EXPIRY);
        if path.try_exists()? {
            drop(sdk::lock_file(&path, false)?);
            fs::remove_file(&path)?;
        }
        write_new(&path, expiry.to_string().as_bytes(), false)?;
        println!(
            "Verified {} and ROOT. Run driver verify as the intended user after sign-in.",
            g.package
        );
        Ok(())
    }

    fn retire(&mut self, base: &Path, i: usize) -> io::Result<()> {
        let g = &self.generations[i];
        require(g.package == "-", "Cannot retire a staged certificate")?;
        let der = g.validate(base, &self.group)?;
        for (bit, store) in STORES.iter().enumerate().rev() {
            if g.stores & (1 << bit) != 0 && win::trusted(&der, store)? {
                win::trust(&der, store, false)?;
            }
            require(
                !win::trusted(&der, store)?,
                "Foreign trust preserved. Stop before key deletion.",
            )?;
        }
        g.invoke(base, SIGN, &["delete-key", &g.id])?;
        recovery::begin(base, "discard", &g.id)?;
        self.discard_retired(base, i)
    }
}

fn deletion_consent(
    base: &Path,
    record: &Record,
    retired: &[Generation],
    confirm: &mut Confirm<'_>,
) -> io::Result<()> {
    let mut details = format!("NSPro2ConnectUsers\n{}", record.users.join("\n"));
    for g in retired {
        let der = g.validate(base, &record.group)?;
        details.push_str(&format!("\n{}\n{}", g.id, win::thumbprint(&der)?));
    }
    confirm(
        &format!(
            "Remove the listed retired signers' added LocalMachine Root and TrustedPublisher trust?\n{details}"
        ),
        "UNTRUST",
    )?;
    confirm(
        &format!(
            "Permanently delete their matching non-exportable machine keys and recovery packages?\n{details}"
        ),
        "DELETE",
    )
}

fn repair_missing(root: &Path) -> io::Result<()> {
    let _version = sdk::lock_dir(root, false)?;
    let _receipt = sdk::lock_dir(&root.join("maintenance"), true)?;
    check_file(&root.join(RECEIPT), receipt().as_bytes(), true)?;
    let mut missing = vec![];
    for child in ["sdk", "driver"] {
        let _dir = sdk::lock_dir(&root.join(child), false)?;
        let mut existing = 0;
        for (name, data) in FILES {
            if !Path::new(name).starts_with(child) {
                continue;
            }
            let path = root.join(name);
            if path.try_exists()? {
                check_file(&path, data, false)?;
                existing += 1;
            } else {
                missing.push((path, data));
            }
        }
        count(&root.join(child), existing)?;
    }
    count(root, 4)?;
    check_file(&root.join("NOTICES.txt"), FILES[4].1, false)?;
    for (path, data) in missing {
        write_new(&path, data, false)?;
    }
    verify(root, true)
}

fn maintain(action: &str, user: &str, confirm: &mut Confirm<'_>) -> io::Result<()> {
    win::check_platform()?;
    verify_embedded()?;
    let root = install_dir()?;
    let app = root.parent().unwrap();
    let base = app.join("Driver");
    println!(
        "Private validation only. WinUHid 0.1.0.0, group NSPro2ConnectUsers, user {user}.\nSDK and driver: {}\nMachine records: {}\nStop all gameplay and audio before maintenance.",
        root.display(),
        base.display()
    );
    let first = action == "install";
    if first {
        win::validate_user(user)?;
        confirm(
            &format!(
                "Install machine SDK, group, one-year code signing key, driver package and ROOT device?\nNSPro2ConnectUsers\n{user}\n{}",
                root.display()
            ),
            "INSTALL",
        )?;
        execute(Action::Stage)?;
    }
    let parent = sdk::lock_dir(app, false)?;
    if action == "repair" {
        confirm(
            "Restore missing reviewed files and rebind the recorded driver?",
            "REPAIR",
        )?;
        repair_missing(&root)?;
    }
    verify(&root, true)?;
    // An exclusive handle conflicts with every bundled Sdk held during gameplay,
    // across Windows sessions. Also serializes maintenance and offline removal.
    let exclusive = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(root.join(FILES[0].0))?;
    if first && !base.try_exists()? {
        require(
            win::group()?.is_none() && !app.join(EXPIRY).try_exists()?,
            "Existing group or expiry record. Do not adopt.",
        )?;
        sdk::create_dir(&base, true)?;
        let lock = sdk::lock_dir(&base, true)?;
        for (name, data) in HELPERS {
            write_new(&base.join(name), data, true)?;
        }
        if let Err(e) = empty(&base) {
            for (name, _) in HELPERS {
                fs::remove_file(base.join(name))?;
            }
            drop(lock);
            fs::remove_dir(&base)?;
            return Err(io::Error::other(format!(
                "Existing or unknown driver. Preserve it and use driver verify. {e}"
            )));
        }
        let mut r = Record {
            group: win::create_group()?,
            users: vec![],
            generations: vec![],
        };
        r.save(&base)?;
        r.access(&base, user, true)?;
    }
    let lock = sdk::lock_dir(&base, true)?;
    let finalizing = base.join(FINAL).try_exists()?;
    if finalizing && !base.join("journal").try_exists()? {
        // Only the private completion marker and the exact remaining helpers
        // may survive group deletion and retirement of the empty journal.
        let sid = String::from_utf8(read(&base.join(FINAL))?).map_err(io::Error::other)?;
        require(
            action == "uninstall"
                && record::sid(&sid)
                && win::group()?.is_none()
                && !app.join(EXPIRY).try_exists()?,
            "Unexpected final cleanup state",
        )?;
        confirm(
            "Finish removing retired maintenance tools and SDK?",
            "UNINSTALL",
        )?;
        remove_helpers(&base, lock)?;
        drop(exclusive);
        drop(parent);
        return execute(Action::Remove);
    }
    for (name, data) in HELPERS {
        check_file(&base.join(name), data, true)?;
    }
    let mut r = Record::load(&base)?;
    if finalizing {
        require(
            action == "uninstall" && r.users.is_empty() && r.generations.is_empty(),
            "Resume with uninstall",
        )?;
        check_file(&base.join(FINAL), r.group.as_bytes(), true)?;
        count(&base, 4)?;
        empty(&base)?;
        if let Some(existing) = win::group()? {
            require(
                existing == r.group && win::members(&existing)?.is_empty(),
                "Group changed after cleanup",
            )?;
        }
    } else {
        r.reconcile(&base, action, confirm)?;
        r.check(&base)?;
    }
    println!("Authorized users: {:?}", r.users);
    let n = r.generations.len();
    match action {
        "install" if n > 0 => {
            require(
                n == 1 && r.generations[0].package != "-",
                "Interrupted installation. Use repair or uninstall.",
            )?;
            r.generations[0].device(&base, "check")?;
            println!("Already installed. Use grant to authorize another account.");
            Ok(())
        }
        "install" | "repair" | "renew" => {
            if action == "renew" {
                require(
                    (n == 1 && r.active() == Some(0)) || (n == 2 && r.active() != Some(1)),
                    "Finish the previous operation first",
                )?;
                confirm(
                    "Create or resume a one-year signer and replace the driver. Retain old trust and package for rollback?",
                    "RENEW",
                )?;
                if n == 1 {
                    r.prepare(&base)?;
                }
            } else if n == 0 {
                if r.users.is_empty() {
                    require(
                        first,
                        "No authorized user. Run install with the intended account SID.",
                    )?;
                    r.access(&base, user, true)?;
                }
                r.prepare(&base)?;
            }
            let target = if action == "renew" {
                1
            } else {
                r.repair_target()?
            };
            let result = r.activate(&base, target, confirm);
            if let Err(error) = &result
                && action == "renew"
                && error.raw_os_error() != Some(REBOOT)
            {
                eprintln!("Renewal stopped: {error}");
                r = Record::load(&base)?;
                r.reconcile(&base, "rollback", confirm)?;
                r.check(&base)?;
                if r.active() != Some(0) || r.generations[0].device(&base, "check").is_err() {
                    eprintln!(
                        "Attempting to restore the previous package. If blocked, preserve both versions and run rollback after checking the device."
                    );
                    r.activate(&base, 0, confirm)?;
                }
            }
            result
        }
        "rollback" if n == 2 => {
            confirm("Reinstall the previous signed package?", "ROLLBACK")?;
            r.activate(&base, 0, confirm)
        }
        "retire" if n == 2 => {
            let active = r
                .generations
                .iter()
                .position(|g| g.package != "-")
                .ok_or_else(|| io::Error::other("No active package"))?;
            let current = &r.generations[active];
            current.device(&base, "check")?;
            current.invoke(&base, SIGN, &["after", &current.id])?;
            println!(
                "Retire only {}. Verify gameplay in the intended account first.",
                r.generations[1 - active].id
            );
            deletion_consent(
                &base,
                &r,
                std::slice::from_ref(&r.generations[1 - active]),
                confirm,
            )?;
            r.retire(&base, 1 - active)
        }
        "grant" | "revoke" => {
            if action == "grant" {
                win::validate_user(user)?;
            } else {
                require(
                    r.users.iter().any(|s| s == user),
                    "This SID is not an authorized member of NSPro2ConnectUsers",
                )?;
            }
            confirm(
                &format!("Change access?\n{action} NSPro2ConnectUsers\n{user}"),
                "CHANGE",
            )?;
            r.access(&base, user, action == "grant")
        }
        "uninstall" => {
            confirm(
                &format!(
                    "Remove all listed driver resources, group and SDK for all users? Personal files stay.\nNSPro2ConnectUsers\n{}",
                    r.users.join("\n")
                ),
                "UNINSTALL",
            )?;
            if n > 0 {
                deletion_consent(&base, &r, &r.generations, confirm)?;
            }
            for i in 0..n {
                if r.generations[i].package != "-" {
                    r.detach(&base, i)?;
                }
            }
            empty(&base)?;
            for i in (0..n).rev() {
                r.retire(&base, i)?;
            }
            for user in r.users.clone() {
                r.access(&base, &user, false)?;
            }
            let expiry = app.join(EXPIRY);
            if expiry.try_exists()? {
                drop(sdk::lock_file(&expiry, false)?);
                fs::remove_file(expiry)?;
            }
            if !finalizing {
                write_new(&base.join(FINAL), r.group.as_bytes(), true)?;
            }
            if win::group()?.is_some() {
                win::delete_group(&r.group)?;
            }
            require(win::group()?.is_none(), "Group still present")?;
            r.erase(&base)?;
            remove_helpers(&base, lock)?;
            drop(exclusive);
            drop(parent);
            execute(Action::Remove)
        }
        _ => Err(io::Error::other(
            "Action unavailable for this maintenance state",
        )),
    }
}

fn remove_helpers(base: &Path, lock: fs::File) -> io::Result<()> {
    let mut files = vec![];
    for (name, bytes) in HELPERS {
        let file = base.join(name);
        if file.try_exists()? {
            check_file(&file, bytes, true)?;
            files.push(file);
        }
    }
    count(base, 1 + files.len())?;
    for file in files {
        fs::remove_file(file)?;
    }
    fs::remove_file(base.join(FINAL))?;
    drop(lock);
    fs::remove_dir(base)
}

const ACTIONS: &str = "install repair renew rollback retire grant revoke uninstall";

fn available(r: &Record, pending: bool) -> Vec<&'static str> {
    let mut actions = vec![];
    let n = r.generations.len();
    let active = r.active();
    if n == 0 && r.users.is_empty() {
        actions.push("install");
    } else if n < 2 || active.is_some() || pending {
        actions.push("repair");
    }
    if (n == 1 && active == Some(0)) || (n == 2 && active != Some(1)) {
        actions.push("renew");
    }
    if n == 2 {
        actions.push("rollback");
        if active.is_some() && !pending {
            actions.push("retire");
        }
    }
    if active.is_some() && !pending {
        actions.push("grant");
        if !r.users.is_empty() {
            actions.push("revoke");
        }
    }
    actions.push("uninstall");
    actions
}

/// Read-only snapshot. Never provision helpers, reconcile a pending intent or
/// adopt an existing device here. The native helper repeats the full OEM and
/// device inventory (including nonpresent instances) during installation.
pub(crate) fn inspect() -> io::Result<Vec<&'static str>> {
    // SAFETY: read-only effective token query, no handles to release.
    if unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    win::check_platform()?;
    verify_embedded()?;
    let root = install_dir()?;
    let app = root.parent().unwrap();
    let _parent = app
        .try_exists()?
        .then(|| sdk::lock_dir(app, false))
        .transpose()?;
    let base = app.join("Driver");
    if !base.try_exists()? {
        require(
            win::group()?.is_none() && !app.join(EXPIRY).try_exists()?,
            "Existing group or expiry record. Do not adopt.",
        )?;
        return Ok(if preflight::driver_absent().map_err(io::Error::other)? {
            vec!["install"]
        } else {
            vec![]
        });
    }
    let _lock = sdk::lock_dir(&base, true)?;
    if base.join(FINAL).try_exists()? {
        return Ok(vec!["uninstall"]);
    }
    for (name, data) in HELPERS {
        check_file(&base.join(name), data, true)?;
    }
    let r = Record::load(&base)?;
    let pending = base.join(recovery::PENDING).try_exists()?;
    if pending {
        require(
            win::group()?.as_ref() == Some(&r.group),
            "Group changed during maintenance",
        )?;
    } else {
        r.check(&base)?;
    }
    Ok(available(&r, pending))
}

pub(crate) fn gui_action(
    action: &str,
    user: &str,
    mut prompt: impl FnMut(&str, &str) -> bool,
) -> io::Result<()> {
    require(record::sid(user), "Expected a Windows user SID")?;
    require(
        inspect()?.contains(&action),
        "Action unavailable for this maintenance state",
    )?;
    maintain(action, user, &mut |message, word| {
        if prompt(message, word) {
            Ok(())
        } else {
            Err(io::ErrorKind::Interrupted.into())
        }
    })
}

fn dispatch(args: &[OsString]) -> io::Result<bool> {
    let mut args = args.iter().map(|v| v.to_str().unwrap_or_default());
    let Some(cmd) = args.next() else {
        return Err(io::Error::other("driver preview | verify | manage"));
    };
    let supplied = args.next();
    require(
        args.next().is_none() && supplied.is_none_or(record::sid),
        "Invalid user SID or extra arguments",
    )?;
    match cmd {
        "preview" if supplied.is_none() => {
            println!(
                "Private Windows 11 x64 validation with code integrity, test signing off and Secure Boot or enforced HVCI. driver manage: {ACTIONS}\nMachine-wide WinUHid 0.1.0.0, NSPro2ConnectUsers, ROOT device, code signing key, LocalMachine Root and TrustedPublisher.\n{}\nUser: {}",
                install_dir()?.parent().unwrap().display(),
                win::current_user()?
            );
            return Ok(false);
        }
        "verify" if supplied.is_none() => {
            preflight::verify(&install_dir()?.join("sdk/WinUHidDevs.dll"))
                .map_err(|e| io::Error::other(e.to_string()))?;
            println!("SDK, driver and user access verified.");
            return Ok(false);
        }
        _ => {}
    }
    // SAFETY: read-only effective token query, no handles to release.
    require(
        unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0
            && io::stdin().is_terminal()
            && io::stdout().is_terminal(),
        "Run driver manage in an elevated interactive console",
    )?;
    let selected;
    let action = if cmd == "manage" {
        selected = input(ACTIONS)?;
        &selected
    } else {
        cmd
    };
    require(
        ACTIONS.split_whitespace().any(|s| s == action),
        "Unknown driver action",
    )?;
    let mut user = match supplied {
        Some(s) => s.to_owned(),
        None => win::current_user()?,
    };
    if cmd == "manage" && matches!(action, "grant" | "revoke") {
        let target = input(&format!("Windows user SID (Enter for {user})"))?;
        if !target.is_empty() {
            user = target;
        }
    }
    require(record::sid(&user), "Expected a Windows user SID")?;
    maintain(action, &user, &mut confirm)?;
    Ok(action == "uninstall" && cmd == "manage")
}

pub fn run(args: &[OsString]) -> ExitCode {
    let result = dispatch(args);
    if result
        .as_ref()
        .is_err_and(|e| e.raw_os_error() == Some(REBOOT))
    {
        eprintln!(
            "Windows requires a restart. Preserve the journal, restart manually, then retry maintenance."
        );
    } else if let Err(e) = &result {
        eprintln!(
            "Driver maintenance stopped: {e}\nPreserve the journal. Use repair to resume or rollback for a retained package. Do not force removal."
        );
    } else {
        println!("Done.");
    }
    if args.first().is_some_and(|s| s == "manage") && io::stdin().is_terminal() {
        let _ = input("Press Enter to exit");
    }
    match result {
        Err(e) if e.raw_os_error() == Some(REBOOT) => ExitCode::from(2),
        Ok(true) => ExitCode::from(10),
        Ok(false) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_inf_is_exact_and_injection_safe() {
        assert_eq!(
            inf("S-1-5-21-407260007-407260008-407260009-1707").unwrap(),
            FILES[3].1
        );
        assert!(inf("S-1-5-21-1)(A;;GA;;;WD").is_err());
        assert_ne!(inf("S-1-5-21-1-2-3-1001").unwrap(), FILES[3].1);
    }
    #[test]
    fn malformed_maintenance_commands_cannot_mutate() {
        for arg in ["--confirm", "S-1-5-1\n", "C:\\untrusted.exe", ""] {
            assert!(dispatch(&["install".into(), arg.into()]).is_err());
            assert!(gui_action("install", arg, |_, _| panic!("unexpected prompt")).is_err());
        }
    }

    #[test]
    fn gui_offers_recovery_for_each_recorded_generation_state() {
        let mut r = Record {
            group: "S-1-5-21-1-2-3-1001".into(),
            users: vec![],
            generations: vec![],
        };
        assert_eq!(available(&r, false), ["install", "uninstall"]);
        r.users.push("S-1-5-21-1-2-3-1002".into());
        assert_eq!(available(&r, false), ["repair", "uninstall"]);
        r.generations.push(Generation {
            id: "{11111111-0000-0000-0000-111111111111}".into(),
            cert: "A".repeat(64),
            cat: "B".repeat(64),
            stores: 0,
            package: "-".into(),
        });
        assert_eq!(available(&r, false), ["repair", "uninstall"]);
        r.generations[0].package = "oem1.inf".into();
        assert_eq!(
            available(&r, false),
            ["repair", "renew", "grant", "revoke", "uninstall"]
        );
        let mut next = r.generations[0].clone();
        next.id = next.id.replace('1', "2");
        next.cert = "C".repeat(64);
        next.package = "-".into();
        r.generations.push(next);
        assert!(available(&r, false).contains(&"retire"));
        assert!(!available(&r, true).contains(&"retire"));
        r.generations[0].package = "-".into();
        assert_eq!(available(&r, false), ["renew", "rollback", "uninstall"]);
        r.generations[1].package = "oem2.inf".into();
        assert_eq!(
            available(&r, false),
            [
                "repair",
                "rollback",
                "retire",
                "grant",
                "revoke",
                "uninstall"
            ]
        );
        r.users.clear();
        assert!(!available(&r, false).contains(&"revoke"));
    }
}
