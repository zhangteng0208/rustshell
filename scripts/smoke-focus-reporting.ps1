[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',
    [string]$Probe = 'target\release\rustshell-pty-probe.exe',
    [string]$ResultDirectory = 'target\focus-smoke'
)

# Release GUI focus-reporting smoke. A protected console probe enables xterm
# mode 1004. Real system focus changes move between RustShell and a short-lived
# WinForms fixture; the child reports the raw VT bytes that survive ConPTY.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($Executable)) { $Executable = Join-Path $repoRoot $Executable }
if (-not [IO.Path]::IsPathRooted($Probe)) { $Probe = Join-Path $repoRoot $Probe }
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) { $ResultDirectory = Join-Path $repoRoot $ResultDirectory }
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $ResultDirectory -Force | Out-Null
$desktopPath = (Resolve-Path -LiteralPath $Executable).Path
$probePath = (Resolve-Path -LiteralPath $Probe).Path
$fixtureScript = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot 'focus-fixture.ps1')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'focus-config.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$reportPath = Join-Path $ResultDirectory 'probe-focus-report.txt'
$readyPath = "$reportPath.ready"
$resultPath = Join-Path $ResultDirectory 'focus-result.json'
$shotPath = Join-Path $ResultDirectory 'focus-probe.png'
$fixtureReady = Join-Path $ResultDirectory 'fixture.ready'
$fixtureStop = Join-Path $ResultDirectory 'fixture.stop'
foreach ($path in @($configPath, $stderrPath, $stdoutPath, $reportPath, $readyPath, $resultPath, $shotPath, $fixtureReady, $fixtureStop)) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}

$config = [ordered]@{
    version = 1
    default_profile = 'focus'
    auto_discover_profiles = $false
    profiles = @([ordered]@{
        id = 'focus'
        name = 'Focus Probe'
        program = $probePath
        args = @('focus', $reportPath)
        cwd = $repoRoot
        env = @{}
    })
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellFocusNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellFocusNative
{
    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)]
    struct INPUTUNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)]
    struct INPUT { public uint type; public INPUTUNION u; }
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)]
    struct POINT { public int X, Y; }

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);

    public static void Enter()
    {
        INPUT[] inputs = new INPUT[2];
        inputs[0].type = 1;
        inputs[0].u.ki.wVk = 0x0D;
        inputs[1].type = 1;
        inputs[1].u.ki.wVk = 0x0D;
        inputs[1].u.ki.dwFlags = 0x0002;
        uint sent = SendInput(2, inputs, Marshal.SizeOf(typeof(INPUT)));
        if (sent != 2)
            throw new Exception("Enter SendInput sent " + sent + "/2 error=" + Marshal.GetLastWin32Error());
    }

    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 10; attempt++)
        {
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(180);
                if (GetForegroundWindow() == hWnd) return true;
            }
            ShowWindow(hWnd, 9);
            Thread.Sleep(130);
            // Raise within the topmost band so an overlay cannot eat the real click.
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
            Thread.Sleep(160);
            if (GetForegroundWindow() == hWnd) return true;
            SetForegroundWindow(hWnd);
            Thread.Sleep(170);
            if (GetForegroundWindow() == hWnd) return true;
            RECT rect;
            POINT oldCursor;
            if (GetWindowRect(hWnd, out rect) && GetCursorPos(out oldCursor))
            {
                SetCursorPos(rect.L + 140, rect.T + 16);
                mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(45);
                mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(190);
                SetCursorPos(oldCursor.X, oldCursor.Y);
            }
            Thread.Sleep(160);
        }
        return GetForegroundWindow() == hWnd;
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
    $wr = [RustShellFocusNative+RECT]::new()
    if (-not [RustShellFocusNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellFocusNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

$fixtureProcess = $null
$appProcess = $null
$forcedClose = $false
$fixtureForced = $false
$errorText = ''
$actualHex = ''
$receivedBytes = $null
$probeElapsedMs = $null
$report = ''
$titleAtReport = ''
$transitions = @()
$focusEvents = @()
$traceProblems = @()
try {
    $fixtureProcess = Start-Process -FilePath (Get-Process -Id $PID).Path `
        -ArgumentList @('-NoLogo', '-NoProfile', '-STA', '-WindowStyle', 'Hidden', '-File', ('"' + $fixtureScript + '"'), '-ReadyFile', ('"' + $fixtureReady + '"'), '-StopFile', ('"' + $fixtureStop + '"')) `
        -PassThru
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    while (-not (Test-Path -LiteralPath $fixtureReady) -and -not $fixtureProcess.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 60
        $fixtureProcess.Refresh()
    }
    if (-not (Test-Path -LiteralPath $fixtureReady)) { throw 'The focus fixture did not become ready.' }
    $fixtureWindow = [IntPtr]([long](Read-SharedText $fixtureReady))
    if ($fixtureWindow -eq [IntPtr]::Zero) { throw 'The focus fixture returned an empty window handle.' }

    $priorTrace = $env:RUSTSHELL_TRACE_INPUT
    try {
        $env:RUSTSHELL_TRACE_INPUT = '1'
        $appProcess = Start-Process -FilePath $desktopPath `
            -ArgumentList @('--config', ('"' + $configPath + '"')) `
            -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    } finally {
        $env:RUSTSHELL_TRACE_INPUT = $priorTrace
    }
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    while (-not (Test-Path -LiteralPath $readyPath) -and -not $appProcess.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 60
        $appProcess.Refresh()
    }
    if (-not (Test-Path -LiteralPath $readyPath)) { throw "Probe did not become ready: $(Read-SharedText $stderrPath)" }
    do {
        $appProcess.Refresh()
        if ($appProcess.HasExited) { throw 'RustShell exited before the focus changes.' }
        Start-Sleep -Milliseconds 70
    } while ($appProcess.MainWindowHandle -eq [IntPtr]::Zero -and [DateTime]::UtcNow -lt $deadline)
    $window = $appProcess.MainWindowHandle
    if ($window -eq [IntPtr]::Zero) { throw 'RustShell did not expose its main window.' }
    Start-Sleep -Milliseconds 350

    # Each entry names the window that must really own foreground after Focus.
    foreach ($target in @('app', 'fixture', 'app', 'fixture', 'app')) {
        $handle = if ($target -eq 'app') { $window } else { $fixtureWindow }
        $owned = [RustShellFocusNative]::Focus($handle)
        $transitions += [ordered]@{ target = $target; foreground = $owned }
        if (-not $owned) { throw "Could not give the foreground to the $target window." }
        Start-Sleep -Milliseconds 320
    }
    $appProcess.Refresh()
    $titleAtReport = $appProcess.MainWindowTitle
    Save-WindowShot $window $shotPath
    [RustShellFocusNative]::Enter()
    # The first Enter belongs to the focused probe and ends its raw read. After
    # ConPTY closes, RustShell deliberately keeps its final exit notice until
    # a second Enter, so wait for that state instead of racing the probe exit.
    $exitDeadline = [DateTime]::UtcNow.AddSeconds(6)
    while (-not $appProcess.HasExited -and [DateTime]::UtcNow -lt $exitDeadline) {
        $appProcess.Refresh()
        if ($appProcess.HasExited) { break }
        if ($appProcess.MainWindowTitle -like '终端已退出*') { break }
        Start-Sleep -Milliseconds 70
    }
    if (-not $appProcess.HasExited) {
        $appProcess.Refresh()
        if ($appProcess.MainWindowTitle -notlike '终端已退出*') {
            throw "The probe ended but RustShell did not show its exit notice (title: $($appProcess.MainWindowTitle))."
        }
        Start-Sleep -Milliseconds 140
        [RustShellFocusNative]::Enter()
    }
    if (-not $appProcess.WaitForExit(5000)) {
        $forcedClose = $true
        $appProcess.Kill()
        $appProcess.WaitForExit(3000) | Out-Null
        throw 'RustShell did not exit normally after Enter ended the probe.'
    }
} catch {
    $errorText = $_.Exception.Message
} finally {
    if ($null -ne $appProcess -and -not $appProcess.HasExited) {
        $forcedClose = $true
        try { $appProcess.Kill(); $appProcess.WaitForExit(3000) | Out-Null } catch { }
    }
    if ($null -ne $fixtureProcess) {
        try {
            [IO.File]::WriteAllText($fixtureStop, 'stop')
            if (-not $fixtureProcess.WaitForExit(3000)) {
                $fixtureForced = $true
                $fixtureProcess.Kill()
                $fixtureProcess.WaitForExit(2000) | Out-Null
            }
        } catch { $fixtureForced = $true }
    }
}
if (Test-Path -LiteralPath $reportPath) {
    $report = Read-SharedText $reportPath
    if ($report -match '^FOCUS_OK bytes=(\d+) elapsed_ms=([0-9.]+) hex=([0-9a-f]*)$') {
        $receivedBytes = [int]$Matches[1]
        $probeElapsedMs = [double]::Parse($Matches[2], [Globalization.CultureInfo]::InvariantCulture)
        $actualHex = $Matches[3]
    } elseif ([string]::IsNullOrEmpty($errorText)) {
        $errorText = "Unexpected probe report: $report"
    }
} elseif ([string]::IsNullOrEmpty($errorText)) {
    $errorText = 'Probe did not produce a focus report.'
}
$stderrText = Read-SharedText $stderrPath
foreach ($line in @($stderrText -split "`r?`n" | Where-Object { -not [string]::IsNullOrEmpty($_) })) {
    if ($line -notmatch '^\[rustshell:input\] ') { $traceProblems += $line }
    if ($line -match '^\[rustshell:input\] focus (in|out) bytes=\[(.*?)\]$') {
        $focusEvents += [ordered]@{ direction = $Matches[1]; bytes = $Matches[2] }
    }
}
$expectedEvents = @('out', 'in', 'out', 'in')
$expectedHex = '1b5b4f1b5b491b5b4f1b5b49'
$matchesExpected = ($actualHex -ceq $expectedHex -and $receivedBytes -eq 12)
$matchesInternal = (@($focusEvents.direction).Count -eq 4 -and (@($focusEvents.direction) -join ',') -ceq ($expectedEvents -join ','))
$allForeground = (@($transitions.Count) -eq 5 -and @($transitions | Where-Object { -not $_.foreground }).Count -eq 0)
$exitCode = if ($null -ne $appProcess -and $appProcess.HasExited) { $appProcess.ExitCode } else { $null }
$fixtureExit = if ($null -ne $fixtureProcess -and $fixtureProcess.HasExited) { $fixtureProcess.ExitCode } else { $null }
$status = if ($matchesExpected -and $matchesInternal -and $allForeground -and $exitCode -eq 0 -and -not $forcedClose -and -not $fixtureForced -and $traceProblems.Count -eq 0 -and [string]::IsNullOrEmpty($errorText)) { 'ok' } else { 'error' }
$result = [ordered]@{
    timestamp = [DateTimeOffset]::Now.ToString('o')
    status = $status
    error = $errorText
    method = 'Release RustShell + raw ConPTY focus probe (mode 1004); real foreground transitions to a short-lived WinForms fixture and back, then real Enter.'
    transitions = @($transitions)
    expected_hex = $expectedHex
    actual_hex = $actualHex
    matches_expected_bytes = $matchesExpected
    internal_focus_events = @($focusEvents)
    matches_internal_focus_order = $matchesInternal
    trace_problems = @($traceProblems)
    bytes_received = $receivedBytes
    probe_elapsed_ms = $probeElapsedMs
    probe_report = $report
    window_title_before_enter = $titleAtReport
    app_exit_code = $exitCode
    forced_close = $forcedClose
    fixture_exit_code = $fixtureExit
    fixture_forced_close = $fixtureForced
    stderr = $stderrText
    screenshot = if (Test-Path -LiteralPath $shotPath) { $shotPath } else { '' }
    executable_sha256 = (Get-FileHash -LiteralPath $desktopPath -Algorithm SHA256).Hash
    probe_sha256 = (Get-FileHash -LiteralPath $probePath -Algorithm SHA256).Hash
}
[IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 10), $utf8)
[pscustomobject]@{
    status = $result.status
    error = $result.error
    actual_hex = $result.actual_hex
    internal_directions = @($focusEvents.direction) -join ','
    app_exit_code = $result.app_exit_code
    fixture_exit_code = $result.fixture_exit_code
    forced_close = $result.forced_close
    fixture_forced_close = $result.fixture_forced_close
    stderr_lines = @($stderrText -split "`r?`n" | Where-Object { $_ }).Count
    result = $resultPath
} | ConvertTo-Json -Depth 6
if ($status -ne 'ok') { exit 1 }
