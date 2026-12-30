//! Bounded stereo PCM for offline and live capture.

use super::{RATE, SAMPLES};
use std::collections::VecDeque;

const CAPACITY: usize = SAMPLES * 2;

pub struct CaptureBuffer {
    rate: u32,
    phase: u32,
    previous: Option<[i16; 2]>,
    queue: VecDeque<[i16; 2]>,
    peak_pairs: usize,
}

impl CaptureBuffer {
    pub fn new(rate: u32) -> Result<Self, &'static str> {
        if !matches!(rate, 44_100 | RATE) {
            return Err("Expected 44.1 or 48 kHz stereo");
        }
        Ok(Self {
            rate,
            phase: 0,
            previous: None,
            queue: VecDeque::with_capacity(CAPACITY),
            peak_pairs: 0,
        })
    }

    /// Maximum queued stereo pairs since open, including before any discontinuity.
    pub fn peak_pairs(&self) -> usize {
        self.peak_pairs
    }

    /// Discard prior samples and interpolation history at a capture discontinuity.
    pub fn reset(&mut self) -> usize {
        let dropped = self.queue.len();
        self.queue.clear();
        self.phase = 0;
        self.previous = None;
        dropped
    }

    /// Returns the number of oldest stereo pairs dropped to stay within 40 ms.
    pub fn push(&mut self, input: &[[i16; 2]]) -> usize {
        let mut dropped = 0;
        for &pair in input {
            let previous = self.previous.replace(pair).unwrap_or(pair);
            // Keep fractional phase across capture callbacks. At 48 kHz
            // the remainder is always zero and each pair passes through.
            self.phase += RATE;
            while self.phase >= self.rate {
                self.phase -= self.rate;
                let output = if self.phase == 0 {
                    pair
                } else {
                    std::array::from_fn(|channel| {
                        let before = i64::from(previous[channel]);
                        let now = i64::from(pair[channel]);
                        (now + (before - now) * i64::from(self.phase) / i64::from(RATE)) as i16
                    })
                };
                if self.queue.len() == CAPACITY {
                    self.queue.pop_front();
                    dropped += 1;
                }
                self.queue.push_back(output);
            }
        }
        self.peak_pairs = self.peak_pairs.max(self.queue.len());
        dropped
    }

    /// Current depth in stereo pairs immediately before requesting a frame.
    pub fn queued_pairs(&self) -> usize {
        self.queue.len()
    }

    /// An underrun leaves partial PCM queued for the next playback tick.
    pub fn pop_frame(&mut self) -> Option<[i16; SAMPLES * 2]> {
        if self.queue.len() < SAMPLES {
            return None;
        }
        let mut frame = [0; SAMPLES * 2];
        for (dst, pair) in frame
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.queue.drain(..SAMPLES))
        {
            *dst = pair;
        }
        Some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_depth_survives_underruns_and_resets_and_stays_bounded() {
        let mut buffer = CaptureBuffer::new(RATE).unwrap();
        assert_eq!(buffer.peak_pairs(), 0);
        buffer.push(&[[0, 0]; 40]);
        assert!(buffer.pop_frame().is_none());
        buffer.reset();
        assert_eq!(buffer.peak_pairs(), 40);
        buffer.push(&[[0, 0]; CAPACITY + 1]);
        buffer.pop_frame().unwrap();
        assert_eq!(buffer.peak_pairs(), CAPACITY);
        assert_eq!(buffer.queued_pairs(), CAPACITY - SAMPLES);
    }

    #[test]
    fn reset_does_not_mix_samples_across_a_capture_gap() {
        for rate in [44_100, RATE] {
            let mut buffer = CaptureBuffer::new(rate).unwrap();
            buffer.push(&[[100, -100]; 10]);
            assert_eq!(buffer.reset(), 10);
            buffer.push(&[[0, 0]; SAMPLES][..rate as usize / 50]);
            assert_eq!(buffer.pop_frame(), Some([0; SAMPLES * 2]));
            assert_eq!(buffer.reset(), 0);
        }
    }

    #[test]
    fn preserves_partial_frames_and_discards_oldest_on_overrun() {
        assert!(CaptureBuffer::new(96_000).is_err());
        let mut buffer = CaptureBuffer::new(RATE).unwrap();
        buffer.push(&[[1, -1]; SAMPLES - 1]);
        assert!(buffer.pop_frame().is_none());
        assert_eq!(buffer.push(&[[i16::MIN, i16::MAX]]), 0);
        let frame = buffer.pop_frame().unwrap();
        assert_eq!(frame[..2], [1, -1]);
        assert_eq!(frame[frame.len() - 2..], [i16::MIN, i16::MAX]);
        buffer.push(&[[1, 1]; SAMPLES]);
        assert_eq!(buffer.push(&[[2, 2]; CAPACITY]), SAMPLES);
        assert_eq!(buffer.pop_frame().unwrap(), [2; SAMPLES * 2]);
        assert_eq!(buffer.pop_frame().unwrap(), [2; SAMPLES * 2]);
        assert!(buffer.pop_frame().is_none());
    }

    #[test]
    fn burst_after_repeated_underruns_retains_newest_stereo_pairs_in_order() {
        let mut buffer = CaptureBuffer::new(RATE).unwrap();
        let pairs: Vec<_> = (0..CAPACITY + 7).map(|i| [i as i16, -(i as i16)]).collect();
        let split = SAMPLES - 1;
        assert_eq!(buffer.push(&pairs[..split]), 0);
        for _ in 0..3 {
            assert!(buffer.pop_frame().is_none());
            assert_eq!(buffer.queued_pairs(), split);
        }
        assert_eq!(buffer.push(&pairs[split..]), 7);
        assert_eq!(buffer.queued_pairs(), CAPACITY);
        for expected in pairs[7..].as_chunks::<SAMPLES>().0 {
            assert_eq!(
                buffer.pop_frame().unwrap().as_slice(),
                expected.as_flattened()
            );
        }
        assert_eq!(buffer.queued_pairs(), 0);
    }

    #[test]
    fn interpolation_is_independent_of_capture_boundaries() {
        let ramp: [[i16; 2]; 882] = std::array::from_fn(|i| [i as i16 * 10, -(i as i16) * 10]);
        let mut whole = CaptureBuffer::new(44_100).unwrap();
        whole.push(&ramp);
        let expected = whole.pop_frame().unwrap();
        assert_eq!(expected[..4], [0, 0, 9, -9]);
        assert_eq!(expected[1918..], [8810, -8810]);
        let mut split = CaptureBuffer::new(44_100).unwrap();
        for batch in ramp.chunks(37) {
            split.push(batch);
        }
        assert_eq!(split.pop_frame().unwrap(), expected);
        assert!(split.queue.is_empty());
    }
}
