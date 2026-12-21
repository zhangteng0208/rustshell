[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$Probe = 'target\release\rustshell-pty-probe.exe',

    [string]$ResultDirectory = 'target\scrollback-smoke'
)

# Real-GUI scrollback smoke in two independent release sessions.
# 1. A foreground PowerShell fixture prints 160 numbered rows. Physical wheel
#    input scrolls to the top of local history and back to the live bottom.
# 2. A raw-console mouse probe prints the same history and enables SGR mouse
#    tracking. Plain wheel-up must reach the application as SGR reports without
#    moving the viewport; Shift+wheel-up/down must scroll locally, without any
#    extra reports reaching the application.
#
# The desktop is given RUSTSHELL_TRACE_INPUT=1 for this run. The diagnostic
# lines are assertions and archived raw evidence, not part of normal output.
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
if (-not [IO.Path]::IsPathRooted($Probe)) {
    $Probe = Join-Path $repoRoot $Probe
}
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$probePath = (Resolve-Path -LiteralPath $Probe).Path
$fixturePath = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot 'scroll-fixture.ps1')).Path
$pwshPath = (Get-Command pwsh -ErrorAction Stop).Source
$utf8 = [Text.UTF8Encoding]::new($false)

$pwshConfig = Join-Path $ResultDirectory 'scroll-pwsh-config.json'
$pwshReady = Join-Path $ResultDirectory 'pwsh-fixture.ready'
$pwshErr = Join-Path $ResultDirectory 'desktop-pwsh-stderr.txt'
$pwshOut = Join-Path $ResultDirectory 'desktop-pwsh-stdout.txt'
$probeConfig = Join-Path $ResultDirectory 'scroll-probe-config.json'
$probeReport = Join-Path $ResultDirectory 'probe-report.txt'
$probeReady = "$probeReport.ready"
$probeErr = Join-Path $ResultDirectory 'desktop-probe-stderr.txt'
$probeOut = Join-Path $ResultDirectory 'desktop-probe-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'scroll-result.json'
$cleanNames = @(
    'pwsh-fixture.ready', 'desktop-pwsh-stderr.txt', 'desktop-pwsh-stdout.txt',
    'probe-report.txt.ready', 'probe-report.txt', 'desktop-probe-stderr.txt',
    'desktop-probe-stdout.txt', 'scroll-result.json',
    'local-bottom.png', 'local-history-top.png', 'local-returned-bottom.png',
    'captured-bottom.png', 'shift-history-top.png', 'shift-returned-bottom.png'
)
foreach ($name in $cleanNames) {
    $cleanPath = Join-Path $ResultDirectory $name
    if (Test-Path -LiteralPath $cleanPath) { Remove-Item -LiteralPath $cleanPath -Force }
}

$fixtureConfig = [ordered]@{
    version = 1
    default_profile = 'scroll-fixture'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'scroll-fixture'
            name = 'Scrollback Fixture'
            program = $pwshPath
            args = @(
                '-NoLogo', '-NoProfile', '-ExecutionPolicy', 'Bypass',
                '-File', $fixturePath, '-ReadyFile', $pwshReady, '-HoldSeconds', '120'
            )
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($pwshConfig, $fixtureConfig, $utf8)

$probeProfile = [ordered]@{
    version = 1
    default_profile = 'scroll-probe'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'scroll-probe'
            name = 'Scrollback Capture Probe'
            program = $probePath
            args = @('scroll', $probeReport)
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($probeConfig, $probeProfile, $utf8)

if (-not ('RustShellScrollNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellScrollNative
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int L, T, R, B; }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X, Y; }

    [DllImport("user32.dll")]
    static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr hWnd, int command);

    [DllImport("user32.dll")]
    static extern void keybd_event(byte virtualKey, byte scanCode, uint flags, UIntPtr extraInfo);

    [DllImport("user32.dll", SetLastError = true)]
    static extern bool SetCursorPos(int x, int y);

    [DllImport("user32.dll")]
    static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);

    [DllImport("user32.dll")]
    public static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);

    [DllImport("user32.dll")]
    public static extern uint GetDpiForWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);

    public static bool Focus(IntPtr hWnd)
    {
        ShowWindow(hWnd, 9);
        for (int attempt = 0; attempt < 8; attempt++)
        {
            if (GetForegroundWindow() == hWnd) return true;
            // A physical click on the empty title-bar area is the same
            // foreground path a user takes and never reaches the terminal.
            RECT wr;
            if (GetWindowRect(hWnd, out wr))
            {
                SetCursorPos(wr.L + 120, wr.T + 16);
                Thread.Sleep(70);
                mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(55);
                mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(320);
            }
            if (GetForegroundWindow() == hWnd) return true;
            keybd_event(0x12, 0, 0, UIntPtr.Zero);
            Thread.Sleep(60);
            SetForegroundWindow(hWnd);
            keybd_event(0x12, 0, 2, UIntPtr.Zero);
            Thread.Sleep(260);
        }
        return GetForegroundWindow() == hWnd;
    }

    static void MoveTo(int x, int y)
    {
        if (!SetCursorPos(x, y)) throw new Exception("SetCursorPos failed at " + x + "," + y);
    }

    static void WheelNotches(int notches)
    {
        int direction = Math.Sign(notches);
        for (int i = 0; i < Math.Abs(notches); i++)
        {
            mouse_event(0x0800, 0, 0, unchecked((uint)(120 * direction)), UIntPtr.Zero);
            Thread.Sleep(42);
        }
    }

    public static void Wheel(int x, int y, int notches)
    {
        MoveTo(x, y);
        Thread.Sleep(180);
        WheelNotches(notches);
        Thread.Sleep(180);
    }

    public static void ShiftWheel(int x, int y, int notches)
    {
        MoveTo(x, y);
        Thread.Sleep(120);
        keybd_event(0x10, 0x2A, 0, UIntPtr.Zero);
        Thread.Sleep(220);
        WheelNotches(notches);
        Thread.Sleep(180);
        keybd_event(0x10, 0x2A, 2, UIntPtr.Zero);
        Thread.Sleep(220);
    }

    public static void Enter()
    {
        keybd_event(0x0D, 0x1C, 0, UIntPtr.Zero);
        Thread.Sleep(70);
        keybd_event(0x0D, 0x1C, 2, UIntPtr.Zero);
    }
}
'@
}
Add-Type -AssemblyName System.Drawing

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new(
        $Path, [IO.FileMode]::Open, [IO.FileAccess]::Read,
        ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    )
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try { return $reader.ReadToEnd().Trim() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}

function Save-WindowShot([IntPtr]$Handle, [string]$Path) {
    $wr = [RustShellScrollNative+RECT]::new()
    [void][RustShellScrollNative]::GetWindowRect($Handle, [ref]$wr)
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try {
        [void][RustShellScrollNative]::PrintWindow($Handle, $dc, 2)
    } finally {
        $graphics.ReleaseHdc($dc)
        $graphics.Dispose()
    }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

function Start-RustShell([string]$ConfigPath, [string]$ErrPath, [string]$OutPath, [string]$ReadyPath) {
    $proc = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $ConfigPath + '"')
    ) -PassThru -RedirectStandardError $ErrPath -RedirectStandardOutput $OutPath
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    while ($proc.MainWindowHandle -eq [IntPtr]::Zero -and -not $proc.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 60
        $proc.Refresh()
    }
    if ($proc.HasExited -or $proc.MainWindowHandle -eq [IntPtr]::Zero) {
        if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
        throw 'RustShell did not show its window for the scrollback smoke.'
    }
    $readyDeadline = [DateTime]::UtcNow.AddSeconds(15)
    while (-not (Test-Path -LiteralPath $ReadyPath) -and -not $proc.HasExited -and [DateTime]::UtcNow -lt $readyDeadline) {
        Start-Sleep -Milliseconds 80
        $proc.Refresh()
    }
    if (-not (Test-Path -LiteralPath $ReadyPath)) {
        if (-not $proc.HasExited) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            [void]$proc.WaitForExit(3000)
        }
        throw "Scrollback child did not become ready; title=$($proc.MainWindowTitle)"
    }
    Start-Sleep -Milliseconds 1100
    if (-not [RustShellScrollNative]::Focus($proc.MainWindowHandle)) {
        if (-not $proc.HasExited) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            [void]$proc.WaitForExit(3000)
        }
        throw 'Could not focus the scrollback window.'
    }
    return $proc
}

function Stop-RustShell($Proc, [IntPtr]$Handle) {
    if ($null -eq $Proc) { return }
    $Proc.Refresh()
    if ($Proc.HasExited) {
        throw "RustShell exited before the smoke closed its window (exit $($Proc.ExitCode))."
    }
    [void][RustShellScrollNative]::PostMessage($Handle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    if (-not $Proc.WaitForExit(7000)) {
        Stop-Process -Id $Proc.Id -Force -ErrorAction SilentlyContinue
        [void]$Proc.WaitForExit(3000)
        throw 'RustShell did not close after WM_CLOSE.'
    }
    if ($Proc.ExitCode -ne 0) { throw "RustShell exited with code $($Proc.ExitCode)." }
}

function Assert-TraceOnlyDiagnostics([string]$Text) {
    $other = @($Text -split "`r?`n" | Where-Object { $_ -ne '' -and -not $_.StartsWith('[rustshell:input] ') })
    if ($other.Count -gt 0) { throw "Unexpected desktop diagnostic: $($other -join ' | ')" }
}

function Read-ViewportEvents([string]$Text) {
    $pattern = '^\[rustshell:input\] viewport scroll lines=(-?\d+) offset=(\d+) history=(\d+) alternate=(true|false) shift=(true|false)$'
    $events = @()
    foreach ($line in ($Text -split "`r?`n")) {
        $m = [regex]::Match($line, $pattern)
        if ($m.Success) {
            $events += [pscustomobject]@{
                lines = [int]$m.Groups[1].Value
                offset = [int]$m.Groups[2].Value
                history = [int]$m.Groups[3].Value
                alternate = $m.Groups[4].Value -eq 'true'
                shift = $m.Groups[5].Value -eq 'true'
            }
        }
    }
    return $events
}

function Send-WheelWhileFocused([IntPtr]$Handle, [int]$X, [int]$Y, [int]$Notches) {
    $remaining = [Math]::Abs($Notches)
    $direction = [Math]::Sign($Notches)
    while ($remaining -gt 0) {
        $batch = [Math]::Min(10, $remaining)
        if (-not [RustShellScrollNative]::Focus($Handle)) {
            throw 'Foreground was lost while sending physical wheel input.'
        }
        [RustShellScrollNative]::Wheel($X, $Y, $direction * $batch)
        Start-Sleep -Milliseconds 70
        $remaining -= $batch
    }
}

function Send-ShiftWheelWhileFocused([IntPtr]$Handle, [int]$X, [int]$Y, [int]$Notches) {
    $remaining = [Math]::Abs($Notches)
    $direction = [Math]::Sign($Notches)
    while ($remaining -gt 0) {
        $batch = [Math]::Min(10, $remaining)
        if (-not [RustShellScrollNative]::Focus($Handle)) {
            throw 'Foreground was lost while sending Shift+wheel input.'
        }
        [RustShellScrollNative]::ShiftWheel($X, $Y, $direction * $batch)
        Start-Sleep -Milliseconds 90
        $remaining -= $batch
    }
}

$previousTrace = $env:RUSTSHELL_TRACE_INPUT
$env:RUSTSHELL_TRACE_INPUT = '1'
$localProc = $null
$captureProc = $null
$localHwnd = [IntPtr]::Zero
$captureHwnd = [IntPtr]::Zero
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'physical mouse wheel input through release RustShell with diagnostic trace'
    executable_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $executablePath).Hash
    probe_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $probePath).Hash
    status = 'running'
    error = ''
    dpi = 0
    pointer_x = 0
    pointer_y = 0
    local = [ordered]@{}
    captured = [ordered]@{}
    local_stderr = ''
    probe_stderr = ''
    probe_report = ''
}
try {
    # Phase 1: ordinary terminal, no mouse tracking enabled by the child.
    $localProc = Start-RustShell $pwshConfig $pwshErr $pwshOut $pwshReady
    $localHwnd = $localProc.MainWindowHandle
    $origin = [RustShellScrollNative+POINT]::new()
    [void][RustShellScrollNative]::ClientToScreen($localHwnd, [ref]$origin)
    $dpi = [RustShellScrollNative]::GetDpiForWindow($localHwnd)
    $scale = [double]$dpi / 96.0
    $pointerX = $origin.X + [int](320 * $scale)
    $pointerY = $origin.Y + [int](220 * $scale)
    $result.dpi = $dpi
    $result.pointer_x = $pointerX
    $result.pointer_y = $pointerY
    Save-WindowShot $localHwnd (Join-Path $ResultDirectory 'local-bottom.png')
    # Other foreground applications may emit incidental wheel input on a shared
    # desktop. Drive toward a measured terminal state instead of trusting an
    # exact number of injected notches; each batch still uses physical input.
    $localUpBatches = 0
    do {
        Send-WheelWhileFocused $localHwnd $pointerX $pointerY 10
        $localUpBatches++
        Start-Sleep -Milliseconds 140
        $probeEvents = @(Read-ViewportEvents (Read-SharedText $pwshErr))
        $probeState = if ($probeEvents.Count -gt 0) { $probeEvents[-1] } else { $null }
    } while ($localUpBatches -lt 40 -and ($null -eq $probeState -or $probeState.offset -lt $probeState.history -or $probeState.offset -le 0))
    Start-Sleep -Milliseconds 300
    $probeEvents = @(Read-ViewportEvents (Read-SharedText $pwshErr))
    if ($probeEvents.Count -eq 0 -or $probeEvents[-1].offset -le 0 -or $probeEvents[-1].offset -ne $probeEvents[-1].history) {
        throw "Local viewport did not reach scrollback top after $($localUpBatches * 10) requested up notches."
    }
    Save-WindowShot $localHwnd (Join-Path $ResultDirectory 'local-history-top.png')
    $localDownBatches = 0
    do {
        Send-WheelWhileFocused $localHwnd $pointerX $pointerY -10
        $localDownBatches++
        Start-Sleep -Milliseconds 140
        $probeEvents = @(Read-ViewportEvents (Read-SharedText $pwshErr))
        $probeState = if ($probeEvents.Count -gt 0) { $probeEvents[-1] } else { $null }
    } while ($localDownBatches -lt 45 -and ($null -eq $probeState -or $probeState.offset -gt 0))
    Start-Sleep -Milliseconds 350
    $probeEvents = @(Read-ViewportEvents (Read-SharedText $pwshErr))
    if ($probeEvents[-1].offset -ne 0) { throw "Local viewport remained at offset $($probeEvents[-1].offset) after down wheel input." }
    Save-WindowShot $localHwnd (Join-Path $ResultDirectory 'local-returned-bottom.png')
    Stop-RustShell $localProc $localHwnd
    $localProc = $null
    $localTrace = Read-SharedText $pwshErr
    Assert-TraceOnlyDiagnostics $localTrace
    $localEvents = @(Read-ViewportEvents $localTrace)
    if ($localEvents.Count -eq 0) { throw 'No local viewport scroll events were recorded.' }
    if (@($localEvents | Where-Object { $_.alternate -or $_.shift }).Count -gt 0) {
        throw 'Local phase unexpectedly reported an alternate-screen or Shift-modified event.'
    }
    $localUp = @($localEvents | Where-Object { $_.lines -gt 0 })
    $localDown = @($localEvents | Where-Object { $_.lines -lt 0 })
    $maxOffset = ($localEvents | Measure-Object -Property offset -Maximum).Maximum
    $topEvents = @($localEvents | Where-Object { $_.offset -gt 0 -and $_.offset -eq $_.history })
    $history = $localEvents[-1].history
    $finalOffset = $localEvents[-1].offset
    $upLines = ($localUp | Measure-Object -Property lines -Sum).Sum
    $downLines = ($localDown | Measure-Object -Property lines -Sum).Sum
    if ($localUp.Count -eq 0 -or $localDown.Count -eq 0) { throw 'Local viewport did not receive both wheel directions.' }
    if ($topEvents.Count -eq 0 -or $maxOffset -lt 80) { throw "Local viewport did not reach scrollback top (max=$maxOffset history=$history)." }
    if ($finalOffset -ne 0) { throw "Local viewport did not return to bottom (offset=$finalOffset)." }
    # Return to bottom must be the tail of the event stream, after the maximum.
    # Measure-Object returns a double; LastIndexOf needs the same boxed type as
    # the Int32[] elements to match rather than comparing Double to Int32.
    $lastTopIndex = [Array]::LastIndexOf($localEvents.offset, [int]$maxOffset)
    $lastEventIndex = $localEvents.Count - 1
    if ($lastTopIndex -lt 0 -or $lastEventIndex -le $lastTopIndex) { throw 'Bottom was not reached after the top.' }
    $result.local = [ordered]@{
        event_count = $localEvents.Count
        up_events = $localUp.Count
        down_events = $localDown.Count
        requested_up_notches = $localUpBatches * 10
        requested_down_notches = $localDownBatches * 10
        up_lines = $upLines
        down_lines = $downLines
        history_lines = $history
        max_offset = $maxOffset
        final_offset = $finalOffset
        reached_top = $true
        shift_events = 0
    }

    # Phase 2: probe enables SGR tracking; plain wheel goes to the app, Shift is local.
    $captureProc = Start-RustShell $probeConfig $probeErr $probeOut $probeReady
    $captureHwnd = $captureProc.MainWindowHandle
    [void][RustShellScrollNative]::ClientToScreen($captureHwnd, [ref]$origin)
    $dpi = [RustShellScrollNative]::GetDpiForWindow($captureHwnd)
    $scale = [double]$dpi / 96.0
    $pointerX = $origin.X + [int](320 * $scale)
    $pointerY = $origin.Y + [int](220 * $scale)
    Send-WheelWhileFocused $captureHwnd $pointerX $pointerY 2
    Start-Sleep -Milliseconds 600
    Save-WindowShot $captureHwnd (Join-Path $ResultDirectory 'captured-bottom.png')
    $traceBeforeShift = Read-SharedText $probeErr
    $viewportBeforeShift = @(Read-ViewportEvents $traceBeforeShift)

    $shiftUpBatches = 0
    do {
        Send-ShiftWheelWhileFocused $captureHwnd $pointerX $pointerY 10
        $shiftUpBatches++
        Start-Sleep -Milliseconds 160
        $shiftProbe = @(Read-ViewportEvents (Read-SharedText $probeErr) | Where-Object { $_.shift })
        $shiftState = if ($shiftProbe.Count -gt 0) { $shiftProbe[-1] } else { $null }
    } while ($shiftUpBatches -lt 40 -and ($null -eq $shiftState -or $shiftState.offset -lt $shiftState.history -or $shiftState.offset -le 0))
    Start-Sleep -Milliseconds 350
    Save-WindowShot $captureHwnd (Join-Path $ResultDirectory 'shift-history-top.png')
    $traceAfterShiftUp = Read-SharedText $probeErr
    $viewportAfterShiftUp = @(Read-ViewportEvents $traceAfterShiftUp)

    $shiftDownBatches = 0
    do {
        Send-ShiftWheelWhileFocused $captureHwnd $pointerX $pointerY -10
        $shiftDownBatches++
        Start-Sleep -Milliseconds 160
        $shiftProbe = @(Read-ViewportEvents (Read-SharedText $probeErr) | Where-Object { $_.shift })
        $shiftState = if ($shiftProbe.Count -gt 0) { $shiftProbe[-1] } else { $null }
    } while ($shiftDownBatches -lt 45 -and ($null -eq $shiftState -or $shiftState.offset -gt 0))
    Start-Sleep -Milliseconds 350
    Save-WindowShot $captureHwnd (Join-Path $ResultDirectory 'shift-returned-bottom.png')
    [RustShellScrollNative]::Enter()

    $reportText = ''
    $reportDeadline = [DateTime]::UtcNow.AddSeconds(6)
    do {
        Start-Sleep -Milliseconds 80
        $reportText = Read-SharedText $probeReport
        $captureProc.Refresh()
    } while ((-not $reportText.StartsWith('SCROLL_OK')) -and -not $captureProc.HasExited -and [DateTime]::UtcNow -lt $reportDeadline)
    if (-not $reportText.StartsWith('SCROLL_OK')) { throw "Scroll probe did not finish after Enter; report=$reportText" }
    $reportMatch = [regex]::Match($reportText, '^SCROLL_OK bytes=(\d+) elapsed_ms=([0-9.]+) hex=([0-9a-f]+)$')
    if (-not $reportMatch.Success) { throw "Unexpected scroll probe report: $reportText" }
    Stop-RustShell $captureProc $captureHwnd
    $captureProc = $null
    $probeTrace = Read-SharedText $probeErr
    Assert-TraceOnlyDiagnostics $probeTrace
    $allViewport = @(Read-ViewportEvents $probeTrace)
    $shiftEvents = @($allViewport | Where-Object { $_.shift })
    $plainLocalEvents = @($allViewport | Where-Object { -not $_.shift })
    $mouseWheelTrace = @($probeTrace -split "`r?`n" | Where-Object { $_ -match '^\[rustshell:input\] mouse (ScrollUp|ScrollDown|ScrollLeft|ScrollRight) ' })
    $mouseWheelCount = 0
    foreach ($line in $mouseWheelTrace) {
        $m = [regex]::Match($line, '^\[rustshell:input\] mouse (ScrollUp|ScrollDown|ScrollLeft|ScrollRight) x(\d+) ')
        if (-not $m.Success) { throw "Unexpected mouse wheel trace line: $line" }
        $mouseWheelCount += [int]$m.Groups[2].Value
    }

    $rawHex = $reportMatch.Groups[3].Value
    $reportedBytes = [int]$reportMatch.Groups[1].Value
    $raw = [byte[]]::new($rawHex.Length / 2)
    for ($i = 0; $i -lt $raw.Length; $i++) { $raw[$i] = [Convert]::ToByte($rawHex.Substring($i * 2, 2), 16) }
    if ($raw.Length -ne $reportedBytes) { throw 'Scroll probe byte count does not match its hex payload.' }
    $ascii = [Text.Encoding]::ASCII.GetString($raw)
    $covered = ([regex]::Matches($ascii, "\x1b\[<\d+;\d+;\d+[Mm]") | ForEach-Object { $_.Value }) -join ''
    if ($covered -cne $ascii) { throw 'Scroll probe received bytes outside SGR mouse reports.' }
    $rawEvents = @()
    foreach ($m in [regex]::Matches($ascii, "\x1b\[<(\d+);(\d+);(\d+)([Mm])")) {
        $rawEvents += [pscustomobject]@{
            code = [int]$m.Groups[1].Value
            x = [int]$m.Groups[2].Value
            y = [int]$m.Groups[3].Value
            final = $m.Groups[4].Value
        }
    }
    $wheelUpRaw = @($rawEvents | Where-Object { $_.code -eq 64 -and $_.final -ceq 'M' })
    $otherWheelRaw = @($rawEvents | Where-Object { ($_.code -band 0x43) -in 64, 65, 66, 67 })
    $unknownRaw = @($rawEvents | Where-Object { $_.code -ne 64 -and $_.code -ne 35 -and $_.code -ne 32 })
    if ($wheelUpRaw.Count -ne 2) { throw "Expected exactly two raw wheel-up reports, got $($wheelUpRaw.Count)." }
    if ($otherWheelRaw.Count -ne $wheelUpRaw.Count) { throw 'Shift-modified wheel leaked to the child as a mouse report.' }
    if ($unknownRaw.Count -gt 0) { throw 'Unexpected SGR mouse button report reached the probe.' }
    if ($mouseWheelCount -ne 2) { throw "Trace reported $mouseWheelCount forwarded wheel notches, expected 2." }
    if ($plainLocalEvents.Count -ne 0) { throw 'Unmodified wheel unexpectedly scrolled the local viewport.' }
    if ($viewportBeforeShift.Count -ne 0) { throw 'Viewport moved before Shift was pressed.' }
    if ($viewportAfterShiftUp.Count -eq 0) { throw 'No local viewport movement during Shift+wheel-up.' }
    if ($viewportAfterShiftUp[-1].offset -lt 80 -or $viewportAfterShiftUp[-1].offset -ne $viewportAfterShiftUp[-1].history) {
        throw "Shift+wheel-up did not reach history (offset=$($viewportAfterShiftUp[-1].offset), history=$($viewportAfterShiftUp[-1].history))."
    }
    if ($shiftEvents[-1].offset -ne 0 -or $shiftEvents[-1].lines -ge 0) { throw 'Shift+wheel-down did not return to bottom.' }
    $shiftUp = @($shiftEvents | Where-Object { $_.lines -gt 0 })
    $shiftDown = @($shiftEvents | Where-Object { $_.lines -lt 0 })
    if ($shiftUp.Count -eq 0 -or $shiftDown.Count -eq 0) { throw 'Missing one or both Shift+wheel directions.' }
    if (@($shiftEvents | Where-Object { $_.alternate }).Count -gt 0) { throw 'Shift local scroll reported alternate screen.' }
    if (@($rawEvents | Where-Object { $_.x -lt 1 -or $_.y -lt 1 }).Count -gt 0) { throw 'Invalid SGR coordinates.' }
    $result.captured = [ordered]@{
        raw_report_bytes = $raw.Length
        sgr_event_count = $rawEvents.Count
        plain_wheel_forwarded_notches = $wheelUpRaw.Count
        trace_forwarded_wheel_notches = $mouseWheelCount
        plain_wheel_reached_child = $true
        plain_wheel_left_viewport_at_bottom = $true
        shift_local_event_count = $shiftEvents.Count
        shift_up_events = $shiftUp.Count
        shift_down_events = $shiftDown.Count
        requested_shift_up_notches = $shiftUpBatches * 10
        requested_shift_down_notches = $shiftDownBatches * 10
        shift_max_offset = ($shiftEvents | Measure-Object -Property offset -Maximum).Maximum
        shift_final_offset = $shiftEvents[-1].offset
        shift_wheel_forwarded_notches = $otherWheelRaw.Count - $wheelUpRaw.Count
        every_raw_byte_is_sgr = $true
    }
    $result.status = 'ok'
} catch {
    $result.status = 'error'
    $result.error = $_.Exception.Message
} finally {
    foreach ($entry in @(@{ Proc = $localProc; Handle = $localHwnd }, @{ Proc = $captureProc; Handle = $captureHwnd })) {
        $proc = $entry.Proc
        if ($null -ne $proc) {
            try {
                $proc.Refresh()
                if (-not $proc.HasExited) {
                    # Error cleanup only: success paths already asserted a
                    # graceful WM_CLOSE in Stop-RustShell.
                    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
                    [void]$proc.WaitForExit(3000)
                }
            } catch { }
        }
    }
    if ($null -eq $previousTrace) { Remove-Item Env:RUSTSHELL_TRACE_INPUT -ErrorAction SilentlyContinue }
    else { $env:RUSTSHELL_TRACE_INPUT = $previousTrace }
    $result.local_stderr = Read-SharedText $pwshErr
    $result.probe_stderr = Read-SharedText $probeErr
    $result.probe_report = Read-SharedText $probeReport
}
$json = $result | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($result.status -ne 'ok') { exit 1 }
