//! Session-owned Windows keyboard output. Only track successfully injected presses.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, SendInput,
};

// Keep the original scan code across layout changes and teardown threads.
#[derive(Clone, Copy)]
pub struct Press {
    key: u16,
    event: KEYBDINPUT,
}

impl Press {
    fn new(key: u16) -> Self {
        let mut flags = 0;
        // SAFETY: This scalar lookup takes no pointers. Games may read the
        // scan code even when desktop shortcuts accept a virtual key alone.
        let scan = unsafe { MapVirtualKeyW(key.into(), MAPVK_VK_TO_VSC_EX) };
        // Some layouts return the numeric keypad code without the E0 prefix.
        if scan >> 8 == 0xe0 || (0x25..=0x28).contains(&key) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if scan != 0 {
            flags |= KEYEVENTF_SCANCODE;
        }
        Self {
            key,
            event: KEYBDINPUT {
                wVk: if scan == 0 { key } else { 0 },
                wScan: (scan & 255) as u16,
                dwFlags: flags,
                ..Default::default()
            },
        }
    }
    fn edge(self, down: bool) -> KEYBDINPUT {
        let mut event = self.event;
        if !down {
            event.dwFlags |= KEYEVENTF_KEYUP;
        }
        event
    }
}

fn inject(press: Press, down: bool) -> bool {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: press.edge(down),
        },
    };
    // SAFETY: The union matches INPUT_KEYBOARD. The one correctly sized INPUT
    // stays alive for this synchronous call. Submit one edge to know exactly
    // which keys need cleanup if a subsequent event is rejected.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
}

pub struct Keyboard<F: FnMut(Press, bool) -> bool = fn(Press, bool) -> bool> {
    pressed: Vec<Press>,
    send: F,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            pressed: Vec::new(),
            send: inject,
        }
    }
}

impl Keyboard {
    pub fn with_sender(send: fn(Press, bool) -> bool) -> Self {
        Self {
            pressed: Vec::new(),
            send,
        }
    }
}

impl<F: FnMut(Press, bool) -> bool> Keyboard<F> {
    fn release_except(&mut self, held: &[u16]) -> Result<(), String> {
        let mut failed = false;
        self.pressed.retain(|&press| {
            if held.contains(&press.key) {
                return true;
            }
            let retry = !(self.send)(press, false);
            failed |= retry;
            retry
        });
        if failed {
            Err("SendInput failed to release one or more keys".into())
        } else {
            Ok(())
        }
    }

    pub fn release_all(&mut self) -> Result<(), String> {
        self.release_except(&[])
    }

    pub fn apply(&mut self, held: &[u16], tap: Option<u16>) -> Result<(), String> {
        let result = self.update(held, tap);
        if let Err(error) = &result
            && let Err(cleanup) = self.release_all()
        {
            return Err(format!("{error}. {cleanup}"));
        }
        result
    }

    fn update(&mut self, held: &[u16], tap: Option<u16>) -> Result<(), String> {
        self.release_except(held)?;
        for key in held.iter().copied().chain(tap) {
            if !self.pressed.iter().any(|p| p.key == key) {
                let press = Press::new(key);
                if !(self.send)(press, true) {
                    return Err("SendInput failed to press a key".into());
                }
                self.pressed.push(press);
            }
        }
        if tap.is_some() {
            self.release_except(held)?;
        }
        Ok(())
    }
}

impl<F: FnMut(Press, bool) -> bool> Drop for Keyboard<F> {
    fn drop(&mut self) {
        if let Err(error) = self.release_all() {
            eprintln!("{error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_F10, VK_F12};

    #[test]
    fn space_and_extended_arrows_have_matching_scan_edges() {
        for (key, scan, extra) in [(0x20, 0x39, 0), (0x25, 0x4b, KEYEVENTF_EXTENDEDKEY)] {
            let press = Press::new(key);
            for down in [true, false] {
                let event = press.edge(down);
                assert_eq!((event.wVk, event.wScan), (0, scan));
                assert_eq!(
                    event.dwFlags,
                    KEYEVENTF_SCANCODE | extra | if down { 0 } else { KEYEVENTF_KEYUP }
                );
            }
        }
    }

    #[test]
    fn taps_and_shared_holds_balance_on_drop() {
        let mut events = Vec::new();
        {
            let mut keys = Keyboard {
                pressed: vec![],
                send: |press: Press, down| {
                    let key = press.key;
                    events.push((key, down));
                    true
                },
            };
            keys.apply(&[], Some(VK_F10)).unwrap();
            keys.apply(&[VK_F10], None).unwrap();
            keys.apply(&[VK_F10], Some(VK_F10)).unwrap();
        }
        assert_eq!(events, [(VK_F10, true), (VK_F10, false)].repeat(2));
    }

    #[test]
    fn failed_press_releases_only_successful_keys() {
        let mut events = Vec::new();
        let mut keys = Keyboard {
            pressed: vec![],
            send: |press: Press, down| {
                let key = press.key;
                events.push((key, down));
                key != 66
            },
        };
        assert!(keys.apply(&[65, 66], None).is_err());
        drop(keys);
        assert_eq!(events, [(65, true), (66, true), (65, false)]);
    }

    #[test]
    fn failed_tap_release_retries_and_cleans_other_keys() {
        let mut events = Vec::new();
        let mut keys = Keyboard {
            pressed: vec![],
            send: |press: Press, down| {
                let key = press.key;
                events.push((key, down));
                events.len() != 3
            },
        };
        assert!(keys.apply(&[65], Some(VK_F12)).is_err());
        drop(keys);
        assert_eq!(
            events,
            [
                (65, true),
                (VK_F12, true),
                (VK_F12, false),
                (65, false),
                (VK_F12, false)
            ]
        );
    }
}
