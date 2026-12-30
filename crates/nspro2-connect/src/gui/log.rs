//! Local diagnostics. No paths, raw errors, input reports or device IDs cross this API.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    time::SystemTime,
};

const MAX_BYTES: u64 = 5_000_000;
const FILES: [&str; 4] = ["app.log", "app.1.log", "app.2.log", "app.3.log"];

#[derive(Clone, Copy, Debug)]
pub(super) enum Event {
    Startup,
    Suspend,
    #[cfg(feature = "playback")]
    SuspendBleDeadline,
    Driver,
    Connection,
    #[cfg(feature = "playback")]
    AudioFailure(crate::app::live::AudioFailure),
    #[cfg(feature = "playback")]
    AudioWrite(crate::playback::WriteDiagnostic),
    Cleanup,
    Apply,
    Load,
    Version,
    Invalid,
    Backup,
    Save,
    Recovery,
    Exit,
}

pub(super) fn record(dir: &Path, event: Event) {
    // Logging failure must never prevent recovery or trigger recursive logging.
    let _ = append(dir, event);
}

fn append(dir: &Path, event: Event) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    // Serialize size checks and rotation across concurrent GUI instances.
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("app.log.lock"))?;
    lock.try_lock()?;
    let timestamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let line = match event {
        #[cfg(feature = "playback")]
        Event::AudioFailure(reason) => format!("{timestamp} AudioFailure {reason:?}\n"),
        #[cfg(feature = "playback")]
        Event::AudioWrite(crate::playback::WriteDiagnostic::Deadline(detail)) => {
            let micros =
                |duration: Option<std::time::Duration>| duration.map(|value| value.as_micros());
            format!(
                "{timestamp} AudioWriteDeadline stage={:?} phase={:?} reason={:?} gate_wait_us={:?} submit_budget_us={:?} elapsed_since_submit_us={:?} pending={}\n",
                detail.stage,
                detail.phase,
                detail.reason,
                micros(detail.gate_wait),
                micros(detail.submit_budget),
                micros(detail.elapsed_since_submit),
                detail.pending,
            )
        }
        #[cfg(feature = "playback")]
        Event::AudioWrite(crate::playback::WriteDiagnostic::Cleanup(outcome)) => {
            format!("{timestamp} AudioWriteCleanup outcome={outcome:?}\n")
        }
        #[cfg(feature = "playback")]
        Event::AudioWrite(crate::playback::WriteDiagnostic::Recovery(event)) => {
            use crate::playback::RecoveryDiagnostic;
            match event {
                RecoveryDiagnostic::Scheduled {
                    stage,
                    cause,
                    delay,
                } => format!(
                    "{timestamp} AudioRecovery outcome=Scheduled trigger_stage={stage:?} cause={cause:?} delay_s={}\n",
                    delay.as_secs(),
                ),
                RecoveryDiagnostic::Restarting(stage) => {
                    format!(
                        "{timestamp} AudioRecovery outcome=Restarting trigger_stage={stage:?}\n"
                    )
                }
                RecoveryDiagnostic::Playing => {
                    format!("{timestamp} AudioRecovery outcome=Playing\n")
                }
                RecoveryDiagnostic::Failed => format!("{timestamp} AudioRecovery outcome=Failed\n"),
            }
        }
        _ => format!("{timestamp} {event:?}\n"),
    };
    let path = dir.join(FILES[0]);
    if path.try_exists()? && fs::metadata(&path)?.len() > MAX_BYTES - line.len() as u64 {
        for pair in FILES.windows(2).rev() {
            let from = dir.join(pair[0]);
            if from.try_exists()? {
                fs::rename(from, dir.join(pair[1]))?;
            }
        }
    }
    File::options()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "playback")]
    #[test]
    fn records_audio_deadline_with_phase_and_timing() {
        use crate::playback::{
            DeadlineReason, RecoveryDiagnostic, WriteCleanup, WriteDeadline, WriteDiagnostic,
            WritePhase, WriteStage,
        };
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!("nspro2-audio-log-{}", std::process::id()));
        append(
            &dir,
            Event::AudioWrite(WriteDiagnostic::Deadline(WriteDeadline {
                stage: WriteStage::Priming,
                phase: WritePhase::SecondHalf,
                reason: DeadlineReason::TimedOut,
                gate_wait: Some(Duration::from_micros(150)),
                submit_budget: None,
                elapsed_since_submit: None,
                pending: false,
            })),
        )
        .unwrap();
        append(
            &dir,
            Event::AudioWrite(WriteDiagnostic::Cleanup(WriteCleanup::TimedOut)),
        )
        .unwrap();
        append(
            &dir,
            Event::AudioWrite(WriteDiagnostic::Recovery(RecoveryDiagnostic::Restarting(
                WriteStage::Priming,
            ))),
        )
        .unwrap();
        let log = fs::read_to_string(dir.join(FILES[0])).unwrap();
        fs::remove_dir_all(dir).unwrap();
        let mut lines = log.lines();
        let line = lines.next().unwrap();
        let (timestamp, event) = line.split_once(' ').unwrap();
        assert!(timestamp.parse::<u64>().is_ok());
        assert_eq!(
            event,
            "AudioWriteDeadline stage=Priming phase=SecondHalf reason=TimedOut gate_wait_us=Some(150) submit_budget_us=None elapsed_since_submit_us=None pending=false"
        );
        assert!(
            lines
                .next()
                .unwrap()
                .ends_with(" AudioWriteCleanup outcome=TimedOut")
        );
        assert!(
            lines
                .next()
                .unwrap()
                .ends_with(" AudioRecovery outcome=Restarting trigger_stage=Priming")
        );
    }

    #[test]
    fn rotates_before_overflow_and_keeps_three_archives() {
        let dir = std::env::temp_dir().join(format!("nspro2-log-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for round in 0..4 {
            let mut file = File::create(dir.join(FILES[0])).unwrap();
            file.write_all(&[round]).unwrap();
            file.set_len(MAX_BYTES - 1).unwrap();
            drop(file);
            record(&dir, Event::Connection);
            let line = fs::read_to_string(dir.join(FILES[0])).unwrap();
            let timestamp = line.strip_suffix(" Connection\n").unwrap();
            assert!(timestamp.parse::<u64>().is_ok());
        }
        for (name, expected) in FILES[1..].iter().zip([3, 2, 1]) {
            use std::io::Read;
            let mut file = File::open(dir.join(name)).unwrap();
            assert_eq!(file.metadata().unwrap().len(), MAX_BYTES - 1);
            let mut byte = [0];
            file.read_exact(&mut byte).unwrap();
            assert_eq!(byte, [expected]);
        }
        assert!(!dir.join("app.4.log").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
