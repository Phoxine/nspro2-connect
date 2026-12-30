//! Windows notification area. A hidden top-level window receives Explorer's
//! TaskbarCreated broadcast even when the eframe window is hidden.
use eframe::egui;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum State {
    Offline = 2,
    Connecting,
    Connected,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Action {
    Open,
    Connect(u64),
    Disconnect(u64),
    #[cfg(feature = "playback")]
    Audio {
        generation: u64,
        enabled: bool,
        connected: bool,
    },
    Exit,
    Suspended,
    Recovered,
    Unavailable,
}

#[cfg(feature = "playback")]
#[derive(Clone, Copy, PartialEq)]
pub(super) struct AudioItem {
    pub generation: u64,
    pub label: &'static str,
    pub checked: bool,
    pub connected: bool,
    pub available: bool,
}

#[cfg(feature = "playback")]
impl AudioItem {
    pub fn action(self) -> Option<Action> {
        self.available.then_some(Action::Audio {
            generation: self.generation,
            enabled: !self.checked,
            connected: self.connected,
        })
    }
}

fn publication_change(available: &mut bool, published: bool) -> Option<Action> {
    if *available == published {
        return None;
    }
    *available = published;
    Some(if published {
        Action::Recovered
    } else {
        Action::Suspended
    })
}

#[test]
fn failed_status_update_can_recover_after_explorer_restarts() {
    let mut available = true;
    let actions: Vec<_> = [true, false, false, true, true]
        .into_iter()
        .filter_map(|ok| publication_change(&mut available, ok))
        .collect();
    assert_eq!(actions, [Action::Suspended, Action::Recovered]);
    assert!(available);
}

#[derive(Clone, PartialEq)]
struct Display {
    generation: u64,
    state: State,
    labels: [String; 5],
    connect: bool,
    disconnect: bool,
    #[cfg(feature = "playback")]
    audio: Option<AudioItem>,
}

impl Display {
    fn commands(&self) -> [Option<Action>; 4] {
        [
            Some(Action::Open),
            self.connect.then_some(Action::Connect(self.generation)),
            self.disconnect
                .then_some(Action::Disconnect(self.generation)),
            Some(Action::Exit),
        ]
    }
}

#[test]
fn open_and_exit_remain_available_during_transitions() {
    let mut display = Display {
        generation: 5,
        state: State::Connecting,
        labels: Default::default(),
        #[cfg(feature = "playback")]
        audio: None,
        connect: false,
        disconnect: false,
    };
    assert_eq!(
        display.commands(),
        [Some(Action::Open), None, None, Some(Action::Exit)]
    );
    display.connect = true;
    assert_eq!(display.commands()[1], Some(Action::Connect(5)));
    display.connect = false;
    display.disconnect = true;
    assert_eq!(display.commands()[2], Some(Action::Disconnect(5)));
    assert_eq!(display.commands()[1], None);
}

pub(super) struct Tray {
    hwnd: isize,
    updates: Sender<Display>,
    actions: Receiver<Action>,
    last: Option<Display>,
    thread: Option<JoinHandle<()>>,
}

const CALLBACK: u32 = WM_APP + 1;

pub(super) fn detach_private_console() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut pid = 0;
    // SAFETY: Space for one PID. Leave shared terminals attached.
    unsafe {
        if GetConsoleProcessList(&mut pid, 1) == 1 && pid == std::process::id() {
            FreeConsole();
        }
    }
}

// Hidden windows don't receive winit's ordinary RedrawWindow requests.
// Post a paint on the GUI queue without calling egui from a native callback.
unsafe extern "system" fn wake(hwnd: HWND, _: u32, _: usize, _: u32) {
    // SAFETY: Window timer, no pointers passed in the posted message.
    unsafe { PostMessageW(hwnd, WM_PAINT, 0, 0) };
}

fn main_window(frame: &impl raw_window_handle::HasWindowHandle) -> Option<HWND> {
    use raw_window_handle::RawWindowHandle;
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(window) => Some(window.hwnd.get() as HWND),
        _ => None,
    }
}

/// Register the native target before either command source can signal.
#[derive(Clone, Default)]
pub(super) struct GuiWake {
    ctx: egui::Context,
    window: Arc<Mutex<Option<isize>>>,
}

impl GuiWake {
    pub(super) fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            ctx: cc.egui_ctx.clone(),
            window: Arc::new(Mutex::new(main_window(cc).map(|hwnd| hwnd as isize))),
        }
    }

    pub(super) fn revoke(&self) {
        *self.window.lock().unwrap() = None;
    }

    pub(super) fn signal(&self) {
        // Always post, even during the frame that hides the window. The
        // command may have arrived just after the GUI drained its queue.
        let window = self.window.lock().unwrap();
        if let Some(hwnd) = *window {
            // SAFETY: The lock serializes this pointer-free post with revoke
            // during on_exit. Only eframe owns and destroys the root HWND.
            if unsafe { PostMessageW(hwnd as HWND, WM_PAINT, 0, 0) } != 0 {
                return;
            }
        }
        drop(window);
        self.ctx.request_repaint();
    }
}

pub(super) fn activate(frame: &eframe::Frame) {
    let Some(hwnd) = main_window(frame) else {
        return;
    };
    // SAFETY: The frame keeps the GUI window alive for this call. Check
    // foreground ownership directly since Explorer can still own the flyout
    // even when winit considers the restored window focused.
    unsafe {
        if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && GetForegroundWindow() != hwnd {
            SetForegroundWindow(hwnd);
        }
    }
}

pub(super) fn background_timer(frame: &eframe::Frame, enabled: bool) -> bool {
    let Some(hwnd) = main_window(frame) else {
        return false;
    };
    let id = wake as *const () as usize;

    // SAFETY: The frame borrows this GUI thread's live HWND. The system
    // destroys any outstanding window timer with it. The callback is static.
    unsafe {
        if enabled {
            SetTimer(hwnd, id, 100, Some(wake)) != 0
        } else {
            KillTimer(hwnd, id);
            true
        }
    }
}
const REFRESH: u32 = WM_APP + 2;
const SHUTDOWN: u32 = WM_APP + 3;

impl Tray {
    pub(super) fn new(gui: GuiWake) -> Option<Self> {
        // Without native wakes a hidden, idle window could become unreachable.
        (*gui.window.lock().unwrap())?;
        let (ready, started) = mpsc::channel();
        let (updates, changes) = mpsc::channel();
        let (events, actions) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("notification-area".into())
            .spawn(move || {
                let Some(window) = Window::new() else { return };
                let mut display = Display {
                    generation: 0,
                    state: State::Offline,
                    labels: ["NSPro2 Connect", "", "", "", ""].map(String::from),
                    #[cfg(feature = "playback")]
                    audio: None,
                    connect: false,
                    disconnect: false,
                };
                if !window.publish(&display, true) || ready.send(window.0 as isize).is_err() {
                    return;
                }
                drop(ready);
                let send = |action| {
                    if events.send(action).is_ok() {
                        gui.signal();
                    }
                };
                let mut msg = MSG::default();
                let mut available = true;
                loop {
                    // SAFETY: This thread owns the message queue and writable MSG.
                    let result = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
                    if result <= 0 {
                        break;
                    }
                    // SAFETY: The message came directly from this thread's queue.
                    unsafe { DispatchMessageW(&msg) };
                    if STOP.get() {
                        return;
                    }
                    if RESUMED.replace(false) {
                        gui.signal();
                    }
                    let recreate = RECREATE.replace(false);
                    let mut refresh = recreate;
                    while let Ok(next) = changes.try_recv() {
                        display = next;
                        refresh = true;
                    }
                    if refresh {
                        // An update can race Explorer shutdown. Keep this HWND
                        // listening for TaskbarCreated with the latest display.
                        let published = window.publish(&display, recreate || !available);
                        if let Some(action) = publication_change(&mut available, published) {
                            send(action);
                        }
                    }
                    if OPEN.replace(false) {
                        send(Action::Open);
                    }
                    if MENU.replace(false) && !display.labels[1].is_empty() {
                        match window.menu(&display) {
                            Ok(Some(action)) => send(action),
                            Ok(None) => (),
                            Err(()) => break,
                        }
                        if STOP.get() {
                            return;
                        }
                    }
                }
                send(Action::Unavailable);
            })
            .ok()?;
        let hwnd = started.recv().ok()?;
        Some(Self {
            hwnd,
            updates,
            actions,
            last: None,
            thread: Some(thread),
        })
    }

    pub(super) fn update(
        &mut self,
        generation: u64,
        state: State,
        labels: [String; 5],
        connect: bool,
        disconnect: bool,
        #[cfg(feature = "playback")] audio: Option<AudioItem>,
    ) {
        let next = Display {
            generation,
            state,
            labels,
            #[cfg(feature = "playback")]
            audio,
            connect,
            disconnect,
        };
        if self.last.as_ref() != Some(&next) && self.updates.send(next.clone()).is_ok() {
            self.last = Some(next);
            // SAFETY: Post only a wake-up without sharing pointers across threads.
            unsafe { PostMessageW(self.hwnd as HWND, REFRESH, 0, 0) };
        }
    }

    pub(super) fn try_recv(&self) -> Option<Action> {
        self.actions.try_recv().ok()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            // SAFETY: Only the window thread destroys its HWND.
            if !thread.is_finished()
                && unsafe { PostMessageW(self.hwnd as HWND, SHUTDOWN, 0, 0) } == 0
            {
                return;
            }
            let _ = thread.join();
        }
    }
}

// Dispatch can re-enter during TrackPopupMenu. Keep the callback pointer-free
// and defer all shell operations until it returns.
thread_local! {
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
    static RECREATE: Cell<bool> = const { Cell::new(false) };
    static RESUMED: Cell<bool> = const { Cell::new(false) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
    static MENU: Cell<bool> = const { Cell::new(false) };
    static STOP: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_POWERBROADCAST if matches!(wp as u32, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) => {
            // Idle hidden windows have no timer. Refresh the menu generation
            // before the first post-wake command. Cancellation itself uses
            // the independent power callback, even without a tray icon.
            RESUMED.set(true);
            // SAFETY: Wake our own loop after this synchronous broadcast.
            unsafe { PostMessageW(hwnd, REFRESH, 0, 0) };
            return 1;
        }
        SHUTDOWN | WM_CLOSE => {
            STOP.set(msg == SHUTDOWN);
            // SAFETY: End any modal menu on this thread and wake GetMessage.
            unsafe {
                EndMenu();
                PostQuitMessage(0);
            }
        }
        CALLBACK => {
            match lp as u32 {
                WM_LBUTTONDBLCLK => OPEN.set(true),
                WM_RBUTTONUP => MENU.set(true),
                _ => return 0,
            }
            // SAFETY: Wake GetMessage even for a synchronously sent callback.
            unsafe { PostMessageW(hwnd, REFRESH, 0, 0) };
        }
        REFRESH => (),
        id if id == TASKBAR.get() => {
            RECREATE.set(true);
            // SAFETY: Broadcasts can be sent synchronously inside GetMessage.
            unsafe { PostMessageW(hwnd, REFRESH, 0, 0) };
        }
        // SAFETY: Forward original window procedure arguments unchanged.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

const CLASS: *const u16 = w!("NSPro2Connect.Tray.SingleInstance");

/// A user launch can have foreground permission that the hidden GUI lacks.
/// Windows may deny the handoff, in which case we still restore visibility.
pub(super) fn allow_restore_focus() {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut pid = 0;
    // SAFETY: Both strings are static and terminated. The HWND is used only
    // to query its process ID. Keep the process handle open through the grant
    // and close it once. The output capacity is in UTF-16 code units.
    unsafe {
        let hwnd = FindWindowW(CLASS, CLASS);
        if hwnd.is_null() || GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == 0 {
            return;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return;
        }
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len) != 0
            && std::ffi::OsString::from_wide(&path[..len as usize]) == exe.as_os_str()
        {
            AllowSetForegroundWindow(pid);
        }
        CloseHandle(process);
    }
}

struct Window(HWND);

#[test]
fn resume_posts_a_refresh_to_the_hidden_window() {
    let window = Window::new().unwrap();
    let mut msg = MSG::default();
    // SAFETY: Target only this test thread's hidden HWND. No broadcast or
    // system power transition. PeekMessage writes to our local MSG.
    unsafe {
        assert_eq!(
            SendMessageW(
                window.0,
                WM_POWERBROADCAST,
                PBT_APMRESUMEAUTOMATIC as usize,
                0
            ),
            1
        );
        assert!(RESUMED.replace(false));
        assert_ne!(
            PeekMessageW(&mut msg, window.0, REFRESH, REFRESH, PM_REMOVE),
            0
        );
    }
}

impl Window {
    fn new() -> Option<Self> {
        // SAFETY: Static terminated class names and callback live for the process.
        // The hidden unparented window stays on its creating thread.
        unsafe {
            let module = GetModuleHandleW(null());
            TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            if module.is_null() || TASKBAR.get() == 0 {
                return None;
            }
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return None;
            }
            let hwnd = CreateWindowExW(
                0,
                CLASS,
                CLASS,
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if hwnd.is_null() {
                UnregisterClassW(CLASS, module);
                return None;
            }
            Some(Self(hwnd))
        }
    }

    fn icon(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.0,
            uID: 1,
            ..Default::default()
        }
    }

    fn publish(&self, display: &Display, add: bool) -> bool {
        let mut data = self.icon();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = CALLBACK;
        for (slot, unit) in data
            .szTip
            .iter_mut()
            .take(127)
            .zip(display.labels[0].encode_utf16())
        {
            *slot = unit;
        }
        // SAFETY: State values are MAKEINTRESOURCE identifiers in the EXE.
        // The Shell copies the icon synchronously. LoadImage without LR_SHARED
        // leaves the original icon owned by this call.
        unsafe {
            data.hIcon = LoadImageW(
                GetModuleHandleW(null()),
                display.state as usize as *const u16,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                0,
            );
            if data.hIcon.is_null() {
                return false;
            }
            let ok = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_MODIFY }, &data) != 0
                || Shell_NotifyIconW(if add { NIM_MODIFY } else { NIM_ADD }, &data) != 0;
            DestroyIcon(data.hIcon);
            ok
        }
    }

    fn menu(&self, display: &Display) -> Result<Option<Action>, ()> {
        let mut point = POINT::default();
        // SAFETY: Menu belongs to this thread. AppendMenu copies each terminated
        // label, and TrackPopupMenu returns a command ID before destruction.
        unsafe {
            if GetCursorPos(&mut point) == 0 {
                return Err(());
            }
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return Err(());
            }
            let commands = display.commands();
            for (i, command) in commands.iter().enumerate() {
                #[cfg(feature = "playback")]
                if *command == Some(Action::Exit)
                    && let Some(audio) = display.audio
                {
                    let mut flags = if audio.checked {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                    if !audio.available {
                        flags |= MF_GRAYED;
                    }
                    let label: Vec<_> = audio.label.encode_utf16().chain([0]).collect();
                    if AppendMenuW(menu, flags, commands.len() + 1, label.as_ptr()) == 0 {
                        DestroyMenu(menu);
                        return Err(());
                    }
                }
                let flags = if command.is_some() {
                    MF_STRING
                } else {
                    MF_GRAYED
                };
                let text: Vec<_> = display.labels[i + 1].encode_utf16().chain([0]).collect();
                if AppendMenuW(menu, flags, i + 1, text.as_ptr()) == 0 {
                    DestroyMenu(menu);
                    return Err(());
                }
            }
            SetForegroundWindow(self.0);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                point.x,
                point.y,
                0,
                self.0,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(self.0, WM_NULL, 0, 0);
            #[cfg(feature = "playback")]
            if id as usize == commands.len() + 1 {
                return Ok(display.audio.and_then(AudioItem::action));
            }
            // TrackPopupMenu returns zero for a dismissed menu.
            Ok(commands.get(id.wrapping_sub(1) as usize).copied().flatten())
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: The owning thread removes its icon before releasing the HWND and class.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.icon());
            DestroyWindow(self.0);
            UnregisterClassW(CLASS, GetModuleHandleW(null()));
        }
    }
}
