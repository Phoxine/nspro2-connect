//! Virtual-time experiment only. Each call owns a fresh playback timeline.

use crate::protocol::audio;
use crate::protocol::{AUDIO_OUTPUT, AUDIO_SETUP};

pub const PRIME_FRAMES: usize = 8;
const FRAME_MS: u64 = 20;
const HALF_OFFSET_MS: u64 = 5;

/// The simulated sink receives (start time in ms, characteristic, value)
/// and returns the elapsed write time in ms or a terminal error.
pub fn simulate(
    mtu: u16,
    frames: &[[u8; 240]],
    write: impl FnMut(u64, u128, &[u8]) -> Result<u64, &'static str>,
) -> Result<(), &'static str> {
    simulate_stream(mtu, frames.iter().copied().map(Ok), write)
}

pub fn simulate_stream(
    mtu: u16,
    frames: impl Iterator<Item = Result<[u8; 240], &'static str>>,
    mut write: impl FnMut(u64, u128, &[u8]) -> Result<u64, &'static str>,
) -> Result<(), &'static str> {
    if mtu < 126 {
        return Err("ATT payload cannot hold a 123-byte write");
    }
    let route_done = write(0, AUDIO_SETUP, &audio::ROUTE)?;
    let format_start = route_done.checked_add(25).ok_or("Invalid setup delay")?;
    let duration = write(format_start, AUDIO_SETUP, &audio::FORMAT)?;
    let mut start = format_start
        .checked_add(duration)
        .and_then(|end| end.checked_add(10))
        .ok_or("Invalid setup delay")?;
    let priming = std::iter::repeat_n(Ok(audio::IDLE), PRIME_FRAMES);
    for packet in priming.chain(frames) {
        let next = start.checked_add(FRAME_MS).ok_or("Invalid frame time")?;
        let [first, second] = audio::split(&packet?).ok_or("Unexpected Opus frame")?;
        let elapsed = write(start, AUDIO_OUTPUT, &first)?;
        // Match the upstream late-first-write rule. Stop this experiment if
        // either half would run into the next frame instead of sending a burst.
        if elapsed >= FRAME_MS - HALF_OFFSET_MS {
            return Err("Missed second half deadline");
        }
        let offset = if elapsed < HALF_OFFSET_MS {
            HALF_OFFSET_MS
        } else {
            elapsed + HALF_OFFSET_MS
        };
        let duration = write(start + offset, AUDIO_OUTPUT, &second)?;
        if duration >= FRAME_MS - offset {
            return Err("Missed next frame deadline");
        }
        start = next;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_waits_for_completion_then_primes_before_content() {
        let mut tone = audio::IDLE;
        tone[239] = 42;
        let mut writes = Vec::new();
        simulate(126, &[tone], |ms, id, value| {
            writes.push((ms, id, value.to_vec()));
            Ok(2)
        })
        .unwrap();
        assert_eq!(writes[0], (0, AUDIO_SETUP, audio::ROUTE.to_vec()));
        assert_eq!(writes[1], (27, AUDIO_SETUP, audio::FORMAT.to_vec()));
        assert_eq!(writes.len(), 20);
        for (index, pair) in writes[2..].as_chunks::<2>().0.iter().enumerate() {
            let start = 39 + index as u64 * 20;
            assert_eq!((pair[0].0, pair[1].0), (start, start + 5));
            assert!(
                pair.iter()
                    .all(|(_, id, v)| *id == AUDIO_OUTPUT && v.len() == 123)
            );
            let expected = if index < 8 { audio::IDLE } else { tone };
            assert_eq!([&pair[0].2[3..], &pair[1].2[3..]].concat(), expected);
        }
    }

    #[test]
    fn small_mtu_prevents_setup() {
        assert!(simulate(125, &[audio::IDLE], |_, _, _| panic!("unexpected write")).is_err());
    }

    #[test]
    fn failure_at_any_write_ends_the_session() {
        for fail_at in 0..20 {
            let mut calls = 0;
            let result = simulate(126, &[audio::IDLE], |_, _, _| {
                calls += 1;
                if calls == fail_at + 1 {
                    return Err("Write failed");
                }
                Ok(0)
            });
            assert_eq!(result, Err("Write failed"));
            assert_eq!(calls, fail_at + 1);
        }
    }

    #[test]
    fn unplug_or_disconnect_between_halves_requires_fresh_setup() {
        for reason in ["Unplugged", "Disconnected", "Cancelled"] {
            let mut sent = Vec::new();
            let result = simulate(126, &[audio::IDLE], |ms, id, value| {
                if ms >= 200 {
                    return Err(reason);
                }
                sent.push((ms, id, value.to_vec()));
                Ok(0)
            });
            assert_eq!(result, Err(reason));
            assert_eq!(sent.len(), 19);
            let restart = sent.len();
            simulate(126, &[audio::IDLE], |ms, id, value| {
                sent.push((ms, id, value.to_vec()));
                Ok(0)
            })
            .unwrap();
            assert_eq!(sent[restart], (0, AUDIO_SETUP, audio::ROUTE.to_vec()));
            assert_eq!(sent[restart + 2].2[..3], [0, 4, 120]);
        }
    }

    #[test]
    fn slow_writes_shift_the_second_half_or_stop_at_the_deadline() {
        let mut times = Vec::new();
        let result = simulate(126, &[audio::IDLE], |ms, _, _| {
            times.push(ms);
            Ok(match ms {
                35 => 6,
                55 => 15,
                _ => 0,
            })
        });
        assert_eq!(result, Err("Missed second half deadline"));
        assert_eq!(times, [0, 25, 35, 46, 55]);
        let result = simulate(126, &[audio::IDLE], |ms, _, _| {
            Ok(if ms == 40 { 15 } else { 0 })
        });
        assert_eq!(result, Err("Missed next frame deadline"));
    }
}
