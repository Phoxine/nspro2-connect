//! Audio and game input share one notification stream and a BLE write gate.
use super::*;
use crate::playback::{
    PlaybackError, RecoveryCause, RecoveryDiagnostic, WriteDiagnostic, WriteStage,
};
use live::{AudioFailure, AudioState};
use tokio::sync::{Mutex as Gate, watch};

#[cfg(test)]
mod recovery_tests;

pub(super) enum Request {
    Live(live::Playback),
    #[cfg(feature = "audio-probe")]
    Probe((u16, u8)),
}

pub(super) struct Setup {
    state: watch::Sender<live::AudioState>,
}

impl Setup {
    // Limit optional setup to eight seconds within the overall connection timeout.
    // Trial retains each attempted characteristic for teardown on cancellation.
    pub(super) async fn prepare(&mut self, subscribe: impl Future<Output = Result<()>>) {
        // Keep the notification subscription for Resume. A stop requested
        // during connection is honored before any audio capture or write.
        if !matches!(timeout(Duration::from_secs(8), subscribe).await, Ok(Ok(()))) {
            self.state
                .send_replace(AudioState::Failed(AudioFailure::Setup));
        }
    }
}

impl Request {
    pub(super) fn setup(&self) -> Option<Setup> {
        self.live().map(|audio| Setup {
            state: audio.state.clone(),
        })
    }

    fn live(&self) -> Option<&live::Playback> {
        match self {
            Self::Live(audio) => Some(audio),
            #[cfg(feature = "audio-probe")]
            Self::Probe(_) => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Trial(Vec<Characteristic>);

impl Trial {
    pub(super) async fn subscribe(
        &mut self,
        device: &Peripheral,
        stream: &mut BoxStream<'static, ValueNotification>,
        live: bool,
    ) -> Result<()> {
        session::subscribe_playback(device, &mut self.0, live).await?;
        if live {
            return Ok(());
        }
        timeout(Duration::from_secs(5), initial_jack(stream))
            .await
            .map_err(|_| "No initial jack report")?
    }

    pub(super) async fn unsubscribe(self, device: &Peripheral, totals: &mut cleanup::Totals) {
        for channel in self.0.iter().rev() {
            if !matches!(
                timeout(CLEANUP, session::unsubscribe(device, channel)).await,
                Ok(Ok(()))
            ) {
                totals.warnings += 1;
                eprintln!("Playback unsubscribe unconfirmed");
            }
        }
    }
}

fn check_jack(event: &ValueNotification) -> std::result::Result<(), &'static str> {
    match protocol::jack_flag(event.uuid.as_u128(), &event.value) {
        Some(true) => Ok(()),
        Some(false) => Err("Headphones unplugged"),
        None => Err("Truncated jack report"),
    }
}

// On the tested controller, subscribing to 09 stops periodic 05 reports.
async fn initial_jack(stream: &mut BoxStream<'static, ValueNotification>) -> Result<()> {
    while let Some(event) = stream.next().await {
        if event.service_uuid.as_u128() == protocol::SERVICE
            && event.uuid.as_u128() == protocol::INPUT_05
        {
            check_jack(&event)?;
            return Ok(());
        }
    }
    Err("BLE stream closed".into())
}

const JACK_GAP: Duration = Duration::from_millis(500);
const FIRST_RETRY_DELAY: Duration = Duration::from_secs(1);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
const MAX_CAPPED_RETRIES: u8 = 5;

struct PlaybackAttempt {
    restarting: bool,
    playing_since: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
struct Presence {
    gaps: u64,
    observed: Instant,
    plugged: bool,
    // A watch receiver may see a replug without seeing the intervening removal.
    removals: u64,
}

impl Presence {
    fn refresh(&mut self, now: Instant) {
        // A newer notification may overwrite an unread one in watch.
        if now.duration_since(self.observed) >= JACK_GAP {
            self.gaps += 1;
        }
        self.observed = now;
    }
    fn remaining(self) -> Duration {
        JACK_GAP.saturating_sub(self.observed.elapsed())
    }
}
type Jack = std::result::Result<Presence, &'static str>;

pub(super) struct Monitor<'a> {
    gate: &'a Arc<Gate<()>>,
    jack: watch::Receiver<Jack>,
}

pub(super) fn monitor<'a>(
    stream: BoxStream<'static, ValueNotification>,
    gate: Option<&'a Arc<Gate<()>>>,
    live: bool,
) -> (BoxStream<'static, ValueNotification>, Option<Monitor<'a>>) {
    let Some(gate) = gate else {
        return (stream, None);
    };
    let (tx, jack) = watch::channel(Ok(Presence {
        observed: Instant::now(),
        plugged: !live,
        removals: 0,
        gaps: 0,
    }));
    let stream = stream
        .inspect(move |event| {
            if event.service_uuid.as_u128() != protocol::SERVICE {
                return;
            }
            let id = event.uuid.as_u128();
            // Only valid gameplay input can start or sustain the trial.
            // Latch any observed removal, even in a burst with a replug.
            if live {
                if let Some(plugged) = protocol::gameplay_headphones(id, &event.value) {
                    tx.send_modify(|status| {
                        if let Ok(current) = status {
                            if current.plugged && !plugged {
                                current.removals += 1;
                            }
                            current.plugged = plugged;
                            current.refresh(Instant::now());
                        }
                    });
                }
            } else if id == protocol::INPUT_05 {
                if let Err(error) = check_jack(event) {
                    let _ = tx.send_replace(Err(error));
                }
            } else if protocol::decode(id, &event.value).is_some() {
                tx.send_modify(|status| {
                    if let Ok(current) = status {
                        current.observed = Instant::now();
                    }
                });
            }
        })
        .boxed();
    (stream, Some(Monitor { gate, jack }))
}

impl Monitor<'_> {
    async fn next(&mut self, budget: Duration) -> Result<Presence> {
        timeout(budget, self.jack.changed())
            .await
            .map_err(|_| "No recognized jack update")??;
        // Setup and worker cleanup can leave an unread report in the channel.
        // Its lifetime starts at receipt, even if newer reports are unrecognized.
        let status = (*self.jack.borrow_and_update())?;
        if status.remaining().is_zero() {
            return Err("No recognized jack update".into());
        }
        Ok(status)
    }

    async fn following(&mut self, previous: Presence) -> Result<Presence> {
        let next = self.next(previous.remaining()).await?;
        if next.gaps != previous.gaps {
            return Err("No recognized jack update".into());
        }
        Ok(next)
    }

    async fn watch_playback(&mut self, initial: Presence, active: impl Fn() -> bool) -> Result<()> {
        let mut latest = initial;
        while active() {
            latest = self.following(latest).await?;
            if latest.plugged != initial.plugged || latest.removals != initial.removals {
                return Ok(());
            }
        }
        Err("Game rumble writer stopped".into())
    }

    async fn wait_to_retry(
        &mut self,
        previous: Presence,
        delay: Duration,
        state: &watch::Sender<AudioState>,
        active: &impl Fn() -> bool,
    ) -> Result<Presence> {
        let ready = tokio::time::sleep(delay);
        tokio::pin!(ready);
        // Discard reports queued before cleanup. Continue watching jack status
        // throughout the backoff so neither a stale plug nor a lost link can restart audio.
        self.jack.mark_unchanged();
        let mut presence = self.next(JACK_GAP).await?;
        if presence.gaps != previous.gaps {
            return Err("No recognized jack update".into());
        }
        let mut plugged = previous.plugged;
        while active() {
            if plugged != presence.plugged {
                plugged = presence.plugged;
                state.send_replace(if plugged {
                    AudioState::Retrying
                } else {
                    AudioState::Waiting
                });
            }
            tokio::select! {
                biased;
                () = &mut ready => return self.following(presence).await,
                result = self.following(presence) => presence = result?,
            }
        }
        Err("Game rumble writer stopped".into())
    }

    pub(super) async fn run(
        self,
        device: &Peripheral,
        light: oneshot::Receiver<()>,
        writer: &std::cell::OnceCell<Option<rumble::Writer>>,
        request: &Request,
        shutdown: &mut crate::playback::Shutdown,
    ) -> Result<()> {
        let Some(audio) = request.live() else {
            return self.stream(device, light, writer, request, shutdown).await;
        };
        if *audio.state.borrow() != live::AudioState::Starting {
            return std::future::pending().await;
        }
        let result = self.stream(device, light, writer, request, shutdown).await;
        // The stream future (including its capture sender) has been dropped.
        // A failed join must reach session teardown, which prohibits unsafe retries.
        if let Err(error) = shutdown.finish_session().await {
            audio
                .state
                .send_replace(AudioState::Failed(AudioFailure::Shutdown));
            return Err(error.into());
        }
        let result = shutdown
            .audio_error()
            .map_or(result, |error| Err(error.into()));
        match result {
            Ok(()) => audio.state.send_replace(live::AudioState::Stopped),
            Err(error) => audio
                .state
                .send_replace(AudioState::Failed(classify_failure(&error.to_string()))),
        };
        // The input future continues independently through audio stop or failure.
        std::future::pending().await
    }

    async fn stream(
        mut self,
        device: &Peripheral,
        light: oneshot::Receiver<()>,
        writer: &std::cell::OnceCell<Option<rumble::Writer>>,
        request: &Request,
        shutdown: &mut crate::playback::Shutdown,
    ) -> Result<()> {
        light.await?;
        let writer = writer
            .get()
            .and_then(Option::as_ref)
            .ok_or("Game rumble unavailable")?;
        let gate = self.gate;
        #[cfg(feature = "audio-probe")]
        if let Request::Probe((seconds, gain)) = request {
            let presence = self.next(Duration::from_secs(5)).await?;
            println!(
                "Initial jack check passed. Keep headphones plugged in. Removal may go undetected."
            );
            return tokio::select! {
                biased;
                result = self.watch_playback(presence, || writer.active()) => result,
                result = crate::playback::coexist(device, gate, *seconds, *gain, shutdown) => result.map_err(Into::into),
            };
        }
        let audio = request.live().expect("probe handled above");
        shutdown.set_deadline_reporter(audio.deadline_reporter.clone());
        self.supervise(
            audio,
            shutdown,
            || writer.active(),
            async |shutdown, attempt| {
                let started = || {
                    attempt.playing_since = Some(Instant::now());
                    audio.state.send_replace(live::AudioState::Playing);
                    if attempt.restarting
                        && let Some(report) = &audio.deadline_reporter
                    {
                        report(WriteDiagnostic::Recovery(RecoveryDiagnostic::Playing));
                    }
                };
                crate::playback::play(device, gate, audio.gain.clone(), started, shutdown).await
            },
        )
        .await
    }

    async fn supervise(
        &mut self,
        audio: &live::Playback,
        shutdown: &mut crate::playback::Shutdown,
        active: impl Fn() -> bool,
        mut play: impl AsyncFnMut(
            &mut crate::playback::Shutdown,
            &mut PlaybackAttempt,
        ) -> std::result::Result<(), PlaybackError>,
    ) -> Result<()> {
        let mut stop = audio.stop.clone();
        loop {
            until_stopped(stop.clone(), async {
                let presence = self.next(Duration::from_secs(5)).await?;
                self.hotplug(presence, &audio.state, shutdown, &active, &mut play)
                    .await
            })
            .await?;
            // Dropping playback closes capture requests. Acknowledge Stop
            // only after the previous worker has released its resources.
            shutdown.finish().await?;
            audio.state.send_replace(AudioState::Stopped);
            if stop.wait_for(|paused| !*paused).await.is_err() {
                return Ok(());
            }
            // Discard notifications accumulated while stopped. Require a
            // fresh jack status before starting another capture worker.
            self.jack.mark_unchanged();
            audio.state.send_replace(AudioState::Starting);
        }
    }

    async fn hotplug(
        &mut self,
        mut presence: Presence,
        state: &watch::Sender<live::AudioState>,
        shutdown: &mut crate::playback::Shutdown,
        active: impl Fn() -> bool,
        mut play: impl AsyncFnMut(
            &mut crate::playback::Shutdown,
            &mut PlaybackAttempt,
        ) -> std::result::Result<(), PlaybackError>,
    ) -> Result<()> {
        // A manual Resume or new connection starts a fresh backoff sequence.
        let mut delay = FIRST_RETRY_DELAY;
        let mut capped_retries = 0;
        let mut restart = None;
        loop {
            if !presence.plugged {
                state.send_replace(live::AudioState::Waiting);
                while !presence.plugged {
                    presence = self.following(presence).await?;
                }
            }
            let restarting = restart.take();
            if let Some(stage) = restarting {
                if !active() {
                    return Err("Game rumble writer stopped".into());
                }
                shutdown.report_recovery(RecoveryDiagnostic::Restarting(stage));
            }
            state.send_replace(if restarting.is_some() {
                AudioState::Retrying
            } else {
                AudioState::Starting
            });
            let mut attempt = PlaybackAttempt {
                restarting: restarting.is_some(),
                playing_since: None,
            };
            let outcome = tokio::select! {
                biased;
                result = self.watch_playback(presence, &active) => {
                    result?;
                    None
                },
                result = play(shutdown, &mut attempt) => Some(result),
            };
            // A minute of uninterrupted playback ends the failure streak.
            if attempt
                .playing_since
                .is_some_and(|since| since.elapsed() >= MAX_RETRY_DELAY)
            {
                delay = FIRST_RETRY_DELAY;
                capped_retries = 0;
            }
            let recovery = match outcome {
                None => None,
                Some(Err(
                    error @ (PlaybackError::Deadline(
                        stage @ (WriteStage::Priming | WriteStage::Streaming),
                        _,
                    )
                    | PlaybackError::Scheduling(stage)),
                )) if capped_retries < MAX_CAPPED_RETRIES => {
                    state.send_replace(AudioState::Retrying);
                    Some((stage, error))
                }
                Some(other) => {
                    if other.is_err() && restarting.is_some() {
                        shutdown.report_recovery(RecoveryDiagnostic::Failed);
                    }
                    return other.map_err(|error| error.message().into());
                }
            };
            // Drop playback first, then confirm worker exit before any restart.
            shutdown.finish().await?;
            if let Some((stage, error)) = recovery {
                let cause = if matches!(error, PlaybackError::Scheduling(_)) {
                    RecoveryCause::Scheduling
                } else {
                    RecoveryCause::BleDeadline
                };
                shutdown.report_recovery(RecoveryDiagnostic::Scheduled {
                    stage,
                    cause,
                    delay,
                });
                use std::io::Write;
                let message = error.message();
                let _ = writeln!(
                    std::io::stderr(),
                    "Audio recovery after {message}: restarting in {delay:?} with fresh jack status"
                );
                presence = self.wait_to_retry(presence, delay, state, &active).await?;
                if delay == MAX_RETRY_DELAY {
                    capped_retries += 1;
                }
                delay = (delay * 2).min(MAX_RETRY_DELAY);
                restart = Some(stage);
            } else {
                state.send_replace(AudioState::Waiting);
                presence = self.next(JACK_GAP).await?;
            }
        }
    }
}

fn classify_failure(message: &str) -> AudioFailure {
    match message {
        "No recognized jack update" => AudioFailure::JackTimeout,
        "Game rumble writer stopped" | "Game rumble unavailable" => AudioFailure::Rumble,
        "Capture missed audio deadline" => AudioFailure::CaptureDeadline,
        "Capture shutdown timed out" | "WASAPI stop unconfirmed" => AudioFailure::Shutdown,
        "Capture endpoint unavailable"
        | "Capture read failed"
        | "Capture release failed"
        | "Invalid capture packet"
        | "Capture worker unavailable"
        | "Capture worker exited"
        | "Capture activation timed out"
        | "Cannot start loopback"
        | "No default render endpoint"
        | "Cannot activate render endpoint"
        | "Cannot initialize 48 kHz stereo loopback"
        | "No loopback capture service"
        | "Cannot query capture buffer"
        | "COM initialization failed"
        | "No audio device enumerator"
        | "Cannot start capture worker" => AudioFailure::Capture,
        "Live Opus encode failed"
        | "Unexpected live Opus size"
        | "Cannot initialize Opus"
        | "Invalid audio frame" => AudioFailure::Encoder,
        "Missed write deadline" | "Write completed too late" | "BLE write timed out" => {
            AudioFailure::BleDeadline
        }
        "Disconnected" | "BLE write failed" => AudioFailure::BleWrite,
        "Repeated audio scheduling overruns" => AudioFailure::Scheduling,
        "Insufficient MTU"
        | "Missing audio setup writer"
        | "Missing audio output writer"
        | "Cannot request 1 ms timer resolution" => AudioFailure::Setup,
        _ => AudioFailure::Other,
    }
}

#[test]
fn audio_failure_categories_distinguish_timeouts_and_discard_unknown_details() {
    assert_eq!(
        classify_failure("No recognized jack update"),
        AudioFailure::JackTimeout
    );
    assert_eq!(
        classify_failure("BLE write timed out"),
        AudioFailure::BleDeadline
    );
    assert_eq!(
        classify_failure("Capture missed audio deadline"),
        AudioFailure::CaptureDeadline
    );
    assert_eq!(
        classify_failure("unrecognized private detail"),
        AudioFailure::Other
    );
}

async fn until_stopped(
    mut stop: watch::Receiver<bool>,
    play: impl Future<Output = Result<()>>,
) -> Result<()> {
    tokio::select! {
        biased;
        _ = stop.wait_for(|v| *v) => Ok(()),
        result = play => result,
    }
}

#[tokio::test]
async fn optional_setup_error_leaves_gameplay_available() {
    let (state, status) = watch::channel(live::AudioState::Starting);
    let mut setup = Setup { state };
    setup.prepare(async { Err("No jack".into()) }).await;
    assert_eq!(*status.borrow(), AudioState::Failed(AudioFailure::Setup));
}

#[tokio::test]
async fn stop_before_setup_or_lost_owner_prevents_capture() {
    for closed in [true, false] {
        let (tx, rx) = watch::channel(false);
        if closed {
            drop(tx)
        } else {
            tx.send_replace(true);
        }
        until_stopped(rx, async { panic!("unexpected capture") })
            .await
            .unwrap();
    }
    let (_tx, rx) = watch::channel(false);
    assert!(
        until_stopped(rx, async { Err("interrupted".into()) })
            .await
            .is_err()
    );
}

#[tokio::test]
async fn stale_plugged_report_cannot_start_playback_after_setup_or_cleanup() {
    let gate = Arc::new(Gate::new(()));
    let events = [5, 0xff].map(|value| {
        let mut report = vec![0; 15];
        report[13] = value;
        ValueNotification {
            service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
            uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
            value: report,
        }
    });
    let (mut stream, monitor) = monitor(
        futures_util::stream::iter(events).boxed(),
        Some(&gate),
        true,
    );
    let mut monitor = monitor.unwrap();
    stream.next().await.unwrap();
    tokio::time::sleep(JACK_GAP).await;
    stream.next().await.unwrap();
    assert_eq!(
        monitor
            .next(Duration::from_secs(5))
            .await
            .unwrap_err()
            .to_string(),
        "No recognized jack update"
    );
}

#[tokio::test]
async fn output_and_capture_failures_end_supervision_without_automatic_retry() {
    for (message, expected) in [
        ("BLE write failed", AudioFailure::BleWrite),
        ("Capture endpoint unavailable", AudioFailure::Capture),
        ("Capture release failed", AudioFailure::Capture),
        ("Capture shutdown timed out", AudioFailure::Shutdown),
    ] {
        let gate = Arc::new(Gate::new(()));
        let (tx, jack) = watch::channel(Ok(Presence {
            plugged: true,
            observed: Instant::now(),
            removals: 0,
            gaps: 0,
        }));
        tx.send_modify(|_| {});
        let mut monitor = Monitor { gate: &gate, jack };
        let (state, _status) = watch::channel(AudioState::Starting);
        let (_pause, stop) = watch::channel(false);
        let (_volume, gain) = watch::channel(5);
        let audio = live::Playback {
            state,
            gain,
            stop,
            deadline_reporter: None,
        };
        let mut shutdown = crate::playback::Shutdown::default();
        let mut attempts = 0;
        let error = monitor
            .supervise(
                &audio,
                &mut shutdown,
                || true,
                async |_, _| {
                    attempts += 1;
                    Err(message.into())
                },
            )
            .await
            .unwrap_err();
        assert_eq!(attempts, 1);
        assert_eq!(classify_failure(&error.to_string()), expected);
    }
}

#[tokio::test]
async fn manual_resume_requires_fresh_status_and_keeps_gain() {
    let gate = Arc::new(Gate::new(()));
    let (tx, jack) = watch::channel(Ok(Presence {
        plugged: false,
        observed: Instant::now(),
        removals: 0,
        gaps: 0,
    }));
    let mut monitor = Monitor { gate: &gate, jack };
    let (state, status) = watch::channel(AudioState::Starting);
    let (pause, stop) = watch::channel(false);
    let (volume, gain) = watch::channel(5);
    let audio = live::Playback {
        state,
        gain,
        stop,
        deadline_reporter: None,
    };
    let mut shutdown = crate::playback::Shutdown::default();
    let (starts, mut sessions) = mpsc::unbounded_channel();
    let mut run = std::pin::pin!(monitor.supervise(
        &audio,
        &mut shutdown,
        || true,
        async |_, _| {
            let (_guard, dropped) = oneshot::channel::<()>();
            starts.send((*audio.gain.borrow(), dropped)).unwrap();
            audio.state.send_replace(AudioState::Playing);
            std::future::pending().await
        }
    ));
    let report = |plugged| {
        tx.send_modify(|s| {
            let status = s.as_mut().unwrap();
            status.plugged = plugged;
            status.observed = Instant::now();
        })
    };
    report(true);
    assert!(futures_util::poll!(&mut run).is_pending());
    let (initial, mut dropped) = sessions.try_recv().unwrap();
    assert_eq!(initial, 5);
    volume.send_replace(3);
    pause.send_replace(true);
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(*status.borrow(), AudioState::Stopped);
    assert_eq!(
        dropped.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    );
    report(false);
    report(true);
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(*status.borrow(), AudioState::Stopped);
    pause.send_replace(false);
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(*status.borrow(), AudioState::Starting);
    report(false);
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(*status.borrow(), AudioState::Waiting);
    assert!(sessions.try_recv().is_err());
    report(true);
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(sessions.try_recv().unwrap().0, 3);
    pause.send_replace(true);
    assert!(futures_util::poll!(&mut run).is_pending());
    drop(pause);
    run.await.unwrap();
}

#[tokio::test]
async fn live_hotplug_drops_each_stream_before_restart_and_latches_stop() {
    use live::AudioState;
    let report = |status| {
        let mut value = vec![0; 15];
        value[13] = status;
        ValueNotification {
            service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
            uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
            value,
        }
    };
    let mut truncated = report(5);
    truncated.value.pop();
    let mut foreign = report(5);
    foreign.service_uuid = foreign.uuid;
    let events = [
        foreign,
        truncated,
        report(0xff),
        report(0),
        report(4),
        report(5),
        report(0x7d),
        report(0x70),
        report(5),
        report(0),
        report(0x6d),
        report(0x65),
        report(0),
        report(5),
        report(0),
        report(5),
    ];
    let gate = Arc::new(Gate::new(()));
    let (mut stream, monitor) = monitor(
        futures_util::stream::iter(events).boxed(),
        Some(&gate),
        true,
    );
    let mut monitor = monitor.unwrap();
    for _ in 0..3 {
        stream.next().await.unwrap();
        assert!(!monitor.jack.has_changed().unwrap());
    }
    stream.next().await.unwrap();
    let first = monitor.next(CLEANUP).await.unwrap();
    let timeout = monitor.next(Duration::ZERO).await.unwrap_err();
    assert_eq!(
        classify_failure(&timeout.to_string()),
        AudioFailure::JackTimeout
    );
    let (state, status) = watch::channel(AudioState::Starting);
    let (cancel, stop) = watch::channel(false);
    let (gain, volume) = watch::channel(5);
    let (started, mut sessions) = mpsc::unbounded_channel();
    let mut shutdown = crate::playback::Shutdown::default();
    let mut run = std::pin::pin!(until_stopped(
        stop,
        monitor.hotplug(
            first,
            &state,
            &mut shutdown,
            || true,
            async |_, _| {
                let (_guard, dropped) = oneshot::channel::<()>();
                started.send((*volume.borrow(), dropped)).unwrap();
                state.send_replace(AudioState::Playing);
                std::future::pending().await
            }
        )
    ));
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(*status.borrow(), AudioState::Waiting);
    for _ in 0..2 {
        stream.next().await.unwrap();
    }
    assert!(futures_util::poll!(&mut run).is_pending());
    let (initial, mut dropped) = sessions.try_recv().unwrap();
    assert_eq!(initial, 5);
    stream.next().await.unwrap();
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(dropped.try_recv(), Err(oneshot::error::TryRecvError::Empty));
    // Two removals and replugs coalesce before the audio task gets a turn.
    for _ in 0..4 {
        stream.next().await.unwrap();
    }
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(
        dropped.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    );
    assert_eq!(*status.borrow(), AudioState::Waiting);
    gain.send_replace(3);
    stream.next().await.unwrap();
    assert!(futures_util::poll!(&mut run).is_pending());
    let (resumed, mut dropped) = sessions.try_recv().unwrap();
    assert_eq!(resumed, 3);
    stream.next().await.unwrap();
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(
        dropped.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    );
    assert_eq!(*status.borrow(), AudioState::Waiting);
    cancel.send_replace(true);
    for _ in 0..3 {
        stream.next().await.unwrap();
    }
    run.await.unwrap();
    assert!(sessions.try_recv().is_err());
}

#[tokio::test]
async fn trial_requires_game_input_and_latches_jack_failure_until_reconnect() {
    let report = |id: u128, value| ValueNotification {
        service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
        uuid: format!("{id:032x}").parse().unwrap(),
        value,
    };
    let plugged = || report(protocol::INPUT_05, vec![16; 8]);
    for bad in [vec![0; 8], vec![16; 7]] {
        let gate = Arc::new(Gate::new(()));
        let events = [
            plugged(),
            report(protocol::INPUT, vec![0; 15]),
            report(protocol::INPUT_05, bad),
            plugged(),
        ];
        let (mut stream, monitor) = monitor(
            futures_util::stream::iter(events).boxed(),
            Some(&gate),
            false,
        );
        let mut monitor = monitor.unwrap();
        assert_eq!(
            stream.next().await.unwrap().uuid.as_u128(),
            protocol::INPUT_05
        );
        assert!(monitor.next(Duration::ZERO).await.is_err());
        stream.next().await.unwrap();
        monitor.next(CLEANUP).await.unwrap();
        stream.next().await.unwrap();
        stream.next().await.unwrap();
        assert!(monitor.next(CLEANUP).await.is_err());
    }
}

#[tokio::test]
async fn fresh_reports_cannot_hide_a_gap_during_playback() {
    let gate = Arc::new(Gate::new(()));
    let now = Instant::now();
    let initial = Presence {
        observed: now - JACK_GAP,
        plugged: true,
        removals: 0,
        gaps: 0,
    };
    let (tx, jack) = watch::channel(Ok(initial));
    let mut monitor = Monitor { gate: &gate, jack };
    for _ in 0..2 {
        tx.send_modify(|s| s.as_mut().unwrap().refresh(now));
    }
    assert_eq!(
        monitor
            .watch_playback(initial, || true)
            .await
            .unwrap_err()
            .to_string(),
        "No recognized jack update"
    );
}
