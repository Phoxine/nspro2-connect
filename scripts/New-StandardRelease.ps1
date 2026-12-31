# Run from the workspace root in an x64 Visual Studio Developer PowerShell.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Test-ReleasePackage.ps1"

function Invoke-Checked {
    param([string]$Command, [string[]]$Arguments)
    & $Command @Arguments
    if ($LASTEXITCODE) { throw "$Command failed with exit code $LASTEXITCODE." }
}

$target = 'x86_64-pc-windows-msvc'
$version = '0.1.0'
if ($env:VSCMD_ARG_TGT_ARCH -cne 'x64') { throw 'Use an x64 Visual Studio Developer PowerShell.' }
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new output directory.' }

$rust = Invoke-Checked rustc '-vV'
if ($rust -cnotcontains "host: $target") { throw "Expected Rust host $target." }
$revision = Invoke-Checked git @('rev-parse','HEAD')
if (Invoke-Checked git @('status','--porcelain')) { throw 'Build from a clean revision.' }
if ($env:GITHUB_ACTIONS -eq 'true' -and ($env:GITHUB_REF -cne "refs/tags/v$version" -or
    $revision -cne $env:GITHUB_SHA)) {
    throw 'Release tag and checked-out revision differ.'
}

$root = (New-Item -ItemType Directory -Path $OutputDirectory).FullName
$package = (New-Item -ItemType Directory -Path (Join-Path $root 'package')).FullName
$evidence = (New-Item -ItemType Directory -Path (Join-Path $root 'evidence')).FullName
$build = Join-Path $root 'build'

$tools = @(
    "Git revision: $revision"
    "Runner image: $env:ImageOS $env:ImageVersion"
    "Visual Studio: $env:VisualStudioVersion"
    "Windows SDK: $env:WindowsSDKVersion"
    $rust
    Invoke-Checked cargo '--version'
    Invoke-Checked cmake '--version'
    foreach ($name in 'cl.exe','link.exe','rc.exe','dumpbin.exe') {
        $tool = Get-Item -LiteralPath (Get-Command $name -CommandType Application | Select-Object -First 1).Source
        "$($tool.FullName) $($tool.VersionInfo.FileVersion)"
    }
)
$tools | Set-Content -LiteralPath (Join-Path $evidence 'toolchain.txt') -Encoding utf8

$features = Invoke-Checked cargo @('tree','--locked','-p','nspro2-connect','--target',$target,
    '--edges','normal,build','--prefix','none','--format','{p}|{f}')
if (@($features | Where-Object { $_ -match '\b(?:offline-bundle|audio-probe)\b' }).Count -or
    @($features | Where-Object { $_ -match '^nspro2-connect v0\.1\.0 \(.*\)\|default,playback$' }).Count -ne 1) {
    throw 'Expected the standard playback configuration at version 0.1.0.'
}
$features | Set-Content -LiteralPath (Join-Path $evidence 'cargo-features.txt') -Encoding utf8

Invoke-Checked cargo @('fetch','--locked','--target',$target)
$notice = & "$PSScriptRoot/New-PlaybackEvidence.ps1" -DistributionReview -StandardRelease
$noticePath = Join-Path $package 'THIRD-PARTY-NOTICES.txt'
Copy-Item -LiteralPath $notice.Path -Destination $noticePath

$savedTargetDir = $env:CARGO_TARGET_DIR
$savedLink = $env:_LINK_
$savedRc = $env:RC
$savedRustcLog = $env:RUSTC_LOG
$savedNotices = $env:NSPRO2_STANDARD_NOTICES
$savedErrorPreference = $ErrorActionPreference
try {
    $env:CARGO_TARGET_DIR = $build
    $env:NSPRO2_STANDARD_NOTICES = $noticePath
    $env:RC = (Get-Command rc.exe -CommandType Application | Select-Object -First 1).Source
    $env:_LINK_ = '/MAP'
    $env:RUSTC_LOG = 'rustc_codegen_ssa::back::link=info'
    # Windows PowerShell can report redirected native stderr as error records.
    $ErrorActionPreference = 'Continue'
    & cargo build --locked --release --target $target -vv *> (Join-Path $evidence 'cargo-build.log')
    if ($LASTEXITCODE) { throw "Release build failed. See $evidence/cargo-build.log." }
} finally {
    $env:CARGO_TARGET_DIR = $savedTargetDir
    $env:_LINK_ = $savedLink
    $env:RC = $savedRc
    $env:RUSTC_LOG = $savedRustcLog
    $env:NSPRO2_STANDARD_NOTICES = $savedNotices
    $ErrorActionPreference = $savedErrorPreference
}

$release = Join-Path $build "$target/release"
$maps = @(Get-ChildItem -LiteralPath $release -Recurse -Filter 'nspro2_connect*.map' -File)
if ($maps.Count -ne 1) { throw 'Expected one MSVC link map for the application.' }
Copy-Item -LiteralPath $maps[0].FullName -Destination (Join-Path $evidence 'application.map')
$exeName = Get-StandardReleaseExecutableName -Version $version
$exe = Join-Path $package $exeName
Copy-Item -LiteralPath (Join-Path $release 'nspro2-connect.exe') -Destination $exe
$pe = Invoke-Checked dumpbin.exe @('/HEADERS','/DEPENDENTS','/IMPORTS',$exe)
if (!($pe -match '8664 machine \(x64\)') -or ($pe -match '(?i)\b(?:winuhid[^\s]*|ViGEmClient)\.dll\b')) {
    throw 'Expected an x64 executable with no virtual controller SDK imports.'
}
$pe | Set-Content -LiteralPath (Join-Path $evidence 'pe-imports.txt') -Encoding utf8
if ((Invoke-Checked $exe '--version') -cne "nspro2-connect $version") { throw 'Unexpected application version.' }

# Latin-1 maps bytes directly to characters for an exact, ordinal byte search.
$bytes = [Text.Encoding]::GetEncoding(28591)
$embedded = $bytes.GetString([IO.File]::ReadAllBytes($exe))
$attachment = $bytes.GetString([IO.File]::ReadAllBytes($noticePath))
if ((Get-FileHash -LiteralPath $noticePath).Hash -cne $notice.SHA256 -or
    $embedded.IndexOf($attachment, [StringComparison]::Ordinal) -lt 0) {
    throw 'The executable must embed the exact reviewed license attachment.'
}
"Verified embedded and attached third-party notices SHA-256: $($notice.SHA256)"
Copy-Item -LiteralPath 'LICENSE' -Destination $package
$hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$exe.sha256", "$hash  $exeName`n", [Text.Encoding]::ASCII)
$null = Test-StandardReleasePackage -Directory $package -Version $version
Get-ChildItem -LiteralPath $package -File | Get-FileHash -Algorithm SHA256 |
    Select-Object @{Name='Name'; Expression={ [IO.Path]::GetFileName($_.Path) }}, Hash |
    Export-Csv -LiteralPath (Join-Path $evidence 'asset-hashes.csv') -NoTypeInformation
"Standard release candidate: $package"
"SHA-256: $hash"
