// Only one complete pair is valid for a given build. Never fall back to a
// second runtime or accept a mixture of the dynamic and static CRT SDKs.
#[cfg(not(feature = "offline-bundle"))]
pub(crate) const SDK: [(&str, &str); 2] = [
    (
        "WinUHid.dll",
        "940B4098AD84CCAD84E69C3DCCB00059AB7F048077310A5E5AF864AFB8ACF93D",
    ),
    (
        "WinUHidDevs.dll",
        "BF4DD03A049D9CFE78134684695CE90E7A20F4573ABDA11DAE5972134A0C85A8",
    ),
];

// 07-B.1 static CRT pair verified in the isolated Windows 11 guest.
#[cfg(feature = "offline-bundle")]
pub(crate) const SDK: [(&str, &str); 2] = [
    (
        "WinUHid.dll",
        "98D8D530FB2A4B4063EAD384D25DE5C9FC6A90BBE8EC051B92D637CC663F30A8",
    ),
    (
        "WinUHidDevs.dll",
        "552CA5EB0B0C0FA63A0CE30DA4E2419360CDB2011BB35660D6EA652F3F756A1C",
    ),
];
