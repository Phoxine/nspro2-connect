# Run at the workspace root with the locked Cargo archives and pinned Rust toolchain cached.
$ErrorActionPreference = 'Stop'
$result = & "$PSScriptRoot/New-PlaybackEvidence.ps1" -DistributionReview
if ($result.Packages -ne 179 -or
    $result.SHA256 -cne '97FBC220CF62D8BBFAA8CDCEBDD10ADC065A705A6B682FFE35CB9D65C0FAC00A') {
    throw 'Distribution notices differ from the reviewed output.'
}
$notice = [IO.File]::ReadAllText($result.Path)
foreach ($required in @(
    'Copyright 2020 Nonpolynomial Labs LLC.',
    'Copyright (c) 2010-2011 Dmitry Vyukov.',
    'Copyright (c) HarfBuzz developers',
    'Copyright 2025 the Vello Authors and the Parley Authors',
    '--- fonts/egui-icons.txt ---',
    '--- LICENSE-UNICODE ---',
    'Copyright (c) 2021 Google Inc.',
    'https://www.w3.org/TR/2017/CR-uievents-key-20170601/',
    'https://www.w3.org/TR/css-ui-3/#cursor'
)) {
    if (!$notice.Contains($required)) { throw "Missing required source notice: $required" }
}

function Assert-Rejected([string]$Message, [scriptblock]$Generate) {
    try { $null = & $Generate }
    catch {
        if ($_.Exception.Message -notlike $Message) { throw }
        return
    }
    throw "Expected notice generation to fail with $Message"
}

$target = (Resolve-Path -LiteralPath './target').ProviderPath
$fixture = Join-Path $target ('d20-notice-test-' + [guid]::NewGuid())
$scripts = Join-Path $fixture 'scripts'
$licenses = Join-Path $fixture 'resources/licenses'
$upstream = Join-Path $licenses 'upstream'
try {
    $null = New-Item -ItemType Directory -Path $scripts,$upstream -Force
    foreach ($script in 'New-PlaybackEvidence.ps1','Test-ReleasePackage.ps1') {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $script) -Destination $scripts
    }
    Copy-Item -LiteralPath './LICENSE' -Destination $fixture
    foreach ($manifest in 'dependencies.csv','source-credits.csv') {
        Copy-Item -LiteralPath "./resources/licenses/$manifest" -Destination $licenses
    }
    foreach ($file in Get-ChildItem -LiteralPath './resources/licenses/upstream' -File) {
        if ($file.Name -ne 'WinUHid.txt') { Copy-Item -LiteralPath $file.FullName -Destination $upstream }
    }

    $generate = { & "$scripts/New-PlaybackEvidence.ps1" -DistributionReview }
    try { $null = & $generate; throw 'Missing upstream evidence was accepted.' }
    catch {
        if ($_.CategoryInfo.Category -ne 'ObjectNotFound' -or
            $_.CategoryInfo.TargetName -notlike '*WinUHid.txt') { throw }
    }
    $tampered = Join-Path $upstream 'WinUHid.txt'
    [IO.File]::WriteAllText($tampered, 'Changed evidence')
    Assert-Rejected 'Recheck https://raw.githubusercontent.com/lurebat/WinUHid/*' $generate

    $lock = (Get-Content -LiteralPath './Cargo.lock' -Raw).Replace('version = "0.7.9"', 'version = "0.7.10"')
    [IO.File]::WriteAllText((Join-Path $fixture 'Cargo.lock'), $lock)
    Push-Location -LiteralPath $fixture
    try { Assert-Rejected 'Unreviewed distribution input: Cargo.lock' $generate }
    finally { Pop-Location }

    if ((Get-FileHash -LiteralPath $result.Path).Hash -cne $result.SHA256) {
        throw 'Rejected evidence changed the existing review output.'
    }
} finally {
    if (Test-Path -LiteralPath $fixture) {
        $resolved = (Resolve-Path -LiteralPath $fixture).ProviderPath
        if (!$resolved.StartsWith("$target\", [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Unexpected notice test fixture path.'
        }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
$result
