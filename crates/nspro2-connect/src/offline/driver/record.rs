//! Protected journal. No paths, executables or command strings come from the record.
use super::*;
const HEADER: &str = "NSPro2Connect/1 empty-root empty-store new-group";
const JOURNAL: &str = "journal";
const NEXT: &str = "journal.new";

pub(super) fn sid(value: &str) -> bool {
    value.strip_prefix("S-1-").is_some_and(|rest| {
        let fields: Vec<_> = rest.split('-').collect();
        (2..=16).contains(&fields.len())
            && fields
                .iter()
                .all(|v| v.parse::<u32>().is_ok_and(|n| n.to_string() == *v))
    })
}

pub(super) fn guid(value: &str) -> bool {
    value.len() == 38
        && value.bytes().enumerate().all(|(i, b)| match i {
            0 => b == b'{',
            37 => b == b'}',
            9 | 14 | 19 | 24 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub(super) fn oem(value: &str) -> bool {
    value
        .strip_prefix("oem")
        .and_then(|s| s.strip_suffix(".inf"))
        .is_some_and(|n| !n.is_empty() && n.len() <= 10 && n.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Debug, PartialEq, Clone)]
pub(super) struct Generation {
    pub id: String,
    pub cert: String,
    pub cat: String,
    // A bit is set only after adding to a previously empty store.
    pub stores: u8,
    pub package: String,
}

#[derive(Debug, PartialEq)]
pub(super) struct Record {
    pub group: String,
    pub users: Vec<String>,
    pub generations: Vec<Generation>,
}

impl Record {
    pub fn active(&self) -> Option<usize> {
        self.generations.iter().position(|g| g.package != "-")
    }

    pub fn repair_target(&self) -> io::Result<usize> {
        match (self.active(), self.generations.len()) {
            (Some(i), _) => Ok(i),
            (None, 1) => Ok(0),
            _ => Err(io::Error::other(
                "No active package. Explicitly select renew or rollback.",
            )),
        }
    }
    fn encode(&self) -> String {
        let mut s = format!("{HEADER}\n{}\n{}\n", self.group, self.users.join(" "));
        for g in &self.generations {
            s.push_str(&format!(
                "{} {} {} {} {}\n",
                g.id, g.cert, g.cat, g.stores, g.package
            ));
        }
        s
    }
    fn parse(text: &str) -> io::Result<Self> {
        let mut lines = text.lines();
        let bad = || io::Error::other("Unrecognized maintenance journal. Preserve all files.");
        require(lines.next() == Some(HEADER), "Missing empty baseline")?;
        let group = lines.next().ok_or_else(bad)?.to_owned();
        let users: Vec<String> = lines
            .next()
            .ok_or_else(bad)?
            .split_whitespace()
            .map(String::from)
            .collect();
        require(
            sid(&group) && users.iter().all(|s| sid(s)) && users.windows(2).all(|w| w[0] < w[1]),
            "Invalid SID inventory",
        )?;
        let mut generations: Vec<Generation> = vec![];
        for line in lines {
            let fields: Vec<_> = line.split(' ').collect();
            let [id, cert, cat, stores, package] = fields[..] else {
                return Err(bad());
            };
            let hash = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
            let stores = stores.parse::<u8>().map_err(|_| bad())?;
            if !guid(id)
                || !hash(cert)
                || !hash(cat)
                || stores > 3
                || (package != "-" && !oem(package))
                || generations.len() >= 2
                || generations.iter().any(|g| {
                    g.id.eq_ignore_ascii_case(id)
                        || g.cert == cert
                        || (g.package != "-" && package != "-")
                })
            {
                return Err(bad());
            }
            generations.push(Generation {
                id: id.into(),
                cert: cert.into(),
                cat: cat.into(),
                stores,
                package: package.into(),
            });
        }
        let result = Self {
            group,
            users,
            generations,
        };
        require(
            result.encode() == text,
            "Truncated or noncanonical maintenance journal",
        )?;
        Ok(result)
    }
    pub fn load(base: &Path) -> io::Result<Self> {
        let mut data = String::new();
        sdk::lock_file(&base.join(JOURNAL), true)?
            .take(65537)
            .read_to_string(&mut data)?;
        require(data.len() <= 65536, "Oversized journal")?;
        Self::parse(&data)
    }
    pub fn save(&self, base: &Path) -> io::Result<()> {
        let data = self.encode();
        require(
            data.len() <= 65536 && Self::parse(&data)? == *self,
            "Invalid journal update",
        )?;
        let next = base.join(NEXT);
        if next.try_exists()? {
            check_file(&next, data.as_bytes(), true)?;
        } else {
            write_new(&next, data.as_bytes(), true)?;
        }
        fs::rename(next, base.join(JOURNAL))
    }
    pub fn erase(&self, base: &Path) -> io::Result<()> {
        require(
            self.generations.is_empty() && self.users.is_empty() && Self::load(base)? == *self,
            "Pending resources",
        )?;
        fs::remove_file(base.join(JOURNAL))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> String {
        format!(
            "{HEADER}\nS-1-5-21-1-2-3-1002\nS-1-5-21-1-2-3-1001\n{{11111111-0000-0000-0000-111111111111}} {} {} 3 oem3.inf\n",
            "A".repeat(64),
            "B".repeat(64)
        )
    }
    #[test]
    fn reject_corrupt_or_ambiguous_ownership() {
        let s = sample();
        assert_eq!(Record::parse(&s).unwrap().encode(), s);
        for broken in [
            s.trim_end().to_string(),
            s.replace("oem3.inf", "../other.inf"),
            s.replace("11111111-", "..\\drivers"),
            s.replace(" 3 ", " 4 "),
            s.replace("S-1-", "S-1--"),
            format!("{s}{}\n", s.lines().last().unwrap()),
        ] {
            assert!(Record::parse(&broken).is_err());
        }
    }
    #[test]
    fn journal_preserves_rollback_identity() {
        let mut r = Record::parse(&sample()).unwrap();
        let mut next = r.generations[0].clone();
        next.id = next.id.replace('1', "2");
        next.cert = "C".repeat(64);
        next.package = "-".into();
        next.stores = 0;
        r.generations.push(next);
        assert_eq!(r.repair_target().unwrap(), 0);
        r.generations[0].package = "-".into();
        assert!(r.repair_target().is_err());
        r.generations[1].package = "oem5.inf".into();
        assert_eq!(r.repair_target().unwrap(), 1);
        assert_eq!(Record::parse(&r.encode()).unwrap(), r);
    }
}
