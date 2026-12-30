//! Native single-file picker. Selection never substitutes for SDK verification.
use windows_sys::Win32::UI::{
    Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_FILEMUSTEXIST,
        OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    },
    Input::KeyboardAndMouse::GetActiveWindow,
};

pub(super) fn browse() -> Result<Option<String>, String> {
    let mut path = vec![0u16; 32768];
    let filter: Vec<_> = "WinUHidDevs.dll\0WinUHidDevs.dll\0\0"
        .encode_utf16()
        .collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        // SAFETY: borrowed window on the calling GUI thread, or null.
        hwndOwner: unsafe { GetActiveWindow() },
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    // SAFETY: the double-NUL filter and writable buffer (capacity in WCHARs)
    // outlive the synchronous dialog. No hooks or callbacks are registered.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        // SAFETY: read this thread's dialog error immediately after failure.
        return match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            code => Err(format!("GetOpenFileNameW failed ({code:#x})")),
        };
    }
    let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    String::from_utf16(&path[..len])
        .map(Some)
        .map_err(|_| "Invalid UTF-16 in file path".into())
}
