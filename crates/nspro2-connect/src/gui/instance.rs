//! The first GUI in a Windows session owns the event. Later launches signal
//! it, including launches before eframe has finished creating the first window.
use super::tray::GuiWake;
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, SetLastError, WAIT_OBJECT_0},
    System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
};

pub(super) struct Owner(OwnedHandle);

pub(super) fn acquire() -> io::Result<Option<Owner>> {
    acquire_named(
        r"Local\NSPro2Connect.Gui.Open",
        super::tray::allow_restore_focus,
    )
}

fn acquire_named(name: &str, before_signal: fn()) -> io::Result<Option<Owner>> {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    // SAFETY: The terminated name lives through CreateEventW. Use default
    // security and a non-inheritable, initially clear auto-reset event.
    let (handle, status) = unsafe {
        SetLastError(0);
        let handle = CreateEventW(std::ptr::null(), 0, 0, wide.as_ptr());
        (handle, GetLastError())
    };
    if handle.is_null() {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    // SAFETY: CreateEventW returned a new handle that we close exactly once.
    let owner = Owner(unsafe { OwnedHandle::from_raw_handle(handle) });
    if status == ERROR_ALREADY_EXISTS {
        before_signal();
        owner.signal()?;
        return Ok(None);
    }
    Ok(Some(owner))
}

struct Shared {
    owner: Owner,
    open: AtomicBool,
    stop: AtomicBool,
}

pub(super) struct Listener {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Owner {
    fn signal(&self) -> io::Result<()> {
        // SAFETY: The borrowed event handle remains open for the call.
        if unsafe { SetEvent(self.0.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn listen(self, gui: GuiWake) -> io::Result<Listener> {
        let shared = Arc::new(Shared {
            owner: self,
            open: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        let state = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("gui-activation".into())
            .spawn(move || {
                let handle = state.owner.0.as_raw_handle();
                loop {
                    // SAFETY: This thread's Arc keeps the event open until
                    // after the wait returns, even during GUI shutdown.
                    let result = unsafe { WaitForSingleObject(handle, INFINITE) };
                    if result != WAIT_OBJECT_0 || state.stop.load(Ordering::Acquire) {
                        return;
                    }
                    state.open.store(true, Ordering::Release);
                    gui.signal();
                }
            })?;
        Ok(Listener {
            shared,
            worker: Some(worker),
        })
    }
}

impl Listener {
    pub(super) fn take_open(&self) -> bool {
        self.shared.open.swap(false, Ordering::AcqRel)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if self.shared.owner.signal().is_ok()
            && let Some(worker) = self.worker.take()
        {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::Barrier,
        time::{Duration, Instant},
    };

    #[test]
    fn racing_launches_restore_one_gui_and_release_on_exit() {
        let name = format!(r"Local\NSPro2Connect.Test.{}", std::process::id());
        let start = Barrier::new(2);
        let owner = thread::scope(|scope| {
            let launch = || {
                start.wait();
                acquire_named(&name, || {}).unwrap()
            };
            let other = scope.spawn(launch);
            let first = launch();
            let second = other.join().unwrap();
            assert_ne!(first.is_some(), second.is_some());
            first.or(second).unwrap()
        });
        // An event signalled during startup must survive until listen().
        let listener = owner.listen(GuiWake::default()).unwrap();
        let expect_open = || {
            let deadline = Instant::now() + Duration::from_secs(3);
            while !listener.take_open() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(1));
            }
            assert!(!listener.take_open());
        };
        expect_open();
        assert!(acquire_named(&name, || {}).unwrap().is_none());
        expect_open();
        drop(listener);
        assert!(acquire_named(&name, || {}).unwrap().is_some());
    }
}
