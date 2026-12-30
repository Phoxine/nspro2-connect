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

pub fn digest(data: &[u8]) -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut hash = [0u8; 32];
    let Ok(len) = u32::try_from(data.len()) else {
        return None;
    };
    // SAFETY: unkeyed SHA-256 pseudo handle, both buffers live for the synchronous call.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            len,
            hash.as_mut_ptr(),
            32,
        )
    };
    (status == 0).then(|| {
        hash.iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<String>()
    })
}
