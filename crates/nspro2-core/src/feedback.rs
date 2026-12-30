//! Bounded feedback mailbox. Each connection owns a fresh instance so late
//! callbacks cannot enqueue vibration for a replacement controller.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const STOP: u64 = 1 << 32;

/// Low four bytes hold the latest nonzero motor values. The separate stop bit
/// survives newer active updates until consumed. The entire state lives in
/// this one atomic, so no other memory needs synchronization.
#[derive(Default)]
pub struct Feedback(AtomicU64);

impl Feedback {
    /// Invalid motor percentages fail closed and return false to the caller.
    pub fn push(&self, motors: [u8; 4]) -> bool {
        let valid = motors.iter().all(|&motor| motor <= 100);
        if !valid || motors == [0; 4] {
            self.0.store(STOP, Relaxed);
        } else {
            let value = u64::from(u32::from_le_bytes(motors));
            self.0.update(Relaxed, Relaxed, |old| (old & STOP) | value);
        }
        valid
    }

    /// Discard both pending stop and activation at a mode boundary.
    pub fn clear(&self) {
        self.0.store(0, Relaxed);
    }

    /// Deliver a pending stop before any subsequent activation.
    pub fn take(&self) -> Option<[u8; 4]> {
        let old = self
            .0
            .try_update(Relaxed, Relaxed, |old| {
                if old & STOP != 0 {
                    Some(old & !STOP)
                } else {
                    (old != 0).then_some(0)
                }
            })
            .ok()?;
        if old & STOP != 0 {
            Some([0; 4])
        } else {
            Some((old as u32).to_le_bytes())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_discards_backlog_and_precedes_latest_update() {
        let feedback = Feedback::default();
        assert_eq!(feedback.take(), None);
        assert!(feedback.push([100; 4]));
        assert!(feedback.push([0; 4]));
        assert!(feedback.push([0; 4]));
        assert!(feedback.push([20; 4]));
        assert!(feedback.push([1, 2, 3, 100]));
        assert_eq!(feedback.take(), Some([0; 4]));
        assert_eq!(feedback.take(), Some([1, 2, 3, 100]));
        assert_eq!(feedback.take(), None);
    }

    #[test]
    fn invalid_feedback_replaces_active_with_stop() {
        let feedback = Feedback::default();
        feedback.push([60; 4]);
        assert!(!feedback.push([0, 101, 0, 0]));
        assert_eq!(feedback.take(), Some([0; 4]));
        assert_eq!(feedback.take(), None);
    }

    #[test]
    fn old_callbacks_cannot_change_new_session() {
        let old = Feedback::default();
        let new = Feedback::default();
        old.push([100; 4]);
        assert_eq!(new.take(), None);
        new.push([10; 4]);
        old.push([0; 4]);
        assert_eq!(new.take(), Some([10; 4]));
    }
}
