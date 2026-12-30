use super::*;
use std::cell::Cell;

fn plugged() -> Jack {
    Ok(Presence {
        plugged: true,
        observed: Instant::now(),
        removals: 0,
        gaps: 0,
    })
}

fn fixture(
    gate: &Arc<Gate<()>>,
) -> (
    Monitor<'_>,
    watch::Sender<Jack>,
    live::Playback,
    watch::Sender<bool>,
) {
    let (reports, jack) = watch::channel(plugged());
    reports.send(plugged()).unwrap();
    let (state, _) = watch::channel(AudioState::Starting);
    let (pause, stop) = watch::channel(false);
    let (_, gain) = watch::channel(5);
    (
        Monitor { gate, jack },
        reports,
        live::Playback {
            state,
            gain,
            stop,
            deadline_reporter: None,
        },
        pause,
    )
}

#[tokio::test]
async fn recovery_rejects_a_fresh_report_that_masks_a_jack_gap() {
    let gate = Arc::new(Gate::new(()));
    let (mut monitor, reports, audio, _pause) = fixture(&gate);
    let mut shutdown = crate::playback::Shutdown::default();
    let mut run = std::pin::pin!(monitor.supervise(
        &audio,
        &mut shutdown,
        || true,
        async |_, _| {
            audio.state.send_replace(AudioState::Playing);
            Err(PlaybackError::Deadline(
                WriteStage::Streaming,
                "Write completed too late",
            ))
        }
    ));
    assert!(futures_util::poll!(&mut run).is_pending());
    reports.send_modify(|jack| jack.as_mut().unwrap().gaps += 1);
    assert_eq!(
        run.await.unwrap_err().to_string(),
        "No recognized jack update"
    );
}

#[tokio::test]
async fn stop_wins_over_a_fresh_report_during_deadline_recovery() {
    let gate = Arc::new(Gate::new(()));
    let (mut monitor, reports, audio, pause) = fixture(&gate);
    let mut shutdown = crate::playback::Shutdown::default();
    let attempts = Cell::new(0);
    let mut run = std::pin::pin!(monitor.supervise(
        &audio,
        &mut shutdown,
        || true,
        async |_, _| {
            attempts.set(attempts.get() + 1);
            audio.state.send_replace(AudioState::Playing);
            Err(PlaybackError::Deadline(
                WriteStage::Streaming,
                "BLE write timed out",
            ))
        }
    ));
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(*audio.state.borrow(), AudioState::Retrying);
    pause.send_replace(true);
    reports.send(plugged()).unwrap();
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(*audio.state.borrow(), AudioState::Stopped);
    drop(pause);
    run.await.unwrap();
    assert_eq!(attempts.get(), 1);
}

#[tokio::test]
async fn setup_deadline_and_live_transport_errors_do_not_restart() {
    for (playing, failure) in [
        (
            false,
            PlaybackError::Deadline(WriteStage::Setup, "BLE write timed out"),
        ),
        (true, PlaybackError::Other("BLE write failed")),
        (true, PlaybackError::Other("Capture missed audio deadline")),
    ] {
        let gate = Arc::new(Gate::new(()));
        let (mut monitor, _reports, audio, _pause) = fixture(&gate);
        let mut shutdown = crate::playback::Shutdown::default();
        let mut attempts = 0;
        let error = monitor
            .supervise(
                &audio,
                &mut shutdown,
                || true,
                async |_, _| {
                    attempts += 1;
                    if playing {
                        audio.state.send_replace(AudioState::Playing);
                    }
                    Err(failure)
                },
            )
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), failure.message());
        assert_eq!(attempts, 1);
    }
}

#[tokio::test(start_paused = true)]
async fn deadlines_and_scheduling_overruns_share_the_capped_backoff() {
    let gate = Arc::new(Gate::new(()));
    let (mut monitor, reports, audio, _pause) = fixture(&gate);
    let (send, mut diagnostics) = mpsc::unbounded_channel();
    let mut shutdown = crate::playback::Shutdown::default();
    shutdown.set_deadline_reporter(Some(Arc::new(move |event| {
        send.send(event).unwrap();
    })));
    let attempts = Cell::new(0);
    let mut run = std::pin::pin!(monitor.supervise(
        &audio,
        &mut shutdown,
        || true,
        async |_, attempt| {
            let index = attempts.get();
            assert_eq!(attempt.restarting, index > 0);
            attempts.set(index + 1);
            let stage = if attempt.restarting {
                WriteStage::Priming
            } else {
                WriteStage::Streaming
            };
            Err(if index < 2 {
                PlaybackError::Deadline(stage, "BLE write timed out")
            } else {
                PlaybackError::Scheduling(stage)
            })
        }
    ));
    assert!(futures_util::poll!(&mut run).is_pending());
    let delays = [1, 2, 4, 8, 16, 32, 60, 60, 60, 60, 60];
    for (index, seconds) in delays.into_iter().enumerate() {
        let expected_stage = if index == 0 {
            WriteStage::Streaming
        } else {
            WriteStage::Priming
        };
        let expected_cause = if index < 2 {
            RecoveryCause::BleDeadline
        } else {
            RecoveryCause::Scheduling
        };
        assert!(matches!(
            diagnostics.try_recv().unwrap(),
            WriteDiagnostic::Recovery(RecoveryDiagnostic::Scheduled { stage, cause, delay })
                if stage == expected_stage && cause == expected_cause && delay == Duration::from_secs(seconds)
        ));
        for _ in 0..seconds * 4 {
            reports.send(plugged()).unwrap();
            assert!(futures_util::poll!(&mut run).is_pending());
            assert_eq!(attempts.get(), index + 1);
            tokio::time::advance(Duration::from_millis(250)).await;
        }
        reports.send(plugged()).unwrap();
        let result = futures_util::poll!(&mut run);
        if index + 1 == delays.len() {
            let std::task::Poll::Ready(Err(error)) = result else {
                panic!("Playback should stop after the fifth retry at the cap");
            };
            assert_eq!(error.to_string(), "Repeated audio scheduling overruns");
        } else {
            assert!(result.is_pending());
        }
        assert_eq!(attempts.get(), index + 2);
        assert!(matches!(
            diagnostics.try_recv().unwrap(),
            WriteDiagnostic::Recovery(RecoveryDiagnostic::Restarting(stage)) if stage == expected_stage
        ));
    }
    assert!(matches!(
        diagnostics.try_recv().unwrap(),
        WriteDiagnostic::Recovery(RecoveryDiagnostic::Failed)
    ));
}

#[tokio::test(start_paused = true)]
async fn sustained_playback_resets_the_next_delay() {
    let gate = Arc::new(Gate::new(()));
    let (mut monitor, reports, audio, _pause) = fixture(&gate);
    let (send, mut diagnostics) = mpsc::unbounded_channel();
    let mut shutdown = crate::playback::Shutdown::default();
    shutdown.set_deadline_reporter(Some(Arc::new(move |event| {
        send.send(event).unwrap();
    })));
    let mut run = std::pin::pin!(monitor.supervise(
        &audio,
        &mut shutdown,
        || true,
        async |_, attempt| {
            if attempt.restarting {
                attempt.playing_since = Some(Instant::now() - MAX_RETRY_DELAY);
                audio.state.send_replace(AudioState::Playing);
            }
            Err(PlaybackError::Deadline(
                WriteStage::Streaming,
                "BLE write timed out",
            ))
        }
    ));
    assert!(futures_util::poll!(&mut run).is_pending());
    for _ in 0..4 {
        reports.send(plugged()).unwrap();
        assert!(futures_util::poll!(&mut run).is_pending());
        tokio::time::advance(Duration::from_millis(250)).await;
    }
    reports.send(plugged()).unwrap();
    assert!(futures_util::poll!(&mut run).is_pending());
    let delays: Vec<_> = std::iter::from_fn(|| diagnostics.try_recv().ok())
        .filter_map(|event| match event {
            WriteDiagnostic::Recovery(RecoveryDiagnostic::Scheduled { delay, .. }) => Some(delay),
            _ => None,
        })
        .collect();
    assert_eq!(delays, [FIRST_RETRY_DELAY, FIRST_RETRY_DELAY]);
}

#[tokio::test(start_paused = true)]
async fn unplugged_headphones_wait_beyond_backoff_until_reinserted() {
    let gate = Arc::new(Gate::new(()));
    let (mut monitor, reports, audio, _pause) = fixture(&gate);
    let mut shutdown = crate::playback::Shutdown::default();
    let attempts = Cell::new(0);
    let mut run = std::pin::pin!(monitor.supervise(
        &audio,
        &mut shutdown,
        || true,
        async |_, _| {
            attempts.set(attempts.get() + 1);
            Err(PlaybackError::Deadline(
                WriteStage::Priming,
                "BLE write timed out",
            ))
        }
    ));
    assert!(futures_util::poll!(&mut run).is_pending());
    for _ in 0..6 {
        reports
            .send(Ok(Presence {
                plugged: false,
                ..plugged().unwrap()
            }))
            .unwrap();
        assert!(futures_util::poll!(&mut run).is_pending());
        assert_eq!(*audio.state.borrow(), AudioState::Waiting);
        assert_eq!(attempts.get(), 1);
        tokio::time::advance(Duration::from_millis(250)).await;
    }
    reports.send(plugged()).unwrap();
    assert!(futures_util::poll!(&mut run).is_pending());
    assert_eq!(attempts.get(), 2);
}
