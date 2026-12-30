//! Switch 2 Pro BLE fields. Report 09 is identified by characteristic, not byte zero.

#[cfg(feature = "playback")]
pub mod audio;
pub mod battery;
pub mod rumble;

pub const COMPANY: u16 = 0x0553;
pub const SERVICE: u128 = 0xab7de9be_89fe_49ad_828f_118f09df7fd0;
pub const INPUT: u128 = 0x7492866c_ec3e_4619_8258_32755ffcc0f8;
pub const INPUT_05: u128 = 0xab7de9be_89fe_49ad_828f_118f09df7fd2;
pub const AUDIO_SETUP: u128 = 0x3dacbc7e_6955_40b5_8eaf_6f9809e8b380;
pub const AUDIO_OUTPUT: u128 = 0xcc483f51_9258_427d_a939_630c31f72b06;
pub const AUDIO_INPUT: u128 = 0x7492866c_ec3e_4619_8258_32755ffcc0f9;

/// Extract only the A button and jack state. Skip microphone payloads.
pub fn headset_status(report: &[u8]) -> Option<(bool, u8)> {
    if report.len() != 112 || !matches!(report[14], 0 | 50) {
        return None;
    }
    Some((report[2] & 2 != 0, report[13] & !8))
}

/// Candidate jack flag from BetterJoy2. Report 0x05 is identified by its UUID.
pub fn jack_flag(uuid: u128, report: &[u8]) -> Option<bool> {
    if uuid != INPUT_05 {
        return None;
    }
    Some(report.get(7)? & 0x10 != 0)
}

/// During playback report 09 offset 13 varies from 05/0d to 75/7d.
/// Only the low nibble indicates jack state. 04 is still settling.
pub fn gameplay_headphones(uuid: u128, report: &[u8]) -> Option<bool> {
    if uuid != INPUT {
        return None;
    }
    controls(report)?;
    match report[13] & 0x0f {
        0 | 4 => Some(false),
        5 | 13 => Some(true),
        _ => None,
    }
}

// Basic command channel only. The extended channel also expects rumble data.
pub const COMMAND: u128 = 0x649d4ac9_8eb7_4e6c_af44_1ea54fe5f005;
pub const RESPONSE: u128 = 0xc765a961_d9d8_4d36_a20a_5315b111836a;
pub const PLAYER_ONE: [u8; 16] = [9, 0x91, 1, 7, 0, 8, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];

pub fn led_response(data: &[u8]) -> Option<u8> {
    let header = data.get(..8)?;
    header.starts_with(&[9, 1, 1, 7]).then_some(header[5])
}

/// Manufacturer data after the Bluetooth company identifier.
pub fn is_pro(data: &[u8]) -> bool {
    data.starts_with(&[1, 0, 3, 0x7e, 5, 0x69, 0x20])
}

/// Only call for the Pro input characteristic. Its UUID identifies report 09.
/// Keep buttons and sticks only, excluding the rolling counter and power state.
pub fn controls(report: &[u8]) -> Option<&[u8; 9]> {
    let motion_len = usize::from(*report.get(14)?);
    report.get(15..15 + motion_len)?;
    report[2..11].try_into().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Input {
    pub buttons: [u8; 3],
    pub axes: [u16; 4],
}

/// Report 09 offset 4, in Capture, Home, GL, GR, C order.
pub fn extra_buttons(raw: u8) -> [bool; 5] {
    [2, 1, 8, 4, 16].map(|mask| raw & mask != 0)
}

pub fn decode(uuid: u128, report: &[u8]) -> Option<Input> {
    if uuid != INPUT {
        return None;
    }
    let &[a, b, c, l, m, h, r, s, t] = controls(report)?;
    let stick = |low: u8, mid: u8, high: u8| {
        [
            low as u16 | (((mid & 15) as u16) << 8),
            (mid >> 4) as u16 | ((high as u16) << 4),
        ]
    };
    let [lx, ly] = stick(l, m, h);
    let [rx, ry] = stick(r, s, t);
    Some(Input {
        buttons: [a, b, c],
        axes: [lx, ly, rx, ry],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_jack_state_ignores_the_alternating_bit() {
        let mut data = [0; 112];
        assert_eq!(headset_status(&data), Some((false, 0)));
        data[2] = 2;
        data[13] = 0x0d;
        data[14] = 50;
        assert_eq!(headset_status(&data), Some((true, 5)));
        assert!(headset_status(&data[..111]).is_none());
        data[14] = 255;
        assert!(headset_status(&data).is_none());
    }

    #[test]
    fn gameplay_jack_requires_complete_report_and_known_status() {
        let mut data = [0; 15];
        for state in 0..=255 {
            data[13] = state;
            let expected = match state % 16 {
                0 | 4 => Some(false),
                5 | 13 => Some(true),
                _ => None,
            };
            assert_eq!(gameplay_headphones(INPUT, &data), expected);
        }
        data[13] = 5;
        assert_eq!(gameplay_headphones(INPUT_05, &data), None);
        assert_eq!(gameplay_headphones(AUDIO_INPUT, &data), None);
        for len in 0..15 {
            assert_eq!(gameplay_headphones(INPUT, &data[..len]), None);
        }
        data[14] = 1;
        assert_eq!(gameplay_headphones(INPUT, &data), None);
    }

    #[test]
    fn playback_status_changes_keep_the_jack_present() {
        let mut report = [0; 15];
        // Distinct statuses in the 500 ms preceding the 2026-12-20 timeout.
        for status in [
            0x0d, 0x15, 0x1d, 0x25, 0x2d, 0x35, 0x3d, 0x45, 0x4d, 0x55, 0x5d, 0x65, 0x6d, 0x75,
            0x7d,
        ] {
            report[13] = status;
            assert_eq!(gameplay_headphones(INPUT, &report), Some(true));
        }
    }

    #[test]
    fn jack_flag_is_specific_to_report_05() {
        let mut report = [0xff; 8];
        assert_eq!(jack_flag(INPUT_05, &report), Some(true));
        assert_eq!(jack_flag(INPUT_05, &report[..7]), None);
        assert_eq!(jack_flag(INPUT, &report), None);
        assert_eq!(jack_flag(AUDIO_INPUT, &report), None);
        report[7] = 0xef;
        assert_eq!(jack_flag(INPUT_05, &report), Some(false));
    }

    #[test]
    fn matches_only_complete_ble_led_responses() {
        assert_eq!(PLAYER_ONE[2], 1);
        assert_eq!(PLAYER_ONE.len(), 8 + usize::from(PLAYER_ONE[5]));
        let mut data = [9, 1, 1, 7, 16, 120, 0, 0];
        assert_eq!(led_response(&data), Some(120));
        assert_eq!(led_response(&data[..7]), None);
        data[3] = 2;
        assert_eq!(led_response(&data), None);
    }

    #[test]
    fn rejects_short_advertisements_and_other_products() {
        let mut data = [1, 0, 3, 0x7e, 5, 0x69, 0x20, 0];
        assert!(is_pro(&data));
        assert!(!is_pro(&data[..6]));
        data[5] = 0x67;
        assert!(!is_pro(&data));
    }

    #[test]
    fn checks_header_and_declared_motion_before_extracting_controls() {
        let mut data = [0; 45];
        data[14] = 30;
        data[0] = 255;
        data[10] = 1;
        for end in 0..45 {
            assert!(controls(&data[..end]).is_none());
        }
        assert_eq!(controls(&data), Some(&[0, 0, 0, 0, 0, 0, 0, 0, 1]));
        data[14] = 0;
        assert!(controls(&data[..15]).is_some());
        data[14] = 255;
        assert!(controls(&data).is_none());
    }
}
