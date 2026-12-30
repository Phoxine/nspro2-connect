//! Pro 2 dedicated BLE rumble output.

pub const OUTPUT: u128 = 0xcc483f51_9258_427d_a939_630c31f72b05;

/// Encode WinUHid percentages in left, right, left trigger, right trigger order.
/// Both actuators use the same rolling four-bit packet counter.
pub fn packet(seq: u8, motors: [u8; 4]) -> Option<[u8; 33]> {
    if motors.iter().any(|&value| value > 100) {
        return None;
    }
    let [left, right, lt, rt] = motors;
    let mut report = [0; 33];
    let sides = [left.max(lt), right.max(rt)];
    for (block, strength) in report[1..].as_chunks_mut::<16>().0.iter_mut().zip(sides) {
        block[0] = 0x50 | (seq & 0x0f);
        // Each 40-bit frame carries two fixed frequencies and two 10-bit
        // amplitudes. Stop keeps the frequencies but zeros both amplitudes.
        let amp = u64::from(strength) * 4;
        let frame = (0xe1 | (amp << 10) | (0x1e1 << 20) | (amp << 30)).to_le_bytes();
        for sample in block[1..].as_chunks_mut::<5>().0 {
            sample.copy_from_slice(&frame[..5]);
        }
    }
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_retains_frequencies_and_wraps_both_counters() {
        let stop = packet(16, [0; 4]).unwrap();
        assert_eq!(stop[0], 0);
        for block in stop[1..].as_chunks::<16>().0 {
            assert_eq!(block[0], 0x50);
            assert_eq!(block[1..], [0xe1, 0, 0x10, 0x1e, 0].repeat(3));
        }
    }

    #[test]
    fn stronger_motor_on_each_side_drives_three_frames() {
        let report = packet(255, [1, 50, 100, 0]).unwrap();
        assert_eq!((report[1], report[17]), (0x5f, 0x5f));
        assert_eq!(report[2..17], [0xe1, 0x40, 0x16, 0x1e, 0x64].repeat(3));
        assert_eq!(report[18..], [0xe1, 0x20, 0x13, 0x1e, 0x32].repeat(3));
        assert_eq!(packet(15, [100, 0, 0, 50]), Some(report));
    }

    #[test]
    fn rejects_out_of_range_motor_values() {
        for index in 0..4 {
            let mut motors = [0; 4];
            motors[index] = 101;
            assert_eq!(packet(0, motors), None);
        }
    }
}
