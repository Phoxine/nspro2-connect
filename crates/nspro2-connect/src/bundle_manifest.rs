//! Shared by the Windows build script and the private offline candidate.
#[path = "../../nspro2-windows/src/virtual_gamepad/sdk/pins.rs"]
mod pins;

pub const INPUTS: [(&str, &str); 5] = [
    ("boot07/rounds/BASE.DLL", pins::SDK[0].1),
    ("boot07/rounds/DEVS.DLL", pins::SDK[1].1),
    (
        "boot07/rounds/LAB.DLL",
        "5EBB45F79DE85BAE098323BC3F0725A50D902A2A56077F81010DFA45DA092EAB",
    ),
    (
        "boot07/rounds/LAB.INF",
        "0DEFEA2331AEC5BAFEF09DF35D3E661F2712978DA74390B5264E8D9FD2FCFD2E",
    ),
    (
        "offline07/input/NOTICES.txt",
        "EAB99D2A27DACC995D1267495575227E377F06206C98A8FB7D2F54F6CFDC323B",
    ),
];

pub fn matches(data: &[u8], expected: &str) -> bool {
    digest(data).is_some_and(|value| value == expected)
}

pub use crate::sha256::digest;
