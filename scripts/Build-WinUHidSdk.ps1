# Run from the repository root in an x64 VS 2022 developer shell.
param([switch]$PassThru)

$ErrorActionPreference = 'Stop'
foreach ($tool in 'cl.exe','link.exe','dumpbin.exe') {
    $sig = Get-AuthenticodeSignature -LiteralPath (Get-Command $tool -CommandType Application | Select-Object -First 1).Source
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation,') {
        throw "Unverified compiler tool $tool"
    }
}

# Git d880a9f3, only the core and Xbox One preset. Never run the upstream build.
$inputs = @{
    'WinUHidDevs_WinUHidDevs.cpp' = '23C49E7011D95853C36C844A6A19AF4EDEAFFD80A09B0FA2B3C5B246815D397A'
    'WinUHidDevs_WinUHidXOne.cpp' = '9CE2C5222484D9E941C4AECF8AD5C3018F0DB715AC11D79D99190B64EF79E9EB'
    'WinUHid_WinUHid.cpp' = '2FF5BA793FE7991CA5954B8B45754F2AC1535E43367C45DEE7BD68A8AF430E2E'
    'WinUHidDevs_pch.h' = 'FD99F204B037A695A284BB9CBD6B1D0D5447C9E6CEF6BBC7757685A7128618C1'
    'WinUHidDevs_WinUHidDevs.h' = 'FE76382D177E77D600C76DD71A242B779899821F8535B49BECE2EA309476647E'
    'WinUHidDevs_WinUHidXOne.h' = '9E138B5CF274CA4C3BF76C0F2B15EFD87EF2A3F4821D0EA86B1FF26AEB890E47'
    'WinUHid_pch.h' = '95E406B3C39E354102E949BC7B7978B552908F8A84699E0BDC4FFCEBD4DE3261'
    'WinUHid_WinUHid.h' = '1762701801D34F6FD7A00C0A943C0D84F82426A5228C6331B2EE83BE90B8BED5'
    'WinUHid Driver_Public.h' = '4C2C8CC2D5244E2D4AA5373F8EA265338910B1DEF913A0DE97D052C7FF62770A'
}
$out = New-Item -ItemType Directory -Path ".\local\xone-$([guid]::NewGuid())"
foreach ($folder in 'WinUHid','WinUHidDevs','WinUHid Driver') {
    New-Item -ItemType Directory -Path "$out\$folder" | Out-Null
}
foreach ($name in $inputs.Keys) {
    $src = if ($name -eq 'WinUHid Driver_Public.h') { '.\local\wdk-audit\build\Public.h' } else { ".\local\sdk-d880\$name" }
    $dest = Join-Path $out ($name.Replace('_','\'))
    Copy-Item -LiteralPath $src -Destination $dest
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $inputs[$name]) { throw "Unexpected $name" }
}
Copy-Item -LiteralPath '.\scripts\test-winuhid-rumble.cpp' -Destination $out.FullName
Push-Location $out.FullName
try {
    # Synchronize stop with ResetEvent to avoid losing the shutdown wakeup.
    # Drain SDK callbacks before closing the event they signal.
    $file = 'WinUHidDevs\WinUHidXOne.cpp'
    $cpp = Get-Content $file -Raw
    $cpp = $cpp.Replace('BOOL Stopping;', 'volatile LONG Stopping;').Replace(
        'device->Stopping', 'InterlockedCompareExchange(&device->Stopping, 0, 0)').Replace(
        'Gamepad->Stopping = TRUE;', 'AcquireSRWLockExclusive(&Gamepad->Lock);
    InterlockedExchange(&Gamepad->Stopping, TRUE);
    ReleaseSRWLockExclusive(&Gamepad->Lock);').Replace(
        'XONE_OUTPUT_REPORT outputReport = device->RumbleState;', 'if (device->Stopping) {
            ReleaseSRWLockShared(&device->Lock);
            break;
        }
        XONE_OUTPUT_REPORT outputReport = device->RumbleState;')
    $cpp = $cpp -replace 'if \(Gamepad->Device\) \{\s*WinUHidDestroyDevice\(Gamepad->Device\);\s*\}', ''
    $cpp = $cpp.Replace(
        'if (Gamepad->RumbleUpdatedEvent) {', 'if (Gamepad->Device) WinUHidDestroyDevice(Gamepad->Device);
    if (Gamepad->RumbleUpdatedEvent) {')
    if ($cpp.IndexOf('WinUHidDestroyDevice(Gamepad->Device);') -lt 0 -or
        $cpp.LastIndexOf('WinUHidDestroyDevice(Gamepad->Device);') -gt $cpp.IndexOf('CloseHandle(Gamepad->RumbleUpdatedEvent);')) {
        throw 'Unexpected teardown order'
    }
    $cpp | Set-Content $file -Encoding Ascii
    @'
#include "WinUHidDevs/pch.h"
#include "WinUHidDevs/WinUHidXOne.h"
#include <type_traits>
static_assert(sizeof(WINUHID_XONE_INPUT_REPORT)==17);
static_assert(offsetof(WINUHID_XONE_INPUT_REPORT,BatteryLevel)==16);
static_assert(std::is_same_v<WINUHID_XONE_FF_CB,void(void*,unsigned char,unsigned char,unsigned char,unsigned char)>);
'@ | Set-Content abi.cpp -Encoding Ascii
    $flags = '/nologo /std:c++20 /O2 /W3 /WX /GS /guard:cf /guard:ehcont /Brepro /EHsc /MD /DWINUHID_EXPORTS /DUNICODE /D_UNICODE /DNDEBUG /LD'.Split(' ')
    $link = '/link /DYNAMICBASE /NXCOMPAT /HIGHENTROPYVA /CETCOMPAT /GUARD:CF /GUARD:EHCONT /INCREMENTAL:NO /Brepro'.Split(' ')
    cl.exe @flags WinUHid\WinUHid.cpp @link /OUT:WinUHid.dll
    if ($LASTEXITCODE) { throw 'Core SDK build failed' }
    cl.exe @flags WinUHidDevs\WinUHidDevs.cpp WinUHidDevs\WinUHidXOne.cpp abi.cpp WinUHid.lib @link /OUT:WinUHidDevs.dll
    if ($LASTEXITCODE) { throw 'Xbox preset build failed' }
    dumpbin.exe /dependents /exports WinUHid.dll WinUHidDevs.dll | Select-String 'XOne|\.dll'
    if ($LASTEXITCODE) { throw 'SDK inspection failed' }
    cl.exe /nologo /std:c++20 /W3 /WX /O2 /guard:cf /MD /DWINUHID_EXPORTS /DUNICODE /D_UNICODE /EHsc test-winuhid-rumble.cpp WinUHidDevs\WinUHidDevs.cpp WinUHid.lib
    if ($LASTEXITCODE) { throw 'Shutdown test compilation failed' }
    $test = Start-Process -FilePath "$out\test-winuhid-rumble.exe" -WorkingDirectory $out.FullName -WindowStyle Hidden -PassThru -RedirectStandardOutput "$out\test.txt"
    if (!$test.WaitForExit(10000)) {
        $test.Kill()
        throw 'Shutdown test timed out'
    }
    $test.WaitForExit()
    if ($test.ExitCode) { throw 'Shutdown test failed' }
    Get-Content test.txt
    $out.FullName
    Get-FileHash *.dll | ForEach-Object { "$($_.Hash) $(Split-Path $_.Path -Leaf)" }
    if ($PassThru) {
        # Keep these hashes in sync with the standard pair in nspro2-windows/src/virtual_gamepad/sdk/pins.rs.
        $reviewed = @{
            'WinUHid.dll' = '940B4098AD84CCAD84E69C3DCCB00059AB7F048077310A5E5AF864AFB8ACF93D'
            'WinUHidDevs.dll' = 'BF4DD03A049D9CFE78134684695CE90E7A20F4573ABDA11DAE5972134A0C85A8'
        }
        foreach ($dll in $reviewed.Keys) {
            if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -ne $reviewed[$dll]) {
                throw "Output differs from the reviewed standard SDK: $dll"
            }
        }
        [pscustomobject]@{ SdkDirectory = $out.FullName }
    }
} finally {
    Pop-Location
}
