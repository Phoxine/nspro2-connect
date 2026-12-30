//! Each attempt owns its snapshot channel until BLE teardown has finished.
use nspro2_core::controller::{Config, Snapshot};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Game,
    Input,
    Simulation,
}
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use tokio::sync::{mpsc, oneshot, watch};

#[derive(Default)]
struct PowerState {
    epoch: u64,
    sleeping: bool,
    stop: Option<oneshot::Sender<()>>,
    #[cfg(feature = "playback")]
    suspended_attempt: bool,
}

/// Shared only by the GUI connection and the Windows power listener. Never
/// hold the lock across a worker wake, thread spawn, join or platform call.
#[derive(Clone, Default)]
pub(crate) struct PowerGate(Arc<Mutex<PowerState>>);

impl PowerGate {
    pub(crate) fn suspend(&self) {
        let stop = {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if state.sleeping {
                return;
            }
            state.sleeping = true;
            state.epoch = state.epoch.wrapping_add(1);
            // A finished worker may still be waiting for the next GUI poll.
            // Leave its terminal result intact if cancellation is too late.
            if state.stop.as_ref().is_none_or(oneshot::Sender::is_closed) {
                return;
            }
            #[cfg(feature = "playback")]
            {
                state.suspended_attempt = true;
            }
            state.stop.take()
        };
        if let Some(stop) = stop {
            let _ = stop.send(());
        }
    }

    pub(crate) fn resume(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).sleeping = false;
    }
}

pub(crate) struct Update {
    pub config: Config,
    pub reply: oneshot::Sender<Result<(), String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Verifying,
    VerificationFailed {
        kind: crate::virtual_gamepad::preflight::Kind,
        reason: String,
    },
    Searching,
    Connecting,
    Creating,
    Connected(Snapshot),
    Cleaning,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RumbleControl {
    pub enabled: bool,
    pub testing: bool,
    // A quick off/on must still invalidate the previous motor state.
    pub resets: u64,
}

impl RumbleControl {
    pub fn channel(enabled: bool) -> watch::Sender<Self> {
        watch::Sender::new(Self {
            enabled,
            testing: false,
            resets: 0,
        })
    }
}

#[cfg(feature = "playback")]
mod audio_control;
#[cfg(feature = "playback")]
pub(crate) use audio_control::{AudioFailure, AudioState, Playback};

struct Attempt {
    control: Option<watch::Sender<RumbleControl>>,
    updates: Option<mpsc::Sender<Update>>,
    latest: watch::Receiver<(State, Option<bool>)>,
    worker: JoinHandle<Result<(), String>>,
}

#[derive(Default)]
pub struct Connection {
    power: PowerGate,
    epoch: u64,
    generation: u64,
    #[cfg(feature = "playback")]
    armed: Option<audio_control::ArmedAudio>,
    #[cfg(feature = "playback")]
    audio: Option<audio_control::Control>,
    pending: Option<(Config, oneshot::Receiver<Result<(), String>>)>,
    state: State,
    attempt: Option<Attempt>,
    rumble: Option<bool>,
    blocked: bool,
}

impl Connection {
    pub(crate) fn with_power(power: PowerGate) -> Self {
        let mut connection = Self::default();
        connection.power = power;
        connection
    }

    /// A complete sleep/wake cycle can pass between two GUI frames.
    pub(crate) fn observe_suspend(&mut self) -> bool {
        let (epoch, cancelled) = {
            let power = self.power.0.lock().unwrap();
            (power.epoch, power.stop.is_none())
        };
        if self.epoch == epoch {
            return false;
        }
        self.epoch = epoch;
        self.generation = self.generation.wrapping_add(1);
        if cancelled {
            self.cancel();
        }
        true
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn reset_for_mode_change(&mut self) {
        let generation = self.generation.wrapping_add(1);
        let power = self.power.clone();
        let epoch = self.epoch;
        *self = Self::with_power(power);
        self.epoch = epoch;
        self.generation = generation;
    }

    #[cfg(test)]
    pub fn game_fixture() -> (Self, mpsc::Receiver<Update>) {
        Self::game_fixture_with_power(PowerGate::default())
    }

    #[cfg(test)]
    pub(crate) fn game_fixture_with_power(power: PowerGate) -> (Self, mpsc::Receiver<Update>) {
        let mut connection = Self::with_power(power);
        let (tx, rx) = mpsc::channel(1);
        connection.start(State::Connected(Snapshot::default()), |stop, _| {
            let _ = stop.blocking_recv();
            Ok(())
        });
        connection.attempt.as_mut().unwrap().updates = Some(tx);
        (connection, rx)
    }

    #[cfg(test)]
    pub fn searching_fixture() -> Self {
        let mut fixture = Self::default();
        fixture.start(State::Searching, |stop, _| {
            let _ = stop.blocking_recv();
            Ok(())
        });
        fixture
    }

    #[cfg(test)]
    pub fn fixture_without_rumble(snapshot: Snapshot) -> Self {
        let (mut fixture, _) = Self::game_fixture();
        fixture.state = State::Connected(snapshot);
        fixture.rumble = Some(false);
        fixture
    }

    #[cfg(test)]
    pub fn fixture(snapshot: Snapshot) -> Self {
        Self {
            state: State::Connected(snapshot),
            power: PowerGate::default(),
            epoch: 0,
            generation: 0,
            #[cfg(feature = "playback")]
            armed: None,
            #[cfg(feature = "playback")]
            audio: None,
            attempt: None,
            blocked: false,
            rumble: None,
            pending: None,
        }
    }
    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn busy(&self) -> bool {
        self.attempt.is_some()
    }

    pub fn blocked(&self) -> bool {
        self.blocked
    }
    pub fn rumble(&self) -> Option<bool> {
        self.rumble
    }

    fn control(&self) -> Option<&watch::Sender<RumbleControl>> {
        self.attempt.as_ref()?.control.as_ref()
    }

    pub fn set_rumble(&mut self, enabled: bool) {
        if let Some(tx) = self.control() {
            tx.send_if_modified(|c| {
                if c.enabled == enabled {
                    return false;
                }
                c.enabled = enabled;
                if !enabled {
                    c.testing = false;
                    c.resets += 1;
                }
                true
            });
        }
    }

    pub fn testing_rumble(&self) -> bool {
        self.rumble == Some(true) && self.control().is_some_and(|tx| tx.borrow().testing)
    }

    pub fn test_rumble(&mut self) -> bool {
        self.rumble == Some(true)
            && matches!(self.state, State::Connected(_))
            && self.control().is_some_and(|tx| {
                tx.send_if_modified(|c| {
                    if !c.enabled || c.testing {
                        return false;
                    }
                    c.testing = true;
                    true
                })
            })
    }

    pub fn applying(&self) -> bool {
        self.pending.is_some()
    }

    pub fn can_apply(&self) -> bool {
        !self.applying() && (!self.busy() || matches!(self.state, State::Connected(_)))
    }

    pub fn apply(&mut self, config: Config) -> Result<(), String> {
        if !self.can_apply() {
            return Err("Connection or mapping change in progress".into());
        }
        config.validate()?;
        let (reply, result) = oneshot::channel();
        if let Some(tx) = self.attempt.as_ref().and_then(|a| a.updates.as_ref()) {
            tx.try_send(Update {
                config: config.clone(),
                reply,
            })
            .map_err(|_| "Game session ended or busy")?;
        } else {
            // Simulation and input monitoring never own an output worker.
            let _ = reply.send(Ok(()));
        }
        self.pending = Some((config, result));
        Ok(())
    }

    pub fn take_applied(&mut self) -> Option<Result<Config, String>> {
        let (_, rx) = self.pending.as_mut()?;
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(oneshot::error::TryRecvError::Empty) => return None,
            Err(oneshot::error::TryRecvError::Closed) => {
                Err("Disconnected before mapping acknowledgement".into())
            }
        };
        let (config, _) = self.pending.take()?;
        Some(result.map(|()| config))
    }

    pub fn connect(&mut self, mode: Mode, path: PathBuf, config: Config, rumble_enabled: bool) {
        #[cfg(feature = "playback")]
        let armed = self.armed.take();
        if self.busy() || self.blocked || self.applying() {
            return;
        }
        #[cfg(feature = "playback")]
        let playback = self.prepare_audio(
            armed
                .as_ref()
                .filter(|_| mode == Mode::Game)
                .map(|audio| audio.settings),
        );
        #[cfg(feature = "playback")]
        let playback = playback.map(|mut playback| {
            playback.deadline_reporter = armed.and_then(|audio| audio.deadline_reporter);
            playback
        });
        let initial = match mode {
            Mode::Simulation => return,
            Mode::Input => State::Searching,
            Mode::Game => State::Verifying,
        };
        let (updates, commands) = mpsc::channel(1);
        let control = RumbleControl::channel(rumble_enabled);
        let writer_control = control.clone();
        self.start(initial, move |stop, tx| {
            let publish = |state, rumble| {
                tx.send_replace((state, rumble));
            };
            let result = match tokio::runtime::Runtime::new() {
                Err(e) => State::Failed(e.to_string()),
                Ok(runtime) => match mode {
                    Mode::Game => runtime.block_on(crate::app::game(
                        &path,
                        config,
                        stop,
                        commands,
                        writer_control,
                        #[cfg(feature = "playback")]
                        playback,
                        publish,
                    ))?,
                    Mode::Input => runtime
                        .block_on(crate::app::monitor(stop, |state| publish(state, None)))
                        .map_or_else(|e| State::Failed(e.to_string()), |()| State::Idle),
                    Mode::Simulation => unreachable!(),
                },
            };
            publish(result, None);
            Ok(())
        });
        if mode == Mode::Game
            && let Some(attempt) = &mut self.attempt
        {
            attempt.updates = Some(updates);
            attempt.control = Some(control);
        }
    }

    fn start(
        &mut self,
        initial: State,
        run: impl FnOnce(
            oneshot::Receiver<()>,
            watch::Sender<(State, Option<bool>)>,
        ) -> Result<(), String>
        + Send
        + 'static,
    ) {
        if self.busy() || self.blocked {
            return;
        }
        let (stop, rx) = oneshot::channel();
        {
            let mut state = self.power.0.lock().unwrap();
            if state.sleeping || self.epoch != state.epoch {
                return;
            }
            state.stop = Some(stop);
            #[cfg(feature = "playback")]
            {
                state.suspended_attempt = false;
            }
        }
        self.generation = self.generation.wrapping_add(1);
        self.rumble = None;
        let (tx, latest) = watch::channel((initial.clone(), None));
        match thread::Builder::new()
            .name("controller-input".into())
            .spawn(move || run(rx, tx))
        {
            Ok(worker) => {
                self.state = initial;
                self.attempt = Some(Attempt {
                    control: None,
                    updates: None,
                    latest,
                    worker,
                });
            }
            Err(error) => {
                self.power.0.lock().unwrap().stop = None;
                self.state = State::Failed(error.to_string());
            }
        }
    }

    pub fn cancel(&mut self) {
        if self.attempt.is_some() {
            self.state = State::Cleaning;
            self.rumble = None;
            let stop = self.power.0.lock().unwrap().stop.take();
            if let Some(stop) = stop {
                let _ = stop.send(());
            }
        }
    }

    pub fn poll(&mut self) {
        let Some(attempt) = &self.attempt else { return };
        let finished = attempt.worker.is_finished();
        // Ignore in-flight notifications as soon as cancellation is requested.
        if self.power.0.lock().unwrap().stop.is_some() {
            (self.state, self.rumble) = attempt.latest.borrow().clone();
        }
        if finished {
            let attempt = self.attempt.take().unwrap();
            let cancelled = self.power.0.lock().unwrap().stop.take().is_none();
            self.rumble = None;
            match attempt
                .worker
                .join()
                .unwrap_or_else(|_| Err("Controller worker panicked".into()))
            {
                Err(reason) => {
                    self.blocked = true;
                    self.state = State::Failed(format!("{reason} (cleanup unconfirmed)"));
                }
                Ok(()) if cancelled => self.state = State::Idle,
                Ok(())
                    if matches!(
                        self.state,
                        State::Idle | State::Failed(_) | State::VerificationFailed { .. }
                    ) => {}
                Ok(()) => self.state = State::Failed("Input worker stopped".into()),
            }
        }
    }

    pub fn shutdown(&mut self) -> Result<State, String> {
        self.cancel();
        if let Some(attempt) = self.attempt.take() {
            attempt
                .worker
                .join()
                .unwrap_or_else(|_| Err("Controller worker panicked".into()))?;
            return Ok(attempt.latest.borrow().0.clone());
        }
        Ok(State::Idle)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
mod power_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for(connection: &mut Connection, ready: impl Fn(&Connection) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !ready(connection) {
            assert!(Instant::now() < deadline, "{:?}", connection.state());
            thread::sleep(Duration::from_millis(1));
            connection.poll();
        }
    }

    #[test]
    fn one_update_per_attempt_and_disconnect_drops_unconfirmed_changes() {
        let mut c = Connection::default();
        let (tx, mut rx) = mpsc::channel(1);
        c.start(State::Creating, move |stop, _| {
            stop.blocking_recv().unwrap();
            Ok(())
        });
        c.attempt.as_mut().unwrap().updates = Some(tx);
        assert!(!c.can_apply());
        c.state = State::Connected(Snapshot::default());
        let mut draft = Config::default();
        draft.set("C=key:Space").unwrap();
        c.apply(draft.clone()).unwrap();
        assert!(c.apply(draft.clone()).is_err());
        assert!(c.take_applied().is_none());
        let first = rx.try_recv().unwrap();
        assert_eq!(first.config, draft);
        first.reply.send(Ok(())).unwrap();
        assert_eq!(c.take_applied(), Some(Ok(draft)));
        c.apply(Config::default()).unwrap();
        c.cancel();
        drop(rx);
        assert!(c.take_applied().unwrap().is_err());
        assert!(!c.can_apply());
        wait_for(&mut c, |c| !c.busy());
        assert!(c.can_apply());
    }

    #[test]
    fn monitor_and_simulation_apply_without_output() {
        let mut c = Connection::default();
        for connected in [false, true] {
            if connected {
                c.start(State::Connected(Snapshot::default()), |stop, _| {
                    stop.blocking_recv().unwrap();
                    Ok(())
                });
            }
            let mut draft = Config::default();
            draft.set_capture_key("F10").unwrap();
            c.apply(draft.clone()).unwrap();
            assert_eq!(c.take_applied(), Some(Ok(draft)));
        }
    }

    #[test]
    fn rumble_requests_are_scoped_to_one_ready_attempt() {
        let (mut c, _rx) = Connection::game_fixture();
        let tx = RumbleControl::channel(true);
        c.attempt.as_mut().unwrap().control = Some(tx.clone());
        assert!(!c.test_rumble());
        c.rumble = Some(true);
        assert!(c.test_rumble());
        assert!(c.testing_rumble());
        assert!(!c.test_rumble());
        c.set_rumble(false);
        assert!(!c.testing_rumble());
        assert!(!c.test_rumble());
        c.set_rumble(true);
        assert_eq!(tx.borrow().resets, 1);
        assert!(c.test_rumble());
        c.cancel();
        assert!(!c.testing_rumble());
        assert!(!c.test_rumble());
    }

    #[test]
    fn simulation_skips_worker_and_bad_sdk_can_retry() {
        use crate::virtual_gamepad::preflight::Kind;

        let mut c = Connection::default();
        c.connect(Mode::Simulation, PathBuf::new(), Config::default(), true);
        assert!(!c.busy());
        for path in ["", "WinUHidDevs.dll", r"C:\wrong.dll"] {
            c.connect(Mode::default(), path.into(), Config::default(), true);
            wait_for(&mut c, |c| !c.busy());
            assert!(
                matches!(c.state(), State::VerificationFailed { kind: Kind::InvalidSdk, reason } if reason.contains("WinUHidDevs.dll"))
            );
            assert!(!c.blocked());
        }
        let missing = std::env::temp_dir()
            .join(format!("nspro2-missing-{}", std::process::id()))
            .join("WinUHidDevs.dll");
        assert!(!missing.parent().unwrap().exists());
        c.connect(Mode::Game, missing, Config::default(), true);
        wait_for(&mut c, |c| !c.busy());
        #[cfg(feature = "offline-bundle")]
        assert!(matches!(
            c.state(),
            State::VerificationFailed {
                kind: Kind::InvalidSdk,
                ..
            }
        ));
        #[cfg(not(feature = "offline-bundle"))]
        assert!(
            matches!(c.state(), State::VerificationFailed { kind: Kind::MissingSdk, reason } if reason.contains("os error"))
        );
        assert!(!c.blocked());
    }

    #[test]
    fn cancelled_shutdown_failure_blocks_restart() {
        let mut c = Connection::default();
        c.start(State::Creating, |stop, _| {
            stop.blocking_recv().unwrap();
            Err("Xbox shutdown timed out".into())
        });
        c.cancel();
        wait_for(&mut c, |c| !c.busy());
        assert!(c.blocked());
        c.start(State::Searching, |_, _| panic!());
        assert!(matches!(c.state(),State::Failed(e) if e.contains("cleanup unconfirmed")));
    }

    #[test]
    fn cancel_ignores_late_input_and_reconnect_waits_for_cleanup() {
        let mut connection = Connection::default();
        let held = Snapshot {
            power: None,
            pressed: [true; 21],
            sticks: [(123, -123); 2],
        };
        connection.start(State::Searching, move |stop, tx| {
            tx.send_replace((State::Connected(held), Some(true)));
            stop.blocking_recv().unwrap();
            tx.send_replace((State::Connected(held), Some(true)));
            Ok(())
        });
        wait_for(&mut connection, |c| c.state() == &State::Connected(held));
        connection.cancel();
        assert_eq!(connection.state(), &State::Cleaning);
        connection.start(State::Searching, |_, _| panic!("overlapping sessions"));
        wait_for(&mut connection, |c| !c.busy());
        assert_eq!(connection.state(), &State::Idle);

        connection.start(State::Searching, move |stop, tx| {
            tx.send_replace((State::Connected(held), Some(true)));
            tx.send_replace((State::Failed("Input timed out".into()), None));
            stop.blocking_recv().unwrap();
            Ok(())
        });
        wait_for(&mut connection, |c| matches!(c.state(), State::Failed(_)));
        assert!(connection.busy());
        drop(connection); // Shutdown signals the worker and joins it.
    }
}
