//! Candidate power fields for the read-only BLE experiment.
use super::{INPUT, INPUT_05, controls};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    pub raw: u8,
    pub external: bool,
    pub charging: bool,
    pub level: Option<u8>,
}

pub fn power(uuid: u128, report: &[u8]) -> Option<Power> {
    if uuid != INPUT {
        return None;
    }
    controls(report)?;
    let raw = report[1];
    let level = (raw >> 2) & 15;
    Some(Power {
        raw,
        external: raw & 1 != 0,
        charging: raw & 2 != 0,
        level: (level <= 9).then_some(level),
    })
}

pub fn voltage(uuid: u128, report: &[u8]) -> Option<u16> {
    if uuid != INPUT_05 {
        return None;
    }
    Some(u16::from_le_bytes(report.get(31..33)?.try_into().ok()?))
}

pub fn percentage(value: &[u8]) -> Option<u8> {
    match value {
        [n @ 0..=100] => Some(*n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_requires_complete_report_09_including_declared_motion() {
        let mut report = [0; 18];
        report[14] = 3;
        assert_eq!(power(INPUT_05, &report), None);
        for len in 0..report.len() {
            assert_eq!(power(INPUT, &report[..len]), None);
        }
        assert_eq!(power(INPUT, &report).unwrap().level, Some(0));
    }

    #[test]
    fn power_keeps_flags_independent_and_preserves_unknown_levels() {
        let mut report = [0xff; 15];
        report[14] = 0;
        for (raw, external, charging, level) in [
            (0x14, false, false, Some(5)),
            (0x25, true, false, Some(9)),
            (0x16, false, true, Some(5)),
            (0xe7, true, true, Some(9)),
            (0x29, true, false, None),
            (0xff, true, true, None),
        ] {
            report[1] = raw;
            assert_eq!(
                power(INPUT, &report),
                Some(Power {
                    raw,
                    external,
                    charging,
                    level,
                })
            );
        }
    }

    #[test]
    fn voltage_requires_both_little_endian_bytes_from_report_05() {
        let mut report = [0; 63];
        report[31..33].copy_from_slice(&[0xa0, 0x0f]);
        assert_eq!(voltage(INPUT, &report), None);
        assert_eq!(voltage(INPUT_05, &report[..32]), None);
        assert_eq!(voltage(INPUT_05, &report), Some(4000));
    }

    #[test]
    fn battery_level_requires_one_valid_percentage_byte() {
        assert_eq!(percentage(&[]), None);
        assert_eq!(percentage(&[0]), Some(0));
        assert_eq!(percentage(&[100]), Some(100));
        assert_eq!(percentage(&[101]), None);
        assert_eq!(percentage(&[50, 0]), None);
    }
}
