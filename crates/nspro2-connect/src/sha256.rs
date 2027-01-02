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
