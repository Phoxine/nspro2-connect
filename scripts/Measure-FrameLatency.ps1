# Each input CSV represents one scene, build and fixed camera frame rate.
function Measure-FrameLatency {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][ValidateRange(1,100000)][double]$FramesPerSecond
    )
    $ErrorActionPreference = 'Stop'
    if ([double]::IsNaN($FramesPerSecond)) { throw 'Invalid camera frame rate.' }
    $durations = [Collections.Generic.List[double]]::new()
    $seen = @{}
    $step = 1000.0 / $FramesPerSecond
    Import-Csv -LiteralPath $Path | ForEach-Object {
        $id = $_.Trial
        if ([string]::IsNullOrWhiteSpace($id) -or $seen.ContainsKey($id) -or
            $_.PressFrame -notmatch '^[0-9]+$' -or $_.ResponseFrame -notmatch '^[0-9]+$') {
            throw 'Expected unique Trial and non-negative PressFrame and ResponseFrame.'
        }
        $seen[$id] = $true
        $frames = [long]$_.ResponseFrame - [long]$_.PressFrame
        if ($frames -lt 0) { throw 'Response precedes press.' }
        $durations.Add($frames * $step)
    }
    if (!$durations.Count) { throw 'No frame pairs.' }
    $durations.Sort()
    [pscustomobject]@{
        Samples=$durations.Count; FramesPerSecond=$FramesPerSecond; ResolutionMs=$step
        P50Ms=$durations[[Math]::Ceiling(0.50*$durations.Count)-1]
        P95Ms=$durations[[Math]::Ceiling(0.95*$durations.Count)-1]
        P99Ms=$durations[[Math]::Ceiling(0.99*$durations.Count)-1]
        MaximumMs=$durations[-1]
    }
}
