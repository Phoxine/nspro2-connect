//! Experimental R1 encoder for interleaved, signed 16-bit stereo PCM.

use opus::{Application, Bandwidth, Bitrate, Channels, Encoder};

mod buffer;
#[cfg(feature = "audio-probe")]
pub mod stress;
pub mod trial;
pub use buffer::CaptureBuffer;

pub const RATE: u32 = 48_000;
pub const SAMPLES: usize = 960;

pub fn stereo_encoder() -> Result<Encoder, opus::Error> {
    let mut encoder = Encoder::new(RATE, Channels::Stereo, Application::LowDelay)?;
    encoder.set_bitrate(Bitrate::Bits(96_000))?;
    encoder.set_vbr(false)?;
    encoder.set_force_channels(Some(Channels::Stereo))?;
    encoder.set_bandwidth(Bandwidth::Fullband)?;
    encoder.set_complexity(2)?;
    Ok(encoder)
}

/// Scale both channels equally. Widen before multiplying even at full scale.
pub fn apply_volume(pcm: &mut [i16], percent: u8) -> Result<(), &'static str> {
    if percent > 100 {
        return Err("Volume exceeds 100 percent");
    }
    for sample in pcm {
        *sample = (i32::from(*sample) * i32::from(percent) / 100) as i16;
    }
    Ok(())
}

pub fn loopback_options(
    seconds: &std::ffi::OsStr,
    gain: &std::ffi::OsStr,
) -> Result<(u16, u8), &'static str> {
    let seconds = seconds
        .to_str()
        .and_then(|v| v.parse().ok())
        .filter(|v| (1..=300).contains(v))
        .ok_or("Expected 1-300 seconds")?;
    let gain = gain
        .to_str()
        .and_then(|v| v.parse().ok())
        .filter(|v| (1..=20).contains(v))
        .ok_or("Expected 1-20 percent gain")?;
    Ok((seconds, gain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_handles_full_scale_and_invalid_gain() {
        let mut pcm = [i16::MIN, i16::MAX];
        assert!(apply_volume(&mut pcm, 101).is_err());
        assert_eq!(pcm, [i16::MIN, i16::MAX]);
        apply_volume(&mut pcm, 100).unwrap();
        assert_eq!(pcm, [i16::MIN, i16::MAX]);
        apply_volume(&mut pcm, 50).unwrap();
        assert_eq!(pcm, [-16384, 16383]);
        apply_volume(&mut pcm, 0).unwrap();
        assert_eq!(pcm, [0, 0]);
    }
}
