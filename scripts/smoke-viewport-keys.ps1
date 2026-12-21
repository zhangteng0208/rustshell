param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$Probe = (Join-Path $PSScriptRoot '..\target\release\rustshell-pty-probe.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\viewport-keys-smoke')
)

# Drives a release build with real foreground keyboard input. A raw-input child
# prints enough history for local scrolling and reports the first bytes it gets.
# The local shortcuts must never reach that child.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$probeExe = (Resolve-Path -LiteralPath $Probe).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$configPath = Join-Path $outDir 'viewport-keys-config.json'
$reportPath = Join-Path $outDir 'scrollkeys-probe-report.txt'
$readyPath = "$reportPath.ready"
$stdoutPath = Join-Path $outDir 'desktop-stdout.txt'
$stderrPath = Join-Path $outDir 'desktop-stderr.txt'
$ownedNames = @(
    'viewport-keys-config.json', 'scrollkeys-probe-report.txt', 'scrollkeys-probe-report.txt.ready',
    'desktop-stdout.txt', 'desktop-stderr.txt', 'viewport-keys-result.json',
    '01-live-bottom.png', '02-page-up.png', '03-history-top.png', '04-returned-live.png',
    '05-before-input.png', '06-after-q-auto-return.png', '07-probe-exited-at-bottom.png'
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
function Send-ModifiedChord([uint16[]]$Modifiers, [uint16]$VirtualKey, [bool]$Extended) {
    [RustShellViewportKeysNative]::WithModifiers($Modifiers, $VirtualKey, $Extended)
}
$ctrlShift = [uint16[]]@(0x11, 0x10)
$ctrlOnly = [uint16[]]@(0x11)
$shiftOnly = [uint16[]]@(0x10)
$expectedActions = @(
    'page-up', 'page-down', 'top', 'line-down', 'line-up', 'bottom', 'page-up', 'page-down', 'page-up'
)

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
$trace = @()
$inputReturn = @()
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
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell release window did not become ready.'
    }
    $hwnd = $process.MainWindowHandle
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    while (-not (Test-Path -LiteralPath $readyPath) -and [DateTime]::UtcNow -lt $deadline) {
        $process.Refresh()
        if ($process.HasExited) { throw 'RustShell exited before the raw keyboard probe became ready.' }
        Start-Sleep -Milliseconds 45
    }
    if (-not (Test-Path -LiteralPath $readyPath)) { throw 'The raw keyboard probe did not become ready.' }
    $checks.probe_ready = $true
    # Let the final history rows / prompt-shaped bottom line commit before the
    # first screenshot and any scrolling.
    Start-Sleep -Milliseconds 1800
    Save-WindowShot $hwnd (Join-Path $outDir '01-live-bottom.png')
    $checks.starts_at_live_bottom = (@(Get-KeyScrollRows $stderrPath).Count -eq 0)
    if (-not $checks.starts_at_live_bottom) { throw 'A viewport record appeared before any scroll shortcut.' }
    if (-not [RustShellViewportKeysNative]::Focus($hwnd)) { throw 'Could not bring RustShell to the foreground.' }
    $process.Refresh()
    if ($process.MainWindowHandle -ne $hwnd) { throw 'The RustShell window handle changed before keyboard input.' }

    # Ctrl+Shift+PageUp / PageDown.
    Send-ModifiedChord $ctrlShift 0x21 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 1)
    Start-Sleep -Milliseconds 300
    Save-WindowShot $hwnd (Join-Path $outDir '02-page-up.png')
    $a = $trace[0]
    $checks.ctrl_shift_page_up_scrolls_into_history = (
        $a.action -eq 'page-up' -and $a.before -eq 0 -and $a.offset -gt 0 -and
        $a.history -gt 0 -and -not $a.alternate
    )
    if (-not $checks.ctrl_shift_page_up_scrolls_into_history) { throw "Unexpected first viewport record: $($a | ConvertTo-Json -Compress)" }
    Send-ModifiedChord $ctrlShift 0x22 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 2)
    $b = $trace[1]
    $checks.ctrl_shift_page_down_moves_toward_live = (
        $b.action -eq 'page-down' -and $b.before -eq $a.offset -and $b.offset -lt $b.before -and
        $b.offset -ge 0 -and $b.history -eq $a.history -and -not $b.alternate
    )
    if (-not $checks.ctrl_shift_page_down_moves_toward_live) { throw "Unexpected Ctrl+Shift+PageDown record: $($b | ConvertTo-Json -Compress)" }

    # Ctrl+Shift+Home reaches the oldest retained history.
    Send-ModifiedChord $ctrlShift 0x24 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 3)
    Start-Sleep -Milliseconds 300
    Save-WindowShot $hwnd (Join-Path $outDir '03-history-top.png')
    $c = $trace[2]
    $checks.ctrl_shift_home_reaches_oldest_history = (
        $c.action -eq 'top' -and $c.before -eq $b.offset -and $c.offset -eq $c.history -and
        $c.offset -gt $a.offset -and -not $c.alternate
    )
    if (-not $checks.ctrl_shift_home_reaches_oldest_history) { throw "Unexpected Ctrl+Shift+Home record: $($c | ConvertTo-Json -Compress)" }

    # Ctrl+Shift+Down then Up: exactly one line toward live, then away again.
    Send-ModifiedChord $ctrlShift 0x28 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 4)
    $d = $trace[3]
    $checks.ctrl_shift_arrow_down_moves_one_line_toward_live = (
        $d.action -eq 'line-down' -and $d.before -eq $c.offset -and $d.offset -eq ($c.offset - 1) -and
        $d.history -eq $c.history -and -not $d.alternate
    )
    if (-not $checks.ctrl_shift_arrow_down_moves_one_line_toward_live) { throw "Unexpected Ctrl+Shift+Down record: $($d | ConvertTo-Json -Compress)" }
    Send-ModifiedChord $ctrlShift 0x26 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 5)
    $e = $trace[4]
    $checks.ctrl_shift_arrow_up_moves_one_line_toward_history = (
        $e.action -eq 'line-up' -and $e.before -eq $d.offset -and $e.offset -eq $d.offset + 1 -and
        $e.offset -eq $c.offset -and $e.history -eq $c.history -and -not $e.alternate
    )
    if (-not $checks.ctrl_shift_arrow_up_moves_one_line_toward_history) { throw "Unexpected Ctrl+Shift+Up record: $($e | ConvertTo-Json -Compress)" }

    # Ctrl+Shift+End returns to live without sending an input byte.
    Send-ModifiedChord $ctrlShift 0x23 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 6)
    Start-Sleep -Milliseconds 300
    Save-WindowShot $hwnd (Join-Path $outDir '04-returned-live.png')
    $f = $trace[5]
    $checks.ctrl_shift_end_returns_to_live = (
        $f.action -eq 'bottom' -and $f.before -eq $e.offset -and $f.offset -eq 0 -and
        $f.history -eq $c.history -and -not $f.alternate
    )
    if (-not $checks.ctrl_shift_end_returns_to_live) { throw "Unexpected Ctrl+Shift+End record: $($f | ConvertTo-Json -Compress)" }

    # Shift+PageUp/PageDown without Ctrl are the xterm-style local aliases.
    Send-ModifiedChord $shiftOnly 0x21 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 7)
    $g = $trace[6]
    $checks.shift_page_up_scrolls_without_ctrl = (
        $g.action -eq 'page-up' -and $g.before -eq 0 -and $g.offset -eq $a.offset -and
        $g.history -eq $c.history -and -not $g.alternate
    )
    if (-not $checks.shift_page_up_scrolls_without_ctrl) { throw "Unexpected Shift+PageUp record: $($g | ConvertTo-Json -Compress)" }
    Send-ModifiedChord $shiftOnly 0x22 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 8)
    $h = $trace[7]
    $checks.shift_page_down_moves_toward_live_without_ctrl = (
        $h.action -eq 'page-down' -and $h.before -eq $g.offset -and $h.offset -lt $h.before -and
        $h.offset -ge 0 -and $h.history -eq $c.history -and -not $h.alternate
    )
    if (-not $checks.shift_page_down_moves_toward_live_without_ctrl) { throw "Unexpected Shift+PageDown record: $($h | ConvertTo-Json -Compress)" }
    Send-ModifiedChord $ctrlShift 0x21 $true
    $trace = @(Wait-KeyScrollRows $stderrPath 9)
    Start-Sleep -Milliseconds 300
    Save-WindowShot $hwnd (Join-Path $outDir '05-before-input.png')
    $i = $trace[8]
    $checks.page_up_before_real_input_is_nonzero = (
        $i.action -eq 'page-up' -and $i.before -eq $h.offset -and $i.offset -gt $i.before -and
        $i.offset -gt 0 -and $i.history -eq $c.history -and -not $i.alternate
    )
    if (-not $checks.page_up_before_real_input_is_nonzero) { throw "Unexpected pre-input PageUp record: $($i | ConvertTo-Json -Compress)" }
    $checks.all_nine_real_shortcut_actions_are_expected = (
        (($trace | ForEach-Object action) -join ',') -ceq ($expectedActions -join ',')
    )
    if (-not $checks.all_nine_real_shortcut_actions_are_expected) { throw 'The ordered real viewport shortcut trace differed from the expected actions.' }

    # Put q on the real clipboard and paste it with Ctrl+V. This avoids the
    # desktop's active IME turning a synthetic physical Q into a preedit. It is
    # still real user input for the child and must first snap the viewport to
    # the live bottom. Raw mode does not report it until Enter, so the report
    # file must not exist yet.
    try {
        $savedClipboard = Get-Clipboard -Raw -ErrorAction Stop
        $clipboardSaved = $true
    } catch { }
    Set-Clipboard -Value 'q'
    Send-ModifiedChord $ctrlOnly 0x56 $false
    $deadline = [DateTime]::UtcNow.AddMilliseconds(5000)
    do {
        $inputReturn = @(Get-InputReturnRows $stderrPath)
        if ($inputReturn.Count -ge 1) { break }
        Start-Sleep -Milliseconds 25
    } while ([DateTime]::UtcNow -lt $deadline)
    if ($inputReturn.Count -ne 1) { throw 'No input-return viewport record appeared for the real q key.' }
    Start-Sleep -Milliseconds 320
    Save-WindowShot $hwnd (Join-Path $outDir '06-after-q-auto-return.png')
    $checks.first_real_input_returns_from_nonzero_to_live = (
        $inputReturn[0].before -eq $i.offset -and $inputReturn[0].before -gt 0 -and $inputReturn[0].offset -eq 0
    )
    if (-not $checks.first_real_input_returns_from_nonzero_to_live) { throw "Unexpected input-return record: $($inputReturn[0] | ConvertTo-Json -Compress)" }
    $checks.raw_child_has_not_reported_before_enter = -not (Test-Path -LiteralPath $reportPath)
    if (-not $checks.raw_child_has_not_reported_before_enter) { throw 'The raw probe reported bytes before Enter was pressed.' }

    # Enter completes the raw child's line. The report proves that only q (0x71)
    # arrived: all nine local shortcuts, Ctrl+V's chord and Enter itself were
    # consumed locally. The pasted q is the only payload byte.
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
    $checks.real_q_only_reaches_raw_child = ($probeBytes -eq 1 -and $probeHex -ceq '71')
    if (-not $checks.real_q_only_reaches_raw_child) { throw "Unexpected raw child bytes: count=$probeBytes hex=$probeHex" }
    $deadline = [DateTime]::UtcNow.AddSeconds(4)
    do {
        Start-Sleep -Milliseconds 60
        $process.Refresh()
    } while (-not $process.HasExited -and $process.MainWindowTitle -notlike '*终端已退出*' -and [DateTime]::UtcNow -lt $deadline)
    Save-WindowShot $hwnd (Join-Path $outDir '07-probe-exited-at-bottom.png')

    # First Enter belonged to the raw child. A second real Enter acknowledges
    # the exit notice and closes the desktop window normally.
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
$trace = @(Get-KeyScrollRows $stderrPath)
$inputReturn = @(Get-InputReturnRows $stderrPath)
$checks.clean_stdout = $stdoutText.Length -eq 0
$checks.no_unexpected_stderr = $unexpectedStderr.Count -eq 0
$checks.normal_desktop_exit = (-not $forcedClose -and $appExitCode -eq 0)
if ($failure -eq '' -and -not $checks.clean_stdout) { $failure = 'RustShell wrote unexpected stdout.' }
if ($failure -eq '' -and -not $checks.no_unexpected_stderr) { $failure = 'RustShell wrote unexpected stderr.' }
if ($failure -eq '' -and -not $checks.normal_desktop_exit) { $failure = "RustShell did not exit normally (code=$appExitCode forced=$forcedClose)." }
if ($failure -eq '' -and ($checks.Values -contains $false)) { $failure = 'One or more viewport evidence checks failed.' }

$result = [ordered]@{
    status = if ($failure -eq '') { 'ok' } else { 'error' }
    error = $failure
    timestamp = $timestamp
    method = 'Release GUI, real foreground input; isolated raw ConPTY probe, no mouse reporting'
    input_mode = 'real SendInput shortcuts, clipboard Ctrl+V q, real Enter; extended scancodes for navigation keys'
    expected_actions = $expectedActions
    viewport_trace = $trace
    input_return_trace = $inputReturn
    checks = $checks
    probe_report = $probeReportText.Trim()
    probe_bytes = $probeBytes
    probe_hex = $probeHex
    app_exit_code = $appExitCode
    forced_close = $forcedClose
    unexpected_stderr = $unexpectedStderr
    executable_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash
    probe_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $probeExe).Hash
    screenshots = @('01-live-bottom.png', '02-page-up.png', '03-history-top.png', '04-returned-live.png', '05-before-input.png', '06-after-q-auto-return.png', '07-probe-exited-at-bottom.png')
}
[IO.File]::WriteAllText((Join-Path $outDir 'viewport-keys-result.json'), ($result | ConvertTo-Json -Depth 10), $utf8)
Write-Output ($result | ConvertTo-Json -Depth 10)
if ($failure -ne '') { throw $failure }
