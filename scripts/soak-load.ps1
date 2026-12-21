[CmdletBinding()]
param(
    [ValidateRange(1, 86400)]
    [int]$DurationSeconds = 7200,

    [ValidateRange(1, 300)]
    [int]$CycleSeconds = 30,

    [ValidateRange(50, 10000)]
    [int]$LinesPerCycle = 150,

    [string]$CompletionFile = ''
)

# Deterministic mixed workload for the release terminal: each cycle emits a
# short colorful, partly wrapping burst and then stays idle. It runs inside
# the ConPTY session as an ordinary PowerShell child; it does not inspect or
# modify terminal state.
$ErrorActionPreference = 'Stop'
$colors = @('Gray', 'Cyan', 'Green', 'Yellow', 'Magenta', 'White')
$started = [Diagnostics.Stopwatch]::StartNew()
$deadline = [TimeSpan]::FromSeconds($DurationSeconds)
$cycles = 0
$lines = 0
while ($started.Elapsed -lt $deadline) {
    $cycles++
    for ($i = 1; $i -le $LinesPerCycle; $i++) {
        $color = $colors[($i + $cycles) % $colors.Count]
        $text = 'RustShell soak c{0:D4} l{1:D4} · 中文/ASCII/{2} · {3}' -f (
            $cycles
        ), $i, ('0123456789abcdef' * 3), ('=' * ($i % 19))
        if (($i % 17) -eq 0) {
            Write-Host ("{0}  [wrapped tail {1}]" -f $text, ('#' * 72)) -ForegroundColor $color
        } else {
            Write-Host $text -ForegroundColor $color
        }
        $lines++
        Start-Sleep -Milliseconds 8
    }
    $cycleSpent = $started.Elapsed.TotalSeconds % $CycleSeconds
    $remainingMs = [int](($CycleSeconds - $cycleSpent) * 1000)
    if ($remainingMs -gt 0 -and $started.Elapsed -lt $deadline) {
        Start-Sleep -Milliseconds $remainingMs
    }
}
$final = "SOAK_LOAD_COMPLETE cycles=$cycles lines=$lines elapsed_s=$([math]::Round($started.Elapsed.TotalSeconds, 3))"
Write-Host $final -ForegroundColor Green
if (-not [string]::IsNullOrWhiteSpace($CompletionFile)) {
    [IO.File]::WriteAllText($CompletionFile, $final + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
}
