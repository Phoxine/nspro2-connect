# Sample one Windows process at 1 Hz. See docs/testing.md for the run protocol.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateRange(1, 2147483647)][int]$ProcessId,
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$')][string]$Scenario,
    [ValidateRange(0, 3600)][int]$WarmupSeconds = 60,
    [ValidateRange(1, 86400)][int]$DurationSeconds = 300,
    [ValidateRange(1, 100)][int]$Rounds = 3
)

$ErrorActionPreference = 'Stop'
$process = Get-Process -Id $ProcessId
$guiAvailable = $true
try {
    if (-not ('NsproGuiCounters' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class NsproGuiCounters {
    // The caller keeps the Process alive and owns the handle throughout the call.
    [DllImport("kernel32.dll")]
    private static extern void SetLastError(uint error);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint GetGuiResources(IntPtr process, uint flags);
    public static object Count(IntPtr process, uint flags) {
        SetLastError(0);
        uint count = GetGuiResources(process, flags);
        if (count == 0 && Marshal.GetLastWin32Error() != 0) return "NA";
        return count;
    }
}
'@
    }
} catch {
    $guiAvailable = $false
    Write-Warning 'GUI counters unavailable.'
}

function Get-BusiestGpuPercent {
    try {
        $engines = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine `
            -Filter "Name LIKE 'pid[_]$ProcessId[_]%'" -OperationTimeoutSec 3
        $peak = ($engines | Where-Object { $null -ne $_.UtilizationPercentage } |
            Measure-Object UtilizationPercentage -Maximum).Maximum
        if ($null -ne $peak) { return $peak }
    } catch {
        # Some adapters and accounts cannot expose these counters.
    }
    return 'NA'
}

function Get-WindowSummary($rows) {
    foreach ($name in $rows[0].PSObject.Properties.Name) {
        if ($name -in 'Scenario','ProcessId','Round','Window','Utc','ElapsedSeconds') { continue }
        $values = @($rows.$name | Where-Object { $_ -ne 'NA' })
        $sorted = @($values | Sort-Object)
        $stats = $values | Measure-Object -Average -Maximum
        $delta = 'NA'
        if ($rows.Count -gt 1 -and $rows[0].$name -ne 'NA' -and $rows[-1].$name -ne 'NA') {
            $delta = $rows[-1].$name - $rows[0].$name
        }
        [pscustomobject]@{
            Scenario = $Scenario
            ProcessId = $ProcessId
            Round = $rows[0].Round
            Window = $rows[0].Window
            Metric = $name
            Samples = $rows.Count
            Valid = $values.Count
            Average = if ($values.Count) { $stats.Average } else { 'NA' }
            P95 = if ($values.Count) { $sorted[[math]::Ceiling(0.95 * $values.Count) - 1] } else { 'NA' }
            Maximum = if ($values.Count) { $stats.Maximum } else { 'NA' }
            Delta = $delta
        }
    }
}

$directory = Join-Path $PSScriptRoot '..\local'
$null = New-Item -ItemType Directory -Force -Path $directory
$prefix = Join-Path $directory "$Scenario-$ProcessId-$(Get-Date -Format yyyyMMdd-HHmmss-fff)"
Write-Host "Recording $prefix.csv and $prefix-summary.csv"
try {
    # Pin the original process handle so PID reuse cannot silently change the target.
    $handle = $process.Handle
    for ($round = 1; $round -le $Rounds; $round++) {
        Write-Host "Round $round of $Rounds. Warming up for $WarmupSeconds seconds."
        if ($process.WaitForExit($WarmupSeconds * 1000)) { throw 'Target exited during warmup.' }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $lastCpu = $process.TotalProcessorTime.TotalSeconds
        $lastTime = $clock.Elapsed.TotalSeconds
        $rows = [Collections.Generic.List[object]]::new()
        for ($second = 1; $second -le $DurationSeconds; $second++) {
            $delay = [math]::Max(0L, $second * 1000 - $clock.ElapsedMilliseconds)
            if ($process.WaitForExit($delay)) { throw 'Target exited during measurement.' }
            $process.Refresh()
            $cpu = $process.TotalProcessorTime.TotalSeconds
            $now = $clock.Elapsed.TotalSeconds
            $sample = [pscustomobject]@{
                Scenario = $Scenario
                ProcessId = $ProcessId
                Round = $round
                Window = 1 + [math]::Floor(($second - 1) / 300)
                Utc = [datetime]::UtcNow.ToString('o')
                ElapsedSeconds = $now
                CpuPercent = 100 * ($cpu - $lastCpu) / ($now - $lastTime) / [Environment]::ProcessorCount
                WorkingSetBytes = $process.WorkingSet64
                PrivateBytes = $process.PrivateMemorySize64
                Handles = $process.HandleCount
                Threads = $process.Threads.Count
                GdiObjects = if ($guiAvailable) { [NsproGuiCounters]::Count($handle, 0) } else { 'NA' }
                UserObjects = if ($guiAvailable) { [NsproGuiCounters]::Count($handle, 1) } else { 'NA' }
                GpuPeakEnginePercent = Get-BusiestGpuPercent
            }
            if ($process.HasExited) { throw 'Target exited during measurement.' }
            $lastCpu = $cpu
            $lastTime = $now
            $sample | Export-Csv -LiteralPath "$prefix.csv" -NoTypeInformation -Append
            $rows.Add($sample)
            # Skip missed ticks after sleep or a slow provider. Never collect catch-up bursts.
            $second = [math]::Max([double]$second, [math]::Floor($clock.Elapsed.TotalSeconds))
            if ($second -ge $sample.Window * 300 -or $second -ge $DurationSeconds) {
                Get-WindowSummary $rows | Export-Csv -LiteralPath "$prefix-summary.csv" -NoTypeInformation -Append
                $rows.Clear()
            }
        }
    }
} finally {
    $process.Dispose()
}
