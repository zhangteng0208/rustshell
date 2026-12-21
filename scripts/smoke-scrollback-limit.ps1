param(
    [string]$Executable = '',
    [string]$Probe = '',
    [string]$ResultDirectory = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$repo = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($Executable)) { $Executable = Join-Path $repo 'target\release\rustshell-desktop.exe' }
if ([string]::IsNullOrWhiteSpace($Probe)) { $Probe = Join-Path $repo 'target\release\rustshell-pty-probe.exe' }
if ([string]::IsNullOrWhiteSpace($ResultDirectory)) { $ResultDirectory = Join-Path $repo 'target\scrollback-limit-smoke' }
$Executable = [System.IO.Path]::GetFullPath($Executable)
$Probe = [System.IO.Path]::GetFullPath($Probe)
$outDir = [System.IO.Path]::GetFullPath($ResultDirectory)
if (!(Test-Path -LiteralPath $Executable -PathType Leaf)) { throw "Missing RustShell executable: $Executable" }
if (!(Test-Path -LiteralPath $Probe -PathType Leaf)) { throw "Missing probe executable: $Probe" }
[void][System.IO.Directory]::CreateDirectory($outDir)

$configPath = Join-Path $outDir 'scrollback-limit-config.json'
$reportPath = Join-Path $outDir 'scrollback-report.txt'
$readyPath = "$reportPath.ready"
$batchPath = "$reportPath.batch"
$stdout1 = Join-Path $outDir 'desktop-stdout-1.txt'
$stderr1 = Join-Path $outDir 'desktop-stderr-1.txt'
$stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
$stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
$resultPath = Join-Path $outDir 'scrollback-limit-result.json'
$assets = @($configPath, $reportPath, $readyPath, $batchPath, $stdout1, $stderr1, $stdout2, $stderr2, $resultPath,
    '01-baseline-top-1500.png', '02-panel-baseline-1500.png', '03-panel-decreased-500.png',
    '04-top-after-decrease-500.png', '05-panel-raised-2500.png', '06-after-new-output-1701.png',
    '07-panel-decrease-after-fill.png', '08-top-after-trimming-filled.png',
    '09-restarted-top-500.png', '10-panel-after-raise-2500.png', '00-before-first-send.png',
    '05-panel-raised-1500.png', '06-after-new-output-1700.png', '10-panel-after-raise-1500.png')
foreach ($name in $assets) {
    $path = Join-Path $outDir $name
    if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force }
}

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellScrollbackLimitNative
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)]
    public struct KEYBDINPUT
    {
        public ushort wVk, wScan;
        public uint dwFlags, time;
        public IntPtr dwExtraInfo;
    }
    [StructLayout(LayoutKind.Explicit)]
    public struct INPUT
    {
        [FieldOffset(0)] public uint type;
        [FieldOffset(8)] public KEYBDINPUT ki;
        [FieldOffset(8)] public MOUSEINPUT mi;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct MOUSEINPUT
    {
        public int dx, dy;
        public uint mouseData, dwFlags, time;
        public IntPtr dwExtraInfo;
    }
    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] private static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] private static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] private static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] private static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] private static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] private static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr info);
    [DllImport("user32.dll")] private static extern uint MapVirtualKey(uint code, uint mapType);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    private const uint EXTENDED = 1;
    private static IntPtr targetWindow = IntPtr.Zero;

    public static void Tap(ushort vk, bool extended)
    {
        Focus(targetWindow);
        TapCore(vk, extended);
    }
    private static void TapCore(ushort vk, bool extended)
    {
        Key(vk, 0, extended);
        Thread.Sleep(45);
        Key(vk, 2, extended);
        Thread.Sleep(55);
    }
    private static void Key(ushort vk, uint flags, bool extended)
    {
        INPUT item = new INPUT();
        item.type = 1;
        item.ki.wVk = vk;
        item.ki.dwFlags = flags | (extended ? EXTENDED : 0);
        if (extended) { item.ki.wScan = (ushort)MapVirtualKey(vk, 0); }
        INPUT[] one = new INPUT[] { item };
        if (SendInput(1, one, Marshal.SizeOf(typeof(INPUT))) != 1) { throw new System.ComponentModel.Win32Exception(); }
    }
    public static void WithModifiers(ushort[] modifiers, ushort vk, bool extended)
    {
        Focus(targetWindow);
        foreach (ushort modifier in modifiers) { Key(modifier, 0, false); Thread.Sleep(45); }
        TapCore(vk, extended);
        for (int i = modifiers.Length - 1; i >= 0; i--) { Key(modifiers[i], 2, false); Thread.Sleep(45); }
    }
    public static void Focus(IntPtr hWnd)
    {
        targetWindow = hWnd;
        for (int attempt = 0; attempt < 10; attempt++)
        {
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(160); return; }
            ShowWindow(hWnd, 9);
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002);
            Thread.Sleep(160);
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(160); return; }
            SetForegroundWindow(hWnd);
            Thread.Sleep(160);
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(160); return; }
            RECT rect;
            POINT old;
            GetWindowRect(hWnd, out rect);
            GetCursorPos(out old);
            SetCursorPos(rect.Left + 120, rect.Top + 16);
            mouse_event(2, 0, 0, 0, UIntPtr.Zero);
            mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            SetCursorPos(old.X, old.Y);
            Thread.Sleep(180);
        }
        throw new InvalidOperationException("Could not bring the release RustShell window to the foreground.");
    }
}
'@

function Read-SharedText([string]$Path) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { return '' }
    $stream = [System.IO.FileStream]::new($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read,
        ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
    $reader = [System.IO.StreamReader]::new($stream, [System.Text.Encoding]::UTF8, $true)
    try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
}

function Save-WindowShot([IntPtr]$Hwnd, [string]$Path) {
    $rect = New-Object RustShellScrollbackLimitNative+RECT
    if (![RustShellScrollbackLimitNative]::GetWindowRect($Hwnd, [ref]$rect)) { throw 'GetWindowRect failed.' }
    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top
    if ($width -le 0 -or $height -le 0) { throw 'Window has no printable area.' }
    $bitmap = [System.Drawing.Bitmap]::new($width, $height)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $hdc = $graphics.GetHdc()
    try { $printed = [RustShellScrollbackLimitNative]::PrintWindow($Hwnd, $hdc, 2) }
    finally { $graphics.ReleaseHdc($hdc); $graphics.Dispose() }
    if (!$printed) { $bitmap.Dispose(); throw 'PrintWindow failed.' }
    try { $bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png) } finally { $bitmap.Dispose() }
}

function Wait-Condition([scriptblock]$Condition, [string]$Description, [int]$TimeoutMs = 9000, [int]$PollMs = 100) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $TimeoutMs) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds $PollMs
    }
    throw "Timed out after $TimeoutMs ms waiting for $Description."
}

function Get-KeyScrollRows([string]$Path) {
    $rows = @()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] viewport key-scroll action=(?<action>\S+) before=(?<before>\d+) offset=(?<offset>\d+) history=(?<history>\d+) alternate=(?<alt>true|false)$') {
            $rows += [pscustomobject][ordered]@{ action = $Matches.action; before = [int]$Matches.before; offset = [int]$Matches.offset; history = [int]$Matches.history; alternate = [bool]::Parse($Matches.alt) }
        }
    }
    return $rows
}

function Get-LimitRows([string]$Path) {
    $rows = @()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] scrollback limit=(?<limit>\d+) updated=(?<updated>\d+) active_history=(?<history>\d+)$') {
            $rows += [pscustomobject][ordered]@{ limit = [int]$Matches.limit; updated = [int]$Matches.updated; active_history = [int]$Matches.history }
        }
    }
    return $rows
}

function Get-ReturnRows([string]$Path) {
    $rows = @()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] viewport input-return before=(?<before>\d+) offset=0$') {
            $rows += [pscustomobject][ordered]@{ before = [int]$Matches.before; offset = 0 }
        }
    }
    return $rows
}

function Get-UnexpectedStderr([string]$Path) {
    $unexpected = @()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line.Length -gt 0 -and $line -notmatch '^\[rustshell:(input|event|lat)\] ') { $unexpected += $line }
    }
    return $unexpected
}

function Get-DiskScrollback([string]$Path) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    try {
        $saved = (Get-Content -LiteralPath $Path -Raw) | ConvertFrom-Json
        return [int]$saved.terminal.scrollback
    } catch { return $null }
}

$result = [ordered]@{
    status = 'running'; error = ''; timestamp = (Get-Date).ToString('o'); method = ''
    executable = $Executable; probe = $Probe; checks = [ordered]@{}
    key_scroll_trace_1 = @(); scrollback_trace_1 = @(); input_return_trace = @()
    scrollback_trace_after_fill = @(); key_scroll_trace_2 = @(); probe_report_1 = ''
    probe_report_2 = ''; first_exit_code = $null; second_exit_code = $null
    forced_close = $false; first_unexpected_stderr = @(); second_unexpected_stderr = @()
}
$process1 = $null
$process2 = $null
$oldClipboard = $null
$hadClipboard = $false
$oldTrace = $env:RUSTSHELL_TRACE_INPUT
$hadTrace = Test-Path Env:RUSTSHELL_TRACE_INPUT

try {
    try { $oldClipboard = Get-Clipboard -Raw; $hadClipboard = $true } catch { $hadClipboard = $false }

    $profile = [ordered]@{
        id = 'scrollback'; name = 'Raw bounded scrollback probe'; program = $Probe
        args = @('scrollback', $reportPath, '2200', '1200'); cwd = $repo; env = @{}
    }
    $config = [ordered]@{ version = 1; default_profile = 'scrollback'; auto_discover_profiles = $false; terminal = @{ scrollback = 1500 }; profiles = @($profile) }
    [System.IO.File]::WriteAllText($configPath, ($config | ConvertTo-Json -Depth 8), [System.Text.UTF8Encoding]::new($false))
    $env:RUSTSHELL_TRACE_INPUT = '1'

    $process1 = Start-Process -FilePath $Executable -ArgumentList @('--config', "`"$configPath`"") -WorkingDirectory $repo -PassThru -RedirectStandardOutput $stdout1 -RedirectStandardError $stderr1
    Wait-Condition { $process1.Refresh(); $process1.MainWindowHandle -ne [IntPtr]::Zero -and $process1.MainWindowTitle -match 'RustShell' -and (Test-Path -LiteralPath $readyPath) } 'first release window and probe ready file' 15000
    $process1.Refresh()
    $hwnd = $process1.MainWindowHandle
    [RustShellScrollbackLimitNative]::Focus($hwnd)
    $result.startup_focus = [ordered]@{ hwnd = $hwnd.ToInt64(); foreground = [RustShellScrollbackLimitNative]::GetForegroundWindow().ToInt64(); title = $process1.MainWindowTitle }
    Start-Sleep -Milliseconds 1000
    [RustShellScrollbackLimitNative]::Focus($hwnd)
    $result.before_first_send = [ordered]@{ foreground = [RustShellScrollbackLimitNative]::GetForegroundWindow().ToInt64(); title = $process1.MainWindowTitle }

    # A real Ctrl+Home reaches the local viewport before any raw probe sees a byte.
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11,0x10), 0x24, $true)
    Wait-Condition { @((Get-KeyScrollRows $stderr1)).Count -ge 1 } 'first local top command'
    Start-Sleep -Milliseconds 220
    $rows = @(Get-KeyScrollRows $stderr1)
    $r = $rows[0]
    $result.key_scroll_trace_1 = $rows
    $result.checks.local_ctrl_home_reaches_history_top = ($r.action -eq 'top' -and $r.before -eq 0 -and $r.offset -eq 1500 -and $r.history -eq 1500 -and !$r.alternate)
    Save-WindowShot $hwnd (Join-Path $outDir '01-baseline-top-1500.png')

    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11,0x10), 0x23, $true)
    Wait-Condition { @((Get-KeyScrollRows $stderr1)).Count -ge 2 } 'local return to bottom'
    $rows = @(Get-KeyScrollRows $stderr1)
    $r = $rows[1]
    $result.checks.local_ctrl_end_returns_bottom = ($r.action -eq 'bottom' -and $r.before -eq 1500 -and $r.offset -eq 0 -and $r.history -eq 1500 -and !$r.alternate)

    # Open the real settings overlay, select the numeric row, and decrease by one step.
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11), 0xBC, $false)
    Start-Sleep -Milliseconds 260
    [RustShellScrollbackLimitNative]::Tap(0x23, $true)
    Start-Sleep -Milliseconds 220
    Save-WindowShot $hwnd (Join-Path $outDir '02-panel-baseline-1500.png')
    [RustShellScrollbackLimitNative]::Tap(0x25, $true)
    Wait-Condition { @((Get-LimitRows $stderr1)).Count -ge 1 -and (Get-DiskScrollback $configPath) -eq 500 } 'immediate 500 line limit and atomic save'
    Start-Sleep -Milliseconds 230
    $limits = @(Get-LimitRows $stderr1)
    $result.checks.decrease_saves_atomically = ((Get-DiskScrollback $configPath) -eq 500)
    $result.checks.decrease_immediately_trims_active_history = ($limits[0].limit -eq 500 -and $limits[0].updated -eq 1 -and $limits[0].active_history -eq 500)
    Save-WindowShot $hwnd (Join-Path $outDir '03-panel-decreased-500.png')
    [RustShellScrollbackLimitNative]::Tap(0x1B, $false)
    Start-Sleep -Milliseconds 320

    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11,0x10), 0x24, $true)
    Wait-Condition { @((Get-KeyScrollRows $stderr1)).Count -ge 3 } 'top after immediate trim'
    Start-Sleep -Milliseconds 220
    $r = @(Get-KeyScrollRows $stderr1)[2]
    $result.checks.trimmed_history_is_navigable = ($r.action -eq 'top' -and $r.before -eq 0 -and $r.offset -eq 500 -and $r.history -eq 500 -and !$r.alternate)
    Save-WindowShot $hwnd (Join-Path $outDir '04-top-after-decrease-500.png')

    # Raising the cap must not invent old rows; scrollback grows only with new output.
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11), 0xBC, $false)
    Start-Sleep -Milliseconds 260
    [RustShellScrollbackLimitNative]::Tap(0x23, $true)
    Start-Sleep -Milliseconds 180
    [RustShellScrollbackLimitNative]::Tap(0x27, $true)
    Wait-Condition { @((Get-LimitRows $stderr1)).Count -ge 2 -and (Get-DiskScrollback $configPath) -eq 1500 } 'intermediate 1500 line limit and atomic save'
    [RustShellScrollbackLimitNative]::Tap(0x27, $true)
    Wait-Condition { @((Get-LimitRows $stderr1)).Count -ge 3 -and (Get-DiskScrollback $configPath) -eq 2500 } 'immediate 2500 line limit and atomic save'
    Start-Sleep -Milliseconds 230
    $limits = @(Get-LimitRows $stderr1)
    $result.checks.increase_saves_without_fabricating_history = ($limits[1].limit -eq 1500 -and $limits[2].limit -eq 2500 -and $limits[1].updated -eq 1 -and $limits[2].updated -eq 1 -and $limits[1].active_history -eq 500 -and $limits[2].active_history -eq 500 -and (Get-DiskScrollback $configPath) -eq 2500)
    Save-WindowShot $hwnd (Join-Path $outDir '05-panel-raised-2500.png')
    [RustShellScrollbackLimitNative]::Tap(0x1B, $false)
    Start-Sleep -Milliseconds 320

    # Paste one raw byte through the real clipboard path while still inspecting history.
    Set-Clipboard -Value 'm'
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11), 0x56, $false)
    Wait-Condition { Test-Path -LiteralPath $batchPath } 'second raw probe batch after paste' 12000
    Start-Sleep -Milliseconds 300
    $returns = @(Get-ReturnRows $stderr1)
    $result.input_return_trace = $returns
    $result.checks.real_keyboard_input_returns_to_live_viewport = ($returns.Count -ge 1 -and $returns[0].before -eq 500 -and $returns[0].offset -eq 0)
    $limits = @(Get-LimitRows $stderr1)
    $result.scrollback_trace_after_fill = $limits
    $batch = Read-SharedText $batchPath
    $result.checks.second_probe_batch_emitted = ($batch -match '^lines=1200 next=3400')
    Save-WindowShot $hwnd (Join-Path $outDir '06-after-new-output-1701.png')

    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11,0x10), 0x24, $true)
    Wait-Condition { @((Get-KeyScrollRows $stderr1)).Count -ge 4 } 'top after new output'
    Start-Sleep -Milliseconds 220
    $r = @(Get-KeyScrollRows $stderr1)[3]
    $result.checks.filled_history_is_navigable = ($r.action -eq 'top' -and $r.before -eq 0 -and $r.offset -eq $r.history -and $r.history -gt 1500 -and $r.history -le 1800 -and !$r.alternate)
    $result.checks.new_output_grows_history_only_within_new_cap = ($r.history -gt 1500 -and $r.history -lt 2500)

    # Reduce again after growth: the freshly retained 1700 rows are trimmed to the latest 500.
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11), 0xBC, $false)
    Start-Sleep -Milliseconds 260
    [RustShellScrollbackLimitNative]::Tap(0x23, $true)
    Start-Sleep -Milliseconds 180
    [RustShellScrollbackLimitNative]::Tap(0x25, $true)
    Wait-Condition { @((Get-LimitRows $stderr1)).Count -ge 4 -and (Get-DiskScrollback $configPath) -eq 1500 } 'first decrease of refilled history'
    [RustShellScrollbackLimitNative]::Tap(0x25, $true)
    Wait-Condition { @((Get-LimitRows $stderr1)).Count -ge 5 -and (Get-DiskScrollback $configPath) -eq 500 } 'trimming the refilled history to its final 500 lines'
    Start-Sleep -Milliseconds 230
    $limits = @(Get-LimitRows $stderr1)
    $result.scrollback_trace_1 = $limits
    $result.checks.refilled_history_trims_immediately = ($limits[3].limit -eq 1500 -and $limits[4].limit -eq 500 -and $limits[4].updated -eq 1 -and $limits[4].active_history -eq 500 -and (Get-DiskScrollback $configPath) -eq 500)
    Save-WindowShot $hwnd (Join-Path $outDir '07-panel-decrease-after-fill.png')
    [RustShellScrollbackLimitNative]::Tap(0x1B, $false)
    Start-Sleep -Milliseconds 320

    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11,0x10), 0x24, $true)
    Wait-Condition { @((Get-KeyScrollRows $stderr1)).Count -ge 5 } 'top after retrimming refilled history'
    Start-Sleep -Milliseconds 250
    $rows = @(Get-KeyScrollRows $stderr1)
    $r = $rows[4]
    $result.key_scroll_trace_2 = $rows
    $result.checks.retrimmed_history_is_navigable = ($r.action -eq 'top' -and $r.before -eq 500 -and $r.offset -eq 500 -and $r.history -eq 500 -and !$r.alternate)
    Save-WindowShot $hwnd (Join-Path $outDir '08-top-after-trimming-filled.png')

    # Ctrl+End is local. A plain Enter is the only raw input of the first probe.
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11,0x10), 0x23, $true)
    Wait-Condition { @((Get-KeyScrollRows $stderr1)).Count -ge 6 } 'bottom before probe exit'
    Start-Sleep -Milliseconds 160
    [RustShellScrollbackLimitNative]::Tap(0x0D, $false)
    Wait-Condition { (Read-SharedText $reportPath) -match '^SCROLLBACK_OK ' } 'first raw probe completion report'
    $result.probe_report_1 = (Read-SharedText $reportPath).Trim()
    $result.checks.probe_received_only_pasted_m_and_enter = ($result.probe_report_1 -match '^SCROLLBACK_OK bytes=2 emitted=true elapsed_ms=[0-9.]+ hex=6d0d$')
    Wait-Condition { $process1.Refresh(); $process1.HasExited -or $process1.MainWindowTitle -match '已退出|exited' } 'normal first terminal exit notice' 6000
    Start-Sleep -Milliseconds 300
    [RustShellScrollbackLimitNative]::Tap(0x0D, $false)
    Wait-Condition { $process1.Refresh(); $process1.HasExited } 'first RustShell normal close' 9000
    $process1.Refresh()
    $result.first_exit_code = $process1.ExitCode
    $result.first_unexpected_stderr = @(Get-UnexpectedStderr $stderr1)
    $result.checks.first_process_exits_normally = ($result.first_exit_code -eq 0 -and $result.first_unexpected_stderr.Count -eq 0 -and (Read-SharedText $stdout1).Trim().Length -eq 0)

    # Re-launch with the same saved file. Final disk value is 500, so use the settings UI
    # in this process to return the persisted fixture to its final 1500 cap.
    foreach ($path in @($reportPath, $readyPath, $batchPath)) { if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force } }
    $process2 = Start-Process -FilePath $Executable -ArgumentList @('--config', "`"$configPath`"") -WorkingDirectory $repo -PassThru -RedirectStandardOutput $stdout2 -RedirectStandardError $stderr2
    Wait-Condition { $process2.Refresh(); $process2.MainWindowHandle -ne [IntPtr]::Zero -and $process2.MainWindowTitle -match 'RustShell' -and (Test-Path -LiteralPath $readyPath) } 'restarted release window and fresh probe ready file' 15000
    $process2.Refresh()
    $hwnd2 = $process2.MainWindowHandle
    [RustShellScrollbackLimitNative]::Focus($hwnd2)
    Start-Sleep -Milliseconds 1800
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11,0x10), 0x24, $true)
    Wait-Condition { @((Get-KeyScrollRows $stderr2)).Count -ge 1 } 'restarted local top command'
    Start-Sleep -Milliseconds 230
    $r = @(Get-KeyScrollRows $stderr2)[0]
    $result.checks.restart_uses_saved_500_limit = ($r.action -eq 'top' -and $r.offset -eq 500 -and $r.history -eq 500 -and !$r.alternate)
    Save-WindowShot $hwnd2 (Join-Path $outDir '09-restarted-top-500.png')
    [RustShellScrollbackLimitNative]::WithModifiers([uint16[]]@(0x11), 0xBC, $false)
    Start-Sleep -Milliseconds 260
    [RustShellScrollbackLimitNative]::Tap(0x23, $true)
    Start-Sleep -Milliseconds 220
    [RustShellScrollbackLimitNative]::Tap(0x27, $true)
    Wait-Condition { @((Get-LimitRows $stderr2)).Count -ge 1 -and (Get-DiskScrollback $configPath) -eq 1500 } 'restarted UI raising saved cap to 1500'
    [RustShellScrollbackLimitNative]::Tap(0x27, $true)
    Wait-Condition { @((Get-LimitRows $stderr2)).Count -ge 2 -and (Get-DiskScrollback $configPath) -eq 2500 } 'restarted UI raising saved cap to 2500'
    Start-Sleep -Milliseconds 230
    $limits2 = @(Get-LimitRows $stderr2)
    $result.restart_scrollback_trace = $limits2
    $result.checks.restarted_ui_saves_final_2500 = ($limits2[0].limit -eq 1500 -and $limits2[1].limit -eq 2500 -and $limits2[0].active_history -eq 500 -and $limits2[1].active_history -eq 500 -and (Get-DiskScrollback $configPath) -eq 2500)
    Save-WindowShot $hwnd2 (Join-Path $outDir '10-panel-after-raise-2500.png')
    [RustShellScrollbackLimitNative]::Tap(0x1B, $false)
    Start-Sleep -Milliseconds 300
    [RustShellScrollbackLimitNative]::Tap(0x0D, $false)
    Wait-Condition { (Read-SharedText $reportPath) -match '^SCROLLBACK_OK ' } 'second raw probe completion report'
    $result.probe_report_2 = (Read-SharedText $reportPath).Trim()
    $result.checks.second_probe_received_plain_enter = ($result.probe_report_2 -match '^SCROLLBACK_OK bytes=1 emitted=false elapsed_ms=[0-9.]+ hex=0d$')
    Wait-Condition { $process2.Refresh(); $process2.HasExited -or $process2.MainWindowTitle -match '已退出|exited' } 'normal second terminal exit notice' 6000
    Start-Sleep -Milliseconds 300
    [RustShellScrollbackLimitNative]::Tap(0x0D, $false)
    Wait-Condition { $process2.Refresh(); $process2.HasExited } 'second RustShell normal close' 9000
    $process2.Refresh()
    $result.second_exit_code = $process2.ExitCode
    $result.second_unexpected_stderr = @(Get-UnexpectedStderr $stderr2)
    $result.checks.second_process_exits_normally = ($result.second_exit_code -eq 0 -and $result.second_unexpected_stderr.Count -eq 0 -and (Read-SharedText $stdout2).Trim().Length -eq 0)
    $failed = @($result.checks.GetEnumerator() | Where-Object { !$_.Value } | ForEach-Object { $_.Key })
    $result.status = if ($failed.Count -eq 0) { 'ok' } else { 'error' }
    if ($failed.Count -gt 0) { $result.error = 'Checks failed: ' + ($failed -join ', ') }
    $result.method = 'Two release GUI launches, raw bounded-history probe with 2200 initial and 1200 later lines; real SendInput settings/navigation and clipboard paste; printed frame capture after each visible change; isolated config, disk readback, per-session history traces, and plain Enter exits.'
}
catch {
    $result.status = 'error'
    $result.error = $_.Exception.Message
}
finally {
    foreach ($proc in @($process1, $process2)) {
        if ($null -ne $proc) {
            try { $proc.Refresh(); if (!$proc.HasExited) { $proc.Kill($true); $proc.WaitForExit(3000); $result.forced_close = $true } } catch { }
        }
    }
    if ($hadTrace) { $env:RUSTSHELL_TRACE_INPUT = $oldTrace } else { Remove-Item Env:RUSTSHELL_TRACE_INPUT -ErrorAction SilentlyContinue }
    if ($hadClipboard) { try { Set-Clipboard -Value $oldClipboard } catch { } }
    $result.completed_at = (Get-Date).ToString('o')
    [System.IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 14), [System.Text.UTF8Encoding]::new($false))
}

Write-Output "$($result.status): $resultPath"
if ($result.status -ne 'ok') { Write-Output $result.error; exit 1 }
