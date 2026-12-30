//! Pin the two reviewed x64 SDK artifacts. Manual builds rely on the operator
//! for directory security. Bundled builds lock the versioned installation.
mod pins;
#[cfg(feature = "offline-bundle")]
mod protected;
#[cfg(feature = "offline-bundle")]
pub use protected::{create_dir, create_file, install_dir, lock_dir, lock_file};

#[cfg(not(feature = "offline-bundle"))]
use std::os::windows::fs::OpenOptionsExt;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Sdk {
    path: PathBuf,
    _locks: Vec<File>,
}

impl Sdk {
    pub fn valid_path(path: &Path) -> bool {
        path.is_absolute() && path.file_name() == Some("WinUHidDevs.dll".as_ref())
    }

    pub fn verify(path: &Path) -> Result<Self> {
        Self::verify_inner(path, false)
    }

    pub(super) fn for_gameplay(path: &Path) -> Result<Self> {
        Self::verify_inner(path, cfg!(feature = "offline-bundle"))
    }

    fn verify_inner(path: &Path, exclusive: bool) -> Result<Self> {
        if !Self::valid_path(path) {
            return Err("Expected absolute path to WinUHidDevs.dll".into());
        }
        let mut locks = Vec::new();
        #[cfg(not(feature = "offline-bundle"))]
        let dir = path.parent().unwrap().canonicalize()?;
        #[cfg(feature = "offline-bundle")]
        let dir = {
            let version = install_dir()?;
            let sdk = version.join("sdk");
            // Compare path components so both Windows separators work. Only
            // the independently resolved known-folder path is ever opened.
            if path != sdk.join("WinUHidDevs.dll") {
                return Err("Use the installed WinUHid SDK for this build".into());
            }
            for parent in [version.parent().unwrap(), &version, &sdk] {
                locks.push(lock_dir(parent, false)?);
            }
            sdk
        };
        let mut count = 0;
        for entry in fs::read_dir(&dir)?.take(3) {
            entry?;
            count += 1;
        }
        if count < 2 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "Missing WinUHid.dll or WinUHidDevs.dll",
            )
            .into());
        }
        if count > 2 {
            return Err("Use an isolated directory with only the two reviewed DLLs".into());
        }
        for (name, expected) in pins::SDK {
            let file = dir.join(name);
            if !file.symlink_metadata()?.is_file() {
                return Err("Expected regular DLL".into());
            }
            // FILE_SHARE_READ prevents replacement or modification while in use.
            #[cfg(not(feature = "offline-bundle"))]
            let mut handle = File::options().read(true).share_mode(1).open(file)?;
            #[cfg(feature = "offline-bundle")]
            let mut handle = lock_file(&file, false)?;
            let mut data = Vec::new();
            (&mut handle)
                .take(16 * 1024 * 1024 + 1)
                .read_to_end(&mut data)?;
            let mut digest = [0u8; 32];
            // SAFETY: one-shot SHA-256 pseudo handle, no key. Both slices remain
            // live for this synchronous call and the input length is bounded.
            let status = unsafe {
                BCryptHash(
                    BCRYPT_SHA256_ALG_HANDLE,
                    std::ptr::null(),
                    0,
                    data.as_ptr(),
                    data.len() as u32,
                    digest.as_mut_ptr(),
                    32,
                )
            };
            let hash = digest
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<String>();
            if status != 0 || hash != expected {
                return Err(format!("Unreviewed SDK or SHA-256 failure: {name}").into());
            }
            if exclusive && name == pins::SDK[0].0 {
                reserve_gameplay(&handle)?;
            }
            locks.push(handle);
        }
        Ok(Self {
            path: dir.join("WinUHidDevs.dll"),
            _locks: locks,
        })
    }

    pub fn open(
        &self,
        feedback: std::sync::Arc<nspro2_core::feedback::Feedback>,
    ) -> Result<super::winuhid::Pad> {
        // SAFETY: exact ABI pinned above, restricted DLL search. The bundled
        // directory is locked, or a manual build uses an operator-reviewed path.
        unsafe { super::winuhid::open(&self.path, feedback) }
    }
}

// The first pinned DLL is shared by all logins. Reserve one byte at 4 GiB,
// beyond every accepted SDK image, so the loader and hash checks can still
// read the entire file. No data is written. Windows releases the reservation
// when the last owner of the SDK drops its handle, including on process exit.
fn reserve_gameplay(file: &File) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{
        Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx},
        System::IO::OVERLAPPED,
    };
    let mut range = OVERLAPPED::default();
    range.Anonymous.Anonymous.OffsetHigh = 1;
    // SAFETY: the verifier opened a synchronous read handle. With fail-fast
    // locking no pending operation can outlive this stack-allocated range.
    let locked = unsafe {
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut range,
        )
    };
    if locked == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(all(test, feature = "offline-bundle"))]
#[test]
fn gameplay_lease_blocks_another_process_until_the_last_owner_exits() {
    use std::sync::Arc;
    use windows_sys::Win32::Foundation::ERROR_LOCK_VIOLATION;
    const CHILD: &str = "NSPRO2_GAMEPLAY_LEASE_CHILD";
    let exe = std::env::current_exe().unwrap();
    let handle = Arc::new(File::open(&exe).unwrap());
    if std::env::var_os(CHILD).is_some() {
        assert_eq!(
            reserve_gameplay(&handle).unwrap_err().raw_os_error(),
            Some(ERROR_LOCK_VIOLATION as i32)
        );
        return;
    }
    reserve_gameplay(&handle).unwrap();
    let worker = handle.clone();
    drop(handle);
    assert!(
        std::process::Command::new(&exe)
            .arg("gameplay_lease_blocks_another_process_until_the_last_owner_exits")
            .env(CHILD, "1")
            .status()
            .unwrap()
            .success()
    );
    let next = File::open(exe).unwrap();
    drop(worker);
    reserve_gameplay(&next).unwrap();
}
