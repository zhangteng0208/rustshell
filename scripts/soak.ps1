[CmdletBinding()]
param(
    [ValidateRange(1, 86400)]
    [int]$DurationSeconds = 7200,

    [ValidateRange(1, 300)]
    [int]$CycleSeconds = 30,

    [ValidateRange(1, 60)]
    [int]$SampleSeconds = 10,

    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$ResultDirectory = 'target\soak',

    [ValidateRange(0, 60)]
    [int]$CloseWaitSeconds = 10
)

# Launches one released RustShell window with a controlled child workload and
# samples that process until the child finishes. Resource counters are read
# from the real process, not estimated from workload size.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) {
    $ResultDirectory = Join-Path $repoRoot $ResultDirectory
}
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Force -Path $ResultDirectory | Out-Null
if (-not [IO.Path]::IsPathRooted($Executable)) {
    $Executable = Join-Path $repoRoot $Executable
}
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$loadScript = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot 'soak-load.ps1')).Path
$pwshPath = (Get-Command pwsh -ErrorAction Stop).Source
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'soak-config.json'
$completionPath = Join-Path $ResultDirectory 'load-complete.txt'
$samplesPath = Join-Path $ResultDirectory 'soak-samples.csv'
$summaryPath = Join-Path $ResultDirectory 'soak-summary.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
foreach ($path in @(
    $configPath, $completionPath, $samplesPath, $summaryPath, $stderrPath, $stdoutPath
)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force
    }
}

if (-not ('RustShellSoakNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;

public static class RustShellSoakNative
{
    [DllImport("user32.dll")]
    public static extern uint GetGuiResources(IntPtr process, uint flags);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
}
'@
}

$config = [ordered]@{
    version = 1
    default_profile = 'soak'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'soak'
            name = 'RustShell Soak'
            program = $pwshPath
            args = @(
                '-NoLogo', '-NoProfile', '-ExecutionPolicy', 'Bypass',
                '-File', $loadScript,
                '-DurationSeconds', [string]$DurationSeconds,
                '-CycleSeconds', [string]$CycleSeconds,
                '-CompletionFile', $completionPath
            )
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

function Read-Sample([Diagnostics.Process]$Process, [double]$Elapsed, [int]$Index) {
    $Process.Refresh()
    $gdi = [RustShellSoakNative]::GetGuiResources($Process.Handle, 0)
    $user = [RustShellSoakNative]::GetGuiResources($Process.Handle, 1)
    return [pscustomobject][ordered]@{
        sample = $Index
        elapsed_s = [math]::Round($Elapsed, 3)
        timestamp = (Get-Date).ToString('o')
        working_set_mib = [math]::Round($Process.WorkingSet64 / 1MB, 2)
        private_mib = [math]::Round($Process.PrivateMemorySize64 / 1MB, 2)
        peak_working_set_mib = [math]::Round($Process.PeakWorkingSet64 / 1MB, 2)
        handles = $Process.HandleCount
        gdi = $gdi
        user = $user
        threads = $Process.Threads.Count
        cpu_s = [math]::Round($Process.TotalProcessorTime.TotalSeconds, 3)
        responding = $Process.Responding
    }
}

$startedAt = (Get-Date).ToString('o')
$clock = [Diagnostics.Stopwatch]::StartNew()
$process = $null
$summary = [ordered]@{
    started_at = $startedAt
    executable = $executablePath
    requested_duration_s = $DurationSeconds
    cycle_seconds = $CycleSeconds
    sample_seconds = $SampleSeconds
    samples = 0
    forced_close = $false
}
try {
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $windowDeadline = [DateTime]::UtcNow.AddSeconds(15)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $windowDeadline) {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
    }
    if ($process.HasExited) {
        throw "RustShell exited before showing its window (exit $($process.ExitCode))."
    }
    if ($process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell did not create a main window within 15 seconds.'
    }

    $samples = [Collections.Generic.List[object]]::new()
    $csvHeader = 'sample,elapsed_s,timestamp,working_set_mib,private_mib,peak_working_set_mib,handles,gdi,user,threads,cpu_s,responding'
    [IO.File]::WriteAllText($samplesPath, $csvHeader + [Environment]::NewLine, $utf8)
    $nextSample = 0.0
    $waitLimit = $DurationSeconds + [math]::Max(30, $CloseWaitSeconds)
    while (-not $process.HasExited) {
        $elapsed = $clock.Elapsed.TotalSeconds
        if ($elapsed -ge $nextSample) {
            $current = Read-Sample $process $elapsed ($samples.Count + 1)
            $samples.Add($current)
            $csvRows = @($current | ConvertTo-Csv)
            if ($csvRows.Count -ge 2) {
                [IO.File]::AppendAllText($samplesPath, $csvRows[1] + [Environment]::NewLine, $utf8)
            }
            $nextSample += $SampleSeconds
        }
        if (Test-Path -LiteralPath $completionPath) {
            break
        }
        if ($elapsed -ge $waitLimit) {
            $summary.status = 'workload-timeout'
            break
        }
        Start-Sleep -Milliseconds 100
    }
    $summary.window_exited_early = $process.HasExited
    if (-not $process.HasExited -and $samples.Count -gt 0) {
        $current = Read-Sample $process ([math]::Round($clock.Elapsed.TotalSeconds, 3)) ($samples.Count + 1)
        if ($current.elapsed_s -gt $samples[$samples.Count - 1].elapsed_s) {
            $samples.Add($current)
            $csvRows = @($current | ConvertTo-Csv)
            if ($csvRows.Count -ge 2) {
                [IO.File]::AppendAllText($samplesPath, $csvRows[1] + [Environment]::NewLine, $utf8)
            }
        }
    }
    if (Test-Path -LiteralPath $completionPath) {
        $summary.workload_completion = [IO.File]::ReadAllText($completionPath, $utf8).Trim()
        if (-not $summary.Contains('status')) {
            $summary.status = 'complete'
        }
    } elseif (-not $summary.Contains('status')) {
        $summary.status = if ($process.HasExited) { 'app-exited-before-completion' } else { 'missing-completion-marker' }
    }
    $summary.actual_seconds = [math]::Round($clock.Elapsed.TotalSeconds, 3)

    if ($samples.Count -gt 0) {
        $summary.samples = $samples.Count
        foreach ($metric in @('working_set_mib', 'private_mib', 'handles', 'gdi', 'user', 'threads')) {
            $values = @($samples | ForEach-Object { [double]$_.$metric })
            $stats = $values | Measure-Object -Minimum -Maximum -Average
            $summary["${metric}_first"] = [math]::Round($values[0], 3)
            $summary["${metric}_last"] = [math]::Round($values[$values.Count - 1], 3)
            $summary["${metric}_min"] = [math]::Round([double]$stats.Minimum, 3)
            $summary["${metric}_max"] = [math]::Round([double]$stats.Maximum, 3)
            $summary["${metric}_avg"] = [math]::Round([double]$stats.Average, 3)
        }
        $summary.sampling_failures = @($samples | Where-Object { -not $_.responding }).Count
    }
} catch {
    $summary.status = 'error'
    $summary.error = $_.Exception.Message
} finally {
    if ($null -ne $process -and -not $process.HasExited) {
        # Closing the native window is the same user path as clicking X.
        [void][RustShellSoakNative]::PostMessage($process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        if (-not $process.WaitForExit($CloseWaitSeconds * 1000)) {
            $summary.forced_close = $true
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            [void]$process.WaitForExit(3000)
        }
    }
    if ($null -ne $process) {
        $summary.app_exit_code = if ($process.HasExited) { $process.ExitCode } else { $null }
    }
    $summary.ended_at = (Get-Date).ToString('o')
    $summary.total_wall_seconds = [math]::Round($clock.Elapsed.TotalSeconds, 3)
    $summary.stderr = if (Test-Path -LiteralPath $stderrPath) {
        [IO.File]::ReadAllText($stderrPath, $utf8).Trim()
    } else {
        ''
    }
}
$json = $summary | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($summaryPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($summary.status -ne 'complete' -or $summary.forced_close -or $summary.stderr -ne '') {
    exit 1
}
