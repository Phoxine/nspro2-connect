//! Windows x64 offline installation. Callers hold the validated parent directory
//! handles for all operations below Program Files and use fixed child names.
use std::{
    ffi::OsString,
    fs::File,
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE, LocalFree},
    Globalization::lstrlenW,
    Security::{
        Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW,
            ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
            SE_FILE_OBJECT,
        },
        DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
        SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::{
        CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ, FILE_SHARE_WRITE,
    },
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_ProgramFilesX64, SHGetKnownFolderPath},
};

/// Resolve the machine's x64 Program Files known folder independently of the
/// executable location, saved preferences and the caller's ProgramFiles variable.
pub fn install_dir() -> io::Result<PathBuf> {
    let mut raw = null_mut();
    // SAFETY: the shell writes a CoTaskMem-owned, terminated path on success.
    // Always free its output, including when the HRESULT reports failure.
    let folder = unsafe {
        let hr = SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, 0, null_mut(), &mut raw);
        let folder = if hr < 0 || raw.is_null() {
            Err(io::Error::other(format!(
                "Program Files lookup failed: {hr:#x}"
            )))
        } else {
            Ok(OsString::from_wide(std::slice::from_raw_parts(
                raw,
                lstrlenW(raw) as usize,
            )))
        };
        CoTaskMemFree(raw.cast());
        folder?
    };
    let folder = PathBuf::from(folder);
    if !folder.is_absolute()
        || folder.symlink_metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(io::Error::other("Unsafe Program Files path"));
    }
    Ok(folder
        .join("NSPro2 Connect")
        .join(env!("CARGO_PKG_VERSION")))
}

// No inheritance. Set the owner and DACL atomically on each new object.
// BA and SYSTEM have full control. BU gets FILE_GENERIC_READ | FILE_GENERIC_EXECUTE
// on public resources only. Maintenance records and their directory stay private.
fn policy(private: bool) -> &'static str {
    if private {
        "O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)"
    } else {
        "O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x1200a9;;;BU)"
    }
}

const SECURITY: u32 = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: both constructors obtain an owned Windows LocalAlloc buffer.
        unsafe { LocalFree(self.0) };
    }
}

impl Descriptor {
    fn parse(sddl: &str) -> io::Result<Self> {
        let wide: Vec<_> = sddl.encode_utf16().chain([0]).collect();
        let mut raw = null_mut();
        // SAFETY: SDDL is terminated. Only a successful call transfers ownership.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut raw,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(raw))
    }

    fn from_file(file: &File) -> io::Result<Self> {
        let mut raw = null_mut();
        // SAFETY: the borrowed, locked file or directory stays open for the
        // query. The returned descriptor owns all its SID and ACL storage.
        let status = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                SECURITY,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut raw,
            )
        };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        Ok(Self(raw))
    }

    fn check(&self, private: bool) -> io::Result<()> {
        let mut raw = null_mut();
        // SAFETY: conversion reads a live security descriptor and returns an
        // independent terminated string allocated with LocalAlloc on success.
        let sddl = unsafe {
            if ConvertSecurityDescriptorToStringSecurityDescriptorW(
                self.0,
                SDDL_REVISION_1,
                SECURITY,
                &mut raw,
                null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let value = String::from_utf16(std::slice::from_raw_parts(raw, lstrlenW(raw) as usize));
            LocalFree(raw.cast());
            value.map_err(io::Error::other)?
        };
        // Windows may mark the ACL auto-inherited even when protected. Require
        // protection and the exact ACEs. Only SYSTEM may substitute as owner.
        let normalized = sddl
            .replacen("O:SYD:", "O:BAD:", 1)
            .replacen("D:PAI(", "D:P(", 1);
        if normalized != policy(private) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Unexpected installation owner or permissions",
            ));
        }
        Ok(())
    }
}

fn create<T>(
    path: &Path,
    private: bool,
    action: impl FnOnce(*const u16, &SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    let mut wide: Vec<_> = path.as_os_str().encode_wide().collect();
    if !path.is_absolute() || wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid installation path",
        ));
    }
    wide.push(0);
    let descriptor = Descriptor::parse(policy(private))?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    action(wide.as_ptr(), &attributes)
}

pub fn create_dir(path: &Path, private: bool) -> io::Result<()> {
    create(path, private, |name, attributes| {
        // SAFETY: create keeps the terminated path and descriptor alive.
        if unsafe { CreateDirectoryW(name, attributes) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    })
}

pub fn create_file(path: &Path, private: bool) -> io::Result<File> {
    create(path, private, |name, attributes| {
        // SAFETY: create keeps both inputs alive. Never follow or replace an
        // existing leaf. Transfer the non-inheritable handle to File once.
        unsafe {
            let raw = CreateFileW(
                name,
                GENERIC_WRITE,
                0,
                attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            );
            if raw == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(File::from_raw_handle(raw))
        }
    })
}

fn lock(path: &Path, private: bool, directory: bool) -> io::Result<File> {
    let mut options = File::options();
    options.read(true).share_mode(FILE_SHARE_READ);
    if directory {
        options
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS);
    } else {
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || metadata.is_dir() != directory
        || (!directory && !metadata.is_file())
    {
        return Err(io::Error::other(
            "Unexpected installation object or reparse point",
        ));
    }
    Descriptor::from_file(&file)?.check(private)?;
    Ok(file)
}

pub fn lock_dir(path: &Path, private: bool) -> io::Result<File> {
    lock(path, private, true)
}

pub fn lock_file(path: &Path, private: bool) -> io::Result<File> {
    lock(path, private, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_and_readable_permissions_are_not_interchangeable() {
        for private in [false, true] {
            let descriptor = Descriptor::parse(policy(private)).unwrap();
            descriptor.check(private).unwrap();
            assert!(descriptor.check(!private).is_err());
            let system = policy(private).replacen("O:BA", "O:SY", 1);
            Descriptor::parse(&system).unwrap().check(private).unwrap();
        }
    }

    #[test]
    fn reject_other_owner_inheritance_or_write_permissions() {
        for sddl in [
            policy(false).replacen("O:BA", "O:BU", 1),
            policy(false).replace("D:P", "D:"),
            policy(false).replace("0x1200a9", "FA"),
            format!("{}(A;;FA;;;WD)", policy(false)),
        ] {
            assert!(Descriptor::parse(&sddl).unwrap().check(false).is_err());
        }
    }

    #[test]
    fn fixed_version_under_known_folder() {
        let path = install_dir().unwrap();
        assert!(path.is_absolute());
        assert!(path.ends_with(Path::new("NSPro2 Connect").join(env!("CARGO_PKG_VERSION"))));
        assert!(create_file(Path::new("relative.dll"), false).is_err());
    }

    #[test]
    fn spoofed_program_files_does_not_redirect_installation() {
        // Give a child process its own environment instead of mutating the
        // environment shared by concurrently running tests.
        const EXPECTED: &str = "NSPRO2_TEST_EXPECTED_INSTALL_DIR";
        if let Some(expected) = std::env::var_os(EXPECTED) {
            assert_eq!(install_dir().unwrap(), PathBuf::from(expected));
            return;
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("spoofed_program_files_does_not_redirect_installation")
            .env(EXPECTED, install_dir().unwrap())
            .env("ProgramFiles", std::env::temp_dir())
            .env("ProgramW6432", std::env::temp_dir())
            .status()
            .unwrap();
        assert!(status.success());
    }
}
