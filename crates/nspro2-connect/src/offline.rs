//! Offline resources and separately confirmed machine maintenance.
pub mod driver;
use crate::{
    bundle_manifest::{self, INPUTS},
    virtual_gamepad::sdk,
};
pub use sdk::install_dir;
use std::{
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

pub const NOTICES: &str = include_str!(concat!(env!("OUT_DIR"), "/NOTICES.txt"));
const FILES: [(&str, &[u8]); 5] = [
    (
        "sdk/WinUHid.dll",
        include_bytes!(concat!(env!("OUT_DIR"), "/BASE.DLL")),
    ),
    (
        "sdk/WinUHidDevs.dll",
        include_bytes!(concat!(env!("OUT_DIR"), "/DEVS.DLL")),
    ),
    (
        "driver/WinUHidDriver.dll",
        include_bytes!(concat!(env!("OUT_DIR"), "/LAB.DLL")),
    ),
    (
        "driver/WinUHidDriver.inf.template",
        include_bytes!(concat!(env!("OUT_DIR"), "/LAB.INF")),
    ),
    ("NOTICES.txt", NOTICES.as_bytes()),
];
const DIRS: [&str; 3] = ["sdk", "driver", "maintenance"];
const RECEIPT: &str = "maintenance/resources.txt";

fn receipt() -> String {
    let mut text = format!(
        "NSPro2 Connect {} offline resources\n",
        env!("CARGO_PKG_VERSION")
    );
    for ((name, _), (_, hash)) in FILES.iter().zip(INPUTS) {
        text.push_str(&format!("{hash}  {name}\n"));
    }
    text
}

pub fn installed() -> bool {
    install_dir().is_ok_and(|root| FILES.iter().all(|(name, _)| root.join(name).is_file()))
}

fn require(ok: bool, reason: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            reason.to_owned(),
        ))
    }
}

fn verify_embedded() -> io::Result<()> {
    for ((name, bytes), (_, hash)) in FILES.iter().zip(INPUTS) {
        require(bundle_manifest::matches(bytes, hash), name)?;
    }
    Ok(())
}

fn count(path: &Path, expected: usize) -> io::Result<()> {
    let entries = fs::read_dir(path)?
        .take(expected + 1)
        .collect::<io::Result<Vec<_>>>()?;
    require(
        entries.len() == expected,
        "Unexpected installation contents",
    )
}

fn check_file(path: &Path, expected: &[u8], private: bool) -> io::Result<()> {
    let file = sdk::lock_file(path, private)?;
    let mut data = Vec::new();
    file.take(expected.len() as u64 + 1)
        .read_to_end(&mut data)?;
    require(data == expected, "Resource mismatch")
}

fn verify(root: &Path, admin: bool) -> io::Result<()> {
    let _root = sdk::lock_dir(root, false)?;
    count(root, 4)?;
    for child in DIRS {
        let private = child == "maintenance";
        if !private || admin {
            let dir = root.join(child);
            let _lock = sdk::lock_dir(&dir, private)?;
            count(&dir, if private { 1 } else { 2 })?;
            if private {
                check_file(&root.join(RECEIPT), receipt().as_bytes(), true)?;
            }
            for (name, bytes) in FILES {
                if Path::new(name).starts_with(child) {
                    check_file(&root.join(name), bytes, false)?;
                }
            }
        }
    }
    check_file(&root.join("NOTICES.txt"), NOTICES.as_bytes(), false)
}

fn write_new(path: &Path, data: &[u8], private: bool) -> io::Result<()> {
    let mut file = sdk::create_file(path, private)?;
    file.write_all(data)?;
    file.sync_all()
}

// Only called on our newly created staging directory or a fully verified version.
// Never recursively delete an installation tree or follow unrecognized children.
fn discard(root: &Path) -> io::Result<()> {
    let root_lock = sdk::lock_dir(root, false)?;
    for child in DIRS {
        let dir = root.join(child);
        if !dir.try_exists()? {
            continue;
        }
        let lock = sdk::lock_dir(&dir, child == "maintenance")?;
        for name in FILES.iter().map(|v| v.0).chain([RECEIPT]) {
            let path = root.join(name);
            if Path::new(name).starts_with(child) && path.try_exists()? {
                fs::remove_file(path)?;
            }
        }
        drop(lock);
        fs::remove_dir(dir)?;
    }
    let notice = root.join("NOTICES.txt");
    if notice.try_exists()? {
        fs::remove_file(notice)?;
    }
    drop(root_lock);
    fs::remove_dir(root)
}

fn stage(root: &Path) -> io::Result<()> {
    if root.try_exists()? {
        return verify(root, true);
    }
    let pending = root.with_added_extension("staging");
    sdk::create_dir(&pending, false)?;
    let result = (|| {
        let lock = sdk::lock_dir(&pending, false)?;
        for dir in DIRS {
            sdk::create_dir(&pending.join(dir), dir == "maintenance")?;
        }
        for (name, bytes) in FILES {
            write_new(&pending.join(name), bytes, false)?;
        }
        write_new(&pending.join(RECEIPT), receipt().as_bytes(), true)?;
        verify(&pending, true)?;
        drop(lock);
        fs::rename(&pending, root)
    })();
    if result.is_err()
        && let Err(e) = discard(&pending)
    {
        eprintln!("Staging cleanup incomplete: {e}");
    }
    result
}

#[derive(PartialEq, Debug)]
enum Action {
    Preview,
    Notices,
    Verify,
    Stage,
    Remove,
}

fn parse(args: &[OsString]) -> io::Result<Action> {
    match args {
        [cmd] if cmd == "preview" => Ok(Action::Preview),
        [cmd] if cmd == "notices" => Ok(Action::Notices),
        [cmd] if cmd == "verify" => Ok(Action::Verify),
        [cmd, flag] if cmd == "stage" && flag == "--confirm" => Ok(Action::Stage),
        [cmd, flag] if cmd == "remove" && flag == "--confirm" => Ok(Action::Remove),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "offline preview | notices | verify | stage --confirm | remove --confirm",
        )),
    }
}

fn execute(action: Action) -> io::Result<()> {
    verify_embedded()?;
    if action == Action::Notices {
        return io::stdout().lock().write_all(NOTICES.as_bytes());
    }
    let root = install_dir()?;
    let app = root.parent().unwrap();
    println!(
        "Local validation only. No driver installation or trust changes.\n{}",
        root.display()
    );
    if action == Action::Preview {
        print!("{}", receipt());
        println!("Administrators only: {RECEIPT}");
        return Ok(());
    }
    // SAFETY: Shell checks the effective token, no arguments or owned objects.
    let admin = unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0;
    if action != Action::Verify && !admin {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Resource maintenance requires an administrator",
        ));
    }
    if action == Action::Stage && !app.try_exists()? {
        sdk::create_dir(app, false)?;
    }
    let parent = sdk::lock_dir(app, false)?;
    for suffix in ["staging", "removing"] {
        let leftover = root.with_added_extension(suffix);
        if leftover.try_exists()? {
            return Err(io::Error::other(format!(
                "Interrupted operation. Have an administrator inspect {} before retrying",
                leftover.display()
            )));
        }
    }
    if action == Action::Stage {
        stage(&root)?;
    }
    verify(&root, admin)?;
    if action == Action::Remove {
        require(
            !app.join("Driver").try_exists()?,
            "Use driver uninstall while maintenance records exist",
        )?;
        let retired = root.with_added_extension("removing");
        // Refuse removal while readers are using a resource, before moving the version.
        use std::os::windows::fs::OpenOptionsExt;
        for name in FILES.iter().map(|v| v.0).chain([RECEIPT]) {
            fs::File::options()
                .read(true)
                .share_mode(0)
                .open(root.join(name))?;
        }
        fs::rename(&root, &retired)?;
        verify(&retired, true)?;
        discard(&retired)?;
        drop(parent);
        if fs::read_dir(app)?.next().is_none() {
            fs::remove_dir(app)?;
        }
        println!("Versioned resources removed.");
    } else {
        let _sdk = sdk::Sdk::verify(&root.join("sdk").join("WinUHidDevs.dll"))
            .map_err(|e| io::Error::other(e.to_string()))?;
        println!("Resources verified. Administrator receipt checked: {admin}");
    }
    Ok(())
}

pub fn run(args: &[OsString]) -> ExitCode {
    match parse(args).and_then(execute) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Offline resources: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maintenance_requires_explicit_confirmation_and_fixed_paths() {
        for cmd in ["stage", "remove"] {
            assert!(parse(&[cmd.into()]).is_err());
            assert!(parse(&[cmd.into(), "--confirm".into(), "C:\\".into()]).is_err());
            assert!(parse(&[cmd.into(), "--confirm".into()]).is_ok());
        }
    }
    #[test]
    fn embedded_allowlist_rejects_substitutions() {
        verify_embedded().unwrap();
        for ((_, bytes), (_, hash)) in FILES.iter().zip(INPUTS) {
            assert!(!bundle_manifest::matches(&bytes[1..], hash));
            assert!(!bundle_manifest::matches(&[], hash));
        }
        assert!(NOTICES.contains("Copyright (c) 2025 Cameron Gutman"));
        assert!(receipt().contains("WinUHidDriver.inf.template"));
    }
}
