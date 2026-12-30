//! Windows playback for game sessions and R1 trials. Never subscribe to microphone data.
use super::discovery;
use crate::loopback::Loopback;
use btleplug::{
    api::{CharPropFlags, Characteristic, ConnectionParameterPreset, Peripheral as _, WriteType},
    platform::Peripheral,
};
use futures_util::StreamExt;
use nspro2_core::protocol::{self, AUDIO_OUTPUT, AUDIO_SETUP, INPUT_05, SERVICE};
use nspro2_core::{audio::trial, protocol::audio};
use std::io::{Write, stdout};
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tokio::time::{Duration, Instant, sleep_until, timeout, timeout_at};

type Result<T> = std::result::Result<T, &'static str>;
const SECOND: Duration = Duration::from_secs(1);
const FRAME: Duration = Duration::from_millis(20);
const HALF: Duration = Duration::from_millis(5);

#[derive(Clone, Copy)]
pub enum Source<'a> {
    Tones(&'a [[u8; 240]]),
    Desktop {
        seconds: u16,
        gain: u8,
        resume: bool,
    },
}

impl Source<'_> {
    fn len(self) -> usize {
        match self {
            Self::Tones(frames) => frames.len(),
            Self::Desktop { seconds, .. } => usize::from(seconds) * 50,
        }
    }
}

enum Feed<'a> {
    Trial(Source<'a>),
    Live(watch::Receiver<u8>),
}

impl Feed<'_> {
    fn deadline(&self, next: Instant) -> Instant {
        match self {
            Self::Live(_) => next + FRAME,
            Self::Trial(_) => next,
        }
    }

    fn next_frame(&self, next: Instant, sent: Instant, end: Instant) -> Instant {
        match self {
            Self::Live(_) => next.max(sent + HALF).max(end),
            Self::Trial(_) => next,
        }
    }

    fn second_due(&self, frame: Instant, sent: Instant, completed: Instant) -> Instant {
        match self {
            // Space live submissions from the actual first write. Time spent
            // waiting for its completion already counts towards the gap.
            Self::Live(_) => (sent + HALF).max(completed),
            // Preserve the R1 trial schedule for comparison.
            Self::Trial(_) if completed < frame + HALF => frame + HALF,
            Self::Trial(_) => completed + HALF,
        }
    }

    fn gain(&self) -> Result<u8> {
        let gain = match self {
            Self::Trial(Source::Tones(_)) => return Err("No capture for tones"),
            Self::Trial(Source::Desktop { gain, .. }) => *gain,
            Self::Live(receiver) => {
                receiver
                    .has_changed()
                    .map_err(|_| "Volume control closed")?;
                *receiver.borrow()
            }
        };
        if !(1..=20).contains(&gain) {
            return Err("Expected 1-20 percent gain");
        }
        Ok(gain)
    }
}

// The default Windows timer tick can exceed the gap between half frames.
struct TimerPeriod;

impl TimerPeriod {
    fn request() -> Result<Self> {
        // SAFETY: The API takes a scalar period in ms. Only a successful
        // request creates a guard, which balances it even on cancellation.
        if unsafe { windows_sys::Win32::Media::timeBeginPeriod(1) } == 0 {
            Ok(Self)
        } else {
            Err("Cannot request 1 ms timer resolution")
        }
    }
}

impl Drop for TimerPeriod {
    fn drop(&mut self) {
        // SAFETY: Match this guard's successful request with the same period.
        unsafe { windows_sys::Win32::Media::timeEndPeriod(1) };
    }
}

enum Request {
    Start(oneshot::Sender<Result<()>>),
    Frame(u8, oneshot::Sender<Result<[u8; 240]>>),
}

// Only encoded packets cross threads. Dropping the sole sender cancels even
// during activation: the worker exits once the current Windows call returns.
struct Capture {
    requests: mpsc::Sender<Request>,
}

/// Owned by the session so cancellation cannot discard a pending shutdown.
#[derive(Default)]
pub struct Shutdown {
    stopped: Option<oneshot::Receiver<Result<()>>>,
    audio_error: Option<&'static str>,
    pending: Option<futures_util::future::BoxFuture<'static, Result<()>>>,
    deadline_reporter: Option<DeadlineReporter>,
}

pub type DeadlineReporter = Arc<dyn Fn(WriteDiagnostic) + Send + Sync>;

#[derive(Clone, Copy, Debug)]
pub enum WriteDiagnostic {
    Deadline(WriteDeadline),
    Cleanup(WriteCleanup),
    Recovery(RecoveryDiagnostic),
}

#[derive(Clone, Copy, Debug)]
pub enum RecoveryDiagnostic {
    Scheduled {
        stage: WriteStage,
        cause: RecoveryCause,
        delay: Duration,
    },
    Restarting(WriteStage),
    Playing,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryCause {
    BleDeadline,
    Scheduling,
}

#[derive(Clone, Copy, Debug)]
pub enum WriteCleanup {
    Completed,
    Failed,
    TimedOut,
}

#[derive(Clone, Copy, Debug)]
pub struct WriteDeadline {
    pub stage: WriteStage,
    pub phase: WritePhase,
    pub reason: DeadlineReason,
    pub gate_wait: Option<Duration>,
    pub submit_budget: Option<Duration>,
    pub elapsed_since_submit: Option<Duration>,
    pub pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStage {
    Setup,
    Priming,
    Streaming,
}

#[derive(Clone, Copy, Debug)]
pub enum PlaybackError {
    Deadline(WriteStage, &'static str),
    Scheduling(WriteStage),
    Other(&'static str),
}

impl PlaybackError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Deadline(_, message) | Self::Other(message) => message,
            Self::Scheduling(_) => "Repeated audio scheduling overruns",
        }
    }
}

impl From<&'static str> for PlaybackError {
    fn from(message: &'static str) -> Self {
        Self::Other(message)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum WritePhase {
    Route,
    Format,
    FirstHalf,
    SecondHalf,
}

#[derive(Clone, Copy, Debug)]
pub enum DeadlineReason {
    MissedBeforeSubmit,
    CompletedLate,
    TimedOut,
}

impl Shutdown {
    /// The reporter must return promptly without blocking the session.
    pub fn set_deadline_reporter(&mut self, reporter: Option<DeadlineReporter>) {
        self.deadline_reporter = reporter;
    }

    pub fn report_recovery(&self, event: RecoveryDiagnostic) {
        if let Some(report) = &self.deadline_reporter {
            report(WriteDiagnostic::Recovery(event));
        }
    }

    async fn complete_write(&mut self) -> Result<()> {
        let result = self.pending.as_mut().expect("submitted write").await;
        self.pending = None;
        result
    }

    pub fn audio_error(&self) -> Option<&'static str> {
        self.audio_error
    }

    pub async fn finish(&mut self) -> Result<()> {
        self.finish_session().await?;
        self.audio_error().map_or(Ok(()), Err)
    }

    // Only an unconfirmed worker exit invalidates the game session.
    // Once COM resources are released, Stop failures are local to audio.
    pub async fn finish_session(&mut self) -> Result<()> {
        // Keep the gate until completion, leaving time for the 250 ms rumble stop.
        // Cancellation of finish itself leaves ownership with the session.
        if self.pending.is_some() {
            let write = timeout(Duration::from_millis(100), self.complete_write())
                .await
                .unwrap_or(Err("BLE write timed out"));
            self.pending = None;
            self.audio_error = write.err();
            let _ = writeln!(stdout(), "Pending audio write at shutdown: {write:?}");
            if let Some(report) = &self.deadline_reporter {
                let outcome = match write {
                    Ok(()) => WriteCleanup::Completed,
                    Err("BLE write timed out") => WriteCleanup::TimedOut,
                    Err(_) => WriteCleanup::Failed,
                };
                report(WriteDiagnostic::Cleanup(outcome));
            }
        }
        if let Some(stopped) = &mut self.stopped {
            let result = timeout(SECOND, stopped)
                .await
                .map_err(|_| "Capture shutdown timed out")?;
            self.stopped = None;
            if let Err(error) = result.unwrap_or(Err("Capture worker exited")) {
                let _ = writeln!(std::io::stderr(), "Capture cleanup: {error}");
                self.audio_error = Some(error);
            }
        }
        Ok(())
    }
}

impl Capture {
    async fn open(shutdown: &mut Shutdown) -> Result<Self> {
        shutdown.finish().await?;
        let (requests, incoming) = mpsc::channel(1);
        let (ready, opened) = oneshot::channel();
        let (done, stopped) = oneshot::channel();
        std::thread::Builder::new()
            .name("WASAPI capture".into())
            .spawn(move || {
                let result = Self::serve(incoming, ready);
                let _ = done.send(result);
            })
            .map_err(|_| "Cannot start capture worker")?;
        shutdown.stopped = Some(stopped);
        timeout(SECOND * 5, opened)
            .await
            .map_err(|_| "Capture activation timed out")?
            .map_err(|_| "Capture worker exited")??;
        Ok(Self { requests })
    }

    fn serve(
        mut incoming: mpsc::Receiver<Request>,
        ready: oneshot::Sender<Result<()>>,
    ) -> Result<()> {
        let mut stream = match Loopback::open() {
            Ok(stream) => stream,
            Err(error) => {
                let _ = ready.send(Err(error));
                return Ok(());
            }
        };
        if ready.send(Ok(())).is_err() {
            return Ok(());
        }
        while let Some(request) = incoming.blocking_recv() {
            let delivered = match request {
                Request::Start(reply) => !reply.is_closed() && reply.send(stream.start()).is_ok(),
                Request::Frame(gain, reply) => {
                    !reply.is_closed() && reply.send(stream.frame(gain)).is_ok()
                }
            };
            if !delivered {
                break;
            }
        }
        stream.stop()
    }

    async fn request<T>(
        &mut self,
        make: impl FnOnce(oneshot::Sender<Result<T>>) -> Request,
        deadline: Instant,
    ) -> Result<T> {
        let (reply, response) = oneshot::channel();
        self.requests
            .try_send(make(reply))
            .map_err(|_| "Capture worker unavailable")?;
        timeout_at(deadline, response)
            .await
            .map_err(|_| "Capture missed audio deadline")?
            .map_err(|_| "Capture worker exited")?
    }
}

struct WriteSlot {
    stage: WriteStage,
    phase: WritePhase,
    due: Instant,
    deadline: Instant,
}

struct Timing<'a> {
    gate: Option<&'a Arc<Mutex<()>>>,
    attempted: usize,
    completed: usize,
    total: Duration,
    longest: Duration,
    latest: Duration,
    rescheduled: usize,
    consecutive_delays: u8,
}

impl Drop for Timing<'_> {
    fn drop(&mut self) {
        // The game session can cancel playback on disconnect or jack removal.
        let _ = writeln!(
            stdout(),
            "Writes completed/attempted: {}/{}, mean {:?}, max {:?}, max start delay {:?}, rescheduled frames {}",
            self.completed,
            self.attempted,
            self.total.div_f64(self.completed.max(1) as f64),
            self.longest,
            self.latest,
            self.rescheduled
        );
    }
}

impl<'a> Timing<'a> {
    fn new(gate: Option<&'a Arc<Mutex<()>>>) -> Self {
        Self {
            gate,
            attempted: 0,
            completed: 0,
            total: Duration::ZERO,
            longest: Duration::ZERO,
            latest: Duration::ZERO,
            rescheduled: 0,
            consecutive_delays: 0,
        }
    }

    fn record_schedule(
        &mut self,
        due: Instant,
        scheduled: Instant,
        stage: WriteStage,
    ) -> std::result::Result<(), PlaybackError> {
        if scheduled <= due {
            self.consecutive_delays = 0;
            return Ok(());
        }
        self.rescheduled += 1;
        self.consecutive_delays += 1;
        if self.consecutive_delays >= 3 {
            return Err(PlaybackError::Scheduling(stage));
        }
        Ok(())
    }

    async fn send(
        &mut self,
        device: &Peripheral,
        channel: &Characteristic,
        data: &[u8],
        shutdown: &mut Shutdown,
        slot: WriteSlot,
    ) -> std::result::Result<(Instant, Instant), PlaybackError> {
        let WriteSlot {
            stage,
            phase,
            due,
            deadline,
        } = slot;
        if due > Instant::now() {
            sleep_until(due).await;
        }
        let mut gate_requested = None;
        let mut gate_acquired = None;
        let mut submitted = None;
        let write = async {
            if !device.is_connected().await.unwrap_or(false) {
                return Err("Disconnected");
            }
            // Charge contention to this packet's deadline. Leave the link
            // available for motor updates between individual half frames.
            gate_requested = Some(Instant::now());
            let _guard = match self.gate {
                Some(gate) => Some(gate.clone().lock_owned().await),
                None => None,
            };
            let start = Instant::now();
            gate_acquired = Some(start);
            if start >= deadline {
                return Err("Missed write deadline");
            }
            submitted = Some(start);
            self.latest = self.latest.max(start.duration_since(due));
            self.attempted += 1;
            let device = device.clone();
            let channel = channel.clone();
            let data = data.to_vec();
            shutdown.pending = Some(Box::pin(async move {
                let _held = _guard;
                device
                    .write(&channel, &data, WriteType::WithoutResponse)
                    .await
                    .map_err(|_| "BLE write failed")
            }));
            shutdown.complete_write().await?;
            let end = Instant::now();
            let duration = end - start;
            self.completed += 1;
            self.longest = self.longest.max(duration);
            self.total += duration;
            if end >= deadline {
                return Err("Write completed too late");
            }
            Ok((start, end))
        };
        let result = timeout_at(deadline, write)
            .await
            .unwrap_or(Err("BLE write timed out"));
        if let Err(error) = result {
            let now = Instant::now();
            let wait = gate_requested.map(|at| gate_acquired.unwrap_or(now) - at);
            let budget = submitted.map(|at| deadline - at);
            let elapsed = submitted.map(|at| now - at);
            let label = match phase {
                WritePhase::Route => "route",
                WritePhase::Format => "format",
                WritePhase::FirstHalf => "first half",
                WritePhase::SecondHalf => "second half",
            };
            let _ = writeln!(
                std::io::stderr(),
                "Audio {label}: {error}, gate wait {wait:?}, submit budget {budget:?}, elapsed since submit {elapsed:?}, pending {}",
                shutdown.pending.is_some()
            );
            let reason = match error {
                "Missed write deadline" => Some(DeadlineReason::MissedBeforeSubmit),
                "Write completed too late" => Some(DeadlineReason::CompletedLate),
                "BLE write timed out" => Some(DeadlineReason::TimedOut),
                _ => None,
            };
            if let Some(reason) = reason {
                if let Some(report) = &shutdown.deadline_reporter {
                    report(WriteDiagnostic::Deadline(WriteDeadline {
                        stage,
                        phase,
                        reason,
                        gate_wait: wait,
                        submit_budget: budget,
                        elapsed_since_submit: elapsed,
                        pending: shutdown.pending.is_some(),
                    }));
                }
                return Err(PlaybackError::Deadline(stage, error));
            }
        }
        result.map_err(Into::into)
    }

    async fn play(
        &mut self,
        device: &Peripheral,
        setup: &Characteristic,
        output: &Characteristic,
        feed: Feed<'_>,
        started: impl FnOnce(),
        shutdown: &mut Shutdown,
    ) -> std::result::Result<(), PlaybackError> {
        let _timer = TimerPeriod::request()?;
        let mut capture = match &feed {
            Feed::Trial(Source::Tones(_)) => None,
            _ => {
                feed.gain()?;
                Some(Capture::open(shutdown).await?)
            }
        };
        // Re-poll cancellation and queued jack events after COM activation.
        tokio::task::yield_now().await;
        let now = Instant::now();
        let (_, route) = self
            .send(
                device,
                setup,
                &audio::ROUTE,
                shutdown,
                WriteSlot {
                    stage: WriteStage::Setup,
                    phase: WritePhase::Route,
                    due: now,
                    deadline: now + SECOND,
                },
            )
            .await?;
        let due = route + Duration::from_millis(25);
        let (_, format) = self
            .send(
                device,
                setup,
                &audio::FORMAT,
                shutdown,
                WriteSlot {
                    stage: WriteStage::Setup,
                    phase: WritePhase::Format,
                    due,
                    deadline: due + SECOND,
                },
            )
            .await?;
        let mut start = format + Duration::from_millis(10);
        let mut started = Some(started);
        for index in 0.. {
            if let Feed::Trial(source) = &feed
                && index >= trial::PRIME_FRAMES + source.len()
            {
                break;
            }
            let next = start + FRAME;
            // Allow one frame of scheduling jitter without retrying a write
            // whose delivery is unknown. Both halves share this hard limit.
            let deadline = feed.deadline(next);
            // Start capture two frames early to fill the bounded PCM queue.
            if index == trial::PRIME_FRAMES - 2
                && let Some(stream) = &mut capture
            {
                stream.request(Request::Start, deadline - HALF).await?;
            }
            let priming = index < trial::PRIME_FRAMES;
            let stage = if priming {
                WriteStage::Priming
            } else {
                WriteStage::Streaming
            };
            let packet = if priming {
                audio::IDLE
            } else if let Some(stream) = &mut capture {
                let gain = feed.gain()?;
                stream
                    .request(|reply| Request::Frame(gain, reply), deadline - HALF)
                    .await?
            } else if let Feed::Trial(Source::Tones(frames)) = &feed {
                frames[index - trial::PRIME_FRAMES]
            } else {
                return Err("Missing capture stream".into());
            };
            let [a, b] = audio::split(&packet).ok_or("Invalid audio frame")?;
            let (sent, end) = self
                .send(
                    device,
                    output,
                    &a,
                    shutdown,
                    WriteSlot {
                        stage,
                        phase: WritePhase::FirstHalf,
                        due: start,
                        deadline: deadline - HALF,
                    },
                )
                .await?;
            let second = feed.second_due(start, sent, end);
            let (sent, end) = self
                .send(
                    device,
                    output,
                    &b,
                    shutdown,
                    WriteSlot {
                        stage,
                        phase: WritePhase::SecondHalf,
                        due: second,
                        deadline,
                    },
                )
                .await?;
            start = feed.next_frame(next, sent, end);
            self.record_schedule(next, start, stage)?;
            if index + 1 == trial::PRIME_FRAMES
                && let Some(signal) = started.take()
            {
                signal();
            }
        }
        sleep_until(start).await;
        Ok(())
    }
}

fn check_jack(bytes: &[u8]) -> Result<bool> {
    protocol::jack_flag(INPUT_05, bytes).ok_or("Truncated jack report")
}

async fn monitor_playback(
    mut report: impl AsyncFnMut() -> Result<bool>,
    mut play: impl AsyncFnMut() -> Result<()>,
    confirmed: bool,
    resume: bool,
    reports: &mut usize,
) -> Result<()> {
    let mut next = async || {
        let plugged = if confirmed {
            report().await?
        } else {
            timeout(Duration::from_millis(500), report())
                .await
                .map_err(|_| "Jack reports stopped")??
        };
        *reports += 1;
        Ok::<_, &'static str>(plugged)
    };
    loop {
        println!("Jack present. Starting playback.");
        tokio::select! {
            biased;
            stopped = async {
                while next().await? {}
                Ok::<_, &'static str>(())
            } => stopped?,
            result = play() => return result,
        }
        if !resume {
            return Err("Headphones unplugged");
        }
        // Dropping play() requests shutdown. The next open waits for teardown.
        // Keep only the BLE session. Reject transient contact on reinsertion.
        println!("Unplugged. Waiting on the same BLE connection.");
        let mut stable = 0;
        while stable < 3 {
            stable = if next().await? { stable + 1 } else { 0 };
        }
    }
}

/// The game session owns connection setup, jack monitoring and cleanup.
#[allow(dead_code)] // The standalone audio probe has no game session.
pub async fn coexist(
    device: &Peripheral,
    gate: &Arc<Mutex<()>>,
    seconds: u16,
    gain: u8,
    shutdown: &mut Shutdown,
) -> Result<()> {
    let source = Source::Desktop {
        seconds,
        gain,
        resume: false,
    };
    play_game(device, gate, Feed::Trial(source), || {}, shutdown)
        .await
        .map_err(PlaybackError::message)
}

/// Run until cancelled or interrupted. Drop this future before awaiting
/// Shutdown::finish so the capture worker observes its queue closing.
#[allow(dead_code)] // Also included by the standalone probe.
pub async fn play(
    device: &Peripheral,
    gate: &Arc<Mutex<()>>,
    gain: watch::Receiver<u8>,
    started: impl FnOnce(),
    shutdown: &mut Shutdown,
) -> std::result::Result<(), PlaybackError> {
    play_game(device, gate, Feed::Live(gain), started, shutdown).await
}

async fn play_game(
    device: &Peripheral,
    gate: &Arc<Mutex<()>>,
    feed: Feed<'_>,
    started: impl FnOnce(),
    shutdown: &mut Shutdown,
) -> std::result::Result<(), PlaybackError> {
    if device.mtu() < 126 {
        return Err("Insufficient MTU".into());
    }
    let chars = device.characteristics();
    let writer = |id| {
        chars.iter().find(|c| {
            c.service_uuid.as_u128() == SERVICE
                && c.uuid.as_u128() == id
                && c.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
        })
    };
    let setup = writer(AUDIO_SETUP).ok_or("Missing audio setup writer")?;
    let output = writer(AUDIO_OUTPUT).ok_or("Missing audio output writer")?;
    let mut timing = Timing::new(Some(gate));
    timing
        .play(device, setup, output, feed, started, shutdown)
        .await
}

async fn session(
    device: &Peripheral,
    source: Source<'_>,
    throughput: bool,
    confirmed: bool,
    subscriptions: &mut Vec<Characteristic>,
    timing: &mut Timing<'_>,
    shutdown: &mut Shutdown,
) -> Result<()> {
    device.connect().await.map_err(|_| "Connection failed")?;
    if throughput {
        device
            .request_connection_parameters(ConnectionParameterPreset::ThroughputOptimized)
            .await
            .map_err(|_| "Throughput request failed")?;
    }
    device
        .discover_services()
        .await
        .map_err(|_| "Discovery failed")?;
    let chars = device.characteristics();
    let find = |id, flag| {
        chars.iter().find(|c| {
            c.service_uuid.as_u128() == SERVICE
                && c.uuid.as_u128() == id
                && c.properties.contains(flag)
        })
    };
    let write = CharPropFlags::WRITE_WITHOUT_RESPONSE;
    let setup = find(AUDIO_SETUP, write).ok_or("Missing audio setup writer")?;
    let output = find(AUDIO_OUTPUT, write).ok_or("Missing audio output writer")?;
    let input = find(INPUT_05, CharPropFlags::NOTIFY).ok_or("Missing jack notification")?;
    println!("MTU {}, throughput requested: {throughput}", device.mtu());
    if device.mtu() < 126 {
        return Err("Insufficient MTU");
    }

    let mut stream = device
        .notifications()
        .await
        .map_err(|_| "Notifications unavailable")?;
    let response =
        find(protocol::RESPONSE, CharPropFlags::NOTIFY).ok_or("Missing command response")?;
    for channel in [response, input] {
        subscriptions.push(channel.clone());
        device
            .subscribe(channel)
            .await
            .map_err(|_| "Subscription failed")?;
    }
    let mut report = async || {
        while let Some(event) = stream.next().await {
            if event.uuid == input.uuid {
                return check_jack(&event.value);
            }
        }
        Err("Notification stream closed")
    };
    // A short trial must not expire successfully before jack validation.
    if !timeout(SECOND * 5, report())
        .await
        .map_err(|_| "No initial jack report")??
    {
        return Err("Headphones unplugged");
    }
    let mut reports = 0;
    let resume = matches!(source, Source::Desktop { resume: true, .. });
    let playback = monitor_playback(
        report,
        async || {
            timing
                .play(device, setup, output, Feed::Trial(source), || {}, shutdown)
                .await
                .map_err(PlaybackError::message)
        },
        confirmed,
        resume,
        &mut reports,
    );
    let result = if resume {
        // One wall-clock budget includes all pauses and restarts.
        timeout(FRAME * source.len() as u32, playback)
            .await
            .unwrap_or(Ok(()))
    } else {
        playback.await
    };
    println!("Additional jack reports: {reports}");
    result
}

pub async fn run(source: Source<'_>, throughput: bool, confirmed: bool) -> Result<()> {
    let cancel = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    tokio::pin!(cancel);
    let (_adapter, device) = discovery::scan(&mut cancel).await?;
    let mut subscription = Vec::new();
    let mut timing = Timing::new(None);
    let mut shutdown = Shutdown::default();
    let result = tokio::select! {
        biased;
        _ = &mut cancel => Err("Cancelled"),
        result = timeout(SECOND * 45 + FRAME * source.len() as u32, session(&device, source, throughput, confirmed, &mut subscription, &mut timing, &mut shutdown)) =>
            result.unwrap_or(Err("Session timed out")),
    };
    let capture = shutdown.finish().await;
    let mut cleanup = Ok(());
    for input in subscription.iter().rev() {
        if !matches!(
            timeout(SECOND * 3, device.unsubscribe(input)).await,
            Ok(Ok(()))
        ) {
            eprintln!("Unsubscribe unconfirmed");
            cleanup = Err("Unsubscribe failed");
        }
    }
    if !matches!(timeout(SECOND * 5, device.disconnect()).await, Ok(Ok(()))) {
        eprintln!("Disconnect unconfirmed");
        cleanup = Err("Disconnect failed");
    }
    capture.and(result).and(cleanup)
}

#[test]
fn live_gain_uses_latest_value_and_rejects_invalid_or_closed_controls() {
    let (tx, rx) = watch::channel(5);
    let feed = Feed::Live(rx);
    assert_eq!(feed.gain(), Ok(5));
    tx.send_replace(1);
    assert_eq!(feed.gain(), Ok(1));
    tx.send_replace(0);
    assert!(feed.gain().is_err());
    tx.send_replace(21);
    assert!(feed.gain().is_err());
    tx.send_replace(8);
    tx.send_replace(20);
    assert_eq!(feed.gain(), Ok(20));
    drop(tx);
    assert_eq!(feed.gain(), Err("Volume control closed"));
}

#[test]
fn isolated_delays_recover_but_three_in_a_row_end_playback() {
    let mut timing = Timing::new(None);
    let due = Instant::now();
    for delay in [HALF, HALF, Duration::ZERO, HALF, HALF] {
        timing
            .record_schedule(due, due + delay, WriteStage::Priming)
            .unwrap();
    }
    assert!(matches!(
        timing.record_schedule(due, due + HALF, WriteStage::Priming),
        Err(PlaybackError::Scheduling(WriteStage::Priming))
    ));
    assert_eq!(timing.rescheduled, 5);
}

#[test]
fn only_live_playback_allows_one_extra_frame_before_timeout() {
    let (_tx, rx) = watch::channel(5);
    let next = Instant::now();
    let trial = Feed::Trial(Source::Tones(&[]));
    assert_eq!(trial.deadline(next), next);
    assert_eq!(
        Feed::Live(rx).deadline(next),
        next + Duration::from_millis(20)
    );
}

#[test]
fn next_frame_keeps_cadence_and_spaces_late_live_submissions() {
    let (_tx, rx) = watch::channel(5);
    let live = Feed::Live(rx);
    let trial = Feed::Trial(Source::Tones(&[]));
    let frame = Instant::now();
    let at = |ms| frame + Duration::from_millis(ms);
    for (sent, end, expected) in [
        (5, 6, 20),
        (15, 19, 20),
        (18, 19, 23),
        (17, 25, 25),
        (24, 26, 29),
        (24, 39, 39),
    ] {
        assert_eq!(live.next_frame(at(20), at(sent), at(end)), at(expected));
        assert_eq!(trial.next_frame(at(20), at(sent), at(end)), at(20));
    }
}

#[test]
fn second_due_counts_live_write_time_and_preserves_trial_pacing() {
    let (_tx, rx) = watch::channel(5);
    let live = Feed::Live(rx);
    let trial = Feed::Trial(Source::Tones(&[]));
    let frame = Instant::now();
    let at = |us| frame + Duration::from_micros(us);
    for (sent, completed, live_due, trial_due) in [
        (0, 1_000, 5_000, 5_000),
        (2_000, 4_999, 7_000, 5_000),
        (0, 5_000, 5_000, 10_000),
        (3_000, 6_000, 8_000, 11_000),
        (0, 12_000, 12_000, 17_000),
        (2_000, 14_900, 14_900, 19_900),
    ] {
        assert_eq!(
            live.second_due(frame, at(sent), at(completed)),
            at(live_due)
        );
        assert_eq!(
            trial.second_due(frame, at(sent), at(completed)),
            at(trial_due)
        );
    }
}

#[test]
fn playback_requires_a_complete_plugged_report() {
    let mut report = [0; 8];
    assert_eq!(check_jack(&report), Ok(false));
    report[7] = 0x10;
    assert_eq!(check_jack(&report), Ok(true));
    assert_eq!(check_jack(&report[..7]), Err("Truncated jack report"));
}

#[tokio::test]
async fn interrupted_shutdown_still_waits_for_worker_before_restart() {
    let (done, stopped) = oneshot::channel();
    let mut shutdown = Shutdown {
        stopped: Some(stopped),
        ..Shutdown::default()
    };
    tokio::select! {
        biased;
        result = shutdown.finish() => panic!("{result:?}"),
        _ = tokio::task::yield_now() => {}
    }
    done.send(Ok(())).unwrap();
    shutdown.finish().await.unwrap();
    shutdown.finish().await.unwrap();
}

#[tokio::test]
async fn cancelling_pending_frame_closes_reply_and_worker_queue() {
    let (requests, mut incoming) = mpsc::channel(1);
    let mut capture = Capture { requests };
    let reply = tokio::select! {
        result = capture.request(|reply| Request::Frame(5, reply), Instant::now() + SECOND) => panic!("{result:?}"),
        Some(Request::Frame(5, reply)) = incoming.recv() => reply,
    };
    drop(capture);
    assert!(reply.is_closed());
    assert!(incoming.recv().await.is_none());
}

#[tokio::test]
async fn only_replug_mode_restarts_after_stable_insertion() {
    for resume in [false, true] {
        let mut sequence = [false, true, false, true, true, true].into_iter();
        let mut starts = 0;
        let mut reports = 0;
        let result = monitor_playback(
            async || {
                tokio::task::yield_now().await;
                sequence.next().ok_or("Disconnected")
            },
            async || {
                starts += 1;
                std::future::pending().await
            },
            false,
            resume,
            &mut reports,
        )
        .await;
        if resume {
            assert_eq!(result, Err("Disconnected"));
            assert_eq!((starts, reports), (2, 6));
        } else {
            assert_eq!(result, Err("Headphones unplugged"));
            assert_eq!((starts, reports), (1, 1));
        }
    }
}

#[tokio::test]
async fn cancelled_send_holds_gate_until_shutdown_drains_it_once() {
    let gate = Arc::new(Mutex::new(()));
    let guard = gate.clone().lock_owned().await;
    let (done, reply) = oneshot::channel();
    let mut shutdown = Shutdown {
        pending: Some(Box::pin(async move {
            let _held = guard;
            reply.await.unwrap()
        })),
        ..Shutdown::default()
    };
    assert!(futures_util::poll!(std::pin::pin!(shutdown.complete_write())).is_pending());
    assert!(futures_util::poll!(std::pin::pin!(shutdown.finish())).is_pending());
    assert!(gate.try_lock().is_err());
    done.send(Ok(())).unwrap();
    shutdown.finish().await.unwrap();
    assert!(gate.try_lock().is_ok());
    shutdown.finish().await.unwrap();
}

#[tokio::test]
async fn worker_stop_failure_is_not_acknowledged_as_success() {
    let (done, stopped) = oneshot::channel();
    let mut shutdown = Shutdown {
        stopped: Some(stopped),
        ..Shutdown::default()
    };
    done.send(Err("WASAPI stop unconfirmed")).unwrap();
    assert_eq!(shutdown.finish().await, Err("WASAPI stop unconfirmed"));
}

#[tokio::test]
async fn failed_drain_survives_interrupted_cleanup_without_failing_game_teardown() {
    let (done, stopped) = oneshot::channel();
    let mut shutdown = Shutdown {
        stopped: Some(stopped),
        pending: Some(Box::pin(async { Err("BLE write failed") })),
        ..Shutdown::default()
    };
    assert!(futures_util::poll!(std::pin::pin!(shutdown.finish())).is_pending());
    done.send(Ok(())).unwrap();
    assert_eq!(shutdown.finish().await, Err("BLE write failed"));
    shutdown.finish_session().await.unwrap();
}

#[tokio::test]
async fn stalled_write_is_bounded_and_does_not_block_game_cleanup() {
    let mut shutdown = Shutdown {
        pending: Some(Box::pin(std::future::pending())),
        ..Shutdown::default()
    };
    shutdown.finish_session().await.unwrap();
    assert!(shutdown.pending.is_none());
    assert_eq!(shutdown.finish().await, Err("BLE write timed out"));
}
