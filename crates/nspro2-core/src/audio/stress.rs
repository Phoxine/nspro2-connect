//! Synthetic capture and shared-link experiments for the offline probe.

use crate::audio::{CaptureBuffer, RATE, stereo_encoder};
use crate::protocol::AUDIO_OUTPUT;
use crate::{audio::trial, protocol::audio};
use std::error::Error;

// Feedback is represented by time on the link only. A stop clears older
// intensity updates and gets the next slot after an in-flight write.
#[derive(Default)]
struct Feedback {
    intensity: Option<u8>,
    stop_at: Option<u64>,
}

impl Feedback {
    fn request(&mut self, ms: u64, value: u8) {
        if value == 0 {
            self.intensity = None;
            self.stop_at.get_or_insert(ms);
        } else {
            self.intensity = Some(value);
        }
    }

    fn take(&mut self, ms: u64) -> Option<(u8, u64)> {
        if let Some(requested) = self.stop_at.take() {
            return Some((0, ms - requested));
        }
        self.intensity.take().map(|value| (value, 0))
    }
}

pub fn run() -> Result<(), Box<dyn Error>> {
    for rate in [44_100, RATE] {
        exercise(rate, 600)?;
    }
    Ok(())
}

fn exercise(rate: u32, seconds: usize) -> Result<(), Box<dyn Error>> {
    let mut buffer = CaptureBuffer::new(rate)?;
    let mut encoder = stereo_encoder()?;
    let source: Vec<_> = (0..rate / 50)
        .map(|index| {
            let phase = std::f64::consts::TAU * 500.0 * f64::from(index) / f64::from(rate);
            let sample = (phase.sin() * 1024.0) as i16;
            [sample, -sample]
        })
        .collect();
    let mut underruns = 0;
    let mut dropped = 0;
    let frames = (0..seconds * 50).map(|tick| {
        // Once per second a callback arrives one tick late with two frames.
        let batches = match tick % 50 {
            10 => 0,
            11 => 2,
            _ => 1,
        };
        for _ in 0..batches {
            for chunk in source.chunks(127) {
                dropped += buffer.push(chunk);
            }
        }
        let Some(pcm) = buffer.pop_frame() else {
            underruns += 1;
            return Ok(audio::IDLE);
        };
        let mut packet = [0; 240];
        let size = encoder
            .encode(&pcm, &mut packet)
            .map_err(|_| "Encode failed")?;
        if size != packet.len() {
            return Err("Unexpected frame size");
        }
        Ok(packet)
    });

    let mut feedback = Feedback::default();
    let mut writes = 0;
    let mut stops = 0;
    let mut max_wait = 0;
    trial::simulate_stream(126, frames, |ms, id, _| {
        if id != AUDIO_OUTPUT {
            return Ok(0);
        }
        let mut busy = 2;
        // Every second, start rumble and then stop during a later audio write.
        match writes % 100 {
            0 => feedback.request(ms + 1, 80),
            50 => {
                feedback.request(ms, 40);
                feedback.request(ms + 1, 0);
            }
            _ => {}
        }
        if let Some((value, wait)) = feedback.take(ms + busy) {
            busy += 1;
            if value == 0 {
                stops += 1;
                max_wait = max_wait.max(wait);
            }
        }
        writes += 1;
        Ok(busy)
    })?;
    // The first missed tick leaves one frame of reserve for later stalls.
    if underruns != 1
        || dropped != 0
        || buffer.pop_frame().is_none()
        || buffer.pop_frame().is_some()
    {
        return Err("Unexpected capture drift or buffer loss".into());
    }
    if writes != (seconds * 50 + trial::PRIME_FRAMES) * 2 || stops != seconds || max_wait > 2 {
        return Err("Unexpected write count or delayed rumble stop".into());
    }
    println!(
        "{rate} Hz, {seconds} simulated seconds: {writes} audio writes, {underruns} idle replacement, {dropped} dropped pairs, {stops} stops, maximum stop wait {max_wait} ms"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_supersedes_backlog_and_precedes_new_feedback() {
        let mut feedback = Feedback::default();
        feedback.request(0, 80);
        feedback.request(1, 0);
        feedback.request(2, 0);
        assert_eq!(feedback.take(3), Some((0, 2)));
        assert_eq!(feedback.take(4), None);
        feedback.request(5, 0);
        feedback.request(6, 30);
        feedback.request(7, 40);
        assert_eq!(feedback.take(8), Some((0, 3)));
        assert_eq!(feedback.take(9), Some((40, 0)));
    }

    #[test]
    fn late_capture_recovers_at_both_rates() -> Result<(), Box<dyn Error>> {
        exercise(44_100, 3)?;
        exercise(RATE, 3)
    }
}
