use libloading::os::windows::Library;
use nspro2_core::{controller::Xbox, feedback::Feedback};
use std::{
    ffi::c_void,
    io::{self, Write},
    path::Path,
    ptr,
    sync::Arc,
    sync::atomic::{AtomicU32, Ordering},
};

// MSVC pack(1) WinUHidXOne.h. Each 10-bit trigger occupies one USHORT.
type Report = [u8; 17];
type Handle = *mut c_void;
type Callback = extern "C" fn(Handle, u8, u8, u8, u8);
type Create = unsafe extern "C" fn(*const c_void, Callback, Handle) -> Handle;
type Initialize = unsafe extern "C" fn(*mut Report);
type Submit = unsafe extern "C" fn(Handle, *const Report) -> i32;
type Destroy = unsafe extern "C" fn(Handle);

static ACTIVE: AtomicU32 = AtomicU32::new(0);
static STOPPED: AtomicU32 = AtomicU32::new(0);
static INVALID: AtomicU32 = AtomicU32::new(0);

// SDK rumble thread. Never block, allocate or unwind.
extern "C" fn rumble(context: Handle, left: u8, right: u8, lt: u8, rt: u8) {
    // SAFETY: open supplies Arc::as_ptr. The owner survives Create and
    // Destroy joins the SDK callback thread before the Arc is released.
    if let Some(mailbox) = unsafe { context.cast::<Feedback>().as_ref() } {
        mailbox.push([left, right, lt, rt]);
    }
    let counter = match left.max(right).max(lt).max(rt) {
        0 => &STOPPED,
        1..=100 => &ACTIVE,
        _ => &INVALID,
    };
    counter.fetch_add(1, Ordering::Relaxed);
}

pub struct Pad {
    handle: Handle,
    submit: Submit,
    destroy: Destroy,
    neutral: Report,
    _sdk: Library,
    _feedback: Arc<Feedback>,
}

impl Pad {
    pub fn send_state(&self, state: Xbox) -> io::Result<()> {
        self.send(&pack(self.neutral, state))
    }

    fn send(&self, report: &Report) -> io::Result<()> {
        // SAFETY: handle is live and the SDK copies the packed report synchronously.
        if unsafe { (self.submit)(self.handle, report) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Pad {
    fn drop(&mut self) {
        let reset = self.send(&self.neutral);
        // SAFETY: sole owner. Destroy joins the callback thread before DLL unload.
        unsafe { (self.destroy)(self.handle) };
        if let Err(e) = reset {
            let _ = writeln!(io::stderr(), "Neutral reset failed: {e}");
        }
        let _ = writeln!(
            io::stderr(),
            "Rumble callbacks: active {}, stop {}, invalid {}",
            ACTIVE.swap(0, Ordering::Relaxed),
            STOPPED.swap(0, Ordering::Relaxed),
            INVALID.swap(0, Ordering::Relaxed)
        );
    }
}

// XInput uses signed, Y-up sticks. HID uses unsigned, Y-down sticks.
// Preserve the SDK center for both axes, including on input reset.
fn pack(mut report: Report, state: Xbox) -> Report {
    let x = |v: i16| (v as u16) ^ 0x8000;
    let y = |v: i16| if v == 0 { 0x8000 } else { !x(v) };
    let trigger = |v: u8| if v == 255 { 1023 } else { u16::from(v) << 2 };
    let fields = [
        x(state.lx),
        y(state.ly),
        x(state.rx),
        y(state.ry),
        trigger(state.lt),
        trigger(state.rt),
    ];
    for (dst, value) in report[..12].as_chunks_mut::<2>().0.iter_mut().zip(fields) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    // HID byte 12: A B X Y LB RB Back Menu. Byte 13: LS RS.
    let b = state.buttons;
    report[12] = ((b >> 12) | ((b & 0x300) >> 4) | ((b & 0x20) << 1) | ((b & 0x10) << 3)) as u8;
    report[13] = ((b >> 6) & 3) as u8;
    // SDK hat is clockwise from 1 (up), with 0 neutral.
    report[14] = match b & 15 {
        1 => 1,
        9 => 2,
        8 => 3,
        10 => 4,
        2 => 5,
        6 => 6,
        4 => 7,
        5 => 8,
        _ => 0,
    };
    report
}

/// # Safety
/// Requires the reviewed x64 WinUHidXOne ABI and trusted DLL directory.
pub unsafe fn open(
    path: &Path,
    feedback: Arc<Feedback>,
) -> Result<Pad, Box<dyn std::error::Error>> {
    // SAFETY: caller reviewed the SDK. Search only its directory and System32.
    // Resolve all symbols before creation. Null info selects defaults and
    // failed creation joins the callback thread before returning null.
    unsafe {
        let sdk = Library::load_with_flags(path, 0x100 | 0x800)?;
        let create = *sdk.get::<Create>(b"WinUHidXOneCreate\0")?;
        let initialize = *sdk.get::<Initialize>(b"WinUHidXOneInitializeInputReport\0")?;
        let submit = *sdk.get::<Submit>(b"WinUHidXOneReportInput\0")?;
        let destroy = *sdk.get::<Destroy>(b"WinUHidXOneDestroy\0")?;
        let mut neutral = [0; 17];
        initialize(&mut neutral);
        let handle = create(
            ptr::null(),
            rumble,
            Arc::as_ptr(&feedback).cast_mut().cast(),
        );
        if handle.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Pad {
            handle,
            submit,
            destroy,
            neutral,
            _sdk: sdk,
            _feedback: feedback,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_stop_active_and_invalid_feedback() {
        let mailbox = Feedback::default();
        let ctx = ptr::from_ref(&mailbox).cast_mut().cast();
        rumble(ctx, 0, 0, 0, 0);
        rumble(ctx, 1, 2, 3, 100);
        assert_eq!(mailbox.take(), Some([0; 4]));
        assert_eq!(mailbox.take(), Some([1, 2, 3, 100]));
        rumble(ctx, 1, 101, 0, 0);
        assert_eq!(mailbox.take(), Some([0; 4]));
        assert_eq!(STOPPED.load(Ordering::Relaxed), 1);
        assert_eq!(ACTIVE.load(Ordering::Relaxed), 1);
        assert_eq!(INVALID.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn axes_triggers_and_sdk_neutral() {
        let neutral = [0, 128, 0, 128, 0, 128, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0, 255];
        assert_eq!(pack(neutral, Xbox::default()), neutral);
        let state = Xbox {
            lx: i16::MIN,
            ly: i16::MIN,
            rx: i16::MAX,
            ry: i16::MAX,
            lt: 255,
            rt: 128,
            buttons: 0x1000,
        };
        assert_eq!(
            pack(neutral, state),
            [
                0, 0, 255, 255, 255, 255, 0, 0, 255, 3, 0, 2, 1, 0, 0, 0, 255
            ]
        );
    }

    #[test]
    fn face_shoulders_menu_clicks_and_diagonals() {
        for (i, bit) in [12, 13, 14, 15, 8, 9, 5, 4, 6, 7].into_iter().enumerate() {
            let report = pack(
                [0; 17],
                Xbox {
                    buttons: 1 << bit,
                    ..Xbox::default()
                },
            );
            assert_eq!(u16::from_le_bytes([report[12], report[13]]), 1 << i);
        }
        for (mask, hat) in [0, 1, 5, 0, 7, 8, 6, 0, 3, 2, 4, 0, 0, 0, 0, 0]
            .into_iter()
            .enumerate()
        {
            let report = pack(
                [0; 17],
                Xbox {
                    buttons: mask as u16,
                    ..Xbox::default()
                },
            );
            assert_eq!(report[14], hat);
        }
    }
}
