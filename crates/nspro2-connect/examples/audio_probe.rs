//! R1 experiment. Only explicit Windows playback modes access Bluetooth.

#[cfg(all(windows, target_arch = "x86_64"))]
use nspro2_windows::bluetooth::playback;

use nspro2_core::audio::{RATE, SAMPLES, apply_volume, stereo_encoder};
use nspro2_core::{
    audio::{stress, trial},
    protocol::audio,
};
use opus::{Channels, Decoder};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args_os().skip(1).collect::<Vec<_>>().as_slice() {
        [] => check_tones(),
        [flag] if flag == "--stress" => stress::run(),
        #[cfg(all(windows, target_arch = "x86_64"))]
        [flag, seconds, gain] if flag == "--loopback" || flag == "--loopback-replug" => {
            let (seconds, gain) = loopback_options(seconds, gain)?;
            let resume = flag == "--loopback-replug";
            if resume {
                println!("Unplug pauses capture. Reinserting during the trial resumes automatically.");
            }
            println!("Streaming ALL default output audio for {seconds}s at {gain}% gain. Keep headphones off ears initially. Ctrl+C stops.");
            tokio::runtime::Runtime::new()?.block_on(playback::run(
                playback::Source::Desktop {seconds, gain, resume}, true, false,
            ))?;
            Ok(())
        }
        #[cfg(all(windows, target_arch = "x86_64"))]
        [flag] if flag == "--play" || flag == "--play-default" || flag == "--play-confirmed" => {
            println!(
                "Keep headphones OFF your ears until sound is safe. Press Ctrl+C to stop."
            );
            if flag == "--play-confirmed" {
                println!("Use only with confirmed insertion. Unplugging may go undetected if reports stop.");
            }
            let frames = listening_trial()?;
            tokio::runtime::Runtime::new()?.block_on(playback::run(
                playback::Source::Tones(&frames),
                flag != "--play-default",
                flag == "--play-confirmed",
            ))?;
            Ok(())
        }
        _ => {
            Err("Usage: audio_probe [--stress]. Windows x64 also supports --play, --play-default, --play-confirmed or (--loopback | --loopback-replug) SECONDS GAIN_PERCENT.".into())
        }
    }
}

#[cfg(any(test, all(windows, target_arch = "x86_64")))]
use nspro2_core::audio::loopback_options;

fn tone(side: usize) -> [i16; SAMPLES * 2] {
    let mut pcm = [0_i16; SAMPLES * 2];
    for (index, pair) in pcm.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let phase = std::f64::consts::TAU * 500.0 * index as f64 / RATE as f64;
        pair[side] = (phase.sin() * 1024.0) as i16;
    }
    pcm
}

#[cfg(any(test, all(windows, target_arch = "x86_64")))]
fn listening_trial() -> Result<Vec<[u8; 240]>, Box<dyn Error>> {
    let mut encoder = stereo_encoder()?;
    let mut frames = Vec::with_capacity(600);
    for side in [None, Some(0), None, Some(1)].into_iter().cycle().take(12) {
        let pcm = side.map_or([0; SAMPLES * 2], tone);
        for _ in 0..50 {
            let mut bytes = [0; 512];
            let size = encoder.encode(&pcm, &mut bytes)?;
            audio::split(&bytes[..size]).ok_or("Invalid listening trial frame")?;
            frames.push(bytes[..size].try_into()?);
        }
    }
    Ok(frames)
}

fn check_tones() -> Result<(), Box<dyn Error>> {
    let mut encoder = stereo_encoder()?;
    let mut decoder = Decoder::new(RATE, Channels::Stereo)?;
    let mut frames = Vec::with_capacity(200);

    let mut reference_energy = 0;
    for (side, volume) in [(0, 0), (0, 100), (1, 100), (1, 50)] {
        let mut pcm = tone(side);
        apply_volume(&mut pcm, volume)?;
        let mut energy = [0_i64; 2];
        for frame in 0..50 {
            let mut encoded = [0; 512];
            let size = encoder.encode(&pcm, &mut encoded)?;
            let packet = &encoded[..size];
            let [first, second] = audio::split(packet).ok_or_else(|| {
                format!(
                    "Unexpected Opus frame: {size} bytes, TOC {:02x?}",
                    packet.first()
                )
            })?;
            let joined = [&first[3..], &second[3..]].concat();
            if joined != packet {
                return Err("BLE payload mismatch".into());
            }
            frames.push(packet.try_into()?);
            let mut decoded = [0_i16; SAMPLES * 2];
            if decoder.decode(&joined, &mut decoded, false)? != SAMPLES {
                return Err("Unexpected decoded duration".into());
            }
            // Exclude the transition from the previous channel and codec delay.
            if frame >= 2 {
                for (index, sample) in decoded.iter().enumerate() {
                    energy[index % 2] += i64::from(*sample).pow(2);
                }
            }
        }
        if volume == 0 {
            if energy.iter().any(|&sum| sum > 48 * SAMPLES as i64) {
                return Err("Unexpected signal during silence".into());
            }
            continue;
        }
        if energy[side] <= 10 * energy[1 - side] {
            return Err("Expected a dominant tone on the selected channel".into());
        }
        if volume == 100 {
            reference_energy = energy[side];
        } else {
            let ratio = (energy[side] as f64 / reference_energy as f64).sqrt();
            if !(0.45..=0.55).contains(&ratio) {
                return Err("Half-volume RMS outside tolerance".into());
            }
            println!("Decoded half-volume RMS ratio: {ratio:.3}");
        }
    }
    let mut writes = 0;
    let mut last_ms = 0;
    trial::simulate(126, &frames, |ms, _, _| {
        writes += 1;
        last_ms = ms;
        Ok(0)
    })?;
    println!(
        "Silence, left and right passed: {} Opus frames",
        frames.len()
    );
    println!(
        "Offline simulation: 2 setup commands, {} idle frames, {writes} total writes, last at {last_ms} ms",
        trial::PRIME_FRAMES
    );
    Ok(())
}

#[test]
fn round_trips_silence_and_stereo_tones() -> Result<(), Box<dyn Error>> {
    check_tones()
}

#[test]
fn idle_frames_decode_to_silence() -> Result<(), Box<dyn Error>> {
    let mut decoder = Decoder::new(RATE, Channels::Stereo)?;
    for _ in 0..trial::PRIME_FRAMES {
        let mut pcm = [0; SAMPLES * 2];
        assert_eq!(decoder.decode(&audio::IDLE, &mut pcm, false)?, SAMPLES);
        assert!(pcm.iter().all(|sample| sample.abs_diff(0) <= 1));
    }
    Ok(())
}

#[test]
fn listening_trial_repeats_quiet_left_then_right_three_times() -> Result<(), Box<dyn Error>> {
    let frames = listening_trial()?;
    assert_eq!(frames.len() * SAMPLES, 12 * RATE as usize);
    let mut decoder = Decoder::new(RATE, Channels::Stereo)?;
    for (index, frame) in frames.iter().enumerate() {
        let mut pcm = [0_i16; SAMPLES * 2];
        assert_eq!(decoder.decode(frame, &mut pcm, false)?, SAMPLES);
        assert!(pcm.iter().all(|v| v.unsigned_abs() < 2048), "frame {index}");
        // Allow the codec to settle at each boundary, including after a tone.
        if index % 50 < 2 {
            continue;
        }
        let mut energy = [0_i64; 2];
        for (i, sample) in pcm.iter().enumerate() {
            energy[i % 2] += i64::from(*sample).pow(2);
        }
        let rms = energy.map(|sum| (sum as f64 / SAMPLES as f64).sqrt());
        match index / 50 % 4 {
            1 => assert!((600.0..850.0).contains(&rms[0]) && rms[1] < 100.0),
            3 => assert!((600.0..850.0).contains(&rms[1]) && rms[0] < 100.0),
            _ => assert!(rms.iter().all(|&v| v < 10.0)),
        }
    }
    Ok(())
}

#[test]
fn loopback_options_bound_duration_and_gain() {
    use std::ffi::OsStr;
    let parse = |s: &str, g: &str| loopback_options(OsStr::new(s), OsStr::new(g));
    assert_eq!(parse("1", "1"), Ok((1, 1)));
    assert_eq!(parse("300", "20"), Ok((300, 20)));
    for seconds in ["", "0", "-1", "301", "65537", "1.5"] {
        assert!(parse(seconds, "10").is_err());
    }
    for gain in ["", "0", "-1", "21", "257", "10%"] {
        assert!(parse("30", gain).is_err());
    }
}

#[test]
fn stereo_chords_and_following_silence_fit_ble_frames() -> Result<(), Box<dyn Error>> {
    let mut encoder = stereo_encoder()?;
    let mut decoder = Decoder::new(RATE, Channels::Stereo)?;
    for frame in 0..40 {
        let mut pcm = [0_i16; SAMPLES * 2];
        if frame < 30 {
            let root = [220.0, 293.66, 329.63][frame / 10];
            for (index, pair) in pcm.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let t = (frame * SAMPLES + index) as f64 / RATE as f64;
                let phase = std::f64::consts::TAU * root * t;
                pair[0] = ((phase.sin() + (phase * 1.5).sin()) * 12000.0) as i16;
                pair[1] = (((phase * 1.25).sin() + (phase * 2.0).sin()) * 12000.0) as i16;
            }
        }
        apply_volume(&mut pcm, 20)?;
        let mut encoded = [0; 512];
        let size = encoder.encode(&pcm, &mut encoded)?;
        let [first, second] = audio::split(&encoded[..size]).ok_or("Unexpected Opus frame")?;
        let joined = [&first[3..], &second[3..]].concat();
        assert_eq!(joined, &encoded[..size]);
        let mut decoded = [0_i16; SAMPLES * 2];
        assert_eq!(decoder.decode(&joined, &mut decoded, false)?, SAMPLES);
        if frame < 30 {
            for side in 0..2 {
                let mut channel = decoded.iter().skip(side).step_by(2);
                assert!(channel.any(|v| v.unsigned_abs() > 1000));
            }
        } else if frame >= 35 {
            assert!(decoded.iter().all(|v| v.unsigned_abs() < 10));
        }
    }
    Ok(())
}
