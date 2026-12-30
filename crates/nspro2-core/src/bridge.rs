//! A bounded queue preserves digital transitions while the output worker is busy.
use crate::{
    controller::{Config, Frame, Layout, Mapper, Snapshot, Xbox},
    protocol::Input,
};
use std::collections::VecDeque;

const LIMIT: usize = 32;

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    Stopped,
    Initializing,
    Ready,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct QueueStats {
    pub peak: usize,
    pub merged: u64,
    pub overflows: u64,
    pub resets: u64,
}

#[derive(Default)]
pub struct Bridge {
    current: u64,
    phase: Phase,
    mapper: Mapper,
    config: Config,
    pub stats: QueueStats,
    pending: VecDeque<Frame>,
    reset: bool,
}

impl Bridge {
    pub fn new(layout: Layout) -> Self {
        let mut config = Config::default();
        config.layout = layout;
        Self::configured(config)
    }

    pub fn configured(config: Config) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    pub fn begin(&mut self) -> u64 {
        self.stop();
        self.stats = QueueStats::default();
        self.current = self.current.wrapping_add(1).max(1);
        self.phase = Phase::Initializing;
        self.current
    }

    pub fn ready(&mut self, id: u64) -> bool {
        if id != self.current || self.phase != Phase::Initializing {
            return false;
        }
        self.phase = Phase::Ready;
        self.reset = true;
        true
    }

    pub fn stop(&mut self) {
        self.phase = Phase::Stopped;
        self.pending.clear();
        self.mapper = Mapper::default();
        self.reset = true;
    }

    pub fn push(&mut self, id: u64, input: Input) {
        self.push_snapshot(id, input);
    }

    pub fn push_snapshot(&mut self, id: u64, input: Input) -> Option<Snapshot> {
        if self.phase != Phase::Ready || id != self.current {
            return None;
        }
        let (mut next, snapshot) = self.mapper.frame_with_snapshot(input, &self.config);
        let digital = |x: Xbox| (x.buttons, x.lt, x.rt);
        if let Some(last) = self.pending.back_mut()
            && digital(last.xbox) == digital(next.xbox)
            && last.held == next.held
            && next.tap.is_none()
        {
            // Preserve an undelivered pulse while refreshing analog coordinates.
            last.xbox = next.xbox;
            self.stats.merged += 1;
            return Some(snapshot);
        }
        if self.pending.len() == LIMIT {
            self.pending.clear();
            self.reset = true;
            self.stats.overflows += 1;
            self.mapper.inhibit_keys(input);
            next.held.clear();
            next.tap = None;
        }
        self.pending.push_back(next);
        self.stats.peak = self.stats.peak.max(self.pending.len());
        Some(snapshot)
    }

    pub fn pop(&mut self) -> Option<Xbox> {
        self.pop_frame().map(|frame| frame.xbox)
    }

    /// Submit this finite batch (older transitions followed by the release
    /// frame) before consuming any reports mapped with the new config.
    pub fn reconfigure(&mut self, id: u64, config: Config) -> Result<Vec<Frame>, String> {
        if self.phase != Phase::Ready || id != self.current {
            return Err("Inactive controller session".into());
        }
        config.validate()?;
        let mut batch = Vec::with_capacity(self.pending.len() + 2);
        batch.extend(std::iter::from_fn(|| self.pop_frame()));
        batch.push(self.mapper.reconfigure(&self.config, &config));
        self.config = config;
        Ok(batch)
    }

    pub fn pop_frame(&mut self) -> Option<Frame> {
        if std::mem::take(&mut self.reset) {
            self.stats.resets += 1;
            Some(Frame::default())
        } else {
            self.pending.pop_front()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(a: u8) -> Input {
        Input {
            buttons: [a, 0, 0],
            axes: [2048; 4],
        }
    }

    #[test]
    fn switching_after_backlog_preserves_sticks_and_shared_holds_until_reset() {
        let mut config = Config::default();
        config.set("A=key:Space").unwrap();
        config.set("B=key:Space").unwrap();
        let mut b = Bridge::configured(config.clone());
        let id = b.begin();
        b.ready(id);
        b.pop();
        b.push(id, event(0));
        b.push(id, event(1));
        let held = Input {
            axes: [4095; 4],
            ..event(0x33)
        };
        b.push(id, held);
        config
            .assign(0, Some(crate::controller::Mapping::Xbox("LT")))
            .unwrap();
        let batch = b.reconfigure(id, config).unwrap();
        assert_eq!(batch.len(), 4);
        assert_eq!(batch[1].held, [32]);
        let old = batch[2].clone();
        assert_ne!(old.xbox.lx, 0);
        assert_eq!(old.held, [32]);
        assert_eq!(batch[3], old);
        assert!(b.pop().is_none());
        b.push(id, held);
        assert_eq!(b.pop_frame().unwrap(), old);
        let reset = b.reconfigure(id, Config::default()).unwrap().pop().unwrap();
        assert!(reset.held.is_empty());
        assert_eq!(reset.xbox, old.xbox);
        b.push(id, held);
        assert_eq!(b.pop_frame().unwrap(), reset);
        b.push(id, event(0));
        b.push(id, held);
        b.pop();
        assert_eq!(b.pop().unwrap().buttons, 0x3200);
    }

    #[test]
    fn stale_updates_and_capture_edges_are_session_scoped() {
        let mut b = Bridge::default();
        let stale = b.begin();
        assert!(b.reconfigure(stale, Config::default()).is_err());
        let id = b.begin();
        b.ready(id);
        b.pop();
        let mut config = Config::default();
        config.set_capture_key("F10").unwrap();
        assert!(b.reconfigure(stale, config.clone()).is_err());
        b.reconfigure(id, config).unwrap();
        let capture = Input {
            buttons: [0, 0, 2],
            ..event(0)
        };
        b.push(id, capture);
        assert_eq!(b.pop_frame().unwrap().tap, None);
        b.push(id, event(0));
        b.push(id, capture);
        b.pop();
        assert_eq!(b.pop_frame().unwrap().tap, Some(0x79));
        assert_eq!(b.reconfigure(id, Config::default()).unwrap()[0].tap, None);
        b.push(id, capture);
        assert_eq!(b.pop_frame().unwrap().tap, None);
        b.push(id, event(0));
        b.push(id, capture);
        b.pop();
        assert_eq!(b.pop_frame().unwrap().tap, Some(0x7b));
        b.stop();
        assert!(b.reconfigure(id, Config::default()).is_err());
    }
    #[test]
    fn display_and_output_share_calibration_and_keep_short_capture() {
        let mut bridge = Bridge::default();
        let id = bridge.begin();
        assert!(bridge.ready(id));
        bridge.pop();
        for (bits, tap) in [(0, None), (2, Some(0x7b)), (2, None), (0, None)] {
            let input = Input {
                buttons: [1, 0, bits],
                axes: [400, 3700, 800, 2800],
            };
            let snapshot = bridge.push_snapshot(id, input).unwrap();
            let frame = bridge.pop_frame().unwrap();
            let x = frame.xbox;
            assert_eq!(snapshot.sticks, [(x.lx, x.ly), (x.rx, x.ry)]);
            assert_ne!(x.buttons, 0);
            assert!(snapshot.pressed.iter().any(|&b| b));
            assert_eq!(frame.tap, tap);
        }
        bridge.stop();
        assert!(bridge.push_snapshot(id, event(1)).is_none());
    }

    #[test]
    fn pulses_survive_merging_and_held_keys_require_release_after_reset() {
        let mut config = Config::default();
        config.set("C=key:Space").unwrap();
        config.set_capture_key("F10").unwrap();
        let mut b = Bridge::configured(config);
        let extra = |bits| Input {
            buttons: [0, 0, bits],
            ..event(0)
        };
        let id = b.begin();
        b.ready(id);
        b.pop_frame();
        for bits in [0, 2, 2, 0, 2, 0, 16, 0] {
            b.push(id, extra(bits));
        }
        let frames: Vec<_> = std::iter::from_fn(|| b.pop_frame()).collect();
        assert_eq!(
            frames.iter().filter_map(|f| f.tap).collect::<Vec<_>>(),
            [0x79; 2]
        );
        assert_eq!(frames[3].held, [32]);
        assert_eq!(frames[4], Frame::default());
        for i in 0..=LIMIT {
            b.push(id, extra(if i % 2 == 0 { 16 } else { 0 }));
        }
        assert_eq!((b.stats.peak, b.stats.overflows), (LIMIT, 1));
        assert_eq!(b.pop_frame(), Some(Frame::default()));
        assert_eq!(b.stats.resets, 2);
        b.push(id, extra(16));
        assert!(b.pop_frame().unwrap().held.is_empty());
        b.push(id, extra(0));
        b.push(id, extra(16));
        b.pop_frame();
        assert_eq!(b.pop_frame().unwrap().held, [32]);
        b.stop();
        assert_eq!(b.pop_frame(), Some(Frame::default()));
        let retry = b.begin();
        b.ready(retry);
        b.pop_frame();
        b.push(retry, extra(18));
        b.push(id, extra(0));
        b.push(retry, extra(18));
        assert_eq!(b.pop_frame(), Some(Frame::default()));
        b.push(retry, extra(0));
        b.push(retry, extra(18));
        b.pop_frame();
        let active = b.pop_frame().unwrap();
        assert_eq!(active.tap, Some(0x79));
        assert_eq!(active.held, [32]);
    }

    #[test]
    fn name_layout_survives_retry_and_only_changes_face_buttons() {
        let mut bridge = Bridge::new(Layout::Name);
        for (bit, mask) in [(1, 0x2000), (2, 0x1000), (4, 0x8000), (8, 0x4000)] {
            let id = bridge.begin();
            assert!(bridge.ready(id));
            assert_eq!(bridge.pop(), Some(Xbox::default()));
            bridge.push(id, event(bit | 0x30));
            let x = bridge.pop().unwrap();
            assert_eq!((x.buttons, x.rt), (mask | 0x200, 255));
        }
    }

    #[test]
    fn cancelled_init_late_packets_and_reconnect() {
        let mut b = Bridge::default();
        let first = b.begin();
        b.stop();
        assert!(!b.ready(first));
        let next = b.begin();
        b.push(next, event(1));
        assert!(b.ready(next));
        assert_eq!(b.pop(), Some(Xbox::default()));
        assert_eq!(b.pop(), None);
        b.push(next, event(1));
        b.stop();
        assert_eq!(b.pop(), Some(Xbox::default()));
        let third = b.begin();
        assert!(b.ready(third));
        b.push(next, event(1));
        b.push(third, event(2));
        assert_eq!(b.pop(), Some(Xbox::default()));
        assert_eq!(b.pop().unwrap().buttons, 0x2000);
        assert_eq!(b.pop(), None);
    }
    #[test]
    fn bursts_preserve_taps_triggers_and_recover_from_loss() {
        let mut b = Bridge::default();
        let id = b.begin();
        b.ready(id);
        b.pop();
        for x in [1, 2, 4095] {
            b.push(
                id,
                Input {
                    axes: [x, 2048, 2048, 2048],
                    ..event(1)
                },
            );
        }
        b.push(id, event(0));
        b.push(id, event(32));
        b.push(id, event(0));
        let down = b.pop().unwrap();
        assert_eq!((down.lx, down.buttons), (32767, 4096));
        assert_eq!(b.pop(), Some(Xbox::default()));
        assert_eq!(b.pop().unwrap().rt, 255);
        assert_eq!(b.pop(), Some(Xbox::default()));
        for i in 0..=LIMIT {
            b.push(id, event(1 + (i % 2) as u8));
        }
        assert_eq!(b.pop(), Some(Xbox::default()));
        assert_eq!(b.pop().unwrap().buttons, 4096);
        assert_eq!(b.pop(), None);
    }
}
