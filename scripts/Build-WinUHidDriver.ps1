# Run from the project root in a trusted x64 VS 2022 developer shell.
# Reuse the reviewed local 26100 WDK headers and libraries.
param([switch]$PassThru)

$ErrorActionPreference = 'Stop'
$build = (Resolve-Path '.\local\wdk-audit\build').Path
$expected = @{
    'WinUHid.c' = '63AD5E339E9AAD7000BED35F79318093B080276DC63C89D5C2D512B1D73EA74E'
    'Public.h' = '4C2C8CC2D5244E2D4AA5373F8EA265338910B1DEF913A0DE97D052C7FF62770A'
    'Trace.h' = '4F2F54B27C3BCA3CF3EA13F277DE02753B2D0A163DEC6CB355C77E6603E8E06E'
    'WinUHid.h' = 'A5AF65CF7A09D56578D16B4C31B9394CCE6900E52833BC71111FACFC58BECAF8'
    'buildflags.h' = '1EC8348EC68AF2B278031304711BCF2D4EE3471B2B04388A90A733B9266B0A33'
    'tools\VhfUm.lib' = 'E857A2D53D30BFAFE110ACCF3DAB8EBD4C86F1F49D6EC5F73AFEF6734E69AA44'
    'tools\WdfDriverStubUm.lib' = '546E8420EF990C4D56D8A1D77058B21F0675423EC3D023DA88DBB561E61F0051'
    'tools\wpprecorderum.lib' = 'D274977C1FBCC16DE8D0AFC4A44F044C088F0B2ADE9B4D9C65E3657315C89E39'
}
foreach ($name in $expected.Keys) {
    if ((Get-FileHash -LiteralPath "$build\$name").Hash -ne $expected[$name]) { throw "Unreviewed $name" }
}
foreach ($tool in 'cl.exe','link.exe') {
    $sig = Get-AuthenticodeSignature (Get-Command $tool -CommandType Application | Select-Object -First 1).Source
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation,') {
        throw "Unverified $tool"
    }
}
$declarations = @'
EVT_WDF_DEVICE_FILE_CREATE WinUHidEvtDeviceFileCreate;
EVT_WDF_FILE_CLOSE WinUHidEvtDeviceFileClose;
EVT_WDF_IO_QUEUE_IO_DEVICE_CONTROL WinUHidEvtIoDeviceControl;
EVT_WDF_IO_QUEUE_IO_WRITE WinUHidEvtIoWrite;
EVT_WDF_OBJECT_CONTEXT_CLEANUP WinUHidEvtDriverContextCleanup;
EVT_WDF_DRIVER_DEVICE_ADD WinUHidEvtDeviceAdd;
'@
$guard = @'
    if (WINUHID_EVENT_TYPE_IS_WRITE(EventType) &&
        (!HidTransferPacket || !HidTransferPacket->reportBuffer ||
         !HidTransferPacket->reportBufferLen)) {
        if (VhfOperationHandle) {
            status = VhfAsyncOperationComplete(VhfOperationHandle, STATUS_INVALID_BUFFER_SIZE);
            WDFVERIFY(NT_SUCCESS(status));
        }
        return;
    }
'@
$copyGuard = @'
        if (opContext->HidTransferPacket.reportBufferLen == 0 ||
            opContext->HidTransferPacket.reportBuffer == NULL) {
            status = STATUS_INVALID_BUFFER_SIZE;
            completeRequest = TRUE;
            goto Exit;
        }
'@
# Insert at reviewed d880a9f3 offsets and pin the resulting source before compilation.
$lines = [Collections.Generic.List[string]]::new()
$lines.AddRange([string[]](Get-Content -LiteralPath "$build\WinUHid.c"))
$lines[430] += [char]10 + ($guard -replace '\r', '')
$lines[376] += [char]10 + ($copyGuard -replace '\r', '')
$lines.Insert(1, ($declarations -replace '\r', ''))
$src = ($lines -join [Environment]::NewLine).Replace('else if (InputBufferLength > MAXUINT16)', 'else if (InputBufferLength == 0 || InputBufferLength > MAXUINT16)')
$src = $src + [Environment]::NewLine
$bytes = [Text.Encoding]::ASCII.GetBytes($src)
if ((Get-FileHash -InputStream ([IO.MemoryStream]::new($bytes))).Hash -ne '4969B377B6A2E3490D1DD04155435AB7D0660A2429BBDD231230F2B89FD49645') {
    throw 'Unexpected patched source'
}
# TraceWPP includes the leaf directory in the trace identity.
$out = New-Item -ItemType Directory -Path "$build\checked-$([guid]::NewGuid())\review"
New-Item -ItemType Directory -Path "$out\package" | Out-Null
foreach ($file in 'Public.h','Trace.h','WinUHid.h','buildflags.h') {
    Copy-Item -LiteralPath "$build\$file" -Destination $out.FullName
}
[IO.File]::WriteAllBytes("$out\WinUHid.c", $bytes)
$includePath = $env:INCLUDE
$libraryPath = $env:LIB
Push-Location $out.FullName
try {
    $sdk = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0'
    $wpp = "$sdk\x64\tracewpp.exe"
    if ((Get-AuthenticodeSignature $wpp).Status -ne 'Valid') { throw 'Unverified TraceWPP' }
    & $wpp "-cfgdir:$sdk\WppConfig\Rev1" -scan:Trace.h -um WinUHid.c
    if ($LASTEXITCODE) { throw 'TraceWPP failed' }
    $env:INCLUDE = "$build\..\headers;$includePath"
    $env:LIB = "$build\tools;$libraryPath"
    $flags = '/nologo /c /O2 /Brepro /W3 /GS /guard:cf /guard:ehcont /MT /FIbuildflags.h /DWPP_MACRO_USE_KM_VERSION_FOR_UM /DENABLE_WPP_RECORDER=1 /DNDEBUG /DUMDF_VERSION_MAJOR=2 /DUMDF_VERSION_MINOR=15 /D_AMD64_ /D_WIN64 /D_WIN32_WINNT=0x0A00'.Split(' ')
    cl.exe @flags /analyze /analyze:only WinUHid.c 2>&1 | Tee-Object analysis.txt
    if ($LASTEXITCODE -or (Select-String -Path analysis.txt -Pattern 'WinUHid\.c\(\d+\).*warning')) {
        throw 'Review driver analysis findings'
    }
    cl.exe @flags /WX WinUHid.c
    if ($LASTEXITCODE) { throw 'Compilation failed' }
    link.exe /nologo /DLL /MACHINE:X64 /DYNAMICBASE /NXCOMPAT /HIGHENTROPYVA /CETCOMPAT /GUARD:CF /GUARD:EHCONT /INCREMENTAL:NO /Brepro /IMPLIB:WinUHidDriver.lib /OUT:package\WinUHidDriver.dll WinUHid.obj WdfDriverStubUm.lib wpprecorderum.lib kernel32.lib advapi32.lib ntdll.lib
    if ($LASTEXITCODE) { throw 'Link failed' }
    $out.FullName
    $hash = (Get-FileHash package\WinUHidDriver.dll).Hash
    $hash
    if ($hash -ne '5EBB45F79DE85BAE098323BC3F0725A50D902A2A56077F81010DFA45DA092EAB') {
        throw 'Output differs from the reviewed driver'
    }
    if ($PassThru) {
        [pscustomobject]@{ DriverDll = (Resolve-Path -LiteralPath 'package\WinUHidDriver.dll').Path }
    }
} finally {
    Pop-Location
    $env:INCLUDE = $includePath
    $env:LIB = $libraryPath
}
