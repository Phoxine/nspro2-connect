//! Optional cleanup runs only in the original GUI, never in the admin child.
use super::{maintenance, persistence};
use std::{
    ffi::OsString,
    fs::{self, File},
    io,
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Globalization::lstrlenW,
    Storage::FileSystem::{
        DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo,
        SetFileInformationByHandle,
    },
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath},
};

fn known_dir() -> Option<PathBuf> {
    let mut raw = null_mut();
    // SAFETY: the shell allocates a terminated string on success. Copy it
    // before releasing the returned buffer on every path.
    let dir = unsafe {
        let hr = SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, null_mut(), &mut raw);
        let dir = (hr >= 0 && !raw.is_null())
            .then(|| OsString::from_wide(std::slice::from_raw_parts(raw, lstrlenW(raw) as usize)));
        CoTaskMemFree(raw.cast());
        PathBuf::from(dir?)
    };
    let Some(Component::Prefix(prefix)) = dir.components().next() else {
        return None;
    };
    let path = dir.join("NSPro2 Connect");
    (matches!(prefix.kind(), Prefix::Disk(_))
        && dir.is_absolute()
        && persistence::personal_dir().as_ref() == Some(&path))
    .then_some(path)
}

fn owned(name: &str) -> bool {
    matches!(
        name,
        "settings.toml" | "settings.bak" | "app.log" | "app.1.log" | "app.2.log" | "app.3.log"
    ) || name
        .strip_prefix("settings.invalid-")
        .and_then(|part| part.strip_suffix(".toml"))
        .is_some_and(|stamp| !stamp.is_empty() && stamp.bytes().all(|c| c.is_ascii_digit()))
}

pub(super) fn clear(dir: &Path, sid: &str) -> io::Result<()> {
    if maintenance::admin()
        || crate::virtual_gamepad::identity::current_user()? != sid
        || known_dir().as_deref() != Some(dir)
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    clear_files(dir)
}

fn clear_files(dir: &Path) -> io::Result<()> {
    // Deny rename/delete while enumerating the app directory, and never
    // descend into junctions, symlinks, or arbitrary user-created subfolders.
    let lock = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)?;
    if lock.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // Exclude both writers across all sessions before deleting anything.
    // Keep the names reserved until cleanup succeeds, including lock cleanup.
    let mut writers = Vec::new();
    for name in ["settings.lock", "app.log.lock"] {
        let writer = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .access_mode(windows_sys::Win32::Foundation::GENERIC_WRITE | DELETE)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(dir.join(name))?;
        if writer.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        writer.try_lock()?;
        writers.push(writer);
    }
    let mut files = Vec::new();
    for child in fs::read_dir(dir)? {
        let child = child?;
        if child.file_name().to_str().is_some_and(owned) {
            let meta = child.metadata()?;
            if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            files.push(child.path());
        }
    }
    for file in files {
        fs::remove_file(file)?;
    }
    for writer in writers {
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: mark the exact exclusive handle for deletion at close.
        // The initialized structure lives until the synchronous call returns.
        if unsafe {
            SetFileInformationByHandle(
                writer.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_ref(&disposition).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[test]
fn cleanup_skips_unrecognized_files_and_refuses_named_directories() {
    let dir = std::env::temp_dir().join(format!("nspro2-clear-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let keep = dir.join("settings.invalid-custom.toml");
    let log = dir.join("app.2.log");
    let backup = dir.join("settings.invalid-123456.toml");
    for file in [&keep, &log, &backup] {
        fs::write(file, b"test").unwrap();
    }
    fs::create_dir(dir.join("settings.toml")).unwrap();
    assert!(clear_files(&dir).is_err());
    assert!(log.exists() && backup.exists());
    fs::remove_dir(dir.join("settings.toml")).unwrap();
    for name in ["settings.lock", "app.log.lock"] {
        let writer = File::create(dir.join(name)).unwrap();
        writer.try_lock().unwrap();
        assert!(clear_files(&dir).is_err());
        assert!(log.exists() && backup.exists());
    }
    clear_files(&dir).unwrap();
    assert!(!log.exists() && !backup.exists());
    assert!(keep.exists());
    fs::remove_file(keep).unwrap();
    fs::remove_dir(dir).unwrap();
}
