//! Candidate Pro 2 playback framing for the audio probe. See docs/research/headphone-audio.md.

// BetterJoy2's BLE setup on the characteristic ending in b380. Keep these
// separate from both the USB commands and the ordinary player LED channel.
pub const ROUTE: [u8; 10] = [0, 0x18, 0x91, 1, 3, 0, 1, 0, 0, 7];
pub const FORMAT: [u8; 16] = [
    0, 0x17, 0x91, 1, 2, 0, 7, 0, 0, 0x80, 0xbb, 0, 0, 2, 0xf0, 0,
];
pub const IDLE: [u8; 240] = {
    let mut packet = [0; 240];
    packet[0] = 0xfc;
    packet[1] = 0xff;
    packet[2] = 0xfe;
    packet
};

pub fn split(packet: &[u8]) -> Option<[[u8; 123]; 2]> {
    if packet.len() != 240 || packet[0] != 0xfc {
        return None;
    }
    let mut values = [[0; 123]; 2];
    values[0][..3].copy_from_slice(&[0, 4, 120]);
    values[1][..3].copy_from_slice(&[0, 2, 120]);
    values[0][3..].copy_from_slice(&packet[..120]);
    values[1][3..].copy_from_slice(&packet[120..]);
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_matches_stereo_frame_format() {
        assert_eq!(&ROUTE[1..5], &[0x18, 0x91, 1, 3]);
        assert_eq!(&FORMAT[1..5], &[0x17, 0x91, 1, 2]);
        assert_eq!(&FORMAT[9..13], &48_000_u32.to_le_bytes());
        assert_eq!(FORMAT[13], 2);
        assert_eq!(&FORMAT[14..], &240_u16.to_le_bytes());
    }

    #[test]
    fn checks_size_and_toc_before_splitting() {
        let mut bytes = [0xfc; 241];
        for len in 0..240 {
            assert!(split(&bytes[..len]).is_none());
        }
        assert!(split(&bytes).is_none());
        bytes[0] = 0xf8;
        assert!(split(&bytes[..240]).is_none());
    }

    #[test]
    fn preserves_order_and_headers() {
        let mut packet: [u8; 240] = std::array::from_fn(|i| i as u8);
        packet[0] = 0xfc;
        let [first, second] = split(&packet).unwrap();
        assert_eq!(&first[..3], &[0, 4, 120]);
        assert_eq!(&second[..3], &[0, 2, 120]);
        assert_eq!(&first[3..], &packet[..120]);
        assert_eq!(&second[3..], &packet[120..]);
    }
}
