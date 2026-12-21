[CmdletBinding()]
param(
    [ValidateRange(10, 1000)]
    [int]$Samples = 120,

    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$TerminalProfile = 'pwsh',

    [string]$BurstCommand = '1..300',

    [string]$OutputPath = '',

    [ValidateRange(500, 10000)]
    [int]$TimeoutMs = 3000
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$phaseClock = [System.Diagnostics.Stopwatch]::StartNew()

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($Executable)) {
    $Executable = Join-Path $repoRoot $Executable
}
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $OutputPath = Join-Path $repoRoot "docs\benchmarks\latency-$TerminalProfile-release-$stamp.json"
} elseif (-not [IO.Path]::IsPathRooted($OutputPath)) {
    $OutputPath = Join-Path $repoRoot $OutputPath
}
$OutputPath = [IO.Path]::GetFullPath($OutputPath)
$outputDirectory = Split-Path -Parent $OutputPath
New-Item -ItemType Directory -Force -Path $outputDirectory | Out-Null

$traceDirectory = Join-Path $repoRoot 'target\latency'
New-Item -ItemType Directory -Force -Path $traceDirectory | Out-Null
$tracePath = Join-Path $traceDirectory "latency-$stamp.log"

if (-not ('RustShellLatencyNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellLatencyNative
{
    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT
    {
        public ushort wVk;
        public ushort wScan;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT
    {
        public int dx;
        public int dy;
        public uint mouseData;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Explicit)]
    struct INPUTUNION
    {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct INPUT
    {
        public uint type;
        public INPUTUNION u;
    }

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint count, INPUT[] inputs, int size);

    [DllImport("user32.dll")]
    static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr hWnd, int command);

    [DllImport("user32.dll")]
    static extern void keybd_event(byte virtualKey, byte scanCode, uint flags, UIntPtr extraInfo);

    const uint KEYEVENTF_KEYUP = 0x0002;
    const uint KEYEVENTF_UNICODE = 0x0004;

    static INPUT Key(ushort virtualKey, ushort scanCode, uint flags)
    {
        INPUT input = new INPUT();
        input.type = 1;
        input.u.ki.wVk = virtualKey;
        input.u.ki.wScan = scanCode;
        input.u.ki.dwFlags = flags;
        return input;
    }

    static void Send(INPUT[] items)
    {
        uint sent = SendInput((uint)items.Length, items, Marshal.SizeOf(typeof(INPUT)));
        if (sent != items.Length)
        {
            throw new Exception("SendInput sent " + sent + "/" + items.Length +
                " error=" + Marshal.GetLastWin32Error());
        }
    }

    public static bool IsForeground(IntPtr hWnd)
    {
        return GetForegroundWindow() == hWnd;
    }

    public static bool Focus(IntPtr hWnd)
    {
        if (GetForegroundWindow() == hWnd)
        {
            return true;
        }
        ShowWindow(hWnd, 9);
        // Windows only permits SetForegroundWindow across processes in
        // limited cases; a synthetic Alt tap is the standard test harness aid.
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
        bool changed = SetForegroundWindow(hWnd);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        Thread.Sleep(180);
        return GetForegroundWindow() == hWnd;
    }

    public static void Text(string text)
    {
        foreach (char ch in text)
        {
            INPUT[] pair = new INPUT[]
            {
                Key(0, (ushort)ch, KEYEVENTF_UNICODE),
                Key(0, (ushort)ch, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)
            };
            Send(pair);
        }
    }

    public static void Enter()
    {
        Send(new INPUT[]
        {
            Key(0x0D, 0, 0),
            Key(0x0D, 0, KEYEVENTF_KEYUP)
        });
    }

    public static void Chord(ushort modifier, ushort key)
    {
        Send(new INPUT[]
        {
            Key(modifier, 0, 0),
            Key(key, 0, 0),
            Key(key, 0, KEYEVENTF_KEYUP),
            Key(modifier, 0, KEYEVENTF_KEYUP)
        });
    }
}
'@
}

$framePattern = [regex]'(?m)^\[rustshell:lat\] [^\r\n]+\r?$'
$inputFramePattern = [regex]'(?m)^\[rustshell:lat\] (?=[^\r\n]*input_submit_us=\d+)[^\r\n]+\r?$'

function Read-TraceText {
    if (-not (Test-Path -LiteralPath $tracePath)) {
        return ''
    }
    $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
    $stream = [IO.File]::Open($tracePath, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share)
    try {
        $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::UTF8)
        try {
            $text = $reader.ReadToEnd()
        } finally {
            $reader.Dispose()
        }
    } finally {
        $stream.Dispose()
    }
    # Only return complete lines so a partially flushed final line is never
    # mistaken for a finished measurement.
    $lastNewline = $text.LastIndexOf("`n")
    if ($lastNewline -lt 0) {
        return ''
    }
    return $text.Substring(0, $lastNewline + 1)
}

function ConvertFrom-TraceLine {
    param([Parameter(Mandatory)][string]$Line)
    $values = @{}
    foreach ($match in [regex]::Matches($Line, '([a-z_]+)=(\d+)')) {
        $values[$match.Groups[1].Value] = [uint64]$match.Groups[2].Value
    }
    return $values
}

function Get-LatencyStats {
    param([System.Collections.Generic.List[uint64]]$Values)
    if ($Values.Count -eq 0) {
        return $null
    }
    $sorted = @($Values | Sort-Object)
    $count = $sorted.Count
    $rank = {
        param([double]$Quantile)
        $index = [int][math]::Ceiling($Quantile * $count) - 1
        $index = [math]::Max(0, [math]::Min($count - 1, $index))
        return [uint64]$sorted[$index]
    }
    return [ordered]@{
        count = $count
        min_us = [uint64]$sorted[0]
        p50_us = & $rank 0.50
        p95_us = & $rank 0.95
        p99_us = & $rank 0.99
        max_us = [uint64]$sorted[$count - 1]
        mean_us = [math]::Round((($sorted | Measure-Object -Average).Average), 1)
    }
}

function Wait-ForNextInputFrame {
    param(
        [Parameter(Mandatory)][int]$BeforeCount,
        [Parameter(Mandatory)][string]$Context
    )
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ($true) {
        $text = Read-TraceText
        $matches = $inputFramePattern.Matches($text)
        if ($matches.Count -gt $BeforeCount) {
            return $matches[$matches.Count - 1].Value
        }
        if ([DateTime]::UtcNow -ge $deadline) {
            throw "Timed out waiting for latency frame: $Context"
        }
        Start-Sleep -Milliseconds 2
    }
}

function Wait-ForFrameQuiet {
    param(
        [int]$QuietMs = 45,
        [int]$MaxMs = 1500,
        [string]$Context = 'frame drain'
    )
    $started = [DateTime]::UtcNow
    $deadline = $started.AddMilliseconds($MaxMs)
    $lastCount = -1
    $stableSince = $started
    while ($true) {
        $text = Read-TraceText
        $count = $framePattern.Matches($text).Count
        $now = [DateTime]::UtcNow
        if ($count -ne $lastCount) {
            $lastCount = $count
            $stableSince = $now
        } elseif (($now - $stableSince).TotalMilliseconds -ge $QuietMs) {
            return
        }
        if ($now -ge $deadline) {
            throw "Timed out waiting for frames to settle: $Context"
        }
        Start-Sleep -Milliseconds 2
    }
}

$process = $null
$previousTrace = [Environment]::GetEnvironmentVariable('RUSTSHELL_TRACE_LATENCY', 'Process')
$cleanup = 'not-started'
$inputOut = [System.Collections.Generic.List[uint64]]::new()
$inputSubmit = [System.Collections.Generic.List[uint64]]::new()
$inputRender = [System.Collections.Generic.List[uint64]]::new()
$allOutputSubmit = [System.Collections.Generic.List[uint64]]::new()
$burstOutputSubmit = [System.Collections.Generic.List[uint64]]::new()
$allRender = [System.Collections.Generic.List[uint64]]::new()
$sampleRows = [System.Collections.Generic.List[object]]::new()
$analysisStartFrame = [uint64]0
$burstCutoffFrame = [uint64]0

try {
    try {
        $env:RUSTSHELL_TRACE_LATENCY = '1'
        $arguments = @()
        if (-not [string]::IsNullOrWhiteSpace($TerminalProfile)) {
            $arguments += @('--profile', $TerminalProfile)
        }
        $process = Start-Process -FilePath $executablePath -ArgumentList $arguments `
            -WorkingDirectory $repoRoot -RedirectStandardError $tracePath -PassThru
    } finally {
        if ($null -eq $previousTrace) {
            Remove-Item Env:RUSTSHELL_TRACE_LATENCY -ErrorAction SilentlyContinue
        } else {
            $env:RUSTSHELL_TRACE_LATENCY = $previousTrace
        }
    }

    $windowDeadline = [DateTime]::UtcNow.AddSeconds(20)
    $hwnd = [IntPtr]::Zero
    while ([DateTime]::UtcNow -lt $windowDeadline) {
        Start-Sleep -Milliseconds 150
        $process.Refresh()
        if ($process.HasExited) {
            throw "RustShell exited during startup with code $($process.ExitCode)"
        }
        $hwnd = $process.MainWindowHandle
        if ($hwnd -ne [IntPtr]::Zero) {
            break
        }
    }
    if ($hwnd -eq [IntPtr]::Zero) {
        throw 'RustShell window handle did not appear within 20 seconds'
    }

    Start-Sleep -Milliseconds 4000
    if (-not [RustShellLatencyNative]::Focus($hwnd)) {
        throw "Unable to focus RustShell window (HWND=$hwnd)"
    }

    # Let prompt startup and glyph/GPU caches settle, then wait for the warm-up
    # command's own echo frames to finish before collecting samples.
    $beforeWarmupInputs = $inputFramePattern.Matches((Read-TraceText)).Count
    [RustShellLatencyNative]::Text('echo warmup')
    [RustShellLatencyNative]::Enter()
    $warmupDeadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($inputFramePattern.Matches((Read-TraceText)).Count -le $beforeWarmupInputs) {
        if ([DateTime]::UtcNow -ge $warmupDeadline) {
            throw 'Timed out waiting for the warm-up command echo'
        }
        Start-Sleep -Milliseconds 5
    }
    Wait-ForFrameQuiet -QuietMs 200 -MaxMs 10000 -Context 'warm-up command'
    Start-Sleep -Milliseconds 80

    $text = Read-TraceText
    $frames = $framePattern.Matches($text)
    if ($frames.Count -eq 0) {
        throw 'No latency frames were written during warm-up'
    }
    $analysisStartFrame = (ConvertFrom-TraceLine $frames[$frames.Count - 1].Value).frame
    $beforeInputCount = $inputFramePattern.Matches($text).Count

    for ($sampleIndex = 1; $sampleIndex -le $Samples; $sampleIndex++) {
        if (-not [RustShellLatencyNative]::IsForeground($hwnd)) {
            if (-not [RustShellLatencyNative]::Focus($hwnd)) {
                throw "RustShell lost foreground before sample $sampleIndex"
            }
        }
        [RustShellLatencyNative]::Text('a')
        $line = Wait-ForNextInputFrame -BeforeCount $beforeInputCount -Context "sample $sampleIndex"
        $sample = ConvertFrom-TraceLine $line
        foreach ($required in @('frame', 'render_us', 'input_out_us', 'input_submit_us')) {
            if (-not $sample.ContainsKey($required)) {
                throw "Latency line missing '$required': $line"
            }
        }
        $sampleRows.Add([ordered]@{
            frame = $sample.frame
            input_out_us = $sample.input_out_us
            input_submit_us = $sample.input_submit_us
            output_submit_us = if ($sample.ContainsKey('out_submit_us')) { $sample['out_submit_us'] } else { $null }
            render_us = $sample.render_us
        })
        $inputOut.Add([uint64]$sample.input_out_us)
        $inputSubmit.Add([uint64]$sample.input_submit_us)
        $inputRender.Add([uint64]$sample.render_us)
        $beforeInputCount++
        # ConPTY/PowerShell can emit a second, trailing redraw for one key.
        # Let it drain so it cannot be associated with the next sample.
        Wait-ForFrameQuiet -Context "sample $sampleIndex"
    }

    # Cancel the synthetic input line and let the real shell return to prompt.
    Write-Verbose "[$($phaseClock.ElapsedMilliseconds) ms] sending Ctrl+C"
    $beforeCancelInputs = $inputFramePattern.Matches((Read-TraceText)).Count
    [RustShellLatencyNative]::Chord(0x11, 0x43)
    $cancelDeadline = [DateTime]::UtcNow.AddSeconds(4)
    while ($inputFramePattern.Matches((Read-TraceText)).Count -le $beforeCancelInputs) {
        if ([DateTime]::UtcNow -ge $cancelDeadline) {
            throw 'Timed out waiting for the cancel keystroke echo'
        }
        Start-Sleep -Milliseconds 5
    }
    Wait-ForFrameQuiet -QuietMs 180 -MaxMs 4000 -Context 'after Ctrl+C'
    Start-Sleep -Milliseconds 80
    Write-Verbose "[$($phaseClock.ElapsedMilliseconds) ms] Ctrl+C settled"

    # Emit a deliberately broad PTY output burst (300 short lines).
    $text = Read-TraceText
    $beforeBurstInputs = $inputFramePattern.Matches($text).Count
    Write-Verbose "[$($phaseClock.ElapsedMilliseconds) ms] typing burst command"
    [RustShellLatencyNative]::Text($BurstCommand)
    Write-Verbose "[$($phaseClock.ElapsedMilliseconds) ms] burst command typed; sending Enter"
    [RustShellLatencyNative]::Enter()
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while ($true) {
        $text = Read-TraceText
        $matches = $inputFramePattern.Matches($text)
        if ($matches.Count -gt $beforeBurstInputs) {
            Write-Verbose "[$($phaseClock.ElapsedMilliseconds) ms] burst echo observed"
            break
        }
        if ([DateTime]::UtcNow -ge $deadline) {
            throw 'Timed out waiting for the output-burst command to be echoed'
        }
        Start-Sleep -Milliseconds 2
    }
    # Wait for the burst and its trailing prompt redraws to finish.
    Start-Sleep -Milliseconds 1800
    Write-Verbose "[$($phaseClock.ElapsedMilliseconds) ms] burst settle elapsed"

    $text = Read-TraceText
    foreach ($match in $framePattern.Matches($text)) {
        $frame = ConvertFrom-TraceLine $match.Value
        if ($frame.frame -le $analysisStartFrame) {
            continue
        }
        if ($frame.ContainsKey('render_us')) {
            $allRender.Add([uint64]$frame.render_us)
        }
        if ($frame.ContainsKey('out_submit_us')) {
            $allOutputSubmit.Add([uint64]$frame.out_submit_us)
            if ($frame.ContainsKey('input_submit_us')) {
                $burstCutoffFrame = [Math]::Max($burstCutoffFrame, $frame.frame)
            }
        }
    }
    # Burst frames are output-only frames after the command's Enter echo.
    # The last input-bearing frame is the Enter echo (or a very late output
    # frame caused by typing); using the last input frame as cutoff is safe
    # for this fixed 1.8 s settle window.
    foreach ($match in $framePattern.Matches($text)) {
        $frame = ConvertFrom-TraceLine $match.Value
        if ($frame.frame -le $burstCutoffFrame) {
            continue
        }
        if ($frame.ContainsKey('out_submit_us') -and -not $frame.ContainsKey('input_submit_us')) {
            $burstOutputSubmit.Add([uint64]$frame.out_submit_us)
        }
    }

    # Close through the real shell, then Enter on RustShell's exit screen.
    Write-Verbose "[$($phaseClock.ElapsedMilliseconds) ms] sending exit"
    [RustShellLatencyNative]::Text('exit')
    [RustShellLatencyNative]::Enter()
    Start-Sleep -Milliseconds 1600
    $process.Refresh()
    if (-not $process.HasExited) {
        [RustShellLatencyNative]::Enter()
        Start-Sleep -Milliseconds 1600
        $process.Refresh()
    }
    if ($process.HasExited) {
        $cleanup = "shell-exit"
    }
} finally {
    if ($null -ne $process) {
        $process.Refresh()
        if (-not $process.HasExited) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            $cleanup = 'forced-stop'
        }
    }
}

$report = [ordered]@{
    generated_at = (Get-Date).ToString('o')
    executable = $executablePath
    terminal_profile = $TerminalProfile
    burst_command = $BurstCommand
    cargo_profile = 'release'
    rustc = (& rustc --version)
    powershell = $PSVersionTable.PSVersion.ToString()
    os = [Environment]::OSVersion.VersionString
    cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)
    samples_requested = $Samples
    samples_collected = $sampleRows.Count
    cleanup = $cleanup
    trace_log = $tracePath
    analysis_start_frame = $analysisStartFrame
    measurement = [ordered]@{
        input_to_output = Get-LatencyStats $inputOut
        input_to_submit = Get-LatencyStats $inputSubmit
        input_frame_render = Get-LatencyStats $inputRender
        output_to_submit_all = Get-LatencyStats $allOutputSubmit
        output_to_submit_burst_300_lines = Get-LatencyStats $burstOutputSubmit
        all_frame_render = Get-LatencyStats $allRender
    }
    samples = $sampleRows
    notes = @(
        'CPU-side trace only; not a photon-to-photon, scanout, or hardware VSync measurement.',
        'input_to_output: application dispatch to PTY (write queued) -> first PTY output chunk consumed by the UI pump.',
        'input_to_submit: same input dispatch -> Renderer::render returned after queue.submit + queue.present.',
        'output_to_submit: first PTY output chunk consumed since the previous presented frame -> Renderer::render returned.',
        'render_us starts at App::redraw entry (snapshot, overlays, layout, text preparation, submit/present call).',
        'Percentiles use nearest-rank on sorted samples. Warm-up frames are excluded from report aggregates.',
        "Inputs are injected with Win32 SendInput by scripts/measure-latency.ps1 into the release app launched with --profile $TerminalProfile.",
        "The burst phase sends '$BurstCommand' to that shell and counts output-only frames after the final input-bearing echo."
    )
}

$json = $report | ConvertTo-Json -Depth 10
[IO.File]::WriteAllText($OutputPath, $json + "`n", [Text.UTF8Encoding]::new($false))

Write-Output "Latency report: $OutputPath"
Write-Output "Trace log:      $tracePath"
Write-Output "Samples:        $($sampleRows.Count) (cleanup=$cleanup)"
Write-Output 'input_to_output (us):'
Write-Output ((Get-LatencyStats $inputOut) | ConvertTo-Json -Compress)
Write-Output 'input_to_submit (us):'
Write-Output ((Get-LatencyStats $inputSubmit) | ConvertTo-Json -Compress)
Write-Output 'input_frame_render (us):'
Write-Output ((Get-LatencyStats $inputRender) | ConvertTo-Json -Compress)
Write-Output 'output_to_submit_all (us):'
Write-Output ((Get-LatencyStats $allOutputSubmit) | ConvertTo-Json -Compress)
Write-Output 'output_to_submit_burst_300_lines (us):'
Write-Output ((Get-LatencyStats $burstOutputSubmit) | ConvertTo-Json -Compress)
Write-Output 'all_frame_render (us):'
Write-Output ((Get-LatencyStats $allRender) | ConvertTo-Json -Compress)
