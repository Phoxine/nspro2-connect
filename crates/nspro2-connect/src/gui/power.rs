//! Power notifications must reach an active session even when the GUI is
//! hidden, a native menu is open or the notification icon is unavailable.
use crate::app::live::PowerGate;
use std::{ffi::c_void, io, ptr::null_mut, sync::LazyLock};
use windows_sys::Win32::{
    System::Power::{
        DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, PowerRegisterSuspendResumeNotification,
        PowerUnregisterSuspendResumeNotification,
    },
    UI::WindowsAndMessaging::{
        DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    },
};

pub(super) static GATE: LazyLock<PowerGate> = LazyLock::new(PowerGate::default);

unsafe extern "system" fn notify(_: *const c_void, event: u32, _: *const c_void) -> u32 {
    match event {
        PBT_APMSUSPEND => GATE.suspend(),
        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => GATE.resume(),
        _ => {}
    }
    0
}

pub(super) struct Registration(HPOWERNOTIFY);

impl Registration {
    pub(super) fn new() -> io::Result<Self> {
        let mut params = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(notify),
            Context: null_mut(),
        };
        let mut handle = null_mut();
        // SAFETY: Windows copies the subscription during registration. The
        // callback uses only process-lifetime state, even during teardown.
        let error = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                (&raw mut params).cast(),
                &mut handle,
            )
        };
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        Ok(Self(handle as HPOWERNOTIFY))
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: This guard uniquely owns a successful registration.
        unsafe { PowerUnregisterSuspendResumeNotification(self.0) };
    }
}

#[test]
fn windows_subscription_and_synthetic_power_cycle() {
    let _registration = Registration::new().unwrap();
    let mut connection = crate::app::live::Connection::with_power(GATE.clone());
    // SAFETY: The callback ignores both pointer arguments. No system power
    // transition is requested by calling our own function.
    unsafe {
        notify(null_mut(), PBT_APMSUSPEND, null_mut());
        notify(null_mut(), PBT_APMRESUMEAUTOMATIC, null_mut());
        notify(null_mut(), PBT_APMRESUMESUSPEND, null_mut());
    }
    assert!(connection.observe_suspend());
    assert!(!connection.observe_suspend());
}
