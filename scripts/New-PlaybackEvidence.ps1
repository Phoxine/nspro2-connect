# Run from the trusted project root with Windows PowerShell 5.1 or newer.
[CmdletBinding()]
param(
    # Retain the existing command line for distribution checks.
    [switch]$DistributionReview,
    [switch]$StandardRelease
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Test-ReleasePackage.ps1"
if (!$DistributionReview) { throw 'Use -DistributionReview to verify the checked-in license evidence.' }
$utf8 = [Text.UTF8Encoding]::new($false, $true)
$out = if ($StandardRelease) { 'target/standard-notices' } else { 'target/d20-notices' }
$features = if ($StandardRelease) { 'playback' } else { 'offline-bundle' }
$evidence = Join-Path $PSScriptRoot '../resources/licenses'
$review = Join-Path $evidence 'dependencies.csv'
$creditsPath = Join-Path $evidence 'source-credits.csv'
$creditPattern = '(?im)^\s*(?://|/\*|\*)\s*(Copyright\s*(?:\(c\)|\u00A9|\d)[^\r\n]+)'
foreach ($entry in @(
    @{Path='Cargo.lock'; Hash='11D3FB3FF3A61D0E5B78608C8904C868EF157B57E68171C0859C302C88CB08F8'},
    @{Path=$review; Hash='391A5B41930873BE793DADA3481CD0E76DA42E68BCB2F04F13F92165ADC1EDA9'},
    @{Path=$creditsPath; Hash='59C6F67143DB8ED82347CB56E1A63B777DE73344D34322D8130B9D477E9BBF42'}
)) {
    $body = [IO.File]::ReadAllText((Get-Item -LiteralPath $entry.Path).FullName, $utf8)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $digest = [BitConverter]::ToString($sha.ComputeHash($utf8.GetBytes($body.Replace("`r`n", "`n")))).Replace('-', '')
    } finally { $sha.Dispose() }
    if ($digest -cne $entry.Hash) { throw "Unreviewed distribution input: $($entry.Path)" }
}
$credits = Import-Csv -LiteralPath $creditsPath | Group-Object -Property Package -AsHashTable -AsString
$rows = @(Import-Csv -LiteralPath $review)
$tree = @(Get-PlaybackDependencies -Features $features)
if ($StandardRelease) {
    $rows = @($rows | Where-Object Package -cin $tree.Package)
}
if ($rows.Count -ne $tree.Count -or (Compare-Object $tree $rows -Property Package,License -CaseSensitive)) {
    throw 'Playback versions or licenses changed. Recheck the evidence before packaging.'
}

$all = (Get-PlaybackDependencies -Features $features -Edges 'normal,build').Package
$metadata = cargo metadata --locked --offline --features "nspro2-connect/$features" --filter-platform x86_64-pc-windows-msvc --format-version 1
if ($LASTEXITCODE) { throw 'Could not read locked metadata.' }
$crates = @{}
foreach ($pkg in ($metadata | ConvertFrom-Json).packages) {
    $crates["$($pkg.name) v$($pkg.version)"] = $pkg
}
$hashes = @{}
$source = 'registry+https://github.com/rust-lang/crates.io-index'
$pattern = 'name = "([^"]+)"\s+version = "([^"]+)"\s+source = "([^"]+)"\s+checksum = "([0-9a-f]{64})"'
foreach ($match in [regex]::Matches((Get-Content Cargo.lock -Raw), $pattern)) {
    if ($match.Groups[3].Value -ceq $source) {
        $hashes["$($match.Groups[1]) v$($match.Groups[2])"] = $match.Groups[4].Value
    }
}
$archives = @{}
foreach ($name in $all) {
    $pkg = $crates[$name]
    if ($pkg.source -cne $source -or !$hashes[$name]) { throw "Unreviewed source for $name" }
    $dir = (Get-Item -LiteralPath $pkg.manifest_path).Directory
    $archive = Join-Path $dir.Parent.Parent.Parent.FullName "cache/$($dir.Parent.Name)/$($dir.Name).crate"
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hashes[$name]) {
        throw "Cargo.lock checksum mismatch for $name"
    }
    $archives[$name] = $archive
}

# Stream files from checked .crate archives without extracting or executing them.
function Read-CrateArchiveText([string]$Name, [string]$Selection) {
    $info = [Diagnostics.ProcessStartInfo]::new("$env:SystemRoot/System32/tar.exe", "-xOf `"$($archives[$Name])`" $Selection")
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.StandardOutputEncoding = $utf8
    $proc = [Diagnostics.Process]::Start($info)
    try {
        $body = $proc.StandardOutput.ReadToEnd()
        $proc.WaitForExit()
        if ($proc.ExitCode -or [string]::IsNullOrWhiteSpace($body)) { throw "Missing evidence in ${Name}: $Selection" }
        $body
    } finally { $proc.Dispose() }
}

function Read-CrateText([string]$Name, [string]$File) {
    if ($File -cnotmatch '^[A-Za-z0-9._/-]+$' -or $File.Contains('..')) { throw 'Invalid evidence path.' }
    $member = $Name.Replace(' v','-') + '/' + $File
    Read-CrateArchiveText $Name "`"$member`""
}

function Read-W3cSourceNotice([string]$Name, [string]$File) {
    $sourceFile = Read-CrateText $Name $File
    if ($sourceFile -cnotmatch '(?ms)^(// This file contains .*?^// -+ END OF W3C SHORT NOTICE[^\r\n]*(?:\r?\n// -+)?)(?:\r?\n|$)' -or
        !$Matches[1].Contains('END OF W3C LICENSE')) {
        throw "Missing W3C license or short notice in $Name/$File"
    }
    "--- $File W3C notices ---"
    $Matches[1]
}

function Read-SourceLicenseBlocks([string]$Name, [string]$Selection) {
    # Include dormant source variants until a final link map is available.
    $body = Read-CrateArchiveText $Name $Selection
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($block in [regex]::Matches($body, '/\*[^*]*(?:\*(?!/)[^*]*)*\*/')) {
        $comment = $block.Value
        if ($comment -match '(?im)^\s*(?:/\*|\*)?\s*(?://\s*)?(?:(?:\(c\)\s+)?Copyright\s*(?:\(c\)|\d|\u00A9)|Redistribution and use|Permission is hereby granted|SPDX-License-Identifier)' -and
            $seen.Add($comment)) {
            $comment
        }
    }
    if (!$seen.Count) { throw "Missing source notices for $Name." }
}

$upstream = @{
    'clipboard-win' = @('DoumanAsh/clipboard-win','a71229f8eab05000491982a0e6b4b3e66b3e0c6c','LICENSE','C9BFF75738922193E67FA726FA225535870D2AA1059F91452C411736284AD566')
    'profiling' = @('aclysma/profiling','8271551172eb6fa4cba47369aedd93790c623df9','LICENSE-MIT','C8167FDEEED46D3F244D3F85C5BF998CE889343691C32BE2C61A8BC4B5C08333')
    'egui' = @('emilk/egui','65cb282a198d2dd72b6ca2346cc73eba45b7a830','LICENSE-MIT','95CA92F5F8EA5231F1580B3A2A799E8260AF3114B900E1DEF5355A7F44BCF60C')
    'accesskit' = @('AccessKit/accesskit','a55d3e1a18bb9ef0e4bccc9083fb13c3e0ad8969','LICENSE-MIT','23F18E03DC49DF91622FE2A76176497404E46CED8A715D9D2B67A7446571CCA3')
    'accesskit-chromium' = @('AccessKit/accesskit','a55d3e1a18bb9ef0e4bccc9083fb13c3e0ad8969','LICENSE.chromium','845022E0C1DB1ABB41A6BA4CD3C4B674EC290F3359D9D3C78AE558D4C0ED9308')
    'WinUHid' = @('lurebat/WinUHid','d880a9f3a42580ea7f6b96d37201f965feb4b310','LICENSE','89A57A9A583A1A54000016FB9C5322C6B0A9C0A8136E21A3C8C2BB18992C3A62')
}
function Read-UpstreamLicense([string]$Id) {
    $repo,$rev,$file,$hash = $upstream[$Id]
    $url = "https://raw.githubusercontent.com/$repo/$rev/$file"
    $path = Join-Path $evidence "upstream/$Id.txt"
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hash) { throw "Recheck $url" }
    $url
    Get-Content -LiteralPath $path -Encoding UTF8 -Raw
}

$notice = @(
    if ($StandardRelease) {
        'NSPro2 Connect | Windows x64 standard build notices'
    } else {
        'NSPro2 Connect | Windows x64 distribution review'
        'Review only. The Microsoft runtime and driver redistribution review is open.'
    }
    '===== NSPro2 Connect original work ====='
    Get-Content -LiteralPath (Join-Path $PSScriptRoot '../LICENSE') -Raw -Encoding UTF8
    '===== Third-party notices ====='
    'Cargo normal dependencies (including procedural macros). Package versions follow.'
    'Opus patent terms and disclosures: https://opus-codec.org/license/'
    'Opus 1.6.1 is bundled through opusic-sys. See opus/COPYING below.'
    'Hack-Regular.ttf: Copyright (c) 2018 Source Foundry Authors / Copyright (c) 2003 by Bitstream, Inc. All Rights Reserved.'
    'NotoEmoji-Regular.ttf: Copyright 2013 Google Inc. All Rights Reserved.'
    'Ubuntu-Light.ttf: Copyright 2011 Canonical Ltd.  Licensed under the Ubuntu Font Licence 1.0'
    'emoji-icon-font.ttf: See John Slegers license below.'
    'Additional source notices from the reviewed crates:'
    'arrayvec: Copyright 2012-2016 The Rust Project Developers. See http://rust-lang.org/COPYRIGHT.'
    'color: Copyright 2024 the Color Authors'
    'fearless_simd: Copyright 2024, 2025 the Fearless_SIMD Authors'
    'kurbo: Copyright 2018-2026 the Kurbo Authors'
    'linebender_resource_handle: Copyright 2022, 2024 the Raw Resource Handle Authors'
    'peniko: Copyright 2022, 2024 the Peniko Authors'
    'polycool: Copyright 2025 the Kurbo Authors'
    'vello_common: Copyright 2024, 2025 the Vello Authors'
    'vello_cpu: Copyright 2025, 2026 the Vello Authors'
    foreach ($row in $rows) {
        $name = $row.Package
        if ($row.Source -cne $source -or $row.SHA256 -cne $hashes[$name] -or
            $row.Reviewed -cne 'yes' -or [string]::IsNullOrWhiteSpace($row.Evidence)) {
            throw "Review required for $name"
        }
        "===== $name | $($row.License) | evidence reviewed: $($row.Reviewed) ====="
        if ($name -eq 'clipboard-win v5.5.0') { 'Author per Cargo.toml: Douman' }
        if ($name -eq 'accesskit v0.24.1') {
            # The upstream MIT text omits the notices in lib.rs and geometry.rs.
            'Copyright 2021 The AccessKit Authors. All rights reserved.'
            'Copyright 2023 The AccessKit Authors. All rights reserved.'
            'Derived from kurbo. Copyright 2018 The kurbo Authors.'
            "Derived from Chromium's accessibility abstraction. Copyright 2018 The Chromium Authors. All rights reserved."
        }
        if ($name -eq 'self_cell v1.3.0') { 'License selected: Apache-2.0' }
        foreach ($file in $row.Evidence.Split(' ')) {
            "--- $file ---"
            if ($file -cmatch '^upstream/([a-z-]+)\.txt$') {
                $id = $Matches[1]
                $vcs = Read-CrateText $name '.cargo_vcs_info.json' | ConvertFrom-Json
                if ($vcs.git.sha1 -cne $upstream[$id][1]) { throw "Review upstream revision for $name" }
                Read-UpstreamLicense $id
            } else {
                Read-CrateText $name $file
            }
        }
        if ($credits.ContainsKey($name)) {
            $seenCredits = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            '--- Additional source attributions ---'
            foreach ($credit in $credits[$name]) {
                $sourceFile = Read-CrateText $name $credit.File
                $sourceCredits = [regex]::Matches($sourceFile, $creditPattern)
                if (!$sourceCredits.Count) { throw "Missing attribution in $name/$($credit.File)." }
                foreach ($match in $sourceCredits) {
                    $line = $match.Groups[1].Value.Trim()
                    if ($seenCredits.Add($line)) { $line }
                }
            }
        }
        if ($name -ceq 'btleplug v0.13.7') {
            foreach ($file in 'src/winrtble/adapter.rs','src/common/util.rs') {
                $btHeader = Read-CrateText $name $file
                if ($btHeader -cnotmatch '(?m)^// (Copyright 2020 Nonpolynomial[^\r\n]+)') {
                    throw "Missing btleplug copyright in $file."
                }
                "--- $file attribution ---"
                $Matches[1]
            }
        }
        if ($name -ceq 'cursor-icon v1.2.0') { Read-W3cSourceNotice $name 'src/lib.rs' }
        if ($name -ceq 'winit v0.30.13') { Read-W3cSourceNotice $name 'src/keyboard.rs' }
        if ($name -cin 'moxcms v0.8.2','pxfm v0.2.2') {
            '--- Rust source license blocks (identical comments listed once) ---'
            $member = $name.Replace(' v', '-')
            Read-SourceLicenseBlocks $name "--include `"$member/src/*.rs`""
        }
        if ($name -ceq 'futures-channel v0.3.34') {
            '--- src/mpsc/queue.rs notice ---'
            $queue = Read-CrateText $name 'src/mpsc/queue.rs'
            if ($queue -cnotmatch '(?s)\A(/\* Copyright.*?\*/)') { throw 'Missing queue.rs notice.' }
            $Matches[1]
        }
        if ($name -ceq 'memoffset v0.9.1') {
            '--- src/raw_field.rs notice ---'
            $rawField = Read-CrateText $name 'src/raw_field.rs'
            if ($rawField -cnotmatch '\A((?://(?![/!])[^\r\n]*\r?\n)+)') {
                throw 'Missing raw_field.rs notice.'
            }
            $Matches[1]
        }
        if ($name -ceq 'opusic-sys v0.7.9') {
            '--- Opus 1.6.1 C and header notices (identical comments listed once) ---'
            $member = 'opusic-sys-0.7.9/opus'
            Read-SourceLicenseBlocks $name "--include `"$member/*.c`" --include `"$member/*.h`""
        }
    }
    '===== Generated glutin EGL and WGL bindings ====='
    'gl_generator 0.14.0: Copyright 2015 Brendan Zabarauskas and the gl-rs developers (Apache-2.0).'
    'khronos_api 3.1.0 WGL registry: Copyright (c) 2013-2018 The Khronos Group Inc. (Apache-2.0).'
    'The Apache-2.0 text is included above. EGL registry terms follow.'
    $egl = Read-CrateText 'khronos_api v3.1.0' 'api_egl/api/egl.xml'
    if ($egl -cnotmatch '(?s)<!--\s*(Copyright .*?)-->') { throw 'Review Khronos EGL terms.' }
    $Matches[1].Trim()
    if (!$StandardRelease) {
        '===== WinUHid (driver and modified SDK under review) ====='
        Read-UpstreamLicense 'WinUHid'
    }
    '===== Rust standard library (upstream HTML notices as plain text) ====='
    $sysroot = rustc --print sysroot
    if ($LASTEXITCODE) { throw 'Could not locate Rust notices.' }
    $rustNotice = "$sysroot/share/doc/rust/COPYRIGHT-library.html"
    if ((Get-FileHash -LiteralPath $rustNotice -Algorithm SHA256).Hash -cne
        '626556344C12679D7CAB2C1AA2CE80DE01937B62C2C88C62F0650A469BE18799') {
        throw 'Unreviewed Rust library notices.'
    }
    Get-Content -LiteralPath $rustNotice -Raw -Encoding UTF8
)
$directory = New-Item -ItemType Directory -Force $out
$path = Join-Path $directory.FullName 'THIRD-PARTY-NOTICES.txt'
$body = ($notice -join "`n").Replace("`r`n", "`n") + "`n"
[IO.File]::WriteAllText($path, $body, $utf8)
[pscustomobject]@{Path=$path; SHA256=(Get-FileHash -LiteralPath $path).Hash; Packages=$rows.Count}
