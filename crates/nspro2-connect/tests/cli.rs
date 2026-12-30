use std::process::Command;

#[cfg(all(windows, target_arch = "x86_64", feature = "audio-probe"))]
#[test]
fn coexist_layout_is_explicit_and_never_bypasses_sdk_verification() {
    for (args, layout) in [
        (&[][..], "Position"),
        (&["--layout", "name"], "Name"),
        (&["--layout", "invalid"], ""),
        (&["--rumble", "off"], ""),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_nspro2-connect"))
            .args(["coexist", "--reviewed-dll", "WinUHidDevs.dll", "120", "2"])
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success());
        if layout.is_empty() {
            assert!(result.stdout.is_empty());
        } else {
            assert_eq!(
                String::from_utf8(result.stdout).unwrap(),
                format!("ABXY layout: {layout}\n")
            );
            assert!(String::from_utf8_lossy(&result.stderr).contains("absolute path"));
        }
    }
}

#[test]
fn version_prints_package_metadata() {
    let output = Command::new(env!("CARGO_BIN_EXE_nspro2-connect"))
        .arg("--version")
        .output()
        .expect("run nspro2-connect --version");

    let expected = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"), "\n");
    assert!(output.status.success());
    assert_eq!(output.stdout, expected.as_bytes());
    assert!(output.stderr.is_empty());
}

#[cfg(not(feature = "offline-bundle"))]
#[test]
fn connect_requires_an_explicit_reviewed_sdk() {
    for args in [
        &["connect"][..],
        &["connect", "--reviewed-dll"],
        &["connect", "--reviewed-dll", "WinUHidDevs.dll"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_nspro2-connect"))
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(!result.stderr.is_empty());
    }
}

#[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
#[test]
fn bundle_rejects_dll_overrides_and_exposes_notices_offline() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_nspro2-connect"))
            .args(args)
            .output()
            .unwrap()
    };
    for args in [
        &["connect", "--reviewed-dll", r"C:\WinUHidDevs.dll"][..],
        &["offline", "stage"],
        &["offline", "remove"],
    ] {
        let result = run(args);
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("offline preview"));
    }
    let preview = run(&["offline", "preview"]);
    assert!(preview.status.success());
    assert!(String::from_utf8_lossy(&preview.stdout).contains("WinUHidDriver.inf.template"));
    let notices = run(&["offline", "notices"]);
    assert!(notices.status.success());
    assert_eq!(
        notices.stdout,
        include_bytes!(concat!(env!("OUT_DIR"), "/NOTICES.txt"))
    );
}

#[cfg(all(windows, target_arch = "x86_64", not(feature = "offline-bundle")))]
#[test]
fn retry_rechecks_missing_sdk_without_starting_discovery() {
    use std::{io::Write, process::Stdio};
    let path = std::env::temp_dir()
        .join(format!("nspro2-missing-{}", std::process::id()))
        .join("WinUHidDevs.dll");
    assert!(!path.exists());
    let mut child = Command::new(env!("CARGO_BIN_EXE_nspro2-connect"))
        .args(["connect", "--reviewed-dll"])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"\n").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr)
            .matches("Press Enter to retry")
            .count(),
        2
    );
}
