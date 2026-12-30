use super::{Failure, Kind};
use std::{
    fs::File,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    NetworkManagement::NetManagement::*,
    Security::*,
    Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
    System::WindowsProgramming::GetComputerNameW,
};

pub(super) fn probe() -> Result<(), Failure> {
    // Same open as WinUHid.cpp's synchronous version probe, without its IOCTL.
    File::options()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(r"\\.\WinUHid")
        .map(drop)
        .map_err(|error| {
            let kind = match error.kind() {
                std::io::ErrorKind::PermissionDenied if stale_token() => Kind::SignIn,
                std::io::ErrorKind::PermissionDenied => Kind::Denied,
                _ => Kind::Query,
            };
            kind.failure(error)
        })
}

// Only refine an actual denial when direct local membership can be proved.
// Failure to read account metadata never grants access or implies a stale token.
fn stale_token() -> bool {
    let stale = |name| group_enabled(name) == Some(false) && direct_member(name);
    stale("NSPro2WinUHid") || (cfg!(feature = "offline-bundle") && stale("NSPro2ConnectUsers"))
}

fn group_enabled(group: &str) -> Option<bool> {
    let mut name = [0u16; 256];
    let mut len = name.len() as u32;
    // SAFETY: the count is in UTF-16 units. Replace the trailing NUL with
    // the separator and local alias, avoiding a domain account lookup.
    if unsafe { GetComputerNameW(name.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    let alias = format!("\\{group}\0").encode_utf16().collect::<Vec<_>>();
    name.get_mut(len as usize..)?
        .get_mut(..alias.len())?
        .copy_from_slice(&alias);
    let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / 4];
    let mut domain = [0u16; 256];
    let (mut bytes, mut chars, mut usage, mut enabled) =
        (size_of_val(&sid) as u32, domain.len() as u32, 0, 0);
    // SAFETY: fixed strings, SID bytes and domain characters match writable buffers.
    // Null token asks Windows to check the effective token.
    unsafe {
        if LookupAccountNameW(
            null(),
            name.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut bytes,
            domain.as_mut_ptr(),
            &mut chars,
            &mut usage,
        ) == 0
            || usage != SidTypeAlias
            || CheckTokenMembership(null_mut(), sid.as_mut_ptr().cast(), &mut enabled) == 0
        {
            return None;
        }
    }
    Some(enabled != 0)
}

fn direct_member(group: &str) -> bool {
    let group: Vec<_> = group.encode_utf16().chain([0]).collect();
    let mut raw = null_mut();
    // SAFETY: this worker never impersonates. Take ownership only on success.
    let token = unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0 {
            return false;
        }
        OwnedHandle::from_raw_handle(raw)
    };
    let mut user = [0usize; 32];
    let mut len = 0;
    // SAFETY: pointer-aligned storage for TOKEN_USER plus its SID, live until
    // EqualSid returns. Level zero yields count SID records owned by NetAPI.
    unsafe {
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of_val(&user) as u32,
            &mut len,
        ) == 0
        {
            return false;
        }
        let current = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let (mut data, mut count, mut total) = (null_mut(), 0, 0);
        let status = NetLocalGroupGetMembers(
            null(),
            group.as_ptr(),
            0,
            &mut data,
            MAX_PREFERRED_LENGTH,
            &mut count,
            &mut total,
            null_mut(),
        );
        if data.is_null() {
            return false;
        }
        let member = status == 0
            && std::slice::from_raw_parts(data.cast::<LOCALGROUP_MEMBERS_INFO_0>(), count as usize)
                .iter()
                .any(|entry| EqualSid(current, entry.lgrmi0_sid) != 0);
        NetApiBufferFree(data.cast());
        member
    }
}

#[test]
#[ignore = "requires a direct member of the local WinUHid group after sign-in"]
fn authorized_login() {
    let name = if cfg!(feature = "offline-bundle") {
        "NSPro2ConnectUsers"
    } else {
        "NSPro2WinUHid"
    };
    assert_eq!(group_enabled(name), Some(true));
    assert!(direct_member(name));
}
