[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$Probe = 'target\release\rustshell-pty-probe.exe',

    [string]$ResultDirectory = 'target\mouse-smoke'
)

# Real-GUI mouse protocol smoke. The child enables xterm modes 1000/1002/1003/1006
# in raw conhost, RustShell forwards physical mouse input through ConPTY, and the
# probe writes back the VT reports it actually received. The driver verifies
# motion, three buttons, drag reports, both wheel directions, and SGR encoding.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) {
    $ResultDirectory = Join-Path $repoRoot $ResultDirectory
}
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Force -Path $ResultDirectory | Out-Null
foreach ($candidate in @($Executable, $Probe)) {
    if ($candidate -ne 'target\release\rustshell-desktop.exe' -and
        $candidate -ne 'target\release\rustshell-pty-probe.exe' -and
        -not [IO.Path]::IsPathRooted($candidate)) {
        $candidate = Join-Path $repoRoot $candidate
    }
}
if (-not [IO.Path]::IsPathRooted($Executable)) { $Executable = Join-Path $repoRoot $Executable }
if (-not [IO.Path]::IsPathRooted($Probe)) { $Probe = Join-Path $repoRoot $Probe }
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$probePath = (Resolve-Path -LiteralPath $Probe).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'mouse-config.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$reportPath = Join-Path $ResultDirectory 'probe-mouse-report.txt'
$readyPath = "$reportPath.ready"
$resultPath = Join-Path $ResultDirectory 'mouse-result.json'
$shotPath = Join-Path $ResultDirectory 'mouse-after-input.png'
foreach ($path in @($configPath, $stderrPath, $stdoutPath, $reportPath, $readyPath, $resultPath, $shotPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force
    }
}
$config = [ordered]@{
    version = 1
    default_profile = 'mouse'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'mouse'
            name = 'Mouse Protocol Probe'
            program = $probePath
            args = @('mouse', $reportPath)
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellMouseNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellMouseNative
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

    const uint MOUSEEVENTF_LEFTDOWN = 0x0002;
    const uint MOUSEEVENTF_LEFTUP = 0x0004;
    const uint MOUSEEVENTF_RIGHTDOWN = 0x0008;
    const uint MOUSEEVENTF_RIGHTUP = 0x0010;
    const uint MOUSEEVENTF_MIDDLEDOWN = 0x0020;
    const uint MOUSEEVENTF_MIDDLEUP = 0x0040;
    const uint MOUSEEVENTF_WHEEL = 0x0800;

    public static bool Focus(IntPtr hWnd)
    {
        if (GetForegroundWindow() == hWnd) return true;
        ShowWindow(hWnd, 9);
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
        SetForegroundWindow(hWnd);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        Thread.Sleep(220);
        return GetForegroundWindow() == hWnd;
    }

    static void MoveTo(int x, int y)
    {
        if (!SetCursorPos(x, y)) throw new Exception("SetCursorPos failed at " + x + "," + y);
        Thread.Sleep(110);
    }

    static void Button(uint down, uint up)
    {
        mouse_event(down, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(75);
        mouse_event(up, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(130);
    }

    public static void LeftClick(int x, int y) { MoveTo(x, y); Button(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP); }
    public static void RightClick(int x, int y) { MoveTo(x, y); Button(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP); }
    public static void MiddleClick(int x, int y) { MoveTo(x, y); Button(MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP); }

    public static void Drag(int x1, int y1, int x2, int y2)
    {
        MoveTo(x1, y1);
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(90);
        for (int step = 1; step <= 14; step++)
        {
            int x = x1 + (x2 - x1) * step / 14;
            int y = y1 + (y2 - y1) * step / 14;
            if (!SetCursorPos(x, y)) throw new Exception("SetCursorPos drag failed at step " + step);
            Thread.Sleep(38);
        }
        Thread.Sleep(90);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(160);
    }

    public static void Wheel(int x, int y, int delta)
    {
        MoveTo(x, y);
        mouse_event(MOUSEEVENTF_WHEEL, 0, 0, unchecked((uint)delta), UIntPtr.Zero);
        Thread.Sleep(200);
    }

    public static void Enter()
    {
        keybd_event(0x0D, 0x1C, 0, UIntPtr.Zero);
        Thread.Sleep(60);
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
    $wr = [RustShellMouseNative+RECT]::new()
    [void][RustShellMouseNative]::GetWindowRect($Handle, [ref]$wr)
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try {
        [void][RustShellMouseNative]::PrintWindow($Handle, $dc, 2)
    } finally {
        $graphics.ReleaseHdc($dc)
        $graphics.Dispose()
    }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

function Get-CellPoint(
    [RustShellMouseNative+POINT]$Origin, [double]$Scale, [double]$Padding,
    [double]$CellWidth, [double]$CellHeight, [int]$Column, [int]$Row
) {
    return @{
        X = $Origin.X + [int][Math]::Floor($Padding + ($Column + 0.5) * $CellWidth)
        Y = $Origin.Y + [int][Math]::Floor($Padding + ($Row + 0.5) * $CellHeight)
    }
}

function ConvertFrom-Hex([string]$Hex) {
    if ($Hex.Length % 2 -ne 0) { throw 'Probe returned an odd-length hex string.' }
    $bytes = [byte[]]::new($Hex.Length / 2)
    for ($i = 0; $i -lt $bytes.Length; $i++) {
        $bytes[$i] = [Convert]::ToByte($Hex.Substring($i * 2, 2), 16)
    }
    return [Text.Encoding]::ASCII.GetString($bytes)
}

function Find-Event($Events, [string]$Kind, [int]$X, [int]$Y, [int]$Start = 0) {
    for ($i = $Start; $i -lt $Events.Count; $i++) {
        $e = $Events[$i]
        if ($e.kind -eq $Kind -and [Math]::Abs($e.x - $X) -le 1 -and [Math]::Abs($e.y - $Y) -le 1) {
            return $i
        }
    }
    return -1
}

$process = $null
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'physical mouse input through release RustShell + ConPTY raw probe'
    status = 'running'
    dpi = 0
    raw_reports = ''
    events = @()
    checks = [ordered]@{}
    expected_milestones = @()
    stderr = ''
}
try {
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 60
        $process.Refresh()
    }
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell did not show its window for the mouse smoke.'
    }
    $readyDeadline = [DateTime]::UtcNow.AddSeconds(12)
    while (-not (Test-Path -LiteralPath $readyPath) -and -not $process.HasExited -and [DateTime]::UtcNow -lt $readyDeadline) {
        Start-Sleep -Milliseconds 80
        $process.Refresh()
    }
    if (-not (Test-Path -LiteralPath $readyPath)) {
        throw "Mouse probe did not become ready; title=$($process.MainWindowTitle)"
    }
    if (-not [RustShellMouseNative]::Focus($process.MainWindowHandle)) {
        throw 'Could not focus the mouse probe window.'
    }
    Start-Sleep -Milliseconds 450
    $origin = [RustShellMouseNative+POINT]::new()
    [void][RustShellMouseNative]::ClientToScreen($process.MainWindowHandle, [ref]$origin)
    $dpi = [RustShellMouseNative]::GetDpiForWindow($process.MainWindowHandle)
    $result.dpi = $dpi
    $scale = [double]$dpi / 96.0
    $padding = 10.0 * $scale
    $cellWidth = 13.36 * $scale
    $cellHeight = 20.0 * $scale
    $p = @{}
    foreach ($cell in @(
        @{ Name = 'click'; Column = 6; Row = 3 },
        @{ Name = 'right'; Column = 10; Row = 4 },
        @{ Name = 'middle'; Column = 14; Row = 5 },
        @{ Name = 'dragStart'; Column = 4; Row = 7 },
        @{ Name = 'dragEnd'; Column = 16; Row = 7 }
    )) {
        $point = Get-CellPoint $origin $scale $padding $cellWidth $cellHeight $cell.Column $cell.Row
        $p[$cell.Name] = $point
        $result.expected_milestones += [ordered]@{
            name = $cell.Name
            zero_based_column = $cell.Column
            zero_based_row = $cell.Row
            screen_x = $point.X
            screen_y = $point.Y
        }
    }

    [RustShellMouseNative]::LeftClick($p.click.X, $p.click.Y)
    [RustShellMouseNative]::RightClick($p.right.X, $p.right.Y)
    [RustShellMouseNative]::MiddleClick($p.middle.X, $p.middle.Y)
    [RustShellMouseNative]::Drag($p.dragStart.X, $p.dragStart.Y, $p.dragEnd.X, $p.dragEnd.Y)
    [RustShellMouseNative]::Wheel($p.dragEnd.X, $p.dragEnd.Y, 120)
    [RustShellMouseNative]::Wheel($p.dragEnd.X, $p.dragEnd.Y, -120)
    Save-WindowShot $process.MainWindowHandle $shotPath
    [RustShellMouseNative]::Enter()

    $reportDeadline = [DateTime]::UtcNow.AddSeconds(5)
    do {
        Start-Sleep -Milliseconds 80
        $reportText = Read-SharedText $reportPath
        $process.Refresh()
    } while ((-not $reportText.StartsWith('MOUSE_OK')) -and -not $process.HasExited -and [DateTime]::UtcNow -lt $reportDeadline)
    if (-not $reportText.StartsWith('MOUSE_OK')) {
        throw "Probe did not receive the terminating Enter; report=$reportText"
    }
    $match = [regex]::Match($reportText, '^MOUSE_OK bytes=(\d+) elapsed_ms=([0-9.]+) hex=([0-9a-f]*)$')
    if (-not $match.Success) { throw "Unexpected probe report: $reportText" }
    $reportedBytes = [int]$match.Groups[1].Value
    $rawHex = $match.Groups[3].Value
    $raw = ConvertFrom-Hex $rawHex
    $result.raw_reports = $raw.Replace([string][char]27, '<ESC>')
    $result.probe_elapsed_ms = [double]$match.Groups[2].Value
    if ($raw.Length -ne $reportedBytes) { throw 'Probe byte count does not match its hex payload.' }

    $events = @()
    foreach ($m in [regex]::Matches($raw, "\x1b\[<(\d+);(\d+);(\d+)([Mm])")) {
        $code = [int]$m.Groups[1].Value
        $x = [int]$m.Groups[2].Value
        $y = [int]$m.Groups[3].Value
        $final = $m.Groups[4].Value
        $kind = switch ($code) {
            35 { 'motion' }
            0 { if ($final -ceq 'M') { 'left_down' } else { 'left_up' } }
            1 { if ($final -ceq 'M') { 'middle_down' } else { 'middle_up' } }
            2 { if ($final -ceq 'M') { 'right_down' } else { 'right_up' } }
            32 { 'drag' }
            64 { 'wheel_up' }
            65 { 'wheel_down' }
            default { "unexpected_$code" }
        }
        if ($kind -eq 'drag' -and $final -cne 'M') { $kind = 'unexpected_drag_release' }
        $events += [pscustomobject]@{ kind = $kind; code = $code; x = $x; y = $y; final = $final }
    }
    $result.events = $events
    $covered = ([regex]::Matches($raw, "\x1b\[<\d+;\d+;\d+[Mm]") | ForEach-Object { $_.Value }) -join ''
    if ($covered -cne $raw) {
        $result.leftover = $raw.Replace($covered, '')
        throw "Probe received bytes that are not SGR mouse reports: $($result.raw_reports)"
    }

    $cursor = 0
    $milestones = @(
        @('motion', 7, 4), @('left_down', 7, 4), @('left_up', 7, 4),
        @('motion', 11, 5), @('right_down', 11, 5), @('right_up', 11, 5),
        @('motion', 15, 6), @('middle_down', 15, 6), @('middle_up', 15, 6),
        @('motion', 5, 8), @('left_down', 5, 8)
    )
    foreach ($milestone in $milestones) {
        $index = Find-Event $events $milestone[0] $milestone[1] $milestone[2] $cursor
        if ($index -lt 0) {
            throw "Missing ordered mouse report $($milestone[0]) at $($milestone[1]),$($milestone[2])."
        }
        $cursor = $index + 1
    }
    $dragRelease = -1
    for ($i = $cursor; $i -lt $events.Count; $i++) {
        if ($events[$i].kind -eq 'left_up') { $dragRelease = $i; break }
    }
    if ($dragRelease -lt 0) { throw 'No drag release report was received.' }
    $dragEvents = @($events[$cursor..($dragRelease - 1)] | Where-Object { $_.kind -eq 'drag' })
    if ($dragEvents.Count -lt 3) { throw "Only $($dragEvents.Count) drag reports were received." }
    if ([Math]::Abs($events[$dragRelease].x - 17) -gt 1 -or [Math]::Abs($events[$dragRelease].y - 8) -gt 1) {
        throw "Drag release at $($events[$dragRelease].x),$($events[$dragRelease].y) missed target 17,8."
    }
    $cursor = $dragRelease + 1
    $wheelUp = Find-Event $events 'wheel_up' 17 8 $cursor
    if ($wheelUp -lt 0) { throw 'Missing wheel-up report at the drag end cell.' }
    $wheelDown = Find-Event $events 'wheel_down' 17 8 ($wheelUp + 1)
    if ($wheelDown -lt 0) { throw 'Missing wheel-down report after wheel-up.' }

    $result.checks = [ordered]@{
        raw_report_bytes = $raw.Length
        event_count = $events.Count
        motion_reports = @($events | Where-Object { $_.kind -eq 'motion' }).Count
        left_click = $true
        right_click = $true
        middle_click = $true
        drag_reports = $dragEvents.Count
        drag_release_column = $events[$dragRelease].x
        drag_release_row = $events[$dragRelease].y
        wheel_up = $true
        wheel_down = $true
        every_byte_is_sgr_mouse = $true
    }
    $result.stderr = Read-SharedText $stderrPath
    if ($result.stderr -ne '') {
        throw "Desktop wrote stderr during mouse smoke: $($result.stderr)"
    }
    $result.status = 'ok'
} catch {
    $result.status = 'error'
    $result.error = $_.Exception.Message
    $result.stderr = Read-SharedText $stderrPath
    if (-not $result.raw_reports) {
        $probeText = Read-SharedText $reportPath
        if ($probeText) { $result.probe_report = $probeText }
    }
} finally {
    if ($null -ne $process -and -not $process.HasExited) {
        [void][RustShellMouseNative]::PostMessage($process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        if (-not $process.WaitForExit(3000)) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        }
    }
}
$json = $result | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($result['status'] -ne 'ok') { exit 1 }
