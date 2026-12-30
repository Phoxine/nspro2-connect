//! Controller adapters. Only BLE discovery and its probe also build on macOS.
#[cfg(any(target_os = "macos", all(windows, target_arch = "x86_64")))]
pub mod bluetooth;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod keyboard;
#[cfg(all(windows, target_arch = "x86_64", feature = "playback"))]
mod loopback;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod virtual_gamepad;
