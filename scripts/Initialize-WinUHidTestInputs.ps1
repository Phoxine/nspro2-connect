# Stage inputs for the pinned local-development build. Run from the repository root.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SourceDirectory,
    [Parameter(Mandatory)][string]$WdkPackage,
    [Parameter(Mandatory)][string]$CatalogCab,
    [Parameter(Mandatory)][string]$DevGenCab
)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\WinUHidSigning.ps1"
$source = (Resolve-Path -LiteralPath $SourceDirectory).Path
$wdk = (Resolve-Path -LiteralPath $WdkPackage).Path
$catalog = (Resolve-Path -LiteralPath $CatalogCab).Path
$devgen = (Resolve-Path -LiteralPath $DevGenCab).Path

function Assert-InputHash([string]$Path, [string]$Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "Unexpected SHA-256: $Path"
    }
}

$revision = git -C $source rev-parse HEAD
if ($LASTEXITCODE -or $revision -cne 'd880a9f3a42580ea7f6b96d37201f965feb4b310') {
    throw 'Use a WinUHid checkout at d880a9f3a42580ea7f6b96d37201f965feb4b310.'
}
Assert-InputHash $wdk 'C393D03DFB640B5C92F546B32F6770EF68CD3AAF691956E7D66D8E2C28A1B55E'
Assert-InputHash $catalog '6A7DA7C70761C00442D4AC3202BA3394069946FB25D4C0850EA4C04346CB4D23'
Assert-InputHash $devgen '608BB1B14DE6F1E1BA81A1239FE2A436C67223A20BAF8DD4CD16317457733162'
Assert-WinUHidTool $catalog
Assert-WinUHidTool $devgen

$outputs = 'wdk-audit', 'sdk-d880', 'wdk-official'
foreach ($name in $outputs) {
    if (Test-Path -LiteralPath ".\local\$name") {
        throw "Move the existing local/$name aside before staging fresh inputs."
    }
}
$stage = (New-Item -ItemType Directory -Path ".\local\winuhid-inputs-$([guid]::NewGuid())").FullName
$build = "$stage\wdk-audit\build"
$tools = "$build\tools"
$headers = "$stage\wdk-audit\headers"
$sdk = "$stage\sdk-d880"
$official = "$stage\wdk-official"
$catalogTools = "$official\catalog-tools"
$sdkInclude = "$stage\wdk-audit\WinUHid"
New-Item -ItemType Directory -Path $tools,"$build\package",$headers,$sdk,$catalogTools,$sdkInclude | Out-Null

foreach ($name in 'WinUHid.c','Public.h','Trace.h','WinUHid.h','WinUHidDriver.inf') {
    Copy-Item -LiteralPath "$source\WinUHid Driver\$name" -Destination $build
}
foreach ($name in 'WinUHid.cpp','WinUHid.h','pch.h') {
    Copy-Item -LiteralPath "$source\WinUHid\$name" -Destination "$sdk\WinUHid_$name"
}
foreach ($name in 'WinUHidDevs.cpp','WinUHidXOne.cpp','WinUHidDevs.h','WinUHidXOne.h','pch.h') {
    Copy-Item -LiteralPath "$source\WinUHidDevs\$name" -Destination "$sdk\WinUHidDevs_$name"
}
Assert-InputHash "$sdk\WinUHid_WinUHid.h" '1762701801D34F6FD7A00C0D84F82426A5228C6331B2EE83BE90B8BED5'
Copy-Item -LiteralPath "$sdk\WinUHid_WinUHid.h" -Destination "$sdkInclude\WinUHid.h"
Assert-InputHash "$build\WinUHidDriver.inf" '6DC14A3CDF45E29F824DEDE018BB020DF815F1A871E8868F2587ECA7CA488517'
[IO.File]::WriteAllText(
    "$build\buildflags.h",
    "#define WIN32_NO_STATUS`r`n#include <windows.h>`r`n#undef WIN32_NO_STATUS`r`n",
    [Text.Encoding]::ASCII
)

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($wdk)
try {
    $entries = @{
        'c/Lib/10.0.26100.0/um/x64/VhfUm.lib' = 'VhfUm.lib'
        'c/Lib/wdf/umdf/x64/2.15/WdfDriverStubUm.lib' = 'WdfDriverStubUm.lib'
        'c/Lib/10.0.26100.0/um/x64/wpprecorderum.lib' = 'wpprecorderum.lib'
        'c/bin/10.0.26100.0/x64/stampinf.exe' = 'stampinf.exe'
        'c/tools//10.0.26100.0/x64/infverif.exe' = 'infverif.exe'
        'c/build/10.0.26100.0/bin/x64/infverif.dll' = 'infverif.dll'
    }
    foreach ($entry in $entries.GetEnumerator()) {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry($entry.Key), "$tools\$($entry.Value)")
    }
    foreach ($header in $zip.Entries) {
        if ($header.FullName -cmatch '^c/Include/wdf/umdf/2\.15/[A-Za-z0-9_]+\.h$') {
            [IO.Compression.ZipFileExtensions]::ExtractToFile($header, "$headers\$($header.Name)")
        }
    }
} finally {
    $zip.Dispose()
}

Assert-WinUHidTool "$tools\stampinf.exe"
$inf = "$build\package\WinUHidDriver.inf"
Copy-Item -LiteralPath "$build\WinUHidDriver.inf" -Destination $inf
& "$tools\stampinf.exe" -f $inf -a amd64 -d 12/16/2026 -v 0.1.0.0 -u 2.15.0
if ($LASTEXITCODE) { throw 'StampInf failed.' }
Assert-InputHash $inf '602DC47AD1D9EC5A89B3CF5FF14EF94D4B1024B8F986A1B54C29F143E9F19FCE'

$expand = "$env:SystemRoot\System32\expand.exe"
function Expand-KitFile([string]$Cab, [string]$Entry, [string]$Destination) {
    & $expand "-F:$Entry" $Cab $stage | Out-Null
    if ($LASTEXITCODE) { throw "Could not extract $Entry from the verified CAB." }
    Move-Item -LiteralPath "$stage\$Entry" -Destination $Destination
}
$catalogFiles = @{
    'fil7e16480daf0b7a75a8c1030af709249c' = 'Inf2Cat.exe'
    'fil72cd0c9462e8c8847699f5003867c3ea' = 'Microsoft.UniversalStore.HardwareWorkflow.Cabinets.dll'
    'fild59cef03ce191127c755c5141025767f' = 'Microsoft.UniversalStore.HardwareWorkflow.Catalogs.dll'
    'fil45bef534491ef6353f8384d6793422af' = 'Microsoft.UniversalStore.HardwareWorkflow.InfReader.dll'
    'fila5ab766f31d23bfcc4c4ca362b83e2b4' = 'Microsoft.UniversalStore.HardwareWorkflow.SubmissionBuilder.dll'
    'filb2c8d89f56e543d7c1d20d020d18600c' = 'WindowsProtectedFiles.xml'
}
foreach ($file in $catalogFiles.GetEnumerator()) {
    Expand-KitFile $catalog $file.Key "$catalogTools\$($file.Value)"
}
Copy-Item -LiteralPath $catalog -Destination "$official\1c3f6986ba821501fd034bb4a8ae537b.cab"
Expand-KitFile $devgen 'fil775d379e2dce92e9de581643a1f0a33e' "$official\devgen.exe"
Assert-InputHash "$official\devgen.exe" 'AD37B38853566B750BF4B6CB21EEFE771E567E6CDB9C7A79C716A0E64BD23170'
Assert-WinUHidTool "$official\devgen.exe"

foreach ($name in $outputs) {
    Move-Item -LiteralPath "$stage\$name" -Destination ".\local\$name"
}
Remove-Item -LiteralPath $stage
'Local test inputs are ready. Use the x64 Visual Studio 2022 developer shell for both builds.'
