//! Launch only the current executable. The elevated process rechecks identity
//! and separately confirms each machine operation in its own window.
mod window;
use crate::gui::Language;
use std::{
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::null_mut,
};
pub(crate) use window::run;
use windows_sys::{
    Win32::{
        Foundation::WAIT_OBJECT_0,
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        },
        UI::{
            Shell::{
                IsUserAnAdmin, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
                SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::w,
};

pub(super) fn admin() -> bool {
    // SAFETY: queries the calling token without arguments or ownership transfer.
    unsafe { IsUserAnAdmin() != 0 }
}

fn arguments(sid: &str, lang: Language, pixel: bool) -> Option<String> {
    let mut parts = sid.strip_prefix("S-1-")?.split('-');
    let authority = parts.next()?.parse::<u64>().ok()?;
    let sub = parts.collect::<Vec<_>>();
    (authority < (1 << 48)
        && (1..=15).contains(&sub.len())
        && sid.bytes().skip(2).all(|c| c.is_ascii_digit() || c == b'-')
        && sub.iter().all(|part| part.parse::<u32>().is_ok()))
    .then(|| format!("driver-window {sid} {lang:?} {pixel}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Stage,
    Manage,
}

pub(super) fn launch(
    sid: &str,
    operation: Operation,
    lang: Language,
    pixel: bool,
) -> io::Result<u32> {
    if admin() || crate::virtual_gamepad::identity::current_user()? != sid {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let args = match operation {
        Operation::Stage => "offline stage --confirm".to_owned(),
        Operation::Manage => arguments(sid, lang, pixel).ok_or(io::ErrorKind::InvalidInput)?,
    };
    let params = args.encode_utf16().chain([0]).collect::<Vec<_>>();
    let exe = std::env::current_exe()?;
    let path = exe.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: path.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: this dedicated worker balances COM initialization on the
    // same thread. The shell consumes the terminated buffers synchronously.
    let launched = unsafe {
        let result = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        if result < 0 {
            return Err(io::Error::other("COM initialization failed"));
        }
        let launched = (ShellExecuteExW(&mut info) != 0)
            .then_some(())
            .ok_or_else(io::Error::last_os_error);
        CoUninitialize();
        launched
    };
    launched?;
    if info.hProcess.is_null() {
        return Err(io::Error::other("No maintenance process"));
    }
    // SAFETY: SEE_MASK_NOCLOSEPROCESS transfers a single process handle.
    // Keep it open through the wait and synchronous exit-code read.
    unsafe {
        let process = OwnedHandle::from_raw_handle(info.hProcess);
        let mut code = 0;
        if WaitForSingleObject(process.as_raw_handle(), INFINITE) != WAIT_OBJECT_0
            || GetExitCodeProcess(process.as_raw_handle(), &mut code) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(code)
    }
}

#[test]
fn maintenance_uses_one_numeric_sid_argument_only() {
    let sid = "S-1-5-21-111-222-333-1001";
    assert_eq!(
        arguments(sid, Language::English, true).unwrap(),
        format!("driver-window {sid} English true")
    );
    for bad in [
        "S-1-5",
        "S-1-5--21",
        "S-1-5-21-0 --confirm",
        "S-1-5-1\0",
        "S-1-5-+1",
        "S-1-5-4294967296",
        "DOMAIN\\user",
    ] {
        assert_eq!(arguments(bad, Language::English, false), None);
    }
}
