//! Session-local playback controls. Only an acknowledged stop can be resumed.
use super::{Connection, watch};
use crate::playback::DeadlineReporter;

pub(super) struct ArmedAudio {
    pub settings: (u8, bool),
    pub deadline_reporter: Option<DeadlineReporter>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AudioState {
    Off,
    Starting,
    Retrying,
    Waiting,
    Playing,
    Stopped,
    Failed(AudioFailure),
}

/// Only fixed categories may reach the local GUI log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AudioFailure {
    Setup,
    JackTimeout,
    Rumble,
    CaptureDeadline,
    Capture,
    Encoder,
    BleDeadline,
    BleWrite,
    Scheduling,
    Shutdown,
    Other,
}

pub(super) struct Control {
    gain: watch::Sender<u8>,
    stop: watch::Sender<bool>,
    state: watch::Receiver<AudioState>,
    deadline: Deadline,
}

// A terminal deadline can remain in the watch channel after worker teardown.
// Keep the first GUI observation for this session, including across resume.
#[derive(PartialEq)]
enum Deadline {
    Unseen,
    Reported,
    DuringSuspend,
}

impl Control {
    pub(super) fn pause(&self) {
        self.stop.send_replace(true);
    }
}

pub(crate) struct Playback {
    pub gain: watch::Receiver<u8>,
    pub stop: watch::Receiver<bool>,
    pub state: watch::Sender<AudioState>,
    pub deadline_reporter: Option<DeadlineReporter>,
}

pub(super) fn channel(gain: u8) -> (Control, Playback) {
    let (volume, gain) = watch::channel(gain);
    let (cancel, stop) = watch::channel(false);
    let (state, status) = watch::channel(AudioState::Starting);
    (
        Control {
            gain: volume,
            stop: cancel,
            state: status,
            deadline: Deadline::Unseen,
        },
        Playback {
            gain,
            stop,
            state,
            deadline_reporter: None,
        },
    )
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.state.send_if_modified(|state| {
            if matches!(state, AudioState::Failed(_)) {
                return false;
            }
            *state = AudioState::Off;
            true
        });
    }
}

impl Connection {
    pub(crate) fn prepare_audio(&mut self, request: Option<(u8, bool)>) -> Option<Playback> {
        self.audio = None;
        let (gain, enabled) = request?;
        let (control, playback) = channel(gain);
        if !enabled {
            control.pause();
        }
        self.audio = Some(control);
        Some(playback)
    }

    pub fn arm_audio(
        &mut self,
        gain: u8,
        enabled: bool,
        deadline_reporter: Option<DeadlineReporter>,
    ) {
        self.armed = (!self.busy() && (1..=20).contains(&gain)).then_some(ArmedAudio {
            settings: (gain, enabled),
            deadline_reporter,
        });
    }

    fn audio_snapshot(&self) -> (AudioState, bool) {
        let Some(control) = &self.audio else {
            return (AudioState::Off, false);
        };
        let state = *control.state.borrow();
        // A terminal status may arrive between the GUI poll and rendering.
        if state == AudioState::Failed(AudioFailure::BleDeadline)
            && control.deadline != Deadline::Reported
            && self.power.0.lock().unwrap().suspended_attempt
        {
            return (AudioState::Off, true);
        }
        (state, false)
    }

    pub fn audio_state(&self) -> AudioState {
        self.audio_snapshot().0
    }

    /// Sample before checking the cancellation source. The Windows callback
    /// can run after the GUI's power poll, even within this frame.
    pub(crate) fn poll_audio(&mut self) -> (AudioState, bool) {
        let (state, suspended) = self.audio_snapshot();
        if let Some(control) = &mut self.audio
            && control.deadline == Deadline::Unseen
        {
            if suspended {
                control.deadline = Deadline::DuringSuspend;
                return (AudioState::Off, true);
            }
            if state == AudioState::Failed(AudioFailure::BleDeadline) {
                control.deadline = Deadline::Reported;
            }
        }
        (state, false)
    }

    pub fn set_gain(&self, gain: u8) {
        if let Some(c) = &self.audio
            && (1..=20).contains(&gain)
        {
            c.gain.send_replace(gain);
        }
    }

    pub fn stop_audio(&self) {
        if let Some(c) = &self.audio {
            c.pause();
        }
    }

    pub fn resume_audio(&self) {
        if let Some(c) = &self.audio
            && *c.state.borrow() == AudioState::Stopped
        {
            c.stop.send_replace(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_for_headphones_keeps_gain_and_stop_available() {
        let mut c = Connection::default();
        let (control, worker) = channel(5);
        c.audio = Some(control);
        for state in [
            AudioState::Waiting,
            AudioState::Playing,
            AudioState::Waiting,
        ] {
            worker.state.send_replace(state);
            assert_eq!(c.audio_state(), state);
            assert!(!*worker.stop.borrow());
        }
        c.set_gain(1);
        assert_eq!(*worker.gain.borrow(), 1);
        c.stop_audio();
        assert!(*worker.stop.borrow());
        c.resume_audio();
        assert!(*worker.stop.borrow());
        worker.state.send_replace(AudioState::Stopped);
        c.resume_audio();
        assert!(!*worker.stop.borrow());
        assert_eq!(*worker.gain.borrow(), 1);
        drop(worker);
        assert_eq!(c.audio_state(), AudioState::Off);
    }

    #[test]
    fn volume_is_bounded_and_failure_cannot_resume() {
        let mut c = Connection::default();
        assert_eq!(c.audio_state(), AudioState::Off);
        let (control, worker) = channel(5);
        c.audio = Some(control);
        c.set_gain(20);
        c.set_gain(21);
        c.set_gain(0);
        assert_eq!(*worker.gain.borrow(), 20);
        c.stop_audio();
        c.set_gain(1);
        assert!(*worker.stop.borrow());
        drop(worker);
        assert_eq!(c.audio_state(), AudioState::Off);
        let (control, next) = channel(5);
        c.audio = Some(control);
        assert!(!*next.stop.borrow());
        let failure = AudioState::Failed(AudioFailure::JackTimeout);
        next.state.send_replace(failure);
        c.stop_audio();
        c.resume_audio();
        assert!(*next.stop.borrow());
        drop(next);
        assert_eq!(c.audio_state(), failure);
    }
}
