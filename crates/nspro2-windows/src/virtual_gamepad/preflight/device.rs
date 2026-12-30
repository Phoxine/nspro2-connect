use super::{Driver, Failure, Kind};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::*},
        Foundation::DEVPROPKEY,
    },
    core::w,
};

const ID: &str = r"Root\WinUHid";

fn success(code: CONFIGRET) -> Result<(), Failure> {
    if code == CR_SUCCESS {
        Ok(())
    } else {
        Err(Kind::Query.failure(format!("Configuration Manager {code:#x}")))
    }
}

fn property(node: u32, key: &DEVPROPKEY, expected: DEVPROPTYPE) -> Result<Option<String>, Failure> {
    // Device ID lists and installation strings are bounded. Oversize or malformed
    // properties fail closed rather than using a partial ID or version.
    let mut data = [0u16; 4096];
    let mut bytes = size_of_val(&data) as u32;
    let mut ty = 0;
    // SAFETY: writable aligned UTF-16 buffer, byte count matches capacity.
    let code = unsafe {
        CM_Get_DevNode_PropertyW(node, key, &mut ty, data.as_mut_ptr().cast(), &mut bytes, 0)
    };
    if code == CR_NO_SUCH_VALUE {
        return Ok(None);
    }
    success(code)?;
    if ty != expected || !bytes.is_multiple_of(2) || bytes as usize > size_of_val(&data) {
        return Err(Kind::Query.failure("invalid property type or size"));
    }
    let units = &data[..bytes as usize / 2];
    let suffix: &[u16] = if expected == DEVPROP_TYPE_STRING_LIST {
        &[0, 0]
    } else {
        &[0]
    };
    let value = units
        .strip_suffix(suffix)
        .ok_or_else(|| Kind::Query.failure("unterminated property"))?;
    String::from_utf16(value)
        .map(Some)
        .map_err(|_| Kind::Query.failure("invalid UTF-16"))
}

fn binding(node: u32) -> Result<String, Failure> {
    let required = |key| {
        property(node, key, DEVPROP_TYPE_STRING)?
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Kind::Device.failure("incomplete driver binding"))
    };
    if !required(&DEVPKEY_Device_MatchingDeviceId)?.eq_ignore_ascii_case(ID)
        || !required(&DEVPKEY_Device_DriverInfSection)?.eq_ignore_ascii_case("WinUHid_Win11.NT")
    {
        return Err(Kind::Device.failure("unexpected driver binding"));
    }
    required(&DEVPKEY_Device_DriverVersion)
}

pub(super) fn query() -> Result<Driver, Failure> {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0;
    // SAFETY: fixed terminated filter and valid output count in UTF-16 units.
    success(unsafe { CM_Get_Device_ID_List_SizeW(&mut len, w!("ROOT"), flags) })?;
    if len == 0 || len > 1024 * 1024 {
        return Err(Kind::Query.failure("invalid device list size"));
    }
    let mut ids = vec![0u16; len as usize];
    // SAFETY: matching filter, flags and length. Device churn can return CR_BUFFER_SMALL.
    success(unsafe { CM_Get_Device_ID_ListW(w!("ROOT"), ids.as_mut_ptr(), len, flags) })?;
    let mut found = None;
    for id in ids
        .split_inclusive(|c| *c == 0)
        .take_while(|id| id.len() > 1)
    {
        if id.last() != Some(&0) {
            return Err(Kind::Query.failure("unterminated device ID"));
        }
        let mut node = 0;
        // SAFETY: id includes the terminator in the original live buffer.
        success(unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) })?;
        let Some(ids) = property(node, &DEVPKEY_Device_HardwareIds, DEVPROP_TYPE_STRING_LIST)?
        else {
            continue;
        };
        if !ids.split('\0').any(|s| s.eq_ignore_ascii_case(ID)) {
            continue;
        }
        if found.is_some() {
            return Err(Kind::Device.failure("multiple WinUHid devices"));
        }
        let (mut status, mut problem) = (0, 0);
        // SAFETY: both outputs are writable, node is a local devinst.
        success(unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, node, 0) })?;
        found = Some(Driver {
            status,
            problem,
            version: binding(node)?,
        });
    }
    found.ok_or_else(|| Kind::MissingDriver.failure("Root\\WinUHid absent"))
}
