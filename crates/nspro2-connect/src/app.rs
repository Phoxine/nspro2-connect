mod cleanup;
pub(crate) mod live;
mod rumble;
mod timings;
#[cfg(feature = "playback")]
mod trial;

pub(crate) const INPUT_TIMEOUT_MESSAGE: &str = "Input timed out";

use crate::{
    bluetooth::discovery,
    keyboard::Keyboard,
    virtual_gamepad::{preflight, sdk::Sdk},
};
use futures_util::{Stream, StreamExt, stream::BoxStream};
use live::{RumbleControl, State, Update};
use nspro2_core::controller::{InputMonitor, Snapshot};
use nspro2_core::feedback::Feedback;
use nspro2_core::{bridge::Bridge, controller::Config, protocol};
use nspro2_windows::bluetooth::session::{
    self, Adapter, Characteristic, Peripheral, ValueNotification, initialize, player_one,
};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use timings::{Samples, Timings};
use tokio::sync::watch;
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CLEANUP: Duration = Duration::from_secs(5);

// Taking the keyboard prevents late presses even if WinUHid is blocked.
type Keys = Arc<Mutex<Option<Keyboard>>>;

fn stop_output(
    bridge: &Shared,
    wake: mpsc::Sender<Wake>,
    keys: &Keys,
) -> std::result::Result<(), String> {
    bridge.lock().unwrap().stop();
    drop(wake);
    if let Some(mut keyboard) = keys.lock().unwrap().take() {
        keyboard.release_all()?;
    }
    Ok(())
}

type Shared = Arc<Mutex<Bridge>>;

enum Wake {
    Input,
    Apply(u64, Update),
}

// Keep the GUI reply in the session. Cancellation drops it even if the SDK
// thread remains blocked, so a late completion cannot commit a stale draft.
async fn updates(
    mut commands: Option<mpsc::Receiver<Update>>,
    id: u64,
    wake: &mpsc::Sender<Wake>,
) -> Result<()> {
    let Some(ref mut commands) = commands else {
        return std::future::pending().await;
    };
    while let Some(Update { config, reply }) = commands.recv().await {
        let (ack, done) = oneshot::channel();
        let result = timeout(CLEANUP, async {
            wake.send(Wake::Apply(id, Update { config, reply: ack }))
                .await
                .map_err(|_| "Xbox worker closed".to_string())?;
            done.await.map_err(|_| "Xbox worker stopped".to_string())?
        })
        .await
        .unwrap_or_else(|_| Err("Mapping update timed out, disconnecting".into()));
        let _ = reply.send(result.clone());
        result?;
    }
    Err("GUI session closed".into())
}

// Take a finite backlog and switch under one lock. Reports arriving during
// submission are mapped with the new config and get their own wakeup.
fn apply_mapping(
    bridge: &Shared,
    id: u64,
    Update { config, reply }: Update,
    mut submit: impl FnMut(nspro2_core::controller::Frame) -> std::result::Result<(), String>,
) -> std::result::Result<(), String> {
    let result = (|| {
        let batch = bridge.lock().unwrap().reconfigure(id, config)?;
        for frame in batch {
            if reply.is_closed() {
                return Err("Mapping request cancelled".into());
            }
            submit(frame)?;
        }
        Ok(())
    })();
    let _ = reply.send(result.clone());
    result
}

fn drain(
    bridge: &Shared,
    wake: &mpsc::Receiver<Wake>,
    event: Wake,
    mut submit: impl FnMut(nspro2_core::controller::Frame) -> std::result::Result<(), String>,
) -> std::result::Result<(), String> {
    if let Wake::Apply(id, update) = event {
        return apply_mapping(bridge, id, update, submit);
    }
    // Yield to queued commands even if analog reports never stop arriving.
    while wake.is_empty() {
        let Some(frame) = bridge.lock().unwrap().pop_frame() else {
            break;
        };
        submit(frame)?;
    }
    Ok(())
}

// Only the worker owns the SDK handle. A wakeup means "drain the bridge",
// so a full wake channel never drops a button transition.
fn output_worker(
    sdk: Arc<Sdk>,
    feedback: Arc<Feedback>,
    bridge: Shared,
    keys: Keys,
    mut wake: mpsc::Receiver<Wake>,
    ready: oneshot::Sender<()>,
    session_start: Instant,
) -> std::result::Result<Samples, String> {
    let pad = sdk.open(feedback).map_err(|e| e.to_string())?;
    pad.send_state(Default::default())
        .map_err(|e| e.to_string())?;
    let mut times = Samples::default();
    let mut taps = 0u64;
    if ready.send(()).is_ok() {
        while let Some(event) = wake.blocking_recv() {
            drain(&bridge, &wake, event, |state| {
                let mut guard = keys.lock().unwrap();
                let Some(keyboard) = guard.as_mut() else {
                    return Ok(());
                };
                keyboard.apply(&state.held, state.tap)?;
                drop(guard);
                if state.tap.is_some_and(|key| !state.held.contains(&key)) {
                    taps += 1;
                }
                let start = Instant::now();
                pad.send_state(state.xbox)
                    .map_err(|error| error.to_string())?;
                let elapsed = start.elapsed();
                times.record(start.duration_since(session_start), elapsed);
                if elapsed >= Duration::from_millis(100) {
                    let stats = bridge.lock().unwrap().stats;
                    eprintln!("Slow Xbox submit {elapsed:?}, cumulative queue {stats:?}");
                }
                Ok(())
            })
            // Notify teardown before Pad::drop can block in the SDK.
            .inspect_err(|_| wake.close())?;
        }
    }
    // Pad::drop also submits neutral on every error path before destruction.
    drop(pad);
    println!("Capture taps submitted: {taps}");
    Ok(times)
}

async fn receive(
    mut stream: impl Stream<Item = ValueNotification> + Unpin,
    timeouts: &mut u32,
    mut on_report: impl FnMut(protocol::Input, Option<protocol::battery::Power>, Instant) -> Result<()>,
) -> Result<()> {
    let mut deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if tokio::time::Instant::now() >= deadline {
            *timeouts += 1;
            return Err(INPUT_TIMEOUT_MESSAGE.into());
        }
        let event = tokio::time::timeout_at(deadline, stream.next())
            .await
            .map_err(|_| {
                *timeouts += 1;
                INPUT_TIMEOUT_MESSAGE
            })?
            .ok_or("BLE stream closed")?;
        let now = Instant::now();
        if event.service_uuid.as_u128() != protocol::SERVICE {
            continue;
        }
        let Some(input) = protocol::decode(event.uuid.as_u128(), &event.value) else {
            continue;
        };

        let power = protocol::battery::power(event.uuid.as_u128(), &event.value);
        on_report(input, power, now)?;
        deadline = tokio::time::Instant::now() + Duration::from_millis(500);
    }
}

async fn forward(
    stream: impl Stream<Item = ValueNotification> + Unpin,
    bridge: &Shared,
    id: u64,
    wake: &mpsc::Sender<Wake>,
    stats: &mut Timings,
    mut display: impl FnMut(Snapshot),
) -> Result<()> {
    let mut last = None;
    receive(stream, &mut stats.input_timeouts, |input, power, now| {
        let snapshot = {
            let mut queue = bridge.lock().unwrap();
            let snapshot = queue.push_snapshot(id, input).ok_or("Expired session")?;
            // A blocked SDK call cannot drain the reset. End the session so
            // teardown releases keys independently and rejects stale input.
            if queue.stats.overflows != 0 {
                queue.stop();
                return Err("Input queue overflow".into());
            }
            snapshot
        };
        let mapping = now.elapsed();
        let wakeup = wake.try_send(Wake::Input);
        let offset = now.duration_since(stats.start);
        stats.mapping.record(offset, mapping);
        if let Some(prev) = last {
            stats.intervals.record(offset, now.duration_since(prev));
        }
        last = Some(now);
        if let Err(mpsc::error::TrySendError::Closed(_)) = wakeup {
            return Err("Xbox worker closed".into());
        }
        display(Snapshot { power, ..snapshot });
        Ok(())
    })
    .await
}

// Continue listening after an input timeout. Never cancel the CCCD write
// just because a matching disconnect event arrived while it was in flight.
async fn observe_unsubscribe<T>(
    operation: impl Future<Output = T>,
    events: &mut (impl Stream<Item = bool> + Unpin),
    observed: &mut bool,
) -> T {
    tokio::pin!(operation);
    if !*observed {
        tokio::select! {
            biased;
            found = events.any(std::future::ready) => *observed = found,
            result = &mut operation => return result,
        }
    }
    operation.await
}

// Keep teardown state outside the cancellable future. Even cancellation during
// the CCCD write must attempt unsubscribe before releasing the BLE connection.
#[derive(Default)]
struct Link {
    listener: Option<BoxStream<'static, bool>>,
    observed: bool,
    subscribed: Option<Characteristic>,
    #[cfg(feature = "playback")]
    trial: Option<trial::Trial>,
    #[cfg(feature = "playback")]
    audio_control: Option<trial::Setup>,
}

impl Link {
    async fn run(
        &mut self,
        adapter: &Adapter,
        device: &Peripheral,
        prepare: impl Future<Output = Result<()>>,
        consume: impl AsyncFnOnce(BoxStream<'static, ValueNotification>) -> Result<()>,
    ) -> Result<()> {
        let events = self
            .listener
            .insert(session::disconnect_events(adapter, device).await?);
        let disconnected = async {
            self.observed = events.any(std::future::ready).await;
            if self.observed {
                return Err("Controller disconnected (device event)".into());
            }
            Err("BLE adapter event stream closed".into())
        };
        let connect = async {
            let c = initialize(device).await?;
            prepare.await?;
            let stream = session::notifications(device)
                .await
                .map_err(|_| "BLE notifications unavailable")?;
            #[cfg(feature = "playback")]
            let stream = if let Some(trial) = &mut self.trial {
                let mut stream = stream;
                let subscribe = trial.subscribe(device, &mut stream, self.audio_control.is_some());
                if let Some(control) = &mut self.audio_control {
                    control.prepare(subscribe).await;
                } else {
                    subscribe.await?;
                }
                stream
            } else {
                stream
            };
            session::subscribe(device, self.subscribed.insert(c))
                .await
                .map_err(|_| "BLE subscribe failed")?;
            Ok::<_, Box<dyn std::error::Error>>(stream)
        };
        let play = async {
            let stream = timeout(Duration::from_secs(60), connect)
                .await
                .map_err(|_| "Initialization timed out")??;
            consume(stream).await
        };
        tokio::select! {
            biased;
            result = disconnected => result,
            result = play => result,
        }
    }

    async fn finish(mut self, device: &Peripheral, totals: &mut cleanup::Totals) {
        #[cfg(feature = "playback")]
        if let Some(trial) = self.trial.take() {
            trial.unsubscribe(device, totals).await;
        }
        totals
            .finish(
                self.subscribed.as_ref().map(|input| {
                    observe_unsubscribe(
                        session::unsubscribe(device, input),
                        self.listener.as_mut().expect("events precede subscription"),
                        &mut self.observed,
                    )
                }),
                session::is_connected(device),
                session::disconnect(device),
            )
            .await;
        println!(
            "Disconnect event before explicit disconnect: {}",
            self.observed
        );
    }
}

async fn preview(
    stream: impl Stream<Item = ValueNotification> + Unpin,
    notify: &mut impl FnMut(State),
    light: impl Future<Output = Result<()>>,
) -> Result<()> {
    let mut monitor = InputMonitor::default();
    notify(State::Connected(Default::default()));
    let mut timeouts = 0;
    let input = receive(stream, &mut timeouts, |input, power, _| {
        notify(State::Connected(Snapshot {
            power,
            ..monitor.update(input)
        }));
        Ok(())
    });
    with_light(input, light, || {}).await
}

async fn with_light(
    input: impl Future<Output = Result<()>>,
    light: impl Future<Output = Result<()>>,
    after_light: impl FnOnce(),
) -> Result<()> {
    // Keep consuming reports during the single optional write. Dropping the
    // session cancels both futures, so no LED task survives a reconnect.
    tokio::pin!(input);
    tokio::select! {
        biased;
        result = &mut input => return result,
        result = timeout(Duration::from_secs(1), light) => match result {
            Ok(Ok(())) => (),
            Ok(Err(error)) => eprintln!("{error}"),
            Err(_) => eprintln!("Player light write timed out"),
        }
    }
    // Only one BLE write at a time. Input stays live during LED setup.
    after_light();
    input.await
}

pub async fn monitor(mut stop: oneshot::Receiver<()>, mut notify: impl FnMut(State)) -> Result<()> {
    if !matches!(stop.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        notify(State::Idle);
        return Ok(());
    }
    let mut cancelled = false;
    let found = discovery::scan(async {
        let _ = (&mut stop).await;
        cancelled = true;
    })
    .await;
    if cancelled {
        notify(State::Idle);
        return Ok(());
    }
    let (adapter, device) =
        found.inspect_err(|reason| notify(State::Failed(reason.to_string())))?;
    notify(State::Connecting);
    let mut link = Link::default();
    let mut totals = cleanup::Totals::default();
    let result = tokio::select! {
        biased;
        _ = stop => Ok(()),
        result = link.run(&adapter, &device, std::future::ready(Ok(())), async |stream| {
            totals.connections += 1;
            preview(stream, &mut notify, player_one(&device)).await
        }) => result,
    };
    notify(State::Cleaning);
    link.finish(&device, &mut totals).await;
    notify(match &result {
        Ok(()) => State::Idle,
        Err(error) => State::Failed(error.to_string()),
    });
    result
}

struct Game {
    sdk: Arc<Sdk>,
    bridge: Shared,
    totals: cleanup::Totals,
    mode: crate::Rumble,
    #[cfg(feature = "playback")]
    playback: Option<trial::Request>,
}

impl Game {
    fn new(
        path: &Path,
        config: Config,
        mode: crate::Rumble,
    ) -> std::result::Result<Self, preflight::Failure> {
        Ok(Self {
            sdk: Arc::new(preflight::verify(path)?),
            bridge: Arc::new(Mutex::new(Bridge::configured(config))),
            totals: Default::default(),
            mode,
            #[cfg(feature = "playback")]
            playback: None,
        })
    }

    // Outer errors prohibit retry while SDK teardown is unconfirmed.
    async fn session(
        &mut self,
        stop: impl Future<Output = Result<()>>,
        commands: Option<mpsc::Receiver<Update>>,
        control: watch::Sender<RumbleControl>,
        notify: impl Fn(State, Option<bool>),
    ) -> Result<Result<()>> {
        tokio::pin!(stop);
        notify(State::Searching, None);
        let mut cancelled = None;
        let found = discovery::scan(async {
            cancelled = Some((&mut stop).await);
        })
        .await;
        if let Some(result) = cancelled {
            return Ok(result);
        }
        let (adapter, device) = match found {
            Ok(pair) => pair,
            Err(error) => return Ok(Err(error.into())),
        };
        let device = &device;
        let Self {
            sdk,
            bridge,
            totals,
            mode,
            #[cfg(feature = "playback")]
            playback,
        } = self;
        let id = bridge.lock().unwrap().begin();
        notify(State::Connecting, None);
        let feedback = Arc::new(Feedback::default());
        let writer = std::cell::OnceCell::<Option<rumble::Writer>>::new();
        let keys = Arc::new(Mutex::new(Some(Keyboard::default())));
        let mut stats = Timings::default();
        let (wake, rx) = mpsc::channel(1);
        let mut done = None;
        #[cfg(feature = "playback")]
        let mut shutdown = crate::playback::Shutdown::default();
        #[cfg(feature = "playback")]
        let gate = playback
            .as_ref()
            .map(|_| Arc::new(tokio::sync::Mutex::new(())));
        #[cfg(not(feature = "playback"))]
        let gate = None;
        let mut link = Link {
            #[cfg(feature = "playback")]
            trial: playback.as_ref().map(|_| trial::Trial::default()),
            #[cfg(feature = "playback")]
            audio_control: playback.as_ref().and_then(trial::Request::setup),
            ..Link::default()
        };
        let session_start = stats.start;
        let prepare = async {
            notify(State::Creating, None);
            let (ready, started) = oneshot::channel();
            let (finish, joined) = oneshot::channel();
            let owner = sdk.clone();
            let queue = bridge.clone();
            let worker_keys = keys.clone();
            let callback = feedback.clone();
            std::thread::Builder::new()
                .name("winuhid".into())
                .spawn(move || {
                    let _ = finish.send(output_worker(
                        owner,
                        callback,
                        queue,
                        worker_keys,
                        rx,
                        ready,
                        session_start,
                    ));
                })?;
            done = Some(joined);
            started.await.map_err(|_| "Xbox initialization failed")?;
            Ok(())
        };
        let result = tokio::select! {
            biased;
            signal = &mut stop => signal,
            result = link.run(&adapter, device, prepare, async |stream| {
                if !bridge.lock().unwrap().ready(id) {
                    return Err("Expired session".into());
                }
                totals.connections += 1;
                let display = |snapshot| {
                    let available = writer.get().map(|w| w.as_ref().is_some_and(rumble::Writer::active));
                    notify(State::Connected(snapshot), available);
                };
                display(Snapshot::default());
                println!("Subscribed. Rest both sticks at center for one second.");
                #[cfg(feature = "playback")]
                let (stream, monitor) = trial::monitor(stream, gate.as_ref(), matches!(playback, Some(trial::Request::Live(_))));
                let input = forward(stream, bridge, id, &wake, &mut stats, display);
                #[cfg(feature = "playback")]
                let (ready, light) = oneshot::channel();
                #[cfg(feature = "playback")]
                let input = async {
                    if let (Some(request), Some(monitor)) = (playback.as_ref(), monitor) {
                        tokio::select! {
                            biased;
                            result = input => result,
                            result = monitor.run(device, light, &writer, request, &mut shutdown) => result,
                        }
                    } else { input.await }
                };
                tokio::select! {
                    result = updates(commands, id, &wake) => result,
                    _ = wake.closed() => Err("Xbox worker stopped".into()),
                    result = with_light(input, player_one(device), || {
                        writer.get_or_init(|| rumble::start(device, *mode, feedback.clone(), gate.clone(), control));
                        #[cfg(feature = "playback")]
                        let _ = ready.send(());
                    }) => result,
                }
            }) => result,
        };
        notify(State::Cleaning, None);
        let writer = writer.into_inner().flatten().map(rumble::Writer::stop);
        let released = stop_output(bridge, wake, &keys);
        #[cfg(feature = "playback")]
        let capture = shutdown.finish_session().await;
        let stopped = match writer {
            Some(writer) => writer.await,
            None => Ok(()),
        };
        match &result {
            Ok(()) => println!("Session end: requested"),
            Err(error) => println!("Session end: {error}"),
        }
        link.finish(device, totals).await;
        let mut outcome = result;
        if let Some(joined) = done {
            match timeout(CLEANUP, joined)
                .await
                .map_err(|_| "Xbox shutdown timed out. Retry disabled.")??
            {
                Ok(times) => stats.submission = times,
                Err(error) => {
                    outcome = Err(format!("Output failed: {error}").into());
                }
            }
        }
        stopped?;
        println!("Queue: {:?}", bridge.lock().unwrap().stats);
        stats.print();
        released?;
        #[cfg(feature = "playback")]
        {
            checked_audio_outcome(capture, outcome)
        }
        #[cfg(not(feature = "playback"))]
        Ok(outcome)
    }
}

// An unconfirmed capture shutdown overrides even a recoverable SDK output error.
#[cfg(feature = "playback")]
fn checked_audio_outcome(
    capture: std::result::Result<(), &'static str>,
    result: Result<()>,
) -> Result<Result<()>> {
    capture?;
    Ok(result)
}

#[cfg(all(test, feature = "playback"))]
#[test]
fn capture_timeout_blocks_retry_after_output_error() {
    let output = || Err("Output failed".into());
    assert!(checked_audio_outcome(Err("Capture shutdown timed out"), output()).is_err());
    assert!(checked_audio_outcome(Ok(()), output()).unwrap().is_err());
}

pub async fn game(
    path: &Path,
    config: Config,
    mut stop: oneshot::Receiver<()>,
    commands: mpsc::Receiver<Update>,
    control: watch::Sender<RumbleControl>,
    #[cfg(feature = "playback")] playback: Option<live::Playback>,
    notify: impl Fn(State, Option<bool>),
) -> std::result::Result<State, String> {
    let mut game = match Game::new(path, config, crate::Rumble::Game) {
        Ok(game) => game,
        Err(e) => {
            return Ok(State::VerificationFailed {
                kind: e.kind,
                reason: e.to_string(),
            });
        }
    };
    // Cancellation can arrive while the worker is in synchronous native checks.
    if !matches!(stop.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Ok(State::Idle);
    }
    #[cfg(feature = "playback")]
    {
        game.playback = playback.map(trial::Request::Live);
    }
    let result = game
        .session(
            async {
                let _ = stop.await;
                Ok(())
            },
            Some(commands),
            control,
            notify,
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(match result {
        Ok(()) => State::Idle,
        Err(e) => State::Failed(e.to_string()),
    })
}

#[test]
#[ignore = "requires the reviewed local SDK and an authorized Windows login"]
fn cancelled_preflight_skips_discovery() {
    #[cfg(feature = "offline-bundle")]
    let path = crate::offline::install_dir()
        .unwrap()
        .join("sdk")
        .join("WinUHidDevs.dll");
    #[cfg(not(feature = "offline-bundle"))]
    let path = std::env::current_dir()
        .unwrap()
        .join("../../local/03a-reviewed-sdk/WinUHidDevs.dll");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    for _ in 0..2 {
        let (cancel, stop) = oneshot::channel();
        cancel.send(()).unwrap();
        let state = runtime.block_on(game(
            &path,
            Config::default(),
            stop,
            mpsc::channel(1).1,
            RumbleControl::channel(true),
            #[cfg(feature = "playback")]
            None,
            |_, _| panic!("cancelled attempt reached discovery"),
        ));
        assert_eq!(state, Ok(State::Idle));
    }
}

#[cfg(feature = "audio-probe")]
pub fn coexist(
    path: &Path,
    seconds: &std::ffi::OsStr,
    gain: &std::ffi::OsStr,
    config: Config,
) -> Result<()> {
    let options = nspro2_core::audio::loopback_options(seconds, gain)?;
    println!("ABXY layout: {:?}", config.layout);
    let mut game = Game::new(path, config, crate::Rumble::Game)?;
    game.playback = Some(trial::Request::Probe(options));
    println!(
        "Streaming ALL default output audio for {}s at {}% gain. Keep headphones off ears initially. Ctrl+C stops.",
        options.0, options.1
    );
    tokio::runtime::Runtime::new()?.block_on(game.session(
        async { tokio::signal::ctrl_c().await.map_err(Into::into) },
        None,
        RumbleControl::channel(true),
        |_, _| {},
    ))?
}

pub async fn run(path: &Path, config: Config, mode: crate::Rumble) -> Result<()> {
    let mut totals = cleanup::Totals::default();
    loop {
        let result: Result<()> = match Game::new(path, config.clone(), mode) {
            Ok(mut game) => {
                println!("Ctrl+C to quit.");
                println!("ABXY layout: {:?}", config.layout);
                println!(
                    "For keyboard mappings and screenshots, run Steam and the game without administrator privileges."
                );
                game.totals = totals;
                let result = game
                    .session(
                        async { tokio::signal::ctrl_c().await.map_err(Into::into) },
                        None,
                        RumbleControl::channel(true),
                        |_, _| {},
                    )
                    .await?;
                totals = game.totals;
                result
            }
            Err(error) if !Sdk::valid_path(path) => return Err(error.into()),
            Err(error) => Err(error.into()),
        };
        let Err(error) = result else { return Ok(()) };
        eprintln!("Session ended: {error}. Press Enter to retry or Ctrl+C to quit.");
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(std::io::stdin().read_line(&mut String::new()));
        });
        tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            line = rx => if line?? == 0 { return Err(error) },
        }
    }
}

#[cfg(test)]
mod tests;
