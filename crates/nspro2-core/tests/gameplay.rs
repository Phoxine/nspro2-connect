use nspro2_core::{
    bridge::Bridge,
    controller::Xbox,
    protocol::{AUDIO_INPUT, INPUT, INPUT_05, RESPONSE, decode},
};

#[test]
fn reviewed_extra_press_release_pairs_ignore_unknown_bits() {
    use nspro2_core::protocol::extra_buttons;
    let rows = include_str!("fixtures/pro2-extra.txt")
        .lines()
        .filter(|line| !line.starts_with('#'));
    let mut count = 0;
    for (i, row) in rows.enumerate() {
        let mut report = [0; 15];
        for (dst, hex) in report[2..5].iter_mut().zip(row.split_whitespace()) {
            *dst = u8::from_str_radix(hex, 16).unwrap();
        }
        report[4] |= 0xe0;
        assert_eq!(decode(INPUT, &report[..14]), None);
        let buttons = decode(INPUT, &report).unwrap().buttons;
        let mut expected = [false; 5];
        expected[[1, 0, 2, 3, 4][i / 2]] = i % 2 == 0;
        assert_eq!(extra_buttons(buttons[2]), expected);
        count += 1;
    }
    assert_eq!(count, 10);
}

// The reviewed rows contain only controls. Supply a synthetic header and no motion.
fn excerpts() -> Vec<[u8; 15]> {
    include_str!("fixtures/pro2-controls.txt")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut report = [0; 15];
            let controls: Vec<_> = line
                .split_whitespace()
                .map(|s| u8::from_str_radix(s, 16).unwrap())
                .collect();
            report[2..11].copy_from_slice(&controls);
            report
        })
        .collect()
}

#[test]
fn reviewed_controls_reach_xbox_in_physical_layout() {
    let mut bridge = Bridge::default();
    let id = bridge.begin();
    assert!(bridge.ready(id));
    assert_eq!(bridge.pop(), Some(Xbox::default()));
    let reports = excerpts();
    for report in &reports[..2] {
        bridge.push(id, decode(INPUT, report).unwrap());
    }
    assert_eq!(
        bridge.pop(),
        Some(Xbox {
            buttons: 0x2000, // Nintendo A occupies Xbox B's position.
            ..Xbox::default()
        })
    );
    assert_eq!(bridge.pop(), Some(Xbox::default()));
    bridge.push(id, decode(INPUT, &reports[2]).unwrap());
    let left = bridge.pop().unwrap();
    assert!(left.ly > 0);
    assert_eq!((left.rx, left.ry), (0, 0));
    bridge.push(id, decode(INPUT, &reports[3]).unwrap());
    let right = bridge.pop().unwrap();
    assert!(right.rx < 0);
    assert_eq!((right.lx, right.ly), (0, 0));
    assert_eq!(bridge.pop(), None);
}

#[test]
fn wrong_channels_and_truncated_motion_cannot_replay_a_press() {
    let mut report = excerpts()[0].to_vec();
    report[0] = 0xff;
    report[14] = 30;
    report.resize(45, 0);
    for end in 0..report.len() {
        assert_eq!(decode(INPUT, &report[..end]), None);
    }
    for uuid in [INPUT_05, AUDIO_INPUT, RESPONSE] {
        assert_eq!(decode(uuid, &report), None);
    }
    assert_eq!(decode(INPUT, &report).unwrap().buttons, [2, 0, 0]);
}

#[test]
fn disconnect_clears_held_controls_and_rejects_old_session() {
    let mut bridge = Bridge::default();
    let first = bridge.begin();
    assert!(bridge.ready(first));
    assert_eq!(bridge.pop(), Some(Xbox::default()));
    let mut report = [0; 15];
    report[2..11].copy_from_slice(&[0x22, 0x20, 0, 255, 15, 128, 0, 8, 0]);
    let held = decode(INPUT, &report).unwrap();
    bridge.push(first, held);
    let active = bridge.pop().unwrap();
    assert_eq!((active.buttons, active.lt, active.rt), (0x2000, 255, 255));
    assert_eq!((active.lx, active.ry), (i16::MAX, i16::MIN));
    bridge.stop();
    assert_eq!(bridge.pop(), Some(Xbox::default()));
    let next = bridge.begin();
    assert!(bridge.ready(next));
    bridge.push(first, held);
    assert_eq!(bridge.pop(), Some(Xbox::default()));
    assert_eq!(bridge.pop(), None);
    bridge.push(next, held);
    assert_eq!(bridge.pop(), Some(active));
}
