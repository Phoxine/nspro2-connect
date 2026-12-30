mod access;
mod device;

use super::sdk::Sdk;
use std::{fmt, path::Path};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{DN_HAS_PROBLEM, DN_STARTED};

const SUPPORTED: &str = "0.1.0.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    MissingSdk,
    InvalidSdk,
    MissingDriver,
    Device,
    Version,
    Busy,
    Denied,
    SignIn,
    Query,
}

#[derive(Debug)]
pub struct Failure {
    pub kind: Kind,
    detail: String,
}

impl Kind {
    fn failure(self, detail: impl ToString) -> Failure {
        Failure {
            kind: self,
            detail: detail.to_string(),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let action = match self.kind {
            Kind::MissingSdk | Kind::InvalidSdk => {
                if cfg!(feature = "offline-bundle") {
                    "Run offline verify to check the installed WinUHidDevs.dll and WinUHid.dll"
                } else {
                    "Select the reviewed WinUHidDevs.dll and matching WinUHid.dll"
                }
            }
            Kind::MissingDriver => "Install the reviewed WinUHid driver first",
            Kind::Device => "Check WinUHid in Device Manager",
            Kind::Version => "Unsupported WinUHid driver",
            Kind::Busy => {
                "WinUHid is in use. Stop the other game session or wait for maintenance to finish, then retry"
            }
            Kind::Denied => "Check your account's WinUHid permissions",
            Kind::SignIn => "Sign out of Windows and sign in again to refresh WinUHid access",
            Kind::Query => "Cannot verify WinUHid. Check Device Manager and retry",
        };
        write!(f, "{action} ({})", self.detail)
    }
}

impl std::error::Error for Failure {}

struct Driver {
    status: u32,
    problem: u32,
    version: String,
}

fn check(
    driver: Result<Driver, Failure>,
    access: impl FnOnce() -> Result<(), Failure>,
) -> Result<(), Failure> {
    let Driver {
        status,
        problem,
        version,
    } = driver?;
    if status & (DN_STARTED | DN_HAS_PROBLEM) != DN_STARTED || problem != 0 {
        return Err(Kind::Device.failure(format!("status {status:#x}, problem {problem}")));
    }
    if version != SUPPORTED {
        return Err(Kind::Version.failure(format!("installed {version}, supported {SUPPORTED}")));
    }
    access()
}

fn sdk_failure(error: Box<dyn std::error::Error>) -> Failure {
    use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    let kind = match error.downcast_ref::<std::io::Error>() {
        Some(e) if e.kind() == std::io::ErrorKind::NotFound => Kind::MissingSdk,
        Some(e)
            if cfg!(feature = "offline-bundle")
                && matches!(
                    e.raw_os_error().map(|code| code as u32),
                    Some(ERROR_LOCK_VIOLATION | ERROR_SHARING_VIOLATION)
                ) =>
        {
            Kind::Busy
        }
        _ => Kind::InvalidSdk,
    };
    kind.failure(error)
}

/// Detect an existing device before an offline installation, even when the
/// SDK has not been staged. Unknown or ambiguous bindings never imply absence.
#[cfg(feature = "offline-bundle")]
pub fn driver_absent() -> Result<bool, Failure> {
    match device::query() {
        Ok(_) => Ok(false),
        Err(e) if e.kind == Kind::MissingDriver => Ok(true),
        Err(e) => Err(e),
    }
}

/// Report device health and user access independently of SDK staging.
#[cfg(feature = "offline-bundle")]
pub fn verify_driver() -> Result<(), Failure> {
    check(device::query(), access::probe)
}

pub fn verify(path: &Path) -> Result<Sdk, Failure> {
    // The shared SDK owner retains both pins and the bundled gameplay
    // reservation through output worker teardown, including timeout paths.
    let sdk = Sdk::for_gameplay(path).map_err(sdk_failure)?;
    check(device::query(), access::probe)?;
    Ok(sdk)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "offline-bundle")]
    fn only_lock_and_sharing_conflicts_report_busy() {
        for (code, expected) in [
            (32, Kind::Busy),
            (33, Kind::Busy),
            (5, Kind::InvalidSdk),
            (2, Kind::MissingSdk),
        ] {
            let err = sdk_failure(std::io::Error::from_raw_os_error(code).into());
            assert_eq!(err.kind, expected);
        }
    }

    fn normal() -> Driver {
        Driver {
            status: DN_STARTED,
            problem: 0,
            version: SUPPORTED.into(),
        }
    }

    #[test]
    fn each_attempt_requires_a_healthy_binding_before_access() {
        for (result, expected) in [
            (
                Err(Kind::MissingDriver.failure("absent")),
                Kind::MissingDriver,
            ),
            (Err(Kind::Query.failure("query")), Kind::Query),
            (
                Ok(Driver {
                    status: 0,
                    ..normal()
                }),
                Kind::Device,
            ),
            (
                Ok(Driver {
                    status: DN_HAS_PROBLEM | DN_STARTED,
                    ..normal()
                }),
                Kind::Device,
            ),
            (
                Ok(Driver {
                    problem: 22,
                    ..normal()
                }),
                Kind::Device,
            ),
            (
                Ok(Driver {
                    version: "0.2.0.0".into(),
                    ..normal()
                }),
                Kind::Version,
            ),
        ] {
            let e = check(result, || panic!("unexpected access")).unwrap_err();
            assert_eq!(e.kind, expected);
            if expected == Kind::Version {
                assert!(e.detail.contains(SUPPORTED) && e.detail.contains("0.2.0.0"));
            }
        }
        for kind in [Kind::Denied, Kind::SignIn, Kind::Query] {
            assert_eq!(
                check(Ok(normal()), || Err(kind.failure("access")))
                    .unwrap_err()
                    .kind,
                kind
            );
        }
        check(Ok(normal()), || Ok(())).unwrap();
    }

    #[test]
    #[cfg(not(feature = "offline-bundle"))]
    fn replaced_sdk_is_rejected_before_device_query() {
        let dir = std::env::temp_dir().join(format!("nspro2-sdk-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("WinUHidDevs.dll");
        std::fs::write(&path, b"replacement").unwrap();
        assert_eq!(verify(&path).err().unwrap().kind, Kind::MissingSdk);
        std::fs::write(dir.join("WinUHid.dll"), b"replacement").unwrap();
        let error = verify(&path).err().unwrap();
        assert_eq!(error.kind, Kind::InvalidSdk);
        assert!(error.detail.contains("SHA-256"));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(dir.join("WinUHid.dll")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[cfg(feature = "offline-bundle")]
    fn alternate_sdk_is_rejected_before_device_query() {
        let path = std::env::temp_dir().join("WinUHidDevs.dll");
        let error = verify(&path).err().unwrap();
        assert_eq!(error.kind, Kind::InvalidSdk);
        assert!(error.detail.contains("installed WinUHid SDK"));
    }

    #[test]
    #[ignore = "requires the reviewed local SDK and an authorized Windows login"]
    fn installed_pair() {
        #[cfg(not(feature = "offline-bundle"))]
        let path = std::env::current_dir()
            .unwrap()
            .join("../../local/03a-reviewed-sdk/WinUHidDevs.dll");
        #[cfg(feature = "offline-bundle")]
        let path = super::super::sdk::install_dir()
            .unwrap()
            .join("sdk")
            .join("WinUHidDevs.dll");
        for _ in 0..2 {
            verify(&path).unwrap();
        }
    }
}
