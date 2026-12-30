# Dot-source these offline helpers. All results are objects suitable for Export-Csv.
function Measure-ResourceWindows {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$Path,
        [ValidateRange(1,86400)][int]$DurationSeconds = 300,
        [ValidateRange(1,100)][int]$Rounds = 3
    )
    $ErrorActionPreference = 'Stop'
    $metrics = 'CpuPercent','WorkingSetBytes','PrivateBytes','Handles','Threads','GdiObjects','UserObjects','GpuPeakEnginePercent'
    $windows = @{}
    $first = $null
    $lastTick = 0
    $lastRound = 0
    $lastUtc = $null
    Import-Csv -LiteralPath $Path | ForEach-Object {
        $row = $_
        if (!$first) { $first = $row }
        $round = [int]$row.Round
        $window = [int]$row.Window
        $time = [double]$row.ElapsedSeconds
        $utc = [DateTimeOffset]::Parse($row.Utc)
        $tick = [int][Math]::Round($time)
        if ($row.ProcessId -notmatch '^[1-9][0-9]*$' -or !$row.Scenario -or
            $first.ProcessId -ne $row.ProcessId -or $first.Scenario -ne $row.Scenario -or
            $round -lt 1 -or $round -gt $Rounds -or $round -lt $lastRound -or
            $window -lt 1 -or $window -gt [Math]::Ceiling($DurationSeconds / 300) -or
            $time -lt (($window-1)*300 + 0.5) -or
            $time -gt ([Math]::Min($window*300, $DurationSeconds) + 0.5) -or ($lastUtc -and $utc -le $lastUtc) -or
            ($round -eq $lastRound -and ($time -le $lastTime -or $window -lt $lastWindow))) {
            throw 'Expected one ordered raw resource CSV matching the requested duration and rounds.'
        }
        $key = "$round/$window"
        if (!$windows.ContainsKey($key)) {
            $windows[$key] = @{Rows=[Collections.Generic.List[object]]::new(); Gaps=0}
        }
        $group = $windows[$key]
        if (($round -eq $lastRound -and (($utc-$lastUtc).TotalSeconds -gt 1.5 -or $tick-$lastTick -gt 1)) -or
            ($round -ne $lastRound -and $time -gt 1.5)) { $group.Gaps++ }
        $group.Rows.Add($row)
        $lastTime = $time
        $lastTick = $tick
        $lastUtc = $utc
        $lastRound = $round
        $lastWindow = $window
    }
    if (!$first) { throw 'Empty resource CSV.' }
    $previous = @{}
    $baseline = @{}
    foreach ($round in 1..$Rounds) {
        foreach ($window in 1..([int][Math]::Ceiling($DurationSeconds / 300))) {
            $group = $windows["$round/$window"]
            $expected = [Math]::Min(300, $DurationSeconds - 300*($window-1))
            $rows = $group.Rows
            if ($rows.Count -gt $expected) { throw 'Too many samples in window.' }
            foreach ($metric in $metrics) {
                $values = [Collections.Generic.List[double]]::new()
                foreach ($row in $rows) {
                    $raw = $row.$metric
                    if ($raw -eq 'NA') { continue }
                    if ([string]::IsNullOrWhiteSpace($raw)) { throw "Missing $metric" }
                    $v = [double]$raw
                    if ($v -lt 0 -or [double]::IsNaN($v) -or [double]::IsInfinity($v)) { throw "Invalid $metric" }
                    $values.Add($v)
                }
                $mean = $peak = $p95 = $delta = $change = $retained = $null
                if ($values.Count) {
                    $stats = $values | Measure-Object -Average -Maximum
                    $mean = $stats.Average
                    $peak = $stats.Maximum
                    $values.Sort()
                    $p95 = $values[[Math]::Ceiling(0.95*$values.Count)-1]
                    if ($null -ne $previous[$metric]) { $change = $mean - $previous[$metric] }
                    if ($rows.Count -gt 1 -and $rows[0].$metric -ne 'NA' -and $rows[-1].$metric -ne 'NA') {
                        $delta = [double]$rows[-1].$metric - [double]$rows[0].$metric
                    }
                    if ($metric -notin 'CpuPercent','GpuPeakEnginePercent') {
                        if ($round -eq 1 -and $window -eq 1 -and $rows[0].$metric -ne 'NA') {
                            $baseline[$metric] = [double]$rows[0].$metric
                        }
                        if ($baseline.ContainsKey($metric) -and $rows[-1].$metric -ne 'NA') {
                            $retained = [double]$rows[-1].$metric - $baseline[$metric]
                        }
                    }
                }
                $previous[$metric] = $mean
                [pscustomobject]@{
                    Scenario=$first.Scenario; ProcessId=$first.ProcessId; Round=$round; Window=$window; Metric=$metric
                    Expected=$expected; Samples=[int]$rows.Count; Valid=$values.Count; Missing=$expected-$values.Count
                    Gaps=[int]$group.Gaps; Average=$mean; P95=$p95; Maximum=$peak; Delta=$delta
                    AverageChange=$change; EndMinusInitial=$retained
                    AboveInitial=if ($null -ne $retained) { $retained -gt 0 }
                }
            }
        }
    }
}

function Measure-AudioWindows {
    [CmdletBinding()]
    param([Parameter(Mandatory)][string]$Path)
    $ErrorActionPreference = 'Stop'
    $previous = $null
    $count = 0
    foreach ($line in (Get-Content -LiteralPath $Path)) {
        if (!$line.StartsWith('AudioWindow,')) { continue }
        if ($line -notmatch '^AudioWindow,(\d+),(\d+),(\d+),(\d+),(\d+),(\d+)$') { throw 'Invalid audio row.' }
        $n = [int]$Matches[1]
        $frames = [int]$Matches[2]
        $peak = [int]$Matches[3]
        $fills = [int]$Matches[5]
        if ($n -lt 1 -or $n -le $count -or $frames -lt 1 -or $frames -gt 15000 -or $peak -gt 1920 -or $fills -gt $frames) {
            throw 'Expected valid windows from a single playback session.'
        }
        [pscustomobject]@{
            Window=$n; Frames=$frames; Partial=$frames -lt 15000; MissingWindows=$n-$count-1
            PeakPairs=$peak; PeakMs=$peak/48; OverflowPairs=[long]$Matches[4]
            SilenceFills=$fills; Discontinuities=[long]$Matches[6]
            PeakChange=if ($count -eq $n-1 -and $count) { $peak-$previous }
        }
        $count = $n
        $previous = $peak
    }
    if (!$count) { throw 'No playback windows found.' }
}
