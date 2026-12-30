//! Machine identities for explicit, serialized driver maintenance. The caller
//! records the initial group SID and store differences in its protected journal
//! and authenticates the package and certificate before requesting changes.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
};
use windows_sys::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemCodeIntegrityInformation},
    Win32::{
        Foundation::{CRYPT_E_NOT_FOUND, ERROR_NONE_MAPPED, LocalFree},
        Globalization::lstrlenW,
        NetworkManagement::NetManagement::*,
        Security::{
            Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW},
            Cryptography::*,
            *,
        },
        System::{
            Com::{CoCreateGuid, StringFromGUID2},
            Registry::{
                HKEY_LOCAL_MACHINE, RRF_NOEXPAND, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
            },
            SystemInformation::{IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_UNKNOWN},
            Threading::{GetCurrentProcess, IsWow64Process2, OpenProcessToken},
            WindowsProgramming::{
                CODEINTEGRITY_OPTION_ENABLED, CODEINTEGRITY_OPTION_HVCI_KMCI_AUDITMODE_ENABLED,
                CODEINTEGRITY_OPTION_HVCI_KMCI_ENABLED, CODEINTEGRITY_OPTION_TESTSIGN,
                GetComputerNameW, SYSTEM_CODEINTEGRITY_INFORMATION,
            },
        },
    },
    core::{GUID, PCWSTR, w},
};

const GROUP: &str = "NSPro2ConnectUsers";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn status_result(status: u32) -> io::Result<()> {
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

fn registry_text(path: &str, name: &str) -> io::Result<String> {
    let mut value = [0u16; 256];
    let mut size = size_of_val(&value) as u32;
    // SAFETY: both names are terminated. The writable buffer size is in
    // bytes and RegGetValueW supplies a terminator on successful REG_SZ reads.
    status_result(unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_NOEXPAND,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    })?;
    if size < 2 || !size.is_multiple_of(2) {
        return Err(io::Error::other("Malformed machine identifier"));
    }
    let text = &value[..size as usize / 2 - 1];
    if text.contains(&0) {
        return Err(io::Error::other("Embedded NUL in machine identifier"));
    }
    String::from_utf16(text).map_err(io::Error::other)
}

// The bundled INF selects WinUHid_Win11 starting at NTamd64.10.0...22000.
// Server builds can share the same build number as Windows clients.
fn supported_platform(native: u16, process: u16, installation: &str, build: &str) -> bool {
    native == IMAGE_FILE_MACHINE_AMD64
        && process == IMAGE_FILE_MACHINE_UNKNOWN
        && installation == "Client"
        && build.bytes().all(|b| b.is_ascii_digit())
        && build.parse::<u32>().is_ok_and(|n| n >= 22000)
}

fn integrity_options() -> io::Result<u32> {
    let size = size_of::<SYSTEM_CODEINTEGRITY_INFORMATION>() as u32;
    let mut info = SYSTEM_CODEINTEGRITY_INFORMATION {
        Length: size,
        CodeIntegrityOptions: 0,
    };
    let mut returned = 0;
    // SAFETY: SystemCodeIntegrityInformation expects this initialized length
    // and a writable buffer of exactly that size, both measured in bytes.
    let status = unsafe {
        NtQuerySystemInformation(
            SystemCodeIntegrityInformation,
            (&raw mut info).cast(),
            size,
            &mut returned,
        )
    };
    if status != 0 || returned != size || info.Length != size {
        return Err(io::Error::other(format!(
            "Cannot verify Windows code integrity (NTSTATUS {status:#010x})"
        )));
    }
    Ok(info.CodeIntegrityOptions)
}

fn supported_security(secure_boot: u32, options: u32) -> bool {
    let hvci = options & CODEINTEGRITY_OPTION_HVCI_KMCI_ENABLED != 0
        && options & CODEINTEGRITY_OPTION_HVCI_KMCI_AUDITMODE_ENABLED == 0;
    options & CODEINTEGRITY_OPTION_ENABLED != 0
        && options & CODEINTEGRITY_OPTION_TESTSIGN == 0
        && (secure_boot == 1 || (secure_boot == 0 && hvci))
}

/// These checks prevent accidental deployment, they do not attest a host.
pub fn check_platform() -> io::Result<()> {
    let (mut process, mut native) = (0, 0);
    let mut enabled = 0u32;
    let mut size = size_of_val(&enabled) as u32;
    // SAFETY: the process pseudo-handle is borrowed, both outputs are
    // writable and the registry query accepts only a four-byte DWORD.
    unsafe {
        check(IsWow64Process2(
            GetCurrentProcess(),
            &mut process,
            &mut native,
        ))?;
        status_result(RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Control\\SecureBoot\\State"),
            w!("UEFISecureBootEnabled"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut enabled).cast(),
            &mut size,
        ))?;
    }
    let version = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    if !supported_platform(
        native,
        process,
        &registry_text(version, "InstallationType")?,
        &registry_text(version, "CurrentBuildNumber")?,
    ) {
        return Err(io::Error::other(
            "Driver maintenance requires native Windows 11 x64",
        ));
    }
    if size != 4 || !supported_security(enabled, integrity_options()?) {
        return Err(io::Error::other(
            "Driver maintenance requires code integrity, test signing off and either Secure Boot or enforced memory integrity",
        ));
    }
    Ok(())
}

pub fn new_id() -> io::Result<String> {
    let mut id = GUID::default();
    let mut text = [0u16; 39];
    // SAFETY: COM initializes the GUID on success. The output includes NUL.
    unsafe {
        if CoCreateGuid(&mut id) != 0
            || StringFromGUID2(&id, text.as_mut_ptr(), text.len() as i32) != 39
        {
            return Err(io::Error::other("Cannot allocate a maintenance GUID"));
        }
    }
    String::from_utf16(&text[..38]).map_err(io::Error::other)
}

// SAFETY: callers keep the Windows-supplied SID allocation alive throughout.
unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut raw = null_mut();
    // SAFETY: successful conversion transfers a terminated LocalAlloc string.
    unsafe {
        check(ConvertSidToStringSidW(sid, &mut raw))?;
        let result = String::from_utf16(std::slice::from_raw_parts(raw, lstrlenW(raw) as usize));
        LocalFree(raw.cast());
        result.map_err(io::Error::other)
    }
}

/// Capture this in the requesting process, before any administrator handoff.
pub fn current_user() -> io::Result<String> {
    let mut raw = null_mut();
    let mut user = [0usize; 32];
    let mut len = 0;
    // SAFETY: take ownership only on success. The aligned buffer holds
    // TOKEN_USER and the referenced SID until conversion is complete.
    unsafe {
        check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw))?;
        let token = OwnedHandle::from_raw_handle(raw);
        check(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of_val(&user) as u32,
            &mut len,
        ))?;
        sid_text((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

pub fn group() -> io::Result<Option<String>> {
    let mut computer = [0u16; 256];
    let mut chars = computer.len() as u32;
    // SAFETY: count is in UTF-16 units, excluding NUL on return.
    unsafe { check(GetComputerNameW(computer.as_mut_ptr(), &mut chars))? };
    let computer = String::from_utf16(&computer[..chars as usize]).map_err(io::Error::other)?;
    let name = wide(&format!("{computer}\\{GROUP}"));
    let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / 4];
    let mut domain = [0u16; 256];
    let (mut bytes, mut chars, mut kind) = (size_of_val(&sid) as u32, domain.len() as u32, 0);
    // SAFETY: the local-qualified name is terminated. SID capacity is in
    // bytes, domain capacity in characters. Only inspect successful output.
    unsafe {
        if LookupAccountNameW(
            null(),
            name.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut bytes,
            domain.as_mut_ptr(),
            &mut chars,
            &mut kind,
        ) == 0
        {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_NONE_MAPPED as i32) {
                return Ok(None);
            }
            return Err(err);
        }
        if kind != SidTypeAlias {
            return Err(io::Error::other("Local group name conflict"));
        }
        sid_text(sid.as_mut_ptr().cast()).map(Some)
    }
}

pub fn create_group() -> io::Result<String> {
    let mut name = wide(GROUP);
    let info = LOCALGROUP_INFO_0 {
        lgrpi0_name: name.as_mut_ptr(),
    };
    // SAFETY: null server selects the local machine. The level-zero record
    // and terminated string stay live. An existing alias always fails.
    status_result(unsafe { NetLocalGroupAdd(null(), 0, (&raw const info).cast(), null_mut()) })?;
    group()?.ok_or_else(|| io::Error::other("Cannot resolve the new local group"))
}

fn verify_group(sid: &str) -> io::Result<()> {
    if group()?.as_deref() != Some(sid) {
        return Err(io::Error::other("Missing or replaced local group"));
    }
    Ok(())
}

pub fn members(group_sid: &str) -> io::Result<Vec<String>> {
    verify_group(group_sid)?;
    let (mut data, mut count, mut total) = (null_mut(), 0, 0);
    // SAFETY: NetAPI returns count level-zero records and owns their SIDs.
    // Copy all strings before freeing the allocation, even on partial errors.
    unsafe {
        let status = NetLocalGroupGetMembers(
            null(),
            wide(GROUP).as_ptr(),
            0,
            &mut data,
            MAX_PREFERRED_LENGTH,
            &mut count,
            &mut total,
            null_mut(),
        );
        let result = status_result(status).and_then(|()| {
            if count != total || (count != 0 && data.is_null()) {
                return Err(io::Error::other("Incomplete group membership"));
            }
            (0..count as usize)
                .map(|i| sid_text((*data.cast::<LOCALGROUP_MEMBERS_INFO_0>().add(i)).lgrmi0_sid))
                .collect::<io::Result<Vec<_>>>()
        });
        if !data.is_null() {
            NetApiBufferFree(data.cast());
        }
        let mut sids = result?;
        sids.sort_unstable();
        Ok(sids)
    }
}

struct User(PSID);

impl Drop for User {
    fn drop(&mut self) {
        // SAFETY: exclusively owned ConvertStringSidToSidW allocation.
        unsafe { LocalFree(self.0) };
    }
}

impl User {
    fn parse(text: &str, add: bool) -> io::Result<Self> {
        let mut raw = null_mut();
        let mut name = [0u16; 512];
        let mut domain = [0u16; 256];
        let (mut names, mut domains, mut kind) = (name.len() as u32, domain.len() as u32, 0);
        // SAFETY: conversion allocates a SID on success. Require an exact
        // round trip so abbreviations and embedded NULs cannot alias a user.
        unsafe {
            check(ConvertStringSidToSidW(wide(text).as_ptr(), &mut raw))?;
            let sid = Self(raw);
            if sid_text(sid.0)? != text {
                return Err(io::Error::other("Noncanonical user SID"));
            }
            // Revocation must still work after account deletion or when
            // the domain is offline. A grant always requires a live user.
            if !add {
                return Ok(sid);
            }
            check(LookupAccountSidW(
                null(),
                sid.0,
                name.as_mut_ptr(),
                &mut names,
                domain.as_mut_ptr(),
                &mut domains,
                &mut kind,
            ))?;
            if kind != SidTypeUser {
                return Err(io::Error::other("Expected a Windows user SID"));
            }
            Ok(sid)
        }
    }
}

pub fn validate_user(user_sid: &str) -> io::Result<()> {
    User::parse(user_sid, true).map(drop)
}

fn plan_member(expected: &mut Vec<String>, user_sid: &str, add: bool) -> io::Result<Option<User>> {
    let user = User::parse(user_sid, add)?;
    match (expected.binary_search_by(|s| s.as_str().cmp(user_sid)), add) {
        (Ok(i), false) => {
            expected.remove(i);
        }
        (Err(i), true) => expected.insert(i, user_sid.to_owned()),
        _ => return Ok(None),
    }
    Ok(Some(user))
}

/// For revocation the caller supplies the exact SID from the protected record.
pub fn member(group_sid: &str, user_sid: &str, add: bool) -> io::Result<()> {
    let mut expected = members(group_sid)?;
    let Some(user) = plan_member(&mut expected, user_sid, add)? else {
        return Ok(());
    };
    verify_group(group_sid)?;
    let change = if add {
        NetLocalGroupAddMembers
    } else {
        NetLocalGroupDelMembers
    };
    let info = LOCALGROUP_MEMBERS_INFO_0 { lgrmi0_sid: user.0 };
    // SAFETY: update one level-zero SID only. The owned SID, record and
    // terminated name stay live throughout the synchronous operation.
    status_result(unsafe { change(null(), wide(GROUP).as_ptr(), 0, (&raw const info).cast(), 1) })?;
    if members(group_sid)? != expected {
        return Err(io::Error::other("Unexpected membership after update"));
    }
    Ok(())
}

pub fn delete_group(group_sid: &str) -> io::Result<()> {
    if !members(group_sid)?.is_empty() {
        return Err(io::Error::other("Local group still has members"));
    }
    verify_group(group_sid)?;
    // SAFETY: the local alias has a fixed terminated name.
    status_result(unsafe { NetLocalGroupDel(null(), wide(GROUP).as_ptr()) })?;
    if group()?.is_some() {
        return Err(io::Error::other("Local group still exists"));
    }
    Ok(())
}

struct Cert(*mut CERT_CONTEXT);

impl Drop for Cert {
    fn drop(&mut self) {
        // SAFETY: one reference from CertCreate... or CertFind... per Cert.
        unsafe { CertFreeCertificateContext(self.0) };
    }
}

impl Cert {
    fn parse(der: &[u8]) -> io::Result<Self> {
        let size = u32::try_from(der.len()).map_err(io::Error::other)?;
        // SAFETY: CryptoAPI reads size bytes and copies the encoded data.
        let raw = unsafe { CertCreateCertificateContext(X509_ASN_ENCODING, der.as_ptr(), size) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(raw))
    }

    fn hash(&self) -> io::Result<[u8; 20]> {
        let mut hash = [0u8; 20];
        let mut size = hash.len() as u32;
        // SAFETY: live context and writable buffer with its byte capacity.
        unsafe {
            check(CertGetCertificateContextProperty(
                self.0,
                CERT_SHA1_HASH_PROP_ID,
                hash.as_mut_ptr().cast(),
                &mut size,
            ))?;
        }
        if size != hash.len() as u32 {
            return Err(io::Error::other("Invalid certificate thumbprint length"));
        }
        Ok(hash)
    }

    fn encoded(&self) -> &[u8] {
        // SAFETY: this context owns a nonempty encoded certificate. Its
        // storage remains valid for the lifetime of the borrow.
        unsafe {
            let ctx = &*self.0;
            std::slice::from_raw_parts(ctx.pbCertEncoded, ctx.cbCertEncoded as usize)
        }
    }
}

/// Windows certificate identifier for the confirmation UI. Store changes
/// additionally require a full DER comparison against the protected copy.
pub fn thumbprint(der: &[u8]) -> io::Result<String> {
    use std::fmt::Write;
    let mut out = String::with_capacity(40);
    for byte in Cert::parse(der)?.hash()? {
        write!(out, "{byte:02X}").unwrap();
    }
    Ok(out)
}

pub fn expiry(der: &[u8]) -> io::Result<u64> {
    let cert = Cert::parse(der)?;
    // SAFETY: CertCreateCertificateContext populates and owns CERT_INFO.
    let time = unsafe { (*(*cert.0).pCertInfo).NotAfter };
    let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (ticks / 10_000_000)
        .checked_sub(11_644_473_600)
        .ok_or_else(|| io::Error::other("Certificate predates the Unix epoch"))
}

struct Store(HCERTSTORE);

impl Drop for Store {
    fn drop(&mut self) {
        // SAFETY: each Store owns one successful CertOpenStore handle.
        unsafe { CertCloseStore(self.0, 0) };
    }
}

fn store_name(name: &str) -> io::Result<PCWSTR> {
    match name {
        "Root" => Ok(w!("Root")),
        "TrustedPublisher" => Ok(w!("TrustedPublisher")),
        _ => Err(io::Error::other("Unexpected local machine store")),
    }
}

impl Store {
    fn open(name: &str, write: bool) -> io::Result<Self> {
        let name = store_name(name)?;
        // Read the complete logical store to detect existing trust, including
        // policy. Only modify the local registry-backed physical store.
        let (provider, flags) = if write {
            (CERT_STORE_PROV_SYSTEM_REGISTRY_W, 0)
        } else {
            (
                CERT_STORE_PROV_SYSTEM_W,
                CERT_STORE_OPEN_EXISTING_FLAG | CERT_STORE_READONLY_FLAG,
            )
        };
        // SAFETY: both providers take a fixed, terminated wide store name.
        let raw = unsafe {
            CertOpenStore(
                provider,
                0,
                0,
                CERT_SYSTEM_STORE_LOCAL_MACHINE | flags,
                name.cast(),
            )
        };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(raw))
    }

    fn find(&self, cert: &Cert) -> io::Result<Option<Cert>> {
        let mut bytes = cert.hash()?;
        let hash = CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_mut_ptr(),
        };
        // SAFETY: the hash blob and backing bytes outlive this search. The
        // result, if present, is a separately referenced certificate.
        let raw = unsafe {
            CertFindCertificateInStore(
                self.0,
                X509_ASN_ENCODING,
                0,
                CERT_FIND_SHA1_HASH,
                (&raw const hash).cast(),
                null(),
            )
        };
        if raw.is_null() {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(CRYPT_E_NOT_FOUND) {
                return Ok(None);
            }
            return Err(err);
        }
        let found = Cert(raw);
        if found.encoded() != cert.encoded() {
            return Err(io::Error::other("Certificate thumbprint collision"));
        }
        Ok(Some(found))
    }
}

pub fn trusted(der: &[u8], store: &str) -> io::Result<bool> {
    let cert = Cert::parse(der)?;
    Ok(Store::open(store, false)?.find(&cert)?.is_some())
}

/// The maintenance journal must establish ownership before authorizing
/// removal. A pre-existing certificate is never replaced or adopted on add.
pub fn trust(der: &[u8], store: &str, add: bool) -> io::Result<()> {
    let cert = Cert::parse(der)?;
    if trusted(der, store)? == add {
        return Err(io::Error::other("Unexpected initial machine trust"));
    }
    let local = Store::open(store, true)?;
    if add {
        // SAFETY: both borrowed handles remain live. ADD_NEW cannot replace
        // an existing entry and no output certificate reference is requested.
        unsafe {
            check(CertAddCertificateContextToStore(
                local.0,
                cert.0,
                CERT_STORE_ADD_NEW,
                null_mut(),
            ))?;
        }
    } else {
        let found = local
            .find(&cert)?
            .ok_or_else(|| io::Error::other("Missing local certificate"))?;
        // SAFETY: deletion consumes the exact match, even on failure.
        let found = std::mem::ManuallyDrop::new(found);
        unsafe { check(CertDeleteCertificateFromStore(found.0))? };
    }
    drop(local);
    if trusted(der, store)? != add {
        return Err(io::Error::other("Machine trust verification failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintenance_requires_native_x64_windows_11_client() {
        let amd64 = IMAGE_FILE_MACHINE_AMD64;
        let native = IMAGE_FILE_MACHINE_UNKNOWN;
        for build in ["22000", "26100", "26300"] {
            assert!(supported_platform(amd64, native, "Client", build));
        }
        for build in ["", "21999", "+22000", "22000.1", "4294967296"] {
            assert!(!supported_platform(amd64, native, "Client", build));
        }
        assert!(!supported_platform(amd64, native, "Server", "26100"));
        assert!(!supported_platform(amd64, amd64, "Client", "26100"));
        assert!(!supported_platform(native, native, "Client", "26100"));
    }

    #[test]
    fn maintenance_requires_code_integrity_and_secure_boot_or_enforced_hvci() {
        let ci = CODEINTEGRITY_OPTION_ENABLED;
        let hvci = CODEINTEGRITY_OPTION_HVCI_KMCI_ENABLED;
        let audit = CODEINTEGRITY_OPTION_HVCI_KMCI_AUDITMODE_ENABLED;
        assert!(supported_security(1, ci));
        assert!(supported_security(0, ci | hvci));
        assert!(supported_security(1, ci | hvci));
        assert!(!supported_security(2, ci | hvci));
        assert!(!supported_security(0, ci));
        assert!(!supported_security(0, ci | audit));
        assert!(!supported_security(0, ci | audit | hvci));
        for boot in [0, 1] {
            assert!(!supported_security(boot, hvci));
            assert!(!supported_security(
                boot,
                ci | hvci | CODEINTEGRITY_OPTION_TESTSIGN
            ));
        }
    }

    #[test]
    fn maintenance_ids_are_distinct_braced_guids() {
        let id = new_id().unwrap();
        assert_ne!(id, new_id().unwrap());
        assert_eq!(id.len(), 38);
        for (i, c) in id.chars().enumerate() {
            match i {
                0 => assert_eq!(c, '{'),
                37 => assert_eq!(c, '}'),
                9 | 14 | 19 | 24 => assert_eq!(c, '-'),
                _ => assert!(c.is_ascii_hexdigit()),
            }
        }
    }

    #[test]
    fn sid_parser_rejects_aliases_groups_and_hidden_suffixes() {
        let sid = current_user().unwrap();
        assert!(sid.starts_with("S-1-"));
        assert!(User::parse(&format!("{sid}\0ignored"), true).is_err());
        for invalid in ["", "BA", "S-1-5-32-544", "S-1-1-0"] {
            assert!(User::parse(invalid, true).is_err());
        }
    }

    #[test]
    fn revocation_matches_only_the_recorded_sid_without_resolving_an_account() {
        let deleted = "S-1-5-21-407260007-407260008-407260009-1707";
        let other = "S-1-5-21-407260007-407260008-407260009-1708";
        let mut list = vec![deleted.to_owned(), other.to_owned()];
        for invalid in [
            "BA",
            &format!("{deleted}\0ignored"),
            &deleted.to_lowercase(),
        ] {
            assert!(plan_member(&mut list, invalid, false).is_err());
            assert_eq!(list, [deleted, other]);
        }
        assert!(plan_member(&mut list, deleted, false).unwrap().is_some());
        assert_eq!(list, [other]);
        assert!(plan_member(&mut list, deleted, false).unwrap().is_none());
        assert_eq!(list, [other]);
    }

    #[test]
    fn malformed_certificates_and_unexpected_stores_are_rejected() {
        for der in [&[][..], &[0x30, 0x82, 1, 0], &[0; 512]] {
            assert!(thumbprint(der).is_err());
            assert!(expiry(der).is_err());
        }
        for name in ["My", "Root\0Other", "TrustedPeople", "Root\\.Default"] {
            assert!(store_name(name).is_err());
        }
        assert!(store_name("Root").is_ok());
        assert!(store_name("TrustedPublisher").is_ok());
    }
}
