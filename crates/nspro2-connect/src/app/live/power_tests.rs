use super::*;
use std::time::{Duration, Instant};

fn finish(connection: &mut Connection) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while connection.busy() {
        assert!(Instant::now() < deadline, "{:?}", connection.state());
        thread::sleep(Duration::from_millis(1));
        connection.poll();
    }
}

#[test]
fn suspend_signals_worker_without_gui_and_wake_does_not_restore_stale_state() {
    let gate = PowerGate::default();
    let mut connection = Connection::with_power(gate.clone());
    let (done, stopped) = std::sync::mpsc::channel();
    connection.start(State::Searching, move |stop, latest| {
        stop.blocking_recv().unwrap();
        latest.send_replace((State::Connected(Snapshot::default()), Some(true)));
        done.send(()).unwrap();
        Ok(())
    });
    let generation = connection.generation();
    gate.suspend();
    stopped.recv_timeout(Duration::from_secs(3)).unwrap();
    gate.resume();
    connection.poll();
    assert!(!matches!(connection.state(), State::Connected(_)));
    assert_eq!(connection.rumble(), None);
    assert!(connection.observe_suspend());
    assert_ne!(generation, connection.generation());
    assert!(!connection.observe_suspend());
    finish(&mut connection);
    assert_eq!(connection.state(), &State::Idle);
    assert!(!connection.blocked());
}

#[test]
fn start_requires_wake_and_an_observed_suspend_even_across_mode_reset() {
    let gate = PowerGate::default();
    let mut connection = Connection::with_power(gate.clone());
    gate.suspend();
    gate.resume();
    connection.reset_for_mode_change();
    let generation = connection.generation();
    connection.start(State::Searching, |_, _| panic!("stale start"));
    assert!(!connection.busy());
    assert_eq!(generation, connection.generation());
    assert!(connection.observe_suspend());
    gate.suspend();
    assert!(connection.observe_suspend());
    gate.suspend();
    assert!(!connection.observe_suspend());
    connection.reset_for_mode_change();
    assert!(!connection.observe_suspend());
    connection.start(State::Searching, |_, _| panic!("started during sleep"));
    assert!(!connection.busy());
    gate.resume();
    connection.start(State::Searching, |stop, _| {
        stop.blocking_recv().unwrap();
        Ok(())
    });
    assert!(connection.busy());
    gate.suspend();
    assert!(connection.observe_suspend());
    assert_eq!(connection.state(), &State::Cleaning);
    finish(&mut connection);
    assert_eq!(connection.state(), &State::Idle);
}

#[test]
fn wake_cannot_hide_failed_cleanup_or_allow_another_worker() {
    let gate = PowerGate::default();
    let mut connection = Connection::with_power(gate.clone());
    connection.start(State::Creating, |stop, _| {
        stop.blocking_recv().unwrap();
        Err("driver teardown failed".into())
    });
    gate.suspend();
    gate.resume();
    assert!(connection.observe_suspend());
    finish(&mut connection);
    assert!(connection.blocked());
    assert!(
        matches!(connection.state(), State::Failed(reason) if reason.contains("driver teardown failed"))
    );
    connection.start(State::Verifying, |_, _| panic!("cleanup not confirmed"));
    assert!(!connection.busy());
}

#[cfg(feature = "playback")]
mod audio {
    use super::*;

    const DEADLINE: AudioState = AudioState::Failed(AudioFailure::BleDeadline);

    fn start(connection: &mut Connection) -> Playback {
        let playback = connection.prepare_audio(Some((5, true))).unwrap();
        connection.start(State::Connected(Snapshot::default()), |stop, _| {
            stop.blocking_recv().unwrap();
            Ok(())
        });
        assert!(connection.busy());
        playback.state.send_replace(AudioState::Playing);
        assert_eq!(connection.poll_audio(), (AudioState::Playing, false));
        playback
    }

    #[test]
    fn suspend_between_gui_polls_emits_one_diagnostic_and_keeps_audio_off() {
        let gate = PowerGate::default();
        let mut connection = Connection::with_power(gate.clone());
        let playback = start(&mut connection);
        assert!(!connection.observe_suspend());
        gate.suspend();
        playback.state.send_replace(DEADLINE);
        assert_eq!(connection.audio_state(), AudioState::Off);
        assert_eq!(connection.poll_audio(), (AudioState::Off, true));
        assert_eq!(connection.audio_state(), AudioState::Off);
        assert_eq!(connection.poll_audio(), (AudioState::Off, false));
        drop(playback);
        gate.resume();
        assert!(connection.observe_suspend());
        finish(&mut connection);
        assert_eq!(connection.poll_audio(), (AudioState::Off, false));
        assert_eq!(connection.audio_state(), AudioState::Off);
    }

    #[test]
    fn first_poll_after_wake_and_worker_exit_classifies_only_the_old_session() {
        let gate = PowerGate::default();
        let mut connection = Connection::with_power(gate.clone());
        let playback = start(&mut connection);
        gate.suspend();
        playback.state.send_replace(DEADLINE);
        drop(playback);
        gate.resume();
        assert!(connection.observe_suspend());
        finish(&mut connection);
        assert_eq!(connection.poll_audio(), (AudioState::Off, true));
        assert_eq!(connection.poll_audio(), (AudioState::Off, false));
        assert_eq!(connection.audio_state(), AudioState::Off);

        let next = start(&mut connection);
        next.state.send_replace(DEADLINE);
        drop(next);
        assert_eq!(connection.poll_audio(), (DEADLINE, false));
        assert_eq!(connection.audio_state(), DEADLINE);
    }

    #[test]
    fn suspend_preserves_reported_deadlines_and_other_terminal_errors() {
        for failure in [DEADLINE, AudioState::Failed(AudioFailure::BleWrite)] {
            let gate = PowerGate::default();
            let mut connection = Connection::with_power(gate.clone());
            let playback = start(&mut connection);
            if failure == DEADLINE {
                playback.state.send_replace(failure);
                assert_eq!(connection.poll_audio(), (failure, false));
            }
            gate.suspend();
            if failure != DEADLINE {
                playback.state.send_replace(failure);
            }
            drop(playback);
            assert_eq!(connection.poll_audio(), (failure, false));
            gate.resume();
            assert!(connection.observe_suspend());
            finish(&mut connection);
            assert_eq!(connection.audio_state(), failure);
            assert_eq!(connection.poll_audio(), (failure, false));
        }
    }

    #[test]
    fn suspend_cannot_claim_a_finished_worker_before_gui_join() {
        let gate = PowerGate::default();
        let mut connection = Connection::with_power(gate.clone());
        let playback = connection.prepare_audio(Some((5, true))).unwrap();
        connection.start(State::Searching, move |stop, latest| {
            drop(stop);
            playback.state.send_replace(DEADLINE);
            latest.send_replace((State::Idle, None));
            Ok(())
        });
        let deadline = Instant::now() + Duration::from_secs(3);
        while !connection.attempt.as_ref().unwrap().worker.is_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        gate.suspend();
        gate.resume();
        assert!(connection.observe_suspend());
        finish(&mut connection);
        assert_eq!(connection.poll_audio(), (DEADLINE, false));
        assert_eq!(connection.audio_state(), DEADLINE);
    }

    #[test]
    fn suspend_after_manual_cancel_does_not_claim_the_deadline() {
        let gate = PowerGate::default();
        let mut connection = Connection::with_power(gate.clone());
        let playback = start(&mut connection);
        connection.cancel();
        playback.state.send_replace(DEADLINE);
        drop(playback);
        gate.suspend();
        gate.resume();
        assert!(connection.observe_suspend());
        finish(&mut connection);
        assert_eq!(connection.poll_audio(), (DEADLINE, false));
        assert_eq!(connection.audio_state(), DEADLINE);
    }
}
