param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$Probe = (Join-Path $PSScriptRoot '..\target\release\rustshell-pty-probe.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\clear-scrollback-smoke')
)

# Drives a release build with real foreground keyboard input. A raw-input child
# prints enough history to browse, then verifies that Ctrl+Shift+K drops only
# the retained history, returns to an untouched live screen, and is a no-op on
# repetition. The local shortcuts must never reach that child.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$probeExe = (Resolve-Path -LiteralPath $Probe).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$configPath = Join-Path $outDir 'clear-scrollback-config.json'
$reportPath = Join-Path $outDir 'scrollkeys-probe-report.txt'
$readyPath = "$reportPath.ready"
$stdoutPath = Join-Path $outDir 'desktop-stdout.txt'
$stderrPath = Join-Path $outDir 'desktop-stderr.txt'
$ownedNames = @(
    'clear-scrollback-config.json', 'scrollkeys-probe-report.txt', 'scrollkeys-probe-report.txt.ready',
    'desktop-stdout.txt', 'desktop-stderr.txt', 'clear-scrollback-result.json',
    '01-live-bottom.png', '02-history-top.png', '03-cleared-at-live.png',
    '04-second-clear-noop.png', '05-top-with-empty-history.png', '06-probe-exited-after-clear.png'
)
foreach ($name in $ownedNames) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellViewportKeysNative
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
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll", SetLastError = true)] static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint mapType);

    const uint KEYUP = 0x0002;
    const uint EXTENDED = 0x0001;

    static INPUT Key(ushort vk, uint flags)
    {
        INPUT input = new INPUT();
        input.type = 1;
        input.u.ki.wVk = vk;
        input.u.ki.dwFlags = flags;
        if ((flags & EXTENDED) != 0)
            input.u.ki.wScan = (ushort)MapVirtualKeyW(vk, 0);
        return input;
    }
    static void SendOne(INPUT item)
    {
        uint sent = SendInput(1, new INPUT[] { item }, Marshal.SizeOf(typeof(INPUT)));
        if (sent != 1)
            throw new Exception("SendInput sent " + sent + "/1 error=" + Marshal.GetLastWin32Error());
        Thread.Sleep(55);
    }
    public static void Tap(ushort vk, bool extended)
    {
        uint flags = extended ? EXTENDED : 0;
        SendOne(Key(vk, flags));
        SendOne(Key(vk, flags | KEYUP));
    }
    public static void WithModifiers(ushort[] modifiers, ushort key, bool extended)
    {
        foreach (ushort modifier in modifiers) SendOne(Key(modifier, 0));
        Tap(key, extended);
        for (int i = modifiers.Length - 1; i >= 0; i--) SendOne(Key(modifiers[i], KEYUP));
    }
    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 8; attempt++)
        {
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(150); if (GetForegroundWindow() == hWnd) return true; }
            ShowWindow(hWnd, 9);
            Thread.Sleep(150);
            // A desktop capture utility may keep a full-screen topmost selector.
            // Raise this fixture in the topmost band until the real click lands.
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002);
            Thread.Sleep(200);
            if (GetForegroundWindow() == hWnd) return true;
            SetForegroundWindow(hWnd);
            Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd) return true;
            RECT rect;
            POINT oldCursor;
            if (GetWindowRect(hWnd, out rect) && GetCursorPos(out oldCursor))
            {
                SetCursorPos(rect.L + 120, rect.T + 16);
                mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(45);
                mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(170);
                SetCursorPos(oldCursor.X, oldCursor.Y);
            }
            Thread.Sleep(180);
        }
        return GetForegroundWindow() == hWnd;
    }
}
'@
Add-Type -AssemblyName System.Drawing

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new(
        $Path, [IO.FileMode]::Open, [IO.FileAccess]::Read,
        ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    )
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Save-WindowShot([IntPtr]$Handle, [string]$Path) {
    $wr = [RustShellViewportKeysNative+RECT]::new()
    if (-not [RustShellViewportKeysNative]::GetWindowRect($Handle, [ref]$wr)) {
        throw 'GetWindowRect failed while capturing the viewport.'
    }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellViewportKeysNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}
function Get-KeyScrollRows([string]$Path) {
    $rows = @()
    $text = Read-SharedText $Path
    foreach ($line in ($text -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] viewport key-scroll action=(line-up|line-down|page-up|page-down|top|bottom) before=(\d+) offset=(\d+) history=(\d+) alternate=(true|false)$') {
            $rows += [pscustomobject]@{
                action = $Matches[1]; before = [int]$Matches[2]; offset = [int]$Matches[3]
                history = [int]$Matches[4]; alternate = ($Matches[5] -eq 'true')
            }
        }
    }
    return $rows
}
function Get-InputReturnRows([string]$Path) {
    $rows = @()
    $text = Read-SharedText $Path
    foreach ($line in ($text -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] viewport input-return before=(\d+) offset=(\d+)$') {
            $rows += [pscustomobject]@{ before = [int]$Matches[1]; offset = [int]$Matches[2] }
        }
    }
    return $rows
}
function Wait-KeyScrollRows([string]$Path, [int]$Count, [int]$TimeoutMs = 5000) {
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    do {
        $rows = @(Get-KeyScrollRows $Path)
        if ($rows.Count -ge $Count) { return $rows }
        Start-Sleep -Milliseconds 30
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed-out waiting for viewport trace record $Count."
}
function Get-ClearRows([string]$Path) {
    $rows = @()
    $text = Read-SharedText $Path
    foreach ($line in ($text -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] viewport clear-scrollback previous_history=(\d+) changed=(true|false) before=(\d+) offset=(\d+) history=(\d+) alternate=(true|false)$') {
            $rows += [pscustomobject]@{
                previous_history = [int]$Matches[1]; changed = ($Matches[2] -eq 'true')
                before = [int]$Matches[3]; offset = [int]$Matches[4]
                history = [int]$Matches[5]; alternate = ($Matches[6] -eq 'true')
            }
        }
    }
    return $rows
}
function Wait-ClearRows([string]$Path, [int]$Count, [int]$TimeoutMs = 5000) {
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    do {
        $rows = @(Get-ClearRows $Path)
        if ($rows.Count -ge $Count) { return $rows }
        Start-Sleep -Milliseconds 30
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed-out waiting for clear-scrollback trace record $Count."
}
function Send-ModifiedChord([uint16[]]$Modifiers, [uint16]$VirtualKey, [bool]$Extended) {
    [RustShellViewportKeysNative]::WithModifiers($Modifiers, $VirtualKey, $Extended)
}
$ctrlShift = [uint16[]]@(0x11, 0x10)
$ctrlOnly = [uint16[]]@(0x11)

$config = [ordered]@{
    version = 1
    default_profile = 'scrollkeys'
    auto_discover_profiles = $false
    profiles = @([ordered]@{
        id = 'scrollkeys'; name = 'Raw keyboard history probe'; program = $probeExe
        args = @('scrollkeys', $reportPath); cwd = $PSScriptRoot | Split-Path -Parent; env = @{}
    })
}
[IO.File]::WriteAllText($configPath, ($config | ConvertTo-Json -Depth 8), $utf8)

$checks = [ordered]@{}
$failure = ''
$scrollTrace = @()
$clearTrace = @()
$probeHex = ''
$probeBytes = -1
$probeReportText = ''
$appExitCode = -1
$forcedClose = $false
$process = $null
$clipboardSaved = $false
$savedClipboard = $null
$oldTraceInput = [Environment]::GetEnvironmentVariable('RUSTSHELL_TRACE_INPUT', 'Process')
$timestamp = [DateTimeOffset]::Now.ToString('o')
try {
    $env:RUSTSHELL_TRACE_INPUT = '1'
    $process = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) `
        -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    $deadline = [DateTime]::UtcNow.AddSeconds(14)
    do {
        Start-Sleep -Milliseconds 70
        $process.Refresh()
    } while (-not $process.HasExited -and ($process.MainWindowHandle -eq [IntPtr]::Zero -or $process.MainWindowTitle -notlike '*RustShell*') -and [DateTime]::UtcNow -lt $deadline)
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) { throw 'RustShell release window did not become ready.' }
    $hwnd = $process.MainWindowHandle
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    while (-not (Test-Path -LiteralPath $readyPath) -and [DateTime]::UtcNow -lt $deadline) {
        $process.Refresh()
        if ($process.HasExited) { throw 'RustShell exited before the raw keyboard probe became ready.' }
        Start-Sleep -Milliseconds 45
    }
    if (-not (Test-Path -LiteralPath $readyPath)) { throw 'The raw keyboard probe did not become ready.' }
    $checks.probe_ready = $true
    Start-Sleep -Milliseconds 1800
    Save-WindowShot $hwnd (Join-Path $outDir '01-live-bottom.png')
    $checks.starts_at_live_bottom_without_viewport_actions = (
        @(Get-KeyScrollRows $stderrPath).Count -eq 0 -and @(Get-ClearRows $stderrPath).Count -eq 0
    )
    if (-not $checks.starts_at_live_bottom_without_viewport_actions) { throw 'A viewport action appeared before any shortcut.' }
    if (-not [RustShellViewportKeysNative]::Focus($hwnd)) { throw 'Could not bring RustShell to the foreground.' }
    $process.Refresh()
    if ($process.MainWindowHandle -ne $hwnd) { throw 'The RustShell window handle changed before keyboard input.' }

    # Browse the old history first, so clearing happens from a nonzero offset.
    Send-ModifiedChord $ctrlShift 0x24 $true
    $scrollTrace = @(Wait-KeyScrollRows $stderrPath 1)
    Start-Sleep -Milliseconds 350
    Save-WindowShot $hwnd (Join-Path $outDir '02-history-top.png')
    $top = $scrollTrace[0]
    $checks.local_ctrl_shift_home_reaches_nonempty_history = (
        $top.action -eq 'top' -and $top.before -eq 0 -and $top.offset -gt 0 -and
        $top.history -gt 0 -and $top.offset -eq $top.history -and -not $top.alternate
    )
    if (-not $checks.local_ctrl_shift_home_reaches_nonempty_history) { throw "Unexpected initial top record: $($top | ConvertTo-Json -Compress)" }

    # Ctrl+Shift+K discards the retained rows and returns to the live screen.
    Send-ModifiedChord $ctrlShift 0x4B $false
    $clearTrace = @(Wait-ClearRows $stderrPath 1)
    Start-Sleep -Milliseconds 350
    Save-WindowShot $hwnd (Join-Path $outDir '03-cleared-at-live.png')
    $first = $clearTrace[0]
    $checks.first_clear_discards_retained_history_and_returns_live = (
        $first.previous_history -eq $top.history -and $first.previous_history -gt 0 -and
        $first.changed -and $first.before -eq $top.offset -and $first.before -gt 0 -and
        $first.offset -eq 0 -and $first.history -eq 0 -and -not $first.alternate
    )
    if (-not $checks.first_clear_discards_retained_history_and_returns_live) { throw "Unexpected first clear record: $($first | ConvertTo-Json -Compress)" }
    $checks.raw_child_still_running_after_clear = (-not $process.HasExited -and -not (Test-Path -LiteralPath $reportPath))
    if (-not $checks.raw_child_still_running_after_clear) { throw 'The raw child exited or reported input during the local clear.' }

    # Repeating the command on an empty history must be a reported no-op.
    Send-ModifiedChord $ctrlShift 0x4B $false
    $clearTrace = @(Wait-ClearRows $stderrPath 2)
    Start-Sleep -Milliseconds 350
    Save-WindowShot $hwnd (Join-Path $outDir '04-second-clear-noop.png')
    $second = $clearTrace[1]
    $checks.repeated_clear_is_a_noop = (
        $second.previous_history -eq 0 -and -not $second.changed -and $second.before -eq 0 -and
        $second.offset -eq 0 -and $second.history -eq 0 -and -not $second.alternate
    )
    if (-not $checks.repeated_clear_is_a_noop) { throw "Unexpected repeated clear record: $($second | ConvertTo-Json -Compress)" }

    # Asking for the top again stays on the live screen with zero retained rows.
    Send-ModifiedChord $ctrlShift 0x24 $true
    $scrollTrace = @(Wait-KeyScrollRows $stderrPath 2)
    Start-Sleep -Milliseconds 350
    Save-WindowShot $hwnd (Join-Path $outDir '05-top-with-empty-history.png')
    $bounded = $scrollTrace[1]
    $checks.top_without_history_stays_at_live_offset = (
        $bounded.action -eq 'top' -and $bounded.before -eq 0 -and $bounded.offset -eq 0 -and
        $bounded.history -eq 0 -and -not $bounded.alternate
    )
    if (-not $checks.top_without_history_stays_at_live_offset) { throw "Unexpected bounded top record: $($bounded | ConvertTo-Json -Compress)" }

    # Paste q through the real clipboard to prove keyboard input still reaches
    # the same raw child after clearing. Its report must remain absent until Enter.
    try {
        $savedClipboard = Get-Clipboard -Raw -ErrorAction Stop
        $clipboardSaved = $true
    } catch { }
    Set-Clipboard -Value 'q'
    Send-ModifiedChord $ctrlOnly 0x56 $false
    Start-Sleep -Milliseconds 350
    $checks.raw_child_has_not_reported_before_enter = (
        -not $process.HasExited -and -not (Test-Path -LiteralPath $reportPath)
    )
    if (-not $checks.raw_child_has_not_reported_before_enter) { throw 'The raw probe exited or reported before Enter was pressed.' }

    [RustShellViewportKeysNative]::Tap(0x0D, $false)
    $deadline = [DateTime]::UtcNow.AddMilliseconds(6000)
    do {
        $probeReportText = Read-SharedText $reportPath
        if ($probeReportText -match '^SCROLLKEYS_OK bytes=(\d+) elapsed_ms=[0-9.]+ hex=([0-9a-f]+)\s*$') { break }
        Start-Sleep -Milliseconds 30
    } while ([DateTime]::UtcNow -lt $deadline)
    if ($probeReportText -notmatch '^SCROLLKEYS_OK bytes=(\d+) elapsed_ms=[0-9.]+ hex=([0-9a-f]+)\s*$') {
        throw "Raw keyboard probe did not produce a valid report: $probeReportText"
    }
    $probeBytes = [int]$Matches[1]
    $probeHex = $Matches[2]
    $checks.real_q_only_reaches_raw_child_after_local_shortcuts = ($probeBytes -eq 1 -and $probeHex -ceq '71')
    if (-not $checks.real_q_only_reaches_raw_child_after_local_shortcuts) { throw "Unexpected raw child bytes: count=$probeBytes hex=$probeHex" }
    $deadline = [DateTime]::UtcNow.AddSeconds(4)
    do {
        Start-Sleep -Milliseconds 60
        $process.Refresh()
    } while (-not $process.HasExited -and $process.MainWindowTitle -notlike '*终端已退出*' -and [DateTime]::UtcNow -lt $deadline)
    Start-Sleep -Milliseconds 200
    Save-WindowShot $hwnd (Join-Path $outDir '06-probe-exited-after-clear.png')

    # The first Enter belongs to the raw child; the second acknowledges exit.
    [RustShellViewportKeysNative]::Tap(0x0D, $false)
    $exited = $process.WaitForExit(7000)
    if (-not $exited) { throw 'A real Enter after the raw child exit did not close RustShell.' }
    $appExitCode = $process.ExitCode
} catch {
    $failure = $_.Exception.Message
} finally {
    if ($null -ne $process) {
        Try { $process.Refresh() } Catch { }
        if (-not $process.HasExited) {
            $forcedClose = $true
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            Try { [void]$process.WaitForExit(3000) } Catch { }
        }
        Try { $appExitCode = $process.ExitCode } Catch { }
    }
    if ($null -eq $oldTraceInput) { Remove-Item Env:RUSTSHELL_TRACE_INPUT -ErrorAction SilentlyContinue }
    else { $env:RUSTSHELL_TRACE_INPUT = $oldTraceInput }
    if ($clipboardSaved) {
        try {
            if ($null -eq $savedClipboard) { Set-Clipboard -Value '' }
            else { Set-Clipboard -Value $savedClipboard }
        } catch { }
    }
}

$stderrText = Read-SharedText $stderrPath
$stdoutText = Read-SharedText $stdoutPath
$unexpectedStderr = @()
foreach ($line in ($stderrText -split "`r?`n")) {
    if ($line.Length -gt 0 -and -not $line.StartsWith('[rustshell:input] ')) { $unexpectedStderr += $line }
}
$scrollTrace = @(Get-KeyScrollRows $stderrPath)
$clearTrace = @(Get-ClearRows $stderrPath)
$screenshots = @(
    '01-live-bottom.png', '02-history-top.png', '03-cleared-at-live.png',
    '04-second-clear-noop.png', '05-top-with-empty-history.png', '06-probe-exited-after-clear.png'
)
$shotHashes = [ordered]@{}
foreach ($name in $screenshots) {
    $path = Join-Path $outDir $name
    if (Test-Path -LiteralPath $path) { $shotHashes[$name] = (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash }
}
$stable = (
    $shotHashes.Count -ge 5 -and $shotHashes[$screenshots[0]] -eq $shotHashes[$screenshots[2]] -and
    $shotHashes[$screenshots[2]] -eq $shotHashes[$screenshots[3]] -and
    $shotHashes[$screenshots[3]] -eq $shotHashes[$screenshots[4]]
)
$checks.baseline_restored_noop_and_empty_top_are_pixel_identical = $stable
if ($failure -eq '' -and -not $stable) { $failure = 'Live pixels changed across clearing, the repeated no-op, or bounded top.' }
$checks.clean_stdout = $stdoutText.Length -eq 0
$checks.no_unexpected_stderr = $unexpectedStderr.Count -eq 0
$checks.normal_desktop_exit = (-not $forcedClose -and $appExitCode -eq 0)
if ($failure -eq '' -and -not $checks.clean_stdout) { $failure = 'RustShell wrote unexpected stdout.' }
if ($failure -eq '' -and -not $checks.no_unexpected_stderr) { $failure = 'RustShell wrote unexpected stderr.' }
if ($failure -eq '' -and -not $checks.normal_desktop_exit) { $failure = "RustShell did not exit normally (code=$appExitCode forced=$forcedClose)." }
if ($failure -eq '' -and ($checks.Values -contains $false)) { $failure = 'One or more clear-scrollback evidence checks failed.' }

$result = [ordered]@{
    status = if ($failure -eq '') { 'ok' } else { 'error' }
    error = $failure
    timestamp = $timestamp
    completed_at = [DateTimeOffset]::Now.ToString('o')
    method = 'Release GUI, real foreground input; isolated raw ConPTY probe, no mouse reporting'
    input_mode = 'real SendInput Ctrl+Shift+Home/Ctrl+Shift+K/Ctrl+V q/Enter; extended scancode for Home only'
    scroll_trace = $scrollTrace
    clear_trace = $clearTrace
    checks = $checks
    probe_report = $probeReportText.Trim()
    probe_bytes = $probeBytes
    probe_hex = $probeHex
    app_exit_code = $appExitCode
    forced_close = $forcedClose
    unexpected_stderr = $unexpectedStderr
    executable_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash
    probe_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $probeExe).Hash
    screenshots = $screenshots
    screenshot_sha256 = $shotHashes
}
[IO.File]::WriteAllText((Join-Path $outDir 'clear-scrollback-result.json'), ($result | ConvertTo-Json -Depth 10), $utf8)
Write-Output ($result | ConvertTo-Json -Depth 10)
if ($failure -ne '') { throw $failure }
