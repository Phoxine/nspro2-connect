use super::*;
use nspro2_core::controller::Xbox;

#[tokio::test]
async fn disconnect_before_worker_ack_rejects_late_success() {
    let (tx, commands) = mpsc::channel(1);
    let (wake, mut worker) = mpsc::channel(1);
    let (reply, mut result) = oneshot::channel();
    tx.send(Update {
        config: Config::default(),
        reply,
    })
    .await
    .unwrap();

    // As in the BLE session, leaving select! drops the pending update.
    let event = tokio::select! {
        _ = updates(Some(commands), 1, &wake) => panic!("unexpected completion"),
        event = worker.recv() => event.unwrap(),
    };
    let Wake::Apply(_, update) = event else {
        panic!("expected a mapping request");
    };
    assert!(update.reply.send(Ok(())).is_err());
    assert!(matches!(
        result.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ));
}

#[tokio::test]
async fn update_waits_for_backlog_and_release_submission() {
    let bridge = Shared::default();
    let id = bridge.lock().unwrap().begin();
    assert!(bridge.lock().unwrap().ready(id));
    let held = protocol::Input {
        buttons: [1, 0, 0],
        axes: [2048; 4],
    };
    bridge.lock().unwrap().push(id, held);
    let (tx, commands) = mpsc::channel(1);
    let (wake, mut worker) = mpsc::channel(1);
    let (reply, mut result) = oneshot::channel();
    let mut config = Config::default();
    config.set("B=key:Space").unwrap();
    tx.send(Update { config, reply }).await.unwrap();
    tokio::select! {
        biased;
        _ = updates(Some(commands), id, &wake) => panic!(),
        _ = async {
            assert!(!worker.is_empty());
            drain(&bridge, &worker, Wake::Input, |_| panic!("queued update must run")).unwrap();
            let event = worker.recv().await.unwrap();
            let mut frames = vec![];
            drain(&bridge, &worker, event, |frame| {
                assert!(matches!(result.try_recv(), Err(oneshot::error::TryRecvError::Empty)));
                assert!(frames.len() < 3);
                bridge.lock().unwrap().push(id, held);
                frames.push(frame.xbox.buttons);
                Ok(())
            }).unwrap();
            assert_eq!(frames, [0, 0x1000, 0]);
            result.await.unwrap().unwrap();
            let mut queue = bridge.lock().unwrap();
            queue.push(id, held);
            assert_eq!(queue.pop_frame(), Some(Default::default()));
        } => {}
    }
}

#[test]
fn failed_release_is_not_acknowledged_as_applied() {
    let bridge = Shared::default();
    let id = bridge.lock().unwrap().begin();
    assert!(bridge.lock().unwrap().ready(id));
    bridge.lock().unwrap().pop();
    let (reply, result) = oneshot::channel();
    let event = Wake::Apply(
        id,
        Update {
            config: Config::default(),
            reply,
        },
    );
    let (_tx, worker) = mpsc::channel(1);
    let error = drain(&bridge, &worker, event, |_| Err("submit failed".into()));
    assert_eq!(error, Err("submit failed".into()));
    assert_eq!(result.blocking_recv().unwrap(), error);
}

#[tokio::test]
async fn cancelled_before_worker_start_skips_discovery() {
    let (tx, rx) = oneshot::channel();
    tx.send(()).unwrap();
    let mut states = Vec::new();
    monitor(rx, |state| states.push(state)).await.unwrap();
    assert_eq!(states, [State::Idle]);
}

#[tokio::test]
async fn preview_only_publishes_valid_input_and_times_out_on_truncated_reports() {
    let report = |size| {
        let mut value = vec![0; size];
        value[2] = 2;
        ValueNotification {
            service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
            uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
            value,
        }
    };
    let stream = futures_util::stream::iter([report(3), report(15), report(14)])
        .chain(futures_util::stream::pending());
    let mut states = Vec::new();
    let error = preview(
        stream,
        &mut |state| states.push(state),
        std::future::pending(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "Input timed out");
    assert_eq!(states.len(), 2);
    assert_eq!(states[0], State::Connected(Default::default()));
    assert!(matches!(&states[1], State::Connected(snapshot) if snapshot.pressed[1]));
}

fn power_reports() -> impl Stream<Item = ValueNotification> + Unpin {
    let report = |raw| {
        let mut value = vec![0; 15];
        value[1] = raw;
        value[2] = 2;
        ValueNotification {
            service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
            uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
            value,
        }
    };
    let mut truncated = report(0x08);
    truncated.value.truncate(14);
    let mut incomplete_motion = report(0x0c);
    incomplete_motion.value[14] = 1;
    let mut other = report(0x10);
    other.uuid = format!("{:032x}", protocol::INPUT_05).parse().unwrap();
    let mut foreign = report(0x14);
    foreign.service_uuid = format!("{:032x}", protocol::SERVICE + 1).parse().unwrap();
    futures_util::stream::iter([
        report(0x18),
        truncated,
        incomplete_motion,
        other,
        foreign,
        report(0x1c),
        report(0x2b),
    ])
}

fn check_power_updates(snapshots: &[Snapshot]) {
    use protocol::battery::Power;

    assert_eq!(snapshots.len(), 3);
    for (snapshot, (raw, level, powered)) in snapshots.iter().zip([
        (0x18, Some(6), false),
        (0x1c, Some(7), false),
        (0x2b, None, true),
    ]) {
        assert!(snapshot.pressed[1]);
        assert_eq!(snapshot.pressed, snapshots[0].pressed);
        assert_eq!(
            snapshot.power,
            Some(Power {
                raw,
                level,
                charging: powered,
                external: powered,
            })
        );
    }
}

#[tokio::test]
async fn preview_starts_without_power_and_updates_on_valid_report_09_only() {
    let mut snapshots = Vec::new();
    let error = preview(
        power_reports(),
        &mut |state| {
            let State::Connected(snapshot) = state else {
                panic!("expected connected snapshot");
            };
            snapshots.push(snapshot);
        },
        std::future::pending(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "BLE stream closed");
    assert_eq!(snapshots[0].power, None);
    check_power_updates(&snapshots[1..]);
}

#[tokio::test]
async fn forward_displays_power_changes_even_with_unchanged_controls() {
    let queue = Shared::default();
    let id = queue.lock().unwrap().begin();
    assert!(queue.lock().unwrap().ready(id));
    let (tx, _rx) = mpsc::channel(1);
    let mut stats = Timings::default();
    let mut snapshots = Vec::new();
    let error = forward(power_reports(), &queue, id, &tx, &mut stats, |snapshot| {
        snapshots.push(snapshot);
    })
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "BLE stream closed");
    assert_eq!(stats.mapping.len(), 3);
    check_power_updates(&snapshots);
}

#[tokio::test]
async fn feedback_waits_for_light_and_skips_cancelled_setup() {
    let (tx, rx) = oneshot::channel();
    let finished = std::cell::Cell::new(false);
    with_light(
        async {
            rx.await?;
            Ok(())
        },
        async {
            tokio::task::yield_now().await;
            finished.set(true);
            Err("LED unavailable".into())
        },
        || {
            assert!(finished.get());
            tx.send(()).unwrap();
        },
    )
    .await
    .unwrap();
    with_light(async { Ok(()) }, std::future::pending(), || {
        panic!("late writer")
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn light_is_attempted_once_per_connection_and_failure_preserves_input() {
    let mut attempts = 0;
    for _ in 0..2 {
        let (tx, rx) = oneshot::channel();
        let light = async {
            attempts += 1;
            tx.send(()).unwrap();
            Err("Write failed".into())
        };
        let stream = futures_util::stream::once(async {
            rx.await.unwrap();
            let mut value = vec![0; 15];
            value[2] = 2;
            ValueNotification {
                service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
                uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
                value,
            }
        })
        .boxed();
        let mut last = State::Idle;
        let error = preview(stream, &mut |state| last = state, light)
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "BLE stream closed");
        assert!(matches!(last, State::Connected(snapshot) if snapshot.pressed[1]));
    }
    assert_eq!(attempts, 2);
}

#[tokio::test]
async fn late_disconnect_is_observed_without_cancelling_unsubscribe() {
    for matching in [false, true] {
        let (tx, mut rx) = mpsc::channel(2);
        let mut events = futures_util::stream::poll_fn(|cx| rx.poll_recv(cx));
        let mut observed = false;
        let write = async {
            tx.send(false).await.unwrap();
            tx.send(matching).await.unwrap();
            tokio::task::yield_now().await;
            42
        };
        let result = observe_unsubscribe(write, &mut events, &mut observed).await;
        assert_eq!(result, 42);
        assert_eq!(observed, matching);
    }
}

#[tokio::test]
async fn input_timeout_releases_outputs_before_failed_ble_cleanup() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DOWN: AtomicBool = AtomicBool::new(false);
    let mut keyboard = Keyboard::with_sender(|_, down| {
        DOWN.store(down, Ordering::SeqCst);
        true
    });
    keyboard.apply(&[32], None).unwrap();
    let keys = Arc::new(Mutex::new(Some(keyboard)));
    let queue = Shared::default();
    let id = queue.lock().unwrap().begin();
    assert!(queue.lock().unwrap().ready(id));
    assert_eq!(queue.lock().unwrap().pop(), Some(Xbox::default()));
    let (tx, rx) = mpsc::channel(1);
    let mut value = vec![0; 15];
    value[2] = 2;
    let stream = futures_util::stream::iter([ValueNotification {
        service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
        uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
        value,
    }])
    .chain(futures_util::stream::pending());
    let mut stats = Timings::default();
    let err = forward(stream, &queue, id, &tx, &mut stats, |_| {})
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "Input timed out");
    assert_eq!(stats.input_timeouts, 1);
    assert!(DOWN.load(Ordering::SeqCst));
    assert_ne!(queue.lock().unwrap().pop().unwrap(), Xbox::default());
    stop_output(&queue, tx, &keys).unwrap();
    cleanup::Totals::default()
        .finish(
            Some(async {
                assert!(!DOWN.load(Ordering::SeqCst));
                assert!(rx.is_closed());
                assert_eq!(queue.lock().unwrap().pop(), Some(Xbox::default()));
                Err(session::Error::PermissionDenied)
            }),
            async { Ok(true) },
            async { Err(session::Error::NotConnected) },
        )
        .await;
}

#[tokio::test]
async fn stalled_worker_overflow_ends_forwarding_and_discards_keys() {
    let mut config = Config::default();
    config.set("B=key:Space").unwrap();
    let queue = Arc::new(Mutex::new(Bridge::configured(config)));
    let id = queue.lock().unwrap().begin();
    assert!(queue.lock().unwrap().ready(id));
    let (tx, _rx) = mpsc::channel(1);
    let stream = futures_util::stream::iter((0..40).map(|i| {
        let mut value = vec![0; 15];
        value[2] = i % 2;
        ValueNotification {
            service_uuid: format!("{:032x}", protocol::SERVICE).parse().unwrap(),
            uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
            value,
        }
    }));
    let error = forward(stream, &queue, id, &tx, &mut Timings::default(), |_| {})
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Input queue overflow");
    let mut bridge = queue.lock().unwrap();
    assert_eq!(bridge.stats.overflows, 1);
    assert_eq!(bridge.pop_frame(), Some(Default::default()));
    assert_eq!(bridge.pop_frame(), None);
}

#[tokio::test]
async fn closed_stream_with_full_wake_channel_and_held_input() {
    let queue = Shared::default();
    let id = queue.lock().unwrap().begin();
    assert!(queue.lock().unwrap().ready(id));
    let (tx, mut rx) = mpsc::channel(1);
    let notification = |service: u128, button| {
        let mut value = vec![0; 15];
        value[2] = button;
        ValueNotification {
            service_uuid: format!("{service:032x}").parse().unwrap(),
            uuid: format!("{:032x}", protocol::INPUT).parse().unwrap(),
            value,
        }
    };
    let stream = futures_util::stream::iter([
        notification(protocol::SERVICE + 1, 1),
        notification(protocol::SERVICE, 2),
        notification(protocol::SERVICE, 0),
        notification(protocol::SERVICE, 32),
    ]);
    let mut stats = Timings::default();
    let err = forward(stream, &queue, id, &tx, &mut stats, |_| {})
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "BLE stream closed");
    assert_eq!(stats.mapping.len(), 3);
    assert_eq!(stats.intervals.len(), 2);
    assert!(matches!(rx.try_recv(), Ok(Wake::Input)));
    let mut bridge = queue.lock().unwrap();
    assert_eq!(bridge.pop(), Some(Xbox::default()));
    assert_eq!(bridge.pop().unwrap().buttons, 0x2000);
    assert_eq!(bridge.pop().unwrap().buttons, 0);
    bridge.stop();
    assert_eq!(bridge.pop(), Some(Xbox::default()));
    assert_eq!(bridge.pop(), None);
}
