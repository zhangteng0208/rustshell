[CmdletBinding()]
param(
    [ValidateRange(30, 3600)]
    [int]$DurationSeconds = 300,

    [ValidateRange(5, 120)]
    [int]$WarmupSeconds = 20,

    [ValidateRange(1, 60)]
    [int]$SampleSeconds = 5,

    [ValidateRange(0.01, 100)]
    [double]$MaxIdleCpuPercent = 1.0,

    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$ResultDirectory = 'target\idle-cpu',

    [ValidateRange(1, 60)]
    [int]$CloseWaitSeconds = 10
)

# Measures a released RustShell window with one settled interactive pwsh and no
# scripted input. CPU usage is the desktop process's CPU time divided by wall
# time, expressed as a percentage of one logical core. Present calls are counted
# through RustShell's opt-in frame trace; this is not a GPU utilisation probe.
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
$pwshPath = (Get-Command pwsh -ErrorAction Stop).Source
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'idle-config.json'
$csvPath = Join-Path $ResultDirectory 'idle-samples.csv'
$resultPath = Join-Path $ResultDirectory 'idle-result.json'
$tracePath = Join-Path $ResultDirectory 'frame-trace.txt'
$stderrPath = Join-Path $ResultDirectory 'unexpected-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'unexpected-stdout.txt'
foreach ($path in @($configPath, $csvPath, $resultPath, $tracePath, $stderrPath, $stdoutPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force
    }
}

if (-not ('RustShellIdleNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class RustShellIdleNative
{
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern uint GetGuiResources(IntPtr process, uint flags);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetClassName(IntPtr hWnd, StringBuilder name, int max);

    [DllImport("user32.dll")]
    static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);

    public static IntPtr FindConfirmationDialog(int processId)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam)
        {
            uint owner;
            GetWindowThreadProcessId(hWnd, out owner);
            if ((int)owner != processId || !IsWindowVisible(hWnd)) return true;
            StringBuilder name = new StringBuilder(64);
            GetClassName(hWnd, name, name.Capacity);
            if (name.ToString() == "#32770") { found = hWnd; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
}

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) {
        return ''
    }
    $stream = [IO.FileStream]::new(
        $Path, [IO.FileMode]::Open, [IO.FileAccess]::Read,
        ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    )
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8)
        try {
            return $reader.ReadToEnd()
        } finally {
            $reader.Dispose()
        }
    } finally {
        $stream.Dispose()
    }
}

function Get-FrameState {
    $text = Read-SharedText $stderrPath
    $found = [regex]::Matches($text, '(?m)^\[rustshell:lat\] frame=(\d+) at_us=(\d+) render_us=(\d+)')
    if ($found.Count -eq 0) {
        return [pscustomobject]@{ lines = 0; last_frame = 0; last_at_us = 0 }
    }
    $last = $found[$found.Count - 1]
    return [pscustomobject]@{
        lines = $found.Count
        last_frame = [long]$last.Groups[1].Value
        last_at_us = [long]$last.Groups[2].Value
    }
}

function Read-Counter([Diagnostics.Process]$Process) {
    $Process.Refresh()
    return [pscustomobject]@{
        cpu_s = $Process.TotalProcessorTime.TotalSeconds
        working_set_mib = $Process.WorkingSet64 / 1MB
        private_mib = $Process.PrivateMemorySize64 / 1MB
        handles = $Process.HandleCount
        threads = $Process.Threads.Count
        gdi = [RustShellIdleNative]::GetGuiResources($Process.Handle, 0)
        user = [RustShellIdleNative]::GetGuiResources($Process.Handle, 1)
        responding = $Process.Responding
    }
}

$config = [ordered]@{
    version = 1
    default_profile = 'idle'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'idle'
            name = 'RustShell Idle Measurement'
            program = $pwshPath
            args = @('-NoLogo', '-NoProfile')
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

$startedAt = (Get-Date).ToString('o')
$wall = [Diagnostics.Stopwatch]::StartNew()
$process = $null
$summary = [ordered]@{
    started_at = $startedAt
    executable = $executablePath
    executable_sha256 = (Get-FileHash -LiteralPath $executablePath -Algorithm SHA256).Hash.ToLowerInvariant()
    shell_profile = 'interactive pwsh -NoLogo -NoProfile'
    warmup_seconds = $WarmupSeconds
    requested_duration_s = $DurationSeconds
    sample_seconds = $SampleSeconds
    max_idle_cpu_percent = $MaxIdleCpuPercent
    metric = 'desktop process CPU time / wall time, percent of one logical core'
    forced_close = $false
    samples = 0
}
$oldTrace = $env:RUSTSHELL_TRACE_LATENCY
$traceArchive = $null
$unexpectedTraceText = ''
$confirmationShown = $false
try {
    $env:RUSTSHELL_TRACE_LATENCY = '1'
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $env:RUSTSHELL_TRACE_LATENCY = $oldTrace
    $bringUpDeadline = [DateTime]::UtcNow.AddSeconds(20)
    while ([DateTime]::UtcNow -lt $bringUpDeadline) {
        if ($process.HasExited) {
            throw "RustShell exited during bring-up (exit $($process.ExitCode))."
        }
        $process.Refresh()
        if ($process.MainWindowHandle -ne [IntPtr]::Zero -and (Get-FrameState).lines -gt 0) {
            break
        }
        Start-Sleep -Milliseconds 100
    }
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero -or (Get-FrameState).lines -eq 0) {
        throw 'RustShell did not present its startup frame and expose a main window within 20 seconds.'
    }
    $summary.bring_up_seconds = [math]::Round($wall.Elapsed.TotalSeconds, 3)

    Start-Sleep -Seconds $WarmupSeconds
    if ($process.HasExited) {
        throw 'RustShell exited during warmup.'
    }
    $process.Refresh()
    $summary.window_title = $process.MainWindowTitle
    $summary.settle_seconds = [math]::Round($wall.Elapsed.TotalSeconds, 3)
    $traceAtStart = Get-FrameState
    $traceTextAtStart = Read-SharedText $tracePath
    $summary.frames_before_measurement = $traceAtStart.last_frame
    if ($summary.frames_before_measurement -le 0) {
        throw 'No startup present was observed in the frame trace.'
    }

    $clock = [Diagnostics.Stopwatch]::StartNew()
    $baseline = Read-Counter $process
    $rows = [Collections.Generic.List[object]]::new()
    $previousCpu = $baseline.cpu_s
    $previousElapsed = 0.0
    $nextSample = 0.0
    $index = 0
    $csvHeader = 'sample,elapsed_s,timestamp,cpu_s,interval_cpu_pct_single_core,working_set_mib,private_mib,handles,threads,gdi,user,responding'
    [IO.File]::WriteAllText($csvPath, $csvHeader + [Environment]::NewLine, $utf8)
    while ($true) {
        $elapsed = $clock.Elapsed.TotalSeconds
        if ($elapsed -ge $nextSample -or $elapsed -ge $DurationSeconds) {
            if ($process.HasExited) {
                throw 'RustShell exited during the idle measurement.'
            }
            $index += 1
            $sampleElapsed = [math]::Round([math]::Min($elapsed, [double]$DurationSeconds), 3)
            $counter = Read-Counter $process
            $intervalCpu = if ($elapsed -gt $previousElapsed) {
                [math]::Max(0.0, ($counter.cpu_s - $previousCpu) / ($elapsed - $previousElapsed) * 100.0)
            } else {
                0.0
            }
            $row = [pscustomobject][ordered]@{
                sample = $index
                elapsed_s = $sampleElapsed
                timestamp = (Get-Date).ToString('o')
                cpu_s = [math]::Round($counter.cpu_s, 4)
                interval_cpu_pct_single_core = [math]::Round($intervalCpu, 5)
                working_set_mib = [math]::Round($counter.working_set_mib, 2)
                private_mib = [math]::Round($counter.private_mib, 2)
                handles = $counter.handles
                threads = $counter.threads
                gdi = $counter.gdi
                user = $counter.user
                responding = $counter.responding
            }
            $rows.Add($row)
            $csvRows = @($row | ConvertTo-Csv)
            if ($csvRows.Count -ge 2) {
                [IO.File]::AppendAllText($csvPath, $csvRows[1] + [Environment]::NewLine, $utf8)
            }
            $previousCpu = $counter.cpu_s
            $previousElapsed = $elapsed
            if ($elapsed -ge $DurationSeconds) {
                break
            }
            while ($nextSample -le $elapsed) {
                $nextSample += $SampleSeconds
            }
        }
        Start-Sleep -Milliseconds 100
    }
    $measurementElapsed = $clock.Elapsed.TotalSeconds
    $traceAtEnd = Get-FrameState
    $responseAll = @($rows | Where-Object { -not $_.responding }).Count -eq 0
    $last = $rows[$rows.Count - 1]
    $cpuDelta = [math]::Max(0.0, $previousCpu - $baseline.cpu_s)
    $idleCpuPercent = $cpuDelta / $measurementElapsed * 100.0
    $idleFrames = $traceAtEnd.last_frame - $traceAtStart.last_frame

    $summary.status = 'measured'
    $summary.measurement_elapsed_s = [math]::Round($measurementElapsed, 3)
    $summary.frames_at_end = $traceAtEnd.last_frame
    $summary.idle_present_delta = $idleFrames
    $summary.idle_presents_per_minute = [math]::Round($idleFrames / $measurementElapsed * 60.0, 3)
    $summary.cpu_time_first_s = [math]::Round($baseline.cpu_s, 4)
    $summary.cpu_time_last_s = [math]::Round($previousCpu, 4)
    $summary.cpu_time_delta_s = [math]::Round($cpuDelta, 4)
    $summary.idle_cpu_percent_single_core = [math]::Round($idleCpuPercent, 5)
    $summary.maximum_sampled_interval_cpu_percent = [math]::Round((@($rows | ForEach-Object { [double]$_.interval_cpu_pct_single_core }) | Measure-Object -Maximum).Maximum, 5)
    $summary.all_samples_responding = $responseAll
    $summary.process_responding_at_end = $last.responding
    $summary.working_set_mib_first = $rows[0].working_set_mib
    $summary.working_set_mib_last = $last.working_set_mib
    $summary.private_mib_first = $rows[0].private_mib
    $summary.private_mib_last = $last.private_mib
    $summary.handles_first = $rows[0].handles
    $summary.handles_last = $last.handles
    $summary.threads_first = $rows[0].threads
    $summary.threads_last = $last.threads
    $summary.samples = $rows.Count

    # The child stays on its idle prompt. The only stderr lines expected here are
    # frame records emitted before the measurement window (and any illegal extra
    # presents, which are reported above rather than hidden).
    $rawTrace = Read-SharedText $stderrPath
    $newTrace = if ($rawTrace.StartsWith($traceTextAtStart, [StringComparison]::Ordinal)) {
        $rawTrace.Substring($traceTextAtStart.Length)
    } else {
        $rawTrace
    }
    $unexpected = @($newTrace -split "`r?`n" | Where-Object { $_.Trim() -ne '' -and $_ -notmatch '^\[rustshell:lat\] ' })
    $summary.unexpected_stderr_lines = $unexpected.Count
    $traceArchive = $rawTrace
    $unexpectedTraceText = (@($unexpected) -join [Environment]::NewLine)
} catch {
    $summary.status = 'error'
    $summary.error = $_.Exception.Message
} finally {
    $env:RUSTSHELL_TRACE_LATENCY = $oldTrace
    if ($null -ne $process -and -not $process.HasExited) {
        [void][RustShellIdleNative]::PostMessage($process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        $closeClock = [Diagnostics.Stopwatch]::StartNew()
        $dialog = [IntPtr]::Zero
        while ($closeClock.ElapsedMilliseconds -lt 2500 -and -not $process.HasExited) {
            $dialog = [RustShellIdleNative]::FindConfirmationDialog($process.Id)
            if ($dialog -ne [IntPtr]::Zero) {
                Start-Sleep -Milliseconds 120
                $confirmationShown = $true
                # IDYES: confirm closing the window while the shell is running.
                [void][RustShellIdleNative]::PostMessage($dialog, 0x0111, [IntPtr]6, [IntPtr]::Zero)
                break
            }
            Start-Sleep -Milliseconds 40
        }
        if (-not $process.HasExited -and -not $process.WaitForExit($CloseWaitSeconds * 1000)) {
            $summary.forced_close = $true
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            [void]$process.WaitForExit(3000)
        }
    }
    if ($null -ne $process) {
        $summary.app_exit_code = if ($process.HasExited) { $process.ExitCode } else { $null }
    }
    $summary.close_confirmation_shown = $confirmationShown
    $summary.total_wall_seconds = [math]::Round($wall.Elapsed.TotalSeconds, 3)
    $summary.ended_at = (Get-Date).ToString('o')
    if ($null -ne $traceArchive) {
        [IO.File]::WriteAllText($tracePath, $traceArchive, $utf8)
        [IO.File]::WriteAllText($stderrPath, $unexpectedTraceText, $utf8)
    }
}

if ($summary.status -eq 'measured') {
    $tracePassed = $summary.idle_present_delta -eq 0
    $cpuPassed = $summary.idle_cpu_percent_single_core -lt $MaxIdleCpuPercent
    $summary.checks = [ordered]@{
        no_present_at_rest = $tracePassed
        process_always_responding = $summary.all_samples_responding
        idle_cpu_below_threshold = $cpuPassed
        clean_native_close = ($summary.forced_close -eq $false -and $summary.app_exit_code -eq 0)
        no_unexpected_stderr = ($summary.unexpected_stderr_lines -eq 0)
    }
    $allPassed = @($summary.checks.Values | Where-Object { -not $_ }).Count -eq 0
    $summary.status = if ($allPassed) { 'ok' } else { 'failed' }
}
$json = $summary | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($summary.status -ne 'ok') {
    exit 1
}
