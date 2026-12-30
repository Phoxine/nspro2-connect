//! Portable bridge mapping. XInput axes are signed, with positive Y up.
use crate::protocol::Input;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Position,
    Name,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Xbox {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Frame {
    pub xbox: Xbox,
    pub held: Vec<u16>,
    pub tap: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Button(u16),
    Lt,
    Rt,
    Key(u16),
    Tap(u16),
    Off,
}

const F12: u16 = 0x7b;
pub const CAPTURE: usize = 16;
// Low 16 bits follow the two basic button bytes. Extras are decoded in protocol.
pub const SOURCES: [&str; 21] = [
    "B", "A", "Y", "X", "R", "ZR", "+", "R3", "Down", "Right", "Left", "Up", "L", "ZL", "-", "L3",
    "Capture", "Home", "GL", "GR", "C",
];
const POSITION: [Target; SOURCES.len()] = {
    use Target::*;
    [
        Button(0x1000),
        Button(0x2000),
        Button(0x4000),
        Button(0x8000),
        Button(0x200),
        Rt,
        Button(0x10),
        Button(0x80),
        Button(2),
        Button(8),
        Button(4),
        Button(1),
        Button(0x100),
        Lt,
        Button(0x20),
        Button(0x40),
        Tap(F12),
        Off,
        Off,
        Off,
        Off,
    ]
};
pub const XBOX: [&str; 16] = [
    "A", "B", "X", "Y", "RB", "RT", "Start", "R3", "Down", "Right", "Left", "Up", "LB", "LT",
    "Back", "L3",
];
#[rustfmt::skip]
pub const KEYS: [&str; 57] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M",
    "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    "Space", "Enter", "Esc", "Tab", "Backspace", "Left", "Up", "Right", "Down",
];

/// Editor choices resolve to compiled targets before the input path sees them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    Xbox(&'static str),
    Key(&'static str),
    Tap(&'static str),
    Off,
}

impl Target {
    fn mapping(self) -> Mapping {
        let name = |code| {
            KEYS[KEY_CODES
                .iter()
                .position(|&vk| u16::from(vk) == code)
                .expect("supported key")]
        };
        match self {
            Self::Key(code) => Mapping::Key(name(code)),
            Self::Tap(code) => Mapping::Tap(name(code)),
            Self::Off => Mapping::Off,
            _ => Mapping::Xbox(
                XBOX[POSITION
                    .iter()
                    .position(|&t| t == self)
                    .expect("supported Xbox target")],
            ),
        }
    }
}

impl Layout {
    fn default_index(self, index: usize) -> usize {
        if self == Self::Name && index < 4 {
            index ^ 1
        } else {
            index
        }
    }

    /// Xbox label for a physical button before any custom overrides.
    pub fn xbox_label(self, index: usize) -> Option<&'static str> {
        XBOX.get(self.default_index(index)).copied()
    }
}

// Single unmodified virtual keys, in editor order.
const KEY_CODES: [u8; KEYS.len()] = [
    b'A', b'B', b'C', b'D', b'E', b'F', b'G', b'H', b'I', b'J', b'K', b'L', b'M', b'N', b'O', b'P',
    b'Q', b'R', b'S', b'T', b'U', b'V', b'W', b'X', b'Y', b'Z', b'0', b'1', b'2', b'3', b'4', b'5',
    b'6', b'7', b'8', b'9', 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x7b,
    0x20, 0x0d, 0x1b, 0x09, 0x08, 0x25, 0x26, 0x27, 0x28,
];

fn key(name: &str) -> Option<u16> {
    KEYS.iter()
        .position(|s| s.eq_ignore_ascii_case(name))
        .map(|i| u16::from(KEY_CODES[i]))
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Config {
    pub layout: Layout,
    overrides: [Option<Target>; SOURCES.len()],
}

impl Config {
    pub fn mapping(&self, index: usize) -> Mapping {
        self.target(index).mapping()
    }

    pub fn custom(&self, index: usize) -> Option<Mapping> {
        self.overrides[index].map(Target::mapping)
    }

    pub fn assign(&mut self, index: usize, choice: Option<Mapping>) -> Result<(), String> {
        let slot = self
            .overrides
            .get_mut(index)
            .ok_or("Unknown physical button")?;
        *slot = match choice {
            None => None,
            Some(Mapping::Off) => Some(Target::Off),
            Some(Mapping::Xbox(name)) => Some(xbox_target(name)?),
            Some(Mapping::Key(name)) => Some(Target::Key(key(name).ok_or("Unknown key")?)),
            Some(Mapping::Tap(name)) if index == CAPTURE => {
                Some(Target::Tap(key(name).ok_or("Unknown key")?))
            }
            Some(Mapping::Tap(_)) => return Err("Only Capture supports taps".into()),
        };
        Ok(())
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn validate(&self) -> Result<(), String> {
        // All codes are compiled by the allowlisted constructors. A frame has one tap slot.
        for (i, target) in self.overrides.iter().enumerate() {
            if i != CAPTURE && matches!(target, Some(Target::Tap(_))) {
                return Err("Only Capture supports taps".into());
            }
        }
        Ok(())
    }

    pub fn set_capture_key(&mut self, name: &str) -> Result<(), String> {
        if self.overrides[CAPTURE].is_some() {
            return Err("Duplicate mapping for Capture".into());
        }
        let code = key(name).ok_or("Expected a supported single key")?;
        self.overrides[CAPTURE] = Some(Target::Tap(code));
        Ok(())
    }

    pub fn set(&mut self, spec: &str) -> Result<(), String> {
        let (source, target) = spec.split_once('=').ok_or("Expected SOURCE=TARGET")?;
        let index = match source.to_ascii_lowercase().as_str() {
            "plus" => 6,
            "minus" => 14,
            _ => SOURCES
                .iter()
                .position(|s| s.eq_ignore_ascii_case(source))
                .ok_or("Unknown physical button")?,
        };
        if self.overrides[index].is_some() {
            return Err(format!("Duplicate mapping for {}", SOURCES[index]));
        }
        let target = target.to_ascii_uppercase();
        self.overrides[index] = Some(if target == "OFF" {
            Target::Off
        } else if let Some(name) = target.strip_prefix("XBOX:") {
            xbox_target(name)?
        } else if let Some(name) = target.strip_prefix("KEY:") {
            let code = key(name).ok_or("Expected a supported single key")?;
            if index == CAPTURE && code == F12 {
                Target::Tap(code)
            } else {
                Target::Key(code)
            }
        } else {
            return Err("Expected xbox:BUTTON, key:KEY or off".into());
        });
        Ok(())
    }

    fn target(&self, index: usize) -> Target {
        let default = self.layout.default_index(index);
        self.overrides[index].unwrap_or(POSITION[default])
    }
}

fn xbox_target(name: &str) -> Result<Target, String> {
    XBOX.iter()
        .position(|s| s.eq_ignore_ascii_case(name))
        .map(|i| POSITION[i])
        .ok_or_else(|| "Unknown Xbox button".into())
}

fn pressed(input: Input) -> u32 {
    let [right, left, extra] = input.buttons;
    let mut bits = u32::from(u16::from_le_bytes([right, left]));
    for (i, down) in crate::protocol::extra_buttons(extra)
        .into_iter()
        .enumerate()
    {
        bits |= u32::from(down) << (CAPTURE + i);
    }
    bits
}

/// Physical controls in SOURCES order and calibrated left/right stick values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Display metadata from the same live report. Never used for mapping.
    pub power: Option<crate::protocol::battery::Power>,
    pub pressed: [bool; SOURCES.len()],
    pub sticks: [(i16, i16); 2],
}

/// Per-session calibration. Input-only updates never resolve output mappings.
#[derive(Default)]
pub struct InputMonitor {
    sums: [u32; 4],
    samples: u32,
    observed: u8,
}

impl InputMonitor {
    pub fn update(&mut self, input: Input) -> Snapshot {
        let bits = pressed(input);
        Snapshot {
            power: None,
            pressed: std::array::from_fn(|i| bits & (1 << i) != 0),
            sticks: self.sticks(input),
        }
    }

    fn sticks(&mut self, input: Input) -> [(i16, i16); 2] {
        // Only learn near-center positions. A held stick at startup must still work.
        let startup = self.observed < 16;
        self.observed = self.observed.saturating_add(1);
        if startup && self.samples < 12 && input.axes.iter().all(|v| v.abs_diff(2048) <= 320) {
            for (sum, axis) in self.sums.iter_mut().zip(input.axes) {
                *sum += u32::from(axis);
            }
            self.samples += 1;
        }
        let [lx, ly, rx, ry] = std::array::from_fn(|i| {
            let center = if self.samples == 0 {
                2048.0
            } else {
                // Bound both corrections so releasing a slightly held diagonal
                // to nominal center still falls inside the radial deadzone.
                (self.sums[i] as f32 / self.samples as f32).clamp(1920.0, 2176.0)
            };
            let delta = f32::from(input.axes[i].min(4095)) - center;
            delta / if delta < 0.0 { center } else { 4095.0 - center }
        });
        // Full downward travel on the tested Pro 2 reached only ~0.73 of
        // the nominal 12-bit range. Keep the inner deadzone in raw units.
        const LEFT_OUTER_RADIUS: f32 = 0.72;
        [radial_stick(lx, ly, LEFT_OUTER_RADIUS), xbox_stick(rx, ry)]
    }
}

#[derive(Default)]
pub struct Mapper {
    monitor: InputMonitor,
    inhibited: Option<u32>,
    previous: u32,
    remapped: u32,
    sticks: [(i16, i16); 2],
}

impl Mapper {
    pub fn map(&mut self, input: Input) -> Xbox {
        self.frame(input, &Config::default()).xbox
    }

    pub fn inhibit_keys(&mut self, input: Input) {
        self.inhibited = Some(pressed(input));
    }

    pub fn frame(&mut self, input: Input, config: &Config) -> Frame {
        self.frame_with_snapshot(input, config).0
    }

    pub(crate) fn frame_with_snapshot(
        &mut self,
        input: Input,
        config: &Config,
    ) -> (Frame, Snapshot) {
        let bits = pressed(input);
        let snapshot = self.monitor.update(input);
        self.sticks = snapshot.sticks;
        (self.digital(bits, config), snapshot)
    }

    pub(crate) fn reconfigure(&mut self, old: &Config, new: &Config) -> Frame {
        if self.inhibited.is_none() {
            // Keep first-report keyboard suppression armed.
            return Frame::default();
        }
        for i in 0..SOURCES.len() {
            if old.target(i) != new.target(i) {
                self.remapped |= self.previous & (1 << i);
            }
        }
        self.digital(self.previous, new)
    }

    fn digital(&mut self, bits: u32, config: &Config) -> Frame {
        // The first report of each session establishes which keys need a release.
        let inhibited = self.inhibited.get_or_insert(bits);
        *inhibited &= bits;
        let mut frame = Frame::default();
        [
            (frame.xbox.lx, frame.xbox.ly),
            (frame.xbox.rx, frame.xbox.ry),
        ] = self.sticks;
        self.remapped &= bits;
        let mut active = bits & !self.remapped;
        while active != 0 {
            let index = active.trailing_zeros() as usize;
            active &= active - 1;
            let mask = 1 << index;
            match config.target(index) {
                Target::Button(button) => frame.xbox.buttons |= button,
                Target::Lt => frame.xbox.lt = 255,
                Target::Rt => frame.xbox.rt = 255,
                Target::Key(_) | Target::Tap(_) if *inhibited & mask != 0 => (),
                Target::Tap(key) => frame.tap = (self.previous & mask == 0).then_some(key),
                Target::Key(key) if !frame.held.contains(&key) => frame.held.push(key),
                Target::Key(_) | Target::Off => (),
            }
        }
        self.previous = bits;
        frame.held.sort_unstable();
        for pair in [3, 12] {
            if frame.xbox.buttons & pair == pair {
                frame.xbox.buttons &= !pair;
            }
        }
        frame
    }
}

/// Convert normalized stick coordinates (right and up positive) to Xbox axes
/// after applying the 10% radial deadzone and circular limit.
pub fn xbox_stick(x: f32, y: f32) -> (i16, i16) {
    radial_stick(x, y, 1.0)
}

fn radial_stick(x: f32, y: f32, outer_radius: f32) -> (i16, i16) {
    let length = x.hypot(y);
    if length <= 0.1 {
        return (0, 0);
    }
    let scale = ((length - 0.1) / (outer_radius - 0.1)).min(1.0) / length;
    let convert = |v: f32| (v * scale * if v < 0.0 { 32768.0 } else { 32767.0 }).round() as i16;
    (convert(x), convert(y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{INPUT, decode};

    fn sample(right: u8, extra: u8) -> Input {
        Input {
            buttons: [right, 0, extra],
            axes: [2048; 4],
        }
    }

    #[test]
    fn editor_validates_and_resolves_all_choices() {
        let mut config = Config::default();
        for choice in XBOX
            .map(Mapping::Xbox)
            .into_iter()
            .chain(KEYS.map(Mapping::Key))
            .chain(KEYS.map(Mapping::Tap))
        {
            config.assign(CAPTURE, Some(choice)).unwrap();
            assert_eq!(config.custom(CAPTURE), Some(choice));
        }
        for bad in [
            Mapping::Tap("F1"),
            Mapping::Key("F13"),
            Mapping::Xbox("Guide"),
        ] {
            assert!(config.assign(0, Some(bad)).is_err());
        }
        config.reset();
        for i in 0..SOURCES.len() {
            let default = config.mapping(i);
            config.assign(i, Some(Mapping::Key("Space"))).unwrap();
            config.layout = Layout::Name;
            assert_eq!(config.mapping(i), Mapping::Key("Space"));
            let mut mapper = Mapper::default();
            mapper.digital(0, &config);
            assert_eq!(mapper.digital(1 << i, &config).held, [32]);
            config.assign(i, Some(Mapping::Off)).unwrap();
            assert_eq!(mapper.digital(1 << i, &config), Frame::default());
            config.assign(i, None).unwrap();
            assert_eq!(config.custom(i), None);
            config.layout = Layout::Position;
            assert_eq!(config.mapping(i), default);
        }
        assert_eq!(config, Config::default());
    }

    #[test]
    fn monitor_reports_each_physical_source_and_release() {
        let mut monitor = InputMonitor::default();
        for i in 0..SOURCES.len() {
            let mut input = sample(0, 0);
            if i < 16 {
                input.buttons[i / 8] = 1 << (i % 8);
            } else {
                input.buttons[2] = [2, 1, 8, 4, 16][i - 16];
            }
            let mut expected = Snapshot::default();
            expected.pressed[i] = true;
            assert_eq!(monitor.update(input), expected);
            assert_eq!(monitor.update(sample(0, 0)), Snapshot::default());
        }
    }

    #[test]
    fn monitor_keeps_diagonal_triggers_and_capture_as_physical_inputs() {
        let mut monitor = InputMonitor::default();
        monitor.update(sample(0, 0));
        let Snapshot {
            pressed, sticks, ..
        } = monitor.update(Input {
            buttons: [0x22, 0x2a, 2],
            axes: [0, 2048, 2048, 4095],
        });
        let active: Vec<_> = SOURCES
            .into_iter()
            .zip(pressed)
            .filter_map(|(name, down)| down.then_some(name))
            .collect();
        assert_eq!(active, ["A", "ZR", "Right", "Up", "ZL", "Capture"]);
        assert_eq!(sticks, [(i16::MIN, 0), (0, i16::MAX)]);
    }

    #[test]
    fn monitor_calibration_and_radial_deadzone_reset_per_session() {
        let mut monitor = InputMonitor::default();
        let read = |axes| Input {
            buttons: [0; 3],
            axes,
        };
        for _ in 0..16 {
            monitor.update(read([2176; 4]));
        }
        let input = read([2300, 2300, 2340, 2340]);
        let [left, right] = monitor.update(input).sticks;
        assert_eq!(left, (0, 0));
        assert!(right.0 > 0 && right.0 == right.1);
        let mut fresh = InputMonitor::default();
        for _ in 0..16 {
            fresh.update(read([2048; 4]));
        }
        assert_ne!(fresh.update(input).sticks[0], left);
    }

    #[test]
    fn overrides_replace_defaults_in_both_layouts() {
        for layout in [Layout::Position, Layout::Name] {
            let mut config = Config {
                layout,
                ..Config::default()
            };
            for spec in [
                "A=xbox:LT",
                "B=off",
                "ZR=xbox:X",
                "GL=xbox:RT",
                "GR=xbox:RB",
            ] {
                config.set(spec).unwrap();
            }
            let mut mapper = Mapper::default();
            let xbox = mapper.frame(sample(3 | 32, 0x0c), &config).xbox;
            assert_eq!((xbox.buttons, xbox.lt, xbox.rt), (0x4200, 255, 255));
            assert_eq!(mapper.frame(sample(0, 8), &config).xbox.rt, 255);
            assert_eq!(mapper.frame(sample(0, 4), &config).xbox.buttons, 0x200);
        }
    }

    #[test]
    fn physical_a_override_preserves_b_layout() {
        for (layout, b_button) in [(Layout::Position, 0x1000), (Layout::Name, 0x2000)] {
            let mut config = Config {
                layout,
                ..Config::default()
            };
            config.set("A=xbox:X").unwrap();
            let mut mapper = Mapper::default();
            for (buttons, expected) in [(2, 0x4000), (3, 0x4000 | b_button), (1, b_button), (0, 0)]
            {
                assert_eq!(
                    mapper.frame(sample(buttons, 0), &config).xbox.buttons,
                    expected
                );
            }
        }
    }

    #[test]
    fn gl_and_gr_hold_one_space_until_last_release() {
        let mut config = Config::default();
        config.set("GL=key:Space").unwrap();
        config.set("GR=key:Space").unwrap();
        let mut mapper = Mapper::default();
        let (gl, gr) = (0x08, 0x04);
        for bits in [0, gl, gl | gr, gr, 0, gr, gl | gr, gl, 0] {
            let frame = mapper.frame(sample(0, bits), &config);
            assert_eq!(frame.held, if bits == 0 { vec![] } else { vec![0x20] });
        }
    }

    #[test]
    fn capture_taps_only_on_fresh_presses() {
        let mut config = Config::default();
        for explicit in [false, true] {
            if explicit {
                config.set("Capture=key:F12").unwrap();
            }
            let mut mapper = Mapper::default();
            for (pressed, expected) in [
                (1, false),
                (0, false),
                (1, true),
                (1, false),
                (1, false),
                (0, false),
                (1, true),
                (0, false),
                (1, true),
            ] {
                let frame = mapper.frame(sample(0, pressed * 2), &config);
                assert_eq!(frame.tap, expected.then_some(F12));
                assert!(frame.held.is_empty());
            }
        }
    }

    #[test]
    fn capture_key_taps_f10_while_regular_mapping_holds_it() {
        let mut tap = Config::default();
        tap.set_capture_key("F10").unwrap();
        let mut hold = Config::default();
        hold.set("Capture=key:F10").unwrap();
        let mut tapping = Mapper::default();
        let mut holding = Mapper::default();
        for (bits, pulse, down) in [
            (2, false, false),
            (0, false, false),
            (2, true, true),
            (2, false, true),
            (0, false, false),
            (2, true, true),
        ] {
            let input = sample(0, bits);
            let tapped = tapping.frame(input, &tap);
            assert_eq!(tapped.tap, pulse.then_some(0x79));
            assert!(tapped.held.is_empty());
            let held = holding.frame(input, &hold);
            assert_eq!(held.tap, None);
            assert_eq!(held.held, if down { vec![0x79] } else { vec![] });
        }
    }

    #[test]
    fn keyboard_sources_share_holds_and_rearm_individually() {
        let mut config = Config::default();
        config.set("Capture=key:Space").unwrap();
        config.set("C=key:Space").unwrap();
        let mut mapper = Mapper::default();
        let capture = 2;
        let c = 0x10;
        for (bits, down) in [
            (c, false),
            (capture | c, true),
            (c, false),
            (0, false),
            (capture, true),
            (capture | c, true),
            (c, true),
            (0, false),
        ] {
            let frame = mapper.frame(sample(0, bits), &config);
            assert_eq!(frame.tap, None);
            assert_eq!(frame.held, if down { vec![0x20] } else { vec![] });
        }
    }

    #[test]
    fn reviewed_excerpt_and_unknown_reports() {
        let mut data = [0; 15];
        let text = include_str!("../tests/fixtures/pro2-controls.txt");
        let row = text.lines().find(|line| line.starts_with("02 ")).unwrap();
        for (dst, src) in data[2..11].iter_mut().zip(row.split_whitespace()) {
            *dst = u8::from_str_radix(src, 16).unwrap();
        }
        let sample = decode(INPUT, &data).unwrap();
        assert_eq!(sample.axes, [0x7fa, 0x89b, 0x85a, 0x85d]);
        assert_eq!(
            Mapper::default().map(sample),
            Xbox {
                buttons: 0x2000,
                ..Xbox::default()
            }
        );
        assert_eq!(decode(INPUT + 1, &data), None);
        assert_eq!(decode(INPUT, &data[..14]), None);
    }

    #[test]
    fn all_buttons_and_diagonals() {
        for (i, expected) in [
            4096, 8192, 16384, 32768, 512, 0, 16, 128, 2, 8, 4, 1, 256, 0, 32, 64,
        ]
        .into_iter()
        .enumerate()
        {
            let [r, l] = (1u16 << i).to_le_bytes();
            let x = Mapper::default().map(Input {
                buttons: [r, l, 255],
                axes: [2048; 4],
            });
            assert_eq!(
                (x.buttons, x.lt, x.rt),
                (
                    expected,
                    if i == 13 { 255 } else { 0 },
                    if i == 5 { 255 } else { 0 }
                )
            );
        }
        for (raw, hat) in [(10, 9), (12, 5), (5, 6), (3, 10), (15, 0)] {
            assert_eq!(
                Mapper::default()
                    .map(Input {
                        buttons: [0, raw, 0],
                        axes: [2048; 4]
                    })
                    .buttons,
                hat
            );
        }
    }

    #[test]
    fn calibration_stops_and_release_cannot_create_reverse_drift() {
        let mut mapper = Mapper::default();
        let mut sample = |v| {
            mapper.map(Input {
                buttons: [0; 3],
                axes: [v; 4],
            })
        };
        for _ in 0..16 {
            sample(2368);
        }
        assert_eq!(sample(2048), Xbox::default());
        let mut held = Mapper::default();
        for _ in 0..16 {
            held.map(Input {
                buttons: [0; 3],
                axes: [0; 4],
            });
        }
        assert_ne!(
            held.map(Input {
                buttons: [0; 3],
                axes: [2300; 4]
            }),
            Xbox::default()
        );
    }

    #[test]
    fn physical_left_stick_reaches_full_travel_without_rescaling_right_or_simulation() {
        let mut mapper = Mapper::default();
        let mut read = |y| {
            mapper.map(Input {
                buttons: [0; 3],
                axes: [2048, y, 2048, y],
            })
        };
        for _ in 0..16 {
            assert_eq!(read(2048), Xbox::default());
        }
        let down = read(552);
        assert_eq!((down.lx, down.ly), (0, i16::MIN));
        assert_eq!((down.rx, down.ry), (0, -22955));
        assert_eq!(read(3544).ly, i16::MAX);
        let partial = read(1024);
        assert_eq!((partial.ly, partial.ry), (-21141, -14564));
        assert_eq!(xbox_stick(0.0, -0.5), (0, -14564));
        assert_eq!(read(2048), Xbox::default());
    }

    #[test]
    fn physical_left_stick_keeps_ten_percent_deadzone_and_circular_limit() {
        let mut monitor = InputMonitor::default();
        let mut read = |x, y| {
            monitor
                .update(Input {
                    buttons: [0; 3],
                    axes: [x, y, 2048, 2048],
                })
                .sticks[0]
        };
        for _ in 0..16 {
            read(2048, 2048);
        }
        assert_eq!(read(2048, 1844), (0, 0));
        assert!(read(2048, 1843).1 < 0);
        assert_eq!(read(1904, 1904), (0, 0));
        let (x, y) = read(1903, 1903);
        assert!(x == y && y < 0);
        assert_eq!(read(960, 960), (-23170, -23170));
    }

    #[test]
    fn packed_extremes_calibration_and_deadzone() {
        let mut data = [0; 15];
        data[5..11].copy_from_slice(&[255, 15, 0, 0, 240, 255]);
        assert_eq!(decode(INPUT, &data).unwrap().axes, [4095, 0, 0, 4095]);
        let mut mapper = Mapper::default();
        let mut map = |axes| {
            mapper.map(Input {
                buttons: [0; 3],
                axes,
            })
        };
        assert_eq!(map([0, 2048, 2048, 4095]).lx, i16::MIN);
        for _ in 0..12 {
            assert_eq!(map([2200; 4]), Xbox::default());
        }
        assert_eq!(map([2300; 4]), Xbox::default());
        let x = map([4095, 2176, 2176, 0]);
        assert_eq!((x.lx, x.ry), (i16::MAX, i16::MIN));
        assert_eq!(xbox_stick(0.1, 0.0), (0, 0));
        assert!(xbox_stick(1.0, 1.0).0 < i16::MAX);
    }
}
