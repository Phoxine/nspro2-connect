//! Diagnostic adapter for the ViGEmBus 1.21.442.0 buffered IOCTL ABI.
//! Only claim serial 1. Never fall back to unplugging another client's device.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
        },
        Foundation::{
            ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, GENERIC_READ, GENERIC_WRITE,
            INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        System::{
            IO::{
                CancelIoEx, DeviceIoControl, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
            },
            Threading::CreateEventW,
        },
    },
    core::GUID,
};

const BUS: GUID = GUID::from_u128(0x96e42b22_f5e9_42f8_b043_ed0f932f014f);
// FILE_DEVICE_BUS_EXTENDER, METHOD_BUFFERED. Only feedback needs read + write.
const PLUG: u32 = 0x002a_a004;
const UNPLUG: u32 = 0x002a_a008;
const VERSION: u32 = 0x002a_a00c;
const READY: u32 = 0x002a_a010;
const NOTIFY: u32 = 0x002a_e804;
const SUBMIT: u32 = 0x002a_a808;
const COMMAND: [u8; 8] = [8, 0, 0, 0, 1, 0, 0, 0]; // ABI version 1 or serial 1
const TARGET: [u8; 16] = [16, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0x5e, 4, 0x8e, 2];
const FEEDBACK: [u8; 12] = [12, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];

fn report(active: bool) -> [u8; 20] {
    let mut packet = [0; 20];
    packet[0] = 20;
    packet[4] = 1;
    if active {
        packet[8..10].copy_from_slice(&0x1000u16.to_le_bytes());
        packet[10..12].copy_from_slice(&[255, 128]);
        packet[12..14].copy_from_slice(&16384i16.to_le_bytes());
        packet[18..20].copy_from_slice(&(-16384i16).to_le_bytes());
    }
    packet
}

fn motors(data: &[u8]) -> io::Result<(u8, u8)> {
    if data.len() != 12 || data[..8] != FEEDBACK[..8] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid feedback size or serial",
        ));
    }
    Ok((data[8], data[9]))
}

fn interface() -> io::Result<Vec<u16>> {
    let mut count = 0;
    // SAFETY: fixed bus GUID, null device filter, present interfaces only.
    let status = unsafe { CM_Get_Device_Interface_List_SizeW(&mut count, &BUS, null(), 0) };
    if status != CR_SUCCESS || !(1..=65536).contains(&count) {
        return Err(io::Error::other(format!(
            "Cannot size bus interface list ({status})"
        )));
    }
    let mut paths = vec![0u16; count as usize];
    // SAFETY: count is in UTF-16 code units, matching the allocation.
    let status =
        unsafe { CM_Get_Device_Interface_ListW(&BUS, null(), paths.as_mut_ptr(), count, 0) };
    if status != CR_SUCCESS {
        return Err(io::Error::other(format!("Cannot enumerate bus ({status})")));
    }
    match paths.iter().position(|&c| c == 0) {
        Some(0) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "ViGEmBus interface absent",
        )),
        Some(end) if paths[end + 1..].iter().all(|&c| c == 0) => Ok(paths),
        _ => Err(io::Error::other("Expected exactly one terminated bus path")),
    }
}

struct Bus(OwnedHandle);
impl Bus {
    fn open() -> io::Result<Self> {
        let path = interface()?;
        // SAFETY: terminated system path. No inherited handles or security attributes.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateFileW transferred ownership of this valid handle.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    fn request(
        &self,
        code: u32,
        input: &[u8],
        output: &mut [u8],
        wait_ms: u32,
    ) -> io::Result<usize> {
        let h = self.0.as_raw_handle();
        // SAFETY: one new manual-reset, unnamed event per request.
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: unique owner keeps event open through final completion.
        let _owner = unsafe { OwnedHandle::from_raw_handle(event) };
        let mut op = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut bytes = 0;
        let dest = if output.is_empty() {
            null_mut()
        } else {
            output.as_mut_ptr().cast()
        };
        // SAFETY: all callers use fixed-size byte packets. Buffers, handle and op
        // stay live on this blocking thread until completion, including cancellation.
        unsafe {
            if DeviceIoControl(
                h,
                code,
                input.as_ptr().cast(),
                input.len() as u32,
                dest,
                output.len() as u32,
                &mut bytes,
                &mut op,
            ) == 0
            {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                    return Err(error);
                }
                if GetOverlappedResultEx(h, &op, &mut bytes, wait_ms, 0) == 0 {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != Some(WAIT_TIMEOUT as i32) {
                        return Err(error);
                    }
                    CancelIoEx(h, &op);
                    if GetOverlappedResult(h, &op, &mut bytes, 1) == 0 {
                        let end = io::Error::last_os_error();
                        return if end.raw_os_error() == Some(ERROR_OPERATION_ABORTED as i32) {
                            Err(io::ErrorKind::TimedOut.into())
                        } else {
                            Err(end)
                        };
                    }
                }
            }
        }
        Ok(bytes as usize)
    }
}

trait Commands {
    fn command(&self, code: u32, data: &[u8]) -> io::Result<()>;
}

impl Commands for Bus {
    fn command(&self, code: u32, data: &[u8]) -> io::Result<()> {
        self.request(code, data, &mut [], 5000).map(|_| ())
    }
}

struct Pad<'a> {
    bus: &'a dyn Commands,
    attached: bool,
}

impl<'a> Pad<'a> {
    fn attach(bus: &'a dyn Commands) -> io::Result<Self> {
        bus.command(PLUG, &TARGET)?;
        let pad = Self {
            bus,
            attached: true,
        };
        bus.command(READY, &COMMAND)?;
        bus.command(SUBMIT, &report(false))?;
        Ok(pad)
    }

    fn close(&mut self) -> io::Result<()> {
        if !std::mem::take(&mut self.attached) {
            return Ok(());
        }
        let reset = self.bus.command(SUBMIT, &report(false));
        self.bus.command(UNPLUG, &COMMAND)?;
        reset
    }
}

impl Drop for Pad<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.close() {
            eprintln!("Virtual controller cleanup failed: {e}");
        }
    }
}

pub fn run(exercise: bool, stop: &AtomicBool) -> io::Result<()> {
    let bus = Bus::open()?;
    bus.command(VERSION, &COMMAND)?;
    println!("ViGEmBus ABI 1 accessible");
    if !exercise || stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut pad = Pad::attach(&bus)?;
    println!("Open Steam controller test. Ctrl+C stops.");
    let start = Instant::now();
    let mut last = false;
    let mut counts = [0u32; 2];
    let mut prompted = false;
    while !stop.load(Ordering::Relaxed) && start.elapsed().as_secs() < 82 {
        let seconds = start.elapsed().as_secs();
        let active = matches!(seconds, 10..12 | 14..16 | 18..20);
        if active != last {
            bus.command(SUBMIT, &report(active))?;
            println!(
                "{}",
                if active {
                    "A, left X+, right Y-, LT full, RT half"
                } else {
                    "Neutral"
                }
            );
            last = active;
        }
        if seconds >= 22 && !prompted {
            println!("Trigger game rumble within 60 seconds");
            prompted = true;
        }
        let mut data = [0; 12];
        match bus.request(NOTIFY, &FEEDBACK, &mut data, 200) {
            Ok(n) => {
                let (l, r) = motors(data.get(..n).unwrap_or_default())?;
                counts[usize::from(l != 0 || r != 0)] += 1;
            }
            Err(e) if e.kind() == io::ErrorKind::TimedOut => (),
            Err(e) => return Err(e),
        }
    }
    pad.close()?;
    println!(
        "Motor samples: nonzero {}, zero {} (including LED updates)",
        counts[1], counts[0]
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeBus {
        calls: RefCell<Vec<u32>>,
        fail: std::cell::Cell<u32>,
    }

    impl Commands for FakeBus {
        fn command(&self, code: u32, data: &[u8]) -> io::Result<()> {
            if code == SUBMIT {
                assert_eq!(data, report(false));
            }
            self.calls.borrow_mut().push(code);
            if code == self.fail.get() {
                return Err(io::Error::other("simulated driver failure"));
            }
            Ok(())
        }
    }

    #[test]
    fn only_unplugs_an_owned_target_even_when_ready_fails() {
        let bus = FakeBus::default();
        bus.fail.set(PLUG);
        assert!(Pad::attach(&bus).is_err());
        assert_eq!(bus.calls.take(), [PLUG]);
        bus.fail.set(READY);
        assert!(Pad::attach(&bus).is_err());
        assert_eq!(bus.calls.take(), [PLUG, READY, SUBMIT, UNPLUG]);
    }

    #[test]
    fn neutral_failure_still_unplugs_once_and_allows_reconnect() {
        let bus = FakeBus::default();
        let mut pad = Pad::attach(&bus).unwrap();
        bus.fail.set(SUBMIT);
        assert!(pad.close().is_err());
        drop(pad);
        assert_eq!(bus.calls.take(), [PLUG, READY, SUBMIT, SUBMIT, UNPLUG]);
        bus.fail.set(0);
        drop(Pad::attach(&bus).unwrap());
        assert_eq!(bus.calls.take(), [PLUG, READY, SUBMIT, SUBMIT, UNPLUG]);
    }
    #[test]
    fn reports_address_one_pad_and_reset_every_control() {
        assert_eq!(
            report(true),
            [
                20, 0, 0, 0, 1, 0, 0, 0, 0, 16, 255, 128, 0, 64, 0, 0, 0, 0, 0, 192
            ]
        );
        assert_eq!(&report(false)[8..], &[0; 12]);
        assert_eq!(&TARGET[4..8], &COMMAND[4..]);
    }
    #[test]
    fn feedback_checks_length_and_target_before_reading_motors() {
        let mut msg = FEEDBACK;
        for n in 0..12 {
            assert!(motors(&msg[..n]).is_err());
        }
        assert!(motors(&[0; 13]).is_err());
        msg[10] = 255;
        assert_eq!(motors(&msg).unwrap(), (0, 0));
        msg[9] = 255;
        assert_eq!(motors(&msg).unwrap(), (0, 255));
        msg[4] = 2;
        assert!(motors(&msg).is_err());
        msg[4] = 1;
        msg[0] = 11;
        assert!(motors(&msg).is_err());
    }
}
