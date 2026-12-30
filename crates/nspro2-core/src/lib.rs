//! Portable foundation for controller protocol decoding and input mapping.

#[cfg(feature = "playback")]
pub mod audio;
pub mod bridge;
pub mod controller;
pub mod feedback;
pub mod protocol;
