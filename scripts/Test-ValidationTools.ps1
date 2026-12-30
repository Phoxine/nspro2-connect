# Load Measure-Session, Measure-FrameLatency and Test-ReleasePackage first.
function Test-ValidationTools {
    [CmdletBinding()]
    param()
    $ErrorActionPreference = 'Stop'
    function Assert-Rejected([scriptblock]$Action) {
        try { $null = & $Action } catch { return }
        throw 'Invalid fixture was accepted.'
    }

    $members = foreach ($name in 'nspro2-connect','nspro2-core','nspro2-windows') {
        [pscustomobject]@{
            id=$name; name=$name; version='0.1.0'; source=$null
            manifest_path=(Join-Path $PWD "crates/$name/Cargo.toml")
        }
    }
    $metadata = @{packages=$members; workspace_members=$members.id}
    $packages = @(
        foreach ($member in $members) {
            "$($member.name) v0.1.0 ($([IO.Path]::GetDirectoryName($member.manifest_path)))|"
        }
        'nspro2-core v0.1.0|MIT'
        'nspro2-windows v1.0.0 (https://example.invalid/repo)|ISC'
    )
    $inventory = @(ConvertFrom-PlaybackTree -Metadata $metadata -Packages $packages)
    if ($inventory.Count -ne 2 -or 'nspro2-core v0.1.0' -cnotin $inventory.Package -or
        'nspro2-windows v1.0.0' -cnotin $inventory.Package) { throw 'Workspace inventory mismatch.' }

    $root = Join-Path ([IO.Path]::GetTempPath()) ("nspro2-check-" + [guid]::NewGuid())
    $stage = Join-Path $root 'stage'
    $null = New-Item -ItemType Directory -Path $stage -Force
    $path = Join-Path $root 'fixture.csv'
    try {
        @(
            'Scenario,ProcessId,Round,Window,Utc,ElapsedSeconds,CpuPercent,WorkingSetBytes,PrivateBytes,Handles,Threads,GdiObjects,UserObjects,GpuPeakEnginePercent'
            'test,42,1,1,2026-01-01T00:00:01Z,1,2,100,50,9,1,2,3,NA'
            'test,42,1,1,2026-01-01T00:00:03Z,3,10,125,65,10,1,2,3,0'
        ) | Set-Content -LiteralPath $path -Encoding ASCII
        $rows = @(Measure-ResourceWindows -Path $path -DurationSeconds 301 -Rounds 1)
        if ($rows.Count -ne 16 -or $rows[0].Average -ne 6 -or $rows[0].P95 -ne 10 -or
            $rows[0].Gaps -ne 1 -or $rows[1].EndMinusInitial -ne 25 -or !$rows[1].AboveInitial -or
            $rows[7].Valid -ne 1 -or $null -ne $rows[7].Delta -or $rows[8].Missing -ne 1) {
            throw 'Resource window mismatch.'
        }
        Add-Content -LiteralPath $path -Encoding ASCII -Value 'other,99,1,1,2026-01-01T00:00:04Z,4,2,100,50,9,1,2,3,0'
        Assert-Rejected { Measure-ResourceWindows -Path $path }
        @('AudioWindow,2,15000,1920,2,0,1','AudioWindow,3,6,960,0,4,0') | Set-Content -LiteralPath $path -Encoding ASCII
        $audio = @(Measure-AudioWindows -Path $path)
        if ($audio.Count -ne 2 -or $audio[0].MissingWindows -ne 1 -or $audio[0].PeakMs -ne 40 -or
            $audio[1].PeakChange -ne -960 -or !$audio[1].Partial) { throw 'Audio mismatch.' }
        Add-Content -LiteralPath $path -Encoding ASCII -Value 'AudioWindow,1,20,2000,0,0,0'
        Assert-Rejected { Measure-AudioWindows -Path $path }

        @('Trial,PressFrame,ResponseFrame','a,7,11','b,12,12','c,15,16') | Set-Content -LiteralPath $path -Encoding ASCII
        $latency = Measure-FrameLatency -Path $path -FramesPerSecond 200
        if ($latency.P50Ms -ne 5 -or $latency.P95Ms -ne 20 -or $latency.P99Ms -ne 20 -or
            $latency.MaximumMs -ne 20 -or $latency.ResolutionMs -ne 5) { throw 'Latency mismatch.' }
        Add-Content -LiteralPath $path -Encoding ASCII -Value 'd,9,8'
        Assert-Rejected { Measure-FrameLatency -Path $path -FramesPerSecond 200 }

        $roles = @{'nspro2-connect.exe'='Application'; 'README.md'='Instructions'; 'THIRD-PARTY-NOTICES.txt'='Notices'; 'dependencies.csv'='Inventory'}
        $manifest = foreach ($name in $roles.Keys) {
            $file = Join-Path $stage $name
            @('Package,License,Reviewed,Evidence','fixture v1,MIT,yes,LICENSE') | Set-Content -LiteralPath $file -Encoding ASCII
            [pscustomobject]@{Name=$name; Role=$roles[$name]; Version='1'; SHA256=(Get-FileHash -LiteralPath $file).Hash}
        }
        $manifest | Export-Csv -LiteralPath $path -NoTypeInformation
        $tree = @([pscustomobject]@{Package='fixture v1'; License='MIT'})
        Assert-Rejected { Test-ReleasePackage -Directory $stage -Manifest $path -Version '1' -Dependencies @([pscustomobject]@{Package='missing v1'; License='MIT'}) }
        if (@(Test-ReleasePackage -Directory $stage -Manifest $path -Version '1' -Dependencies $tree).Count -ne 4) { throw 'Package mismatch.' }
        Assert-Rejected { Test-ReleasePackage -Directory $stage -Manifest $path -Version '2' -Dependencies $tree }
        $check = { Test-ReleasePackage -Directory $stage -Manifest $path -Version '1' -Dependencies $tree }
        $baseline = [pscustomobject]@{Package='fixture v1'; License='MIT'; Reviewed='yes'; Evidence='LICENSE'}
        $checkBaseline = { Test-ReleasePackage -Directory $stage -Manifest $path -Version '1' -Dependencies @($baseline) }
        $null = & $checkBaseline
        $baseline.Reviewed = 'no'
        Assert-Rejected $checkBaseline
        $baseline.Reviewed = 'yes'
        $baseline.Evidence = 'OTHER'
        Assert-Rejected $checkBaseline
        $extra = Join-Path $stage 'extra.txt'
        'extra' | Set-Content -LiteralPath $extra
        Assert-Rejected $check
        [IO.File]::Delete($extra)
        $csv = Join-Path $stage 'dependencies.csv'
        $entry = $manifest | Where-Object Role -eq 'Inventory'
        foreach ($row in 'fixture v2,MIT,yes,LICENSE','fixture v1,ISC,yes,LICENSE','fixture v1,MIT,no,LICENSE',
            'fixture v1,MIT,yes,',"fixture v1,MIT,yes,LICENSE`nextra v1,MIT,yes,LICENSE",
            "fixture v1,MIT,yes,LICENSE`nfixture v1,MIT,yes,LICENSE") {
            # Refresh the trusted hash so the test reaches inventory validation.
            @('Package,License,Reviewed,Evidence',$row) | Set-Content -LiteralPath $csv -Encoding ASCII
            $entry.SHA256 = (Get-FileHash -LiteralPath $csv).Hash
            $manifest | Export-Csv -LiteralPath $path -NoTypeInformation
            Assert-Rejected $check
        }
        @('Package,License,Reviewed,Evidence','fixture v1,MIT,yes,LICENSE') | Set-Content -LiteralPath $csv -Encoding ASCII
        $entry.SHA256 = (Get-FileHash -LiteralPath $csv).Hash
        $manifest | Export-Csv -LiteralPath $path -NoTypeInformation
        $null = & $check
        [IO.File]::Delete($csv)
        Assert-Rejected $check
        [IO.File]::Copy((Join-Path $stage 'README.md'), $csv)
        $null = & $check
        Add-Content -LiteralPath (Join-Path $stage 'README.md') -Value 'changed'
        Assert-Rejected { Test-ReleasePackage -Directory $stage -Manifest $path -Version '1' -Dependencies $tree }
        'Validation tool fixtures passed.'
    } finally {
        # Only the known files in this newly created private fixture directory.
        foreach ($name in 'nspro2-connect.exe','README.md','THIRD-PARTY-NOTICES.txt','dependencies.csv','extra.txt') {
            [IO.File]::Delete((Join-Path $stage $name))
        }
        [IO.File]::Delete($path)
        [IO.Directory]::Delete($stage)
        [IO.Directory]::Delete($root)
    }
}
