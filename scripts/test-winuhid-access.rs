//! Standalone x64 VM probe. Keep this open identical to preflight/access.rs.
use std::{fs::File, io, os::windows::fs::OpenOptionsExt, process::ExitCode};

fn classify(result: io::Result<()>, authorized: bool) -> (u8, Option<i32>) {
    match result {
        Ok(()) if authorized => (0, Some(0)),
        Ok(()) => (2, Some(0)), // stop the deployment trial immediately
        Err(e) if !authorized && e.raw_os_error() == Some(5) => (0, Some(5)),
        Err(e) => (1, e.raw_os_error()),
    }
}

fn main() -> ExitCode {
    let authorized = match std::env::args().nth(1).as_deref() {
        Some("allow") => true,
        Some("deny") => false,
        _ => return ExitCode::FAILURE,
    };
    let result = File::options()
        .read(true)
        .write(true)
        .share_mode(1 | 2 | 4) // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        .open(r"\\.\WinUHid")
        .map(drop);
    let (status, code) = classify(result, authorized);
    println!("WinUHid authorized={authorized} win32={code:?}");
    ExitCode::from(status)
}

#[test]
fn unexpected_open_stops_trial() {
    assert_eq!(classify(Ok(()), false), (2, Some(0)));
    assert_eq!(classify(Ok(()), true), (0, Some(0)));
}

#[test]
fn only_exact_access_denied_passes_negative_case() {
    for code in [2, 5, 32, 1314] {
        let error = || Err(io::Error::from_raw_os_error(code));
        assert_eq!(classify(error(), false), (u8::from(code != 5), Some(code)));
        assert_eq!(classify(error(), true), (1, Some(code)));
    }
    assert_eq!(
        classify(Err(io::ErrorKind::PermissionDenied.into()), false),
        (1, None)
    );
}
