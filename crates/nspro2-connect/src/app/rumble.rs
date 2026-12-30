//! One BLE writer per connection. Never run writes on the input or SDK threads.
use crate::{Rumble, app::live::RumbleControl};
use nspro2_core::{feedback::Feedback, protocol::rumble::packet};
use nspro2_windows::bluetooth::session::{self, Peripheral};
use std::{
    io::{Write, stderr, stdout},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{oneshot, watch},
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};

const PERIOD: Duration = Duration::from_millis(15);
const PROBE: [u8; 4] = [25, 25, 0, 0];
const STOP: [u8; 4] = [0; 4];

pub(super) struct Writer {
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Writer {
    pub fn active(&self) -> bool {
        !self.task.is_finished()
    }

    pub fn stop(self) -> JoinHandle<()> {
        let _ = self.shutdown.send(());
        self.task
    }
}

#[derive(Default)]
struct Schedule {
    current: [u8; 4],
    stops: u8,
}

impl Schedule {
    fn next(&mut self, update: Option<[u8; 4]>) -> Option<[u8; 4]> {
        if let Some(motors) = update {
            if motors == STOP && self.current != STOP {
                self.stops = 3;
            }
            self.current = motors;
        }
        if self.stops > 0 {
            self.stops -= 1;
            Some(STOP)
        } else {
            (self.current != STOP).then_some(self.current)
        }
    }
}

pub(super) fn start(
    device: &Peripheral,
    mode: Rumble,
    feedback: Arc<Feedback>,
    gate: Option<Arc<tokio::sync::Mutex<()>>>,
    control: watch::Sender<RumbleControl>,
) -> Option<Writer> {
    if mode == Rumble::Off {
        return None;
    }
    let Some(channel) = session::rumble_channel(device) else {
        let _ = writeln!(
            stderr(),
            "Rumble unavailable: missing writable output. Input remains enabled."
        );
        return None;
    };
    if session::mtu(device) < 36 {
        let _ = writeln!(
            stderr(),
            "Rumble unavailable: MTU {} below 36",
            session::mtu(device)
        );
        return None;
    }
    let _ = writeln!(stdout(), "Rumble {mode:?}, MTU {}", session::mtu(device));
    let device = device.clone();
    let (shutdown, close) = oneshot::channel();
    let task = tokio::spawn(async move {
        let (device, channel) = (&device, &channel);
        let gate = gate.as_deref();
        let max_wait = std::sync::atomic::AtomicU64::new(0);
        let wait = &max_wait;
        run(mode, &feedback, close, control, |report| async move {
            let _guard = if let Some(gate) = gate {
                let start = std::time::Instant::now();
                let guard = gate.lock().await;
                wait.fetch_max(
                    start.elapsed().as_micros() as u64,
                    std::sync::atomic::Ordering::Relaxed,
                );
                Some(guard)
            } else {
                None
            };
            session::write_rumble(device, channel, &report).await
        })
        .await;
        if gate.is_some() {
            println!("Max rumble BLE lock wait: {} us", max_wait.into_inner());
        }
    });
    Some(Writer { shutdown, task })
}

type Report = [u8; 33];

#[derive(Default)]
struct Writes {
    seq: u8,
    active: u64,
    stopped: u64,
}

impl Writes {
    async fn send<F: Future<Output = bool>>(
        &mut self,
        motors: [u8; 4],
        write: &mut impl FnMut(Report) -> F,
    ) -> bool {
        let report = packet(self.seq, motors).expect("validated motor percentages");
        self.seq = self.seq.wrapping_add(1);
        if !matches!(
            timeout(Duration::from_millis(250), write(report)).await,
            Ok(true)
        ) {
            return false;
        }
        if motors == STOP {
            if self.stopped == 0 {
                let _ = writeln!(stdout(), "First rumble stop written");
            }
            self.stopped += 1;
        } else {
            if self.active == 0 {
                let _ = writeln!(stdout(), "First rumble written: {motors:?}");
            }
            self.active += 1;
        }
        true
    }
}

struct Manual {
    enabled: bool,
    resets: u64,
    until: Option<Instant>,
}

impl Default for Manual {
    fn default() -> Self {
        Self {
            enabled: true,
            resets: 0,
            until: None,
        }
    }
}

impl Manual {
    fn update(
        &mut self,
        now: Instant,
        command: RumbleControl,
        feedback: &Feedback,
        schedule: &mut Schedule,
    ) -> Option<[u8; 4]> {
        if self.resets != command.resets || self.enabled != command.enabled {
            self.resets = command.resets;
            self.enabled = command.enabled;
            self.until = None;
            feedback.clear();
            *schedule = Schedule {
                stops: 3,
                ..Schedule::default()
            };
        }
        if !self.enabled {
            return None;
        }
        if command.testing {
            if schedule.stops > 0 {
                return None;
            }
            let until = *self.until.get_or_insert(now + Duration::from_secs(1));
            if now < until {
                return Some(PROBE);
            }
            self.until = None;
            feedback.clear();
            return Some(STOP);
        }
        feedback.take()
    }
}

async fn run<F: Future<Output = bool>>(
    mode: Rumble,
    feedback: &Feedback,
    mut close: oneshot::Receiver<()>,
    control: watch::Sender<RumbleControl>,
    mut write: impl FnMut(Report) -> F,
) {
    let mut writes = Writes::default();
    let mut schedule = Schedule::default();
    let mut commands = control.subscribe();
    let mut manual = Manual::default();
    let mut probe_ticks = 12u8;
    let mut needs_stop = false;
    let mut delay = if mode == Rumble::Probe {
        Duration::from_secs(2)
    } else {
        PERIOD
    };
    loop {
        tokio::select! {
            biased;
            _ = &mut close => break,
            // Only disabling can interrupt pacing, even if re-enabled before this tick.
            _ = commands.wait_for(|c| c.resets != manual.resets) => {},
            _ = sleep(delay) => {}
        }
        delay = PERIOD;
        let command = *commands.borrow_and_update();
        let update = if mode == Rumble::Probe {
            if probe_ticks == 0 {
                break;
            }
            probe_ticks -= 1;
            Some(PROBE)
        } else {
            manual.update(Instant::now(), command, feedback, &mut schedule)
        };
        let Some(motors) = schedule.next(update) else {
            continue;
        };
        if !writes.send(motors, &mut write).await {
            let _ = writeln!(
                stderr(),
                "Rumble write failed or timed out. Disabling feedback for this connection."
            );
            needs_stop = true;
            break;
        }
        if let Some(until) = manual.until {
            delay = PERIOD.min(until.saturating_duration_since(Instant::now()));
        }
        if command.testing && update == Some(STOP) {
            // Acknowledge only after the first stop. Never acknowledge a newer test.
            feedback.clear();
            control.send_if_modified(|current| {
                if *current != command {
                    return false;
                }
                current.testing = false;
                true
            });
        }
        needs_stop = motors != STOP || schedule.stops != 0;
    }
    if needs_stop {
        for i in 0..3 {
            if i != 0 {
                sleep(PERIOD).await;
            }
            if !writes.send(STOP, &mut write).await {
                let _ = writeln!(stderr(), "Rumble stop write failed or timed out");
            }
        }
    }
    let _ = writeln!(
        stdout(),
        "Rumble writes: active {}, stop {}",
        writes.active,
        writes.stopped
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    const ACTIVE: [u8; 4] = [1, 2, 3, 4];

    #[tokio::test]
    async fn shutdown_preempts_pending_game_and_probe() {
        for mode in [Rumble::Game, Rumble::Probe] {
            let (shutdown, close) = oneshot::channel();
            let feedback = Feedback::default();
            feedback.push(ACTIVE);
            shutdown.send(()).unwrap();
            run(
                mode,
                &feedback,
                close,
                RumbleControl::channel(true),
                |_| async { panic!("unexpected write") },
            )
            .await;
            assert_eq!(feedback.take(), Some(ACTIVE));
        }
    }

    #[test]
    fn manual_test_expires_once_and_discards_intervening_feedback() {
        let mut manual = Manual::default();
        let feedback = Feedback::default();
        let mut schedule = Schedule::default();
        let start = Instant::now();
        let mut command = RumbleControl {
            enabled: true,
            testing: true,
            resets: 0,
        };
        let mut tick = |ms, command| {
            let update = manual.update(
                start + Duration::from_millis(ms),
                command,
                &feedback,
                &mut schedule,
            );
            schedule.next(update)
        };
        assert_eq!(tick(0, command), Some(PROBE));
        feedback.push(STOP);
        feedback.push(ACTIVE);
        assert_eq!(tick(999, command), Some(PROBE));
        assert_eq!(tick(1000, command), Some(STOP));
        command.testing = false;
        assert_eq!(tick(1015, command), Some(STOP));
        assert_eq!(tick(1030, command), Some(STOP));
        assert_eq!(tick(1045, command), None);
        feedback.push(ACTIVE);
        assert_eq!(tick(1060, command), Some(ACTIVE));
    }

    #[tokio::test]
    async fn disable_or_disconnect_during_test_preempts_game_feedback() {
        for disconnect in [true, false] {
            let (shutdown, close) = oneshot::channel();
            let mut shutdown = Some(shutdown);
            let control = RumbleControl::channel(true);
            control.send_modify(|c| c.testing = true);
            let feedback = Feedback::default();
            let mut sent = Vec::new();
            let writer = run(Rumble::Game, &feedback, close, control.clone(), |report| {
                sent.push(report);
                if sent.len() == 1 {
                    feedback.push(ACTIVE);
                    if disconnect {
                        shutdown.take().unwrap().send(()).unwrap();
                    } else {
                        control.send_modify(|c| {
                            c.testing = false;
                            c.enabled = false;
                            c.resets += 1;
                        });
                    }
                } else if !disconnect && sent.len() == 4 {
                    shutdown.take().unwrap().send(()).unwrap();
                }
                async { true }
            });
            timeout(Duration::from_secs(2), writer).await.unwrap();
            assert_eq!(
                sent,
                [
                    packet(0, PROBE).unwrap(),
                    packet(1, STOP).unwrap(),
                    packet(2, STOP).unwrap(),
                    packet(3, STOP).unwrap()
                ]
            );
            if !disconnect {
                assert_eq!(feedback.take(), None);
            }
        }
    }

    #[tokio::test]
    async fn completing_a_test_preserves_stop_pacing() {
        let (shutdown, close) = oneshot::channel();
        let mut shutdown = Some(shutdown);
        let control = RumbleControl::channel(true);
        control.send_modify(|c| c.testing = true);
        let feedback = Feedback::default();
        let mut stops = Vec::new();
        let mut seq = 0u8;
        let writer = run(Rumble::Game, &feedback, close, control.clone(), |report| {
            if report == packet(seq, STOP).unwrap() {
                stops.push(Instant::now());
                if stops.len() == 3 {
                    shutdown.take().unwrap().send(()).unwrap();
                }
            } else {
                assert_eq!(report, packet(seq, PROBE).unwrap());
                feedback.push(ACTIVE);
            }
            seq = seq.wrapping_add(1);
            async { true }
        });
        timeout(Duration::from_secs(4), writer).await.unwrap();
        assert!(!control.borrow().testing);
        assert_eq!(feedback.take(), None);
        assert_eq!(stops.len(), 3);
        assert!(stops.windows(2).all(|w| w[1] - w[0] >= PERIOD / 2));
    }

    enum End {
        Shutdown,
        Failure,
        Timeout,
    }

    #[tokio::test]
    async fn shutdown_failure_and_timeout_attempt_three_stops() {
        for end in [End::Shutdown, End::Failure, End::Timeout] {
            let (shutdown, close) = oneshot::channel();
            let mut shutdown = Some(shutdown);
            let feedback = Feedback::default();
            feedback.push(ACTIVE);
            let mut sent = Vec::new();
            let writer = run(
                Rumble::Game,
                &feedback,
                close,
                RumbleControl::channel(true),
                |report| {
                    sent.push(report);
                    let result = if sent.len() > 1 {
                        // A failed first stop must not suppress the two retries.
                        Some(sent.len() != 2)
                    } else {
                        match end {
                            End::Shutdown => {
                                feedback.push([100; 4]);
                                shutdown.take().unwrap().send(()).unwrap();
                                Some(true)
                            }
                            End::Failure => Some(false),
                            End::Timeout => None,
                        }
                    };
                    async move {
                        match result {
                            Some(ok) => ok,
                            None => std::future::pending().await,
                        }
                    }
                },
            );
            timeout(Duration::from_secs(3), writer).await.unwrap();
            assert_eq!(
                sent,
                [
                    packet(0, ACTIVE).unwrap(),
                    packet(1, STOP).unwrap(),
                    packet(2, STOP).unwrap(),
                    packet(3, STOP).unwrap(),
                ]
            );
        }
    }

    #[test]
    fn idle_is_silent_and_stops_precede_reactivation() {
        let mut s = Schedule::default();
        assert_eq!(s.next(Some(STOP)), None);
        let a = [1; 4];
        assert_eq!(s.next(Some(a)), Some(a));
        assert_eq!(s.next(None), Some(a));
        assert_eq!(s.next(Some(STOP)), Some(STOP));
        assert_eq!(s.next(Some(a)), Some(STOP));
        assert_eq!(s.next(None), Some(STOP));
        assert_eq!(s.next(None), Some(a));
        for _ in 0..3 {
            assert_eq!(s.next(Some(STOP)), Some(STOP));
        }
        assert_eq!(s.next(None), None);
    }
}
