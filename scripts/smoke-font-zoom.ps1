param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$Probe = (Join-Path $PSScriptRoot '..\target\release\rustshell-pty-probe.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\font-zoom-smoke')
)

# Drives the release window with native keyboard chords while a raw-input child
# is running. Ctrl+= / Ctrl+- / Ctrl+0 change only the type size, survive a
# read-only save failure and a process restart, and never leak to the child.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$probeExe = (Resolve-Path -LiteralPath $Probe).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$configPath = Join-Path $outDir 'font-zoom-config.json'
$initialPath = Join-Path $outDir 'initial-config.json'
$reportPath = Join-Path $outDir 'zoom-keys-report.txt'
$readyPath = "$reportPath.ready"
$firstReportPath = Join-Path $outDir 'first-keys-report.txt'
$stderrFirst = Join-Path $outDir 'desktop-first-stderr.txt'
$stdoutFirst = Join-Path $outDir 'desktop-first-stdout.txt'
$stderrSecond = Join-Path $outDir 'desktop-second-stderr.txt'
$stdoutSecond = Join-Path $outDir 'desktop-second-stdout.txt'
$resultPath = Join-Path $outDir 'result.json'
$shotNames = @(
    '01-startup-default-15.png', '02-first-increase-16.png', '03-second-increase-17.png',
    '04-decrease-16.png', '05-shift-increase-17.png', '06-reset-15.png',
    '07-final-increased-18.png', '08-first-raw-child-exited.png',
    '09-restarted-saved-18.png', '10-restarted-settings-18pt.png'
)
$ownedPaths = @(
    $configPath, $initialPath, $reportPath, $readyPath, $firstReportPath, $stderrFirst,
    $stdoutFirst, $stderrSecond, $stdoutSecond, $resultPath
) + @($shotNames | ForEach-Object { Join-Path $outDir $_ })
foreach ($owned in $ownedPaths) {
    if (Test-Path -LiteralPath $owned -PathType Leaf) { Remove-Item -LiteralPath $owned -Force }
}

$initialSettings = [ordered]@{
    version = 1
    default_profile = 'zoom-sample'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'zoom-sample'; name = 'Font zoom probe'; program = $probeExe
            args = @('keys', $reportPath); cwd = $repoRoot; env = @{}
        }
    )
}
[IO.File]::WriteAllText($configPath, ($initialSettings | ConvertTo-Json -Depth 8) + "`n", $utf8)
[IO.File]::WriteAllBytes($initialPath, [IO.File]::ReadAllBytes($configPath))

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class RustShellFontZoomNative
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
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll", SetLastError = true)] static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hWnd, StringBuilder name, int capacity);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);

    const uint KEYUP = 0x0002;
    const uint EXTENDED = 0x0001;
    static INPUT Key(ushort vk, uint flags)
    {
        INPUT input = new INPUT();
        input.type = 1;
        input.u.ki.wVk = vk;
        input.u.ki.dwFlags = flags;
        if ((flags & EXTENDED) != 0) input.u.ki.wScan = (ushort)MapVirtualKeyW(vk, 0);
        return input;
    }
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint mapType);
    static void Send(INPUT[] items)
    {
        uint sent = SendInput((uint)items.Length, items, Marshal.SizeOf(typeof(INPUT)));
        if (sent != items.Length) throw new Exception("SendInput sent " + sent + "/" + items.Length + " error=" + Marshal.GetLastWin32Error());
    }
    static void SendOne(INPUT item)
    {
        Send(new INPUT[] { item });
        Thread.Sleep(65);
    }
    public static void Tap(ushort vk, bool extended)
    {
        uint flags = extended ? EXTENDED : 0;
        SendOne(Key(vk, flags));
        SendOne(Key(vk, flags | KEYUP));
    }
    public static void Chord(ushort modifier, ushort key)
    {
        SendOne(Key(modifier, 0));
        SendOne(Key(key, 0));
        SendOne(Key(key, KEYUP));
        SendOne(Key(modifier, KEYUP));
    }
    public static void ChordShift(ushort modifier, ushort shift, ushort key)
    {
        SendOne(Key(modifier, 0));
        SendOne(Key(shift, 0));
        SendOne(Key(key, 0));
        SendOne(Key(key, KEYUP));
        SendOne(Key(shift, KEYUP));
        SendOne(Key(modifier, KEYUP));
    }
    public static void ChordExtended(ushort modifier, ushort key)
    {
        SendOne(Key(modifier, 0));
        SendOne(Key(key, EXTENDED));
        SendOne(Key(key, EXTENDED | KEYUP));
        SendOne(Key(modifier, KEYUP));
    }
    public static IntPtr FindDialog(int processId)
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
    public static bool DialogCommand(IntPtr dialog, int command)
    {
        return PostMessage(dialog, 0x0111, (IntPtr)command, IntPtr.Zero);
    }
    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 10; ++attempt)
        {
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(170);
                if (GetForegroundWindow() == hWnd) return true;
            }
            ShowWindow(hWnd, 9);
            Thread.Sleep(140);
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
            SetForegroundWindow(hWnd);
            Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(160);
                if (GetForegroundWindow() == hWnd) return true;
            }
            RECT rect;
            POINT oldCursor;
            if (GetWindowRect(hWnd, out rect) && GetCursorPos(out oldCursor))
            {
                SetCursorPos(rect.L + 180, rect.T + 16);
                Thread.Sleep(55);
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
Add-Type -AssemblyName System.Drawing

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read,
        ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Get-BytesSha256([byte[]]$Bytes) {
    return [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes))
}
function Get-FileSha256([string]$Path) {
    return Get-BytesSha256 ([IO.File]::ReadAllBytes($Path))
}
function Wait-Until([scriptblock]$Condition, [int]$TimeoutMs, [string]$Description) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $TimeoutMs) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 40
    }
    throw "Timed out after $TimeoutMs ms waiting for $Description."
}
function Get-ConfigSize {
    $cfg = (Read-SharedText $configPath) | ConvertFrom-Json
    $appearance = $cfg.PSObject.Properties['appearance']
    if ($null -eq $appearance -or $null -eq $appearance.Value) { return 15.0 }
    return [double]$appearance.Value.font_size
}
function Get-StartupEvent([string]$Path) {
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:event\] font startup family="([^"]+)" cell_width=([0-9.]+) cell_height=([0-9.]+) installed=(\d+) size=([0-9.]+)$') {
            $inv = [Globalization.CultureInfo]::InvariantCulture
            return [pscustomobject]@{
                family = $Matches[1]; cell_width = [double]::Parse($Matches[2], $inv)
                cell_height = [double]::Parse($Matches[3], $inv); installed = [int]$Matches[4]
                size = [double]::Parse($Matches[5], $inv)
            }
        }
    }
    return $null
}
function Get-ZoomEvents([string]$Path) {
    $items = [Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -notmatch '^\[rustshell:event\] font zoom action=(increase|decrease|reset) previous_size=([0-9.]+) requested_size=([0-9.]+) saved=(true|false) size=([0-9.]+) cell_width=([0-9.]+) cell_height=([0-9.]+)$') { continue }
        $inv = [Globalization.CultureInfo]::InvariantCulture
        $items.Add([pscustomobject]@{
            action = $Matches[1]; previous_size = [double]::Parse($Matches[2], $inv)
            requested_size = [double]::Parse($Matches[3], $inv); saved = ($Matches[4] -eq 'true')
            size = [double]::Parse($Matches[5], $inv); cell_width = [double]::Parse($Matches[6], $inv)
            cell_height = [double]::Parse($Matches[7], $inv)
        })
    }
    return $items.ToArray()
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $path = Join-Path $outDir $Name
    $wr = [RustShellFontZoomNative+RECT]::new()
    if (-not [RustShellFontZoomNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { if (-not [RustShellFontZoomNative]::PrintWindow($Handle, $dc, 2)) { throw 'PrintWindow failed.' } }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    try { $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png) } finally { $bitmap.Dispose() }
    $bytes = [IO.File]::ReadAllBytes($path)
    $script:result.screenshots[$Name] = [ordered]@{ bytes = $bytes.Length; sha256 = (Get-BytesSha256 $bytes) }
}
function Require-Focus([IntPtr]$Handle) {
    if (-not [RustShellFontZoomNative]::Focus($Handle)) { throw 'Could not bring the release RustShell window to the foreground.' }
}
function Wait-MainWindow([Diagnostics.Process]$Process, [string]$Description) {
    Wait-Until {
        $p = Get-Process -Id $Process.Id -ErrorAction SilentlyContinue
        if ($p) { $p.Refresh() }
        $p -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -match 'RustShell'
    } 10000 $Description
    $Process.Refresh()
    if ($Process.MainWindowHandle -eq [IntPtr]::Zero) { throw 'RustShell did not expose a main window.' }
}
function Get-KeysProbe {
    $items = @(Get-Process -Name 'rustshell-pty-probe' -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $probeExe })
    if ($items.Count -ne 1) { throw "Expected one raw keys probe, found $($items.Count)." }
    return $items[0]
}
function Stop-RustShell([Diagnostics.Process]$Process) {
    if ($Process.HasExited) { return $false }
    $seenDialog = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $Process.HasExited; $attempt++) {
        if (-not [RustShellFontZoomNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Could not post WM_CLOSE.' }
        Start-Sleep -Milliseconds 180
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not $Process.HasExited -and $clock.ElapsedMilliseconds -lt 3500) {
            $dialog = [RustShellFontZoomNative]::FindDialog($Process.Id)
            if ($dialog -ne [IntPtr]::Zero) { $seenDialog = $true; [void][RustShellFontZoomNative]::DialogCommand($dialog, 6) }
            [void]$Process.WaitForExit(160)
        }
    }
    if (-not $Process.HasExited) { throw 'RustShell did not exit normally after WM_CLOSE.' }
    $Process.WaitForExit()
    return $seenDialog
}
function Get-UnexpectedTrace([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -ne '' -and $_ -notmatch '^\[rustshell:(event|input)\] ' })
}
function Wait-ZoomCount([string]$Path, [int]$Count) {
    Wait-Until { @(Get-ZoomEvents $Path).Count -ge $Count } 5000 "zoom event $Count"
    $items = @(Get-ZoomEvents $Path)
    if ($items.Count -ne $Count) { throw "Expected $Count zoom events, got $($items.Count)." }
    return $items[$Count - 1]
}
function Invoke-Zoom([IntPtr]$Handle, [string]$Kind) {
    Require-Focus $Handle
    switch ($Kind) {
        'increase' { [RustShellFontZoomNative]::Chord(0x11, 0xBB) }
        'shift-increase' { [RustShellFontZoomNative]::ChordShift(0x11, 0xA0, 0xBB) }
        'decrease' { [RustShellFontZoomNative]::Chord(0x11, 0xBD) }
        'reset' { [RustShellFontZoomNative]::Chord(0x11, 0x30) }
        default { throw "Unknown zoom chord $Kind" }
    }
}
function Wait-RawReport([string]$Path) {
    Wait-Until {
        $text = Read-SharedText $Path
        $text -match '^KEYS_OK bytes=7 elapsed_ms=[0-9.]+ hex=1b5b32343b357e\r?\n?$'
    } 7000 'raw keys report with only the sentinel'
    return (Read-SharedText $Path).Trim()
}

$script:result = [ordered]@{
    timestamp = (Get-Date).ToString('o'); completed_at = $null; status = 'running'; error = ''
    method = 'release GUI with raw-input ConPTY child -> native system keyboard -> immediate font rebuild and atomic save -> restart'
    executable = $exe; executable_sha256 = (Get-FileSha256 $exe)
    probe = $probeExe; probe_sha256 = (Get-FileSha256 $probeExe)
    config = $configPath; dpi = $null; screenshots = [ordered]@{}; checks = [ordered]@{}
    zoom_events_first = @(); zoom_events_second = @(); startup_first = $null; startup_second = $null
    initial_config_sha256 = $null; config_after_failed_save_sha256 = $null; final_config_sha256 = $null
    initial_font_size = $null; final_font_size = $null
    first_probe_pid = $null; second_probe_pid = $null; first_desktop_pid = $null; second_desktop_pid = $null
    first_raw_report = ''; second_raw_report = ''; first_exit_code = $null; second_exit_code = $null
    first_close_dialog = $false; second_close_dialog = $false; forced_close = $false; children_reaped = $false
    unexpected_stderr_first = @(); unexpected_stderr_second = @(); stdout_bytes_first = $null; stdout_bytes_second = $null
}
function Require-Check([string]$Name, [bool]$Value) {
    $script:result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name" }
}

$firstProcess = $null
$secondProcess = $null
$ownedProbePids = [Collections.Generic.List[int]]::new()
$windowDpi = $null
$readonlySet = $false
$oldEnv = @{}
$configInitialBytes = [IO.File]::ReadAllBytes($configPath)
$initialHash = Get-BytesSha256 $configInitialBytes
$script:result.initial_config_sha256 = $initialHash

try {
    $existing = @(Get-Process -Name 'rustshell-desktop','rustshell-pty-probe' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -ieq $exe -or $_.Path -ieq $probeExe })
    if ($existing.Count -ne 0) { throw 'A release RustShell or probe process is already running.' }
    foreach ($name in @('RUSTSHELL_TRACE_EVENTS', 'RUSTSHELL_TRACE_INPUT')) {
        $oldEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, '1', 'Process')
    }

    $firstProcess = Start-Process -FilePath $exe -ArgumentList @('--config', $configPath) -WorkingDirectory $repoRoot -RedirectStandardOutput $stdoutFirst -RedirectStandardError $stderrFirst -PassThru
    $script:result.first_desktop_pid = $firstProcess.Id
    Wait-MainWindow $firstProcess 'first RustShell main window'
    Require-Check 'first_release_window_created' ($firstProcess.MainWindowTitle -match 'RustShell')
    $windowDpi = [RustShellFontZoomNative]::GetDpiForWindow($firstProcess.MainWindowHandle)
    $script:result.dpi = $windowDpi
    Require-Check 'first_window_dpi_is_96' ($windowDpi -eq 96)
    Wait-Until { $null -ne (Get-StartupEvent $stderrFirst) } 7000 'first startup font trace'
    $startupFirst = Get-StartupEvent $stderrFirst
    $script:result.startup_first = $startupFirst
    Wait-Until { Test-Path -LiteralPath $readyPath } 7000 'raw keys probe ready'
    $probeFirst = Get-KeysProbe
    $script:result.first_probe_pid = $probeFirst.Id
    $ownedProbePids.Add($probeFirst.Id)
    Require-Check 'initial_real_conpty_keys_probe_started' ($probeFirst.Id -ne $firstProcess.Id)
    $initialSize = Get-ConfigSize
    $script:result.initial_font_size = $initialSize
    Require-Check 'initial_config_font_size_is_15' ($initialSize -eq 15.0)
    Require-Check 'startup_font_trace_reports_size_15' ($startupFirst.size -eq 15.0)
    Start-Sleep -Milliseconds 1100
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[0]

    # Make the real atomic-save destination read-only. The chord reaches the
    # commit path, which must restore both the document and GPU layout.
    Set-ItemProperty -LiteralPath $configPath -Name IsReadOnly -Value $true
    $readonlySet = $true
    Invoke-Zoom $firstProcess.MainWindowHandle 'increase'
    $failed = Wait-ZoomCount $stderrFirst 1
    $afterFailedBytes = [IO.File]::ReadAllBytes($configPath)
    $script:result.config_after_failed_save_sha256 = Get-BytesSha256 $afterFailedBytes
    Require-Check 'readonly_zoom_save_failure_is_reported' ($failed.action -eq 'increase' -and -not $failed.saved -and $failed.previous_size -eq 15.0 -and $failed.requested_size -eq 16.0 -and $failed.size -eq 15.0)
    Require-Check 'failed_zoom_restores_default_renderer_metrics' ($failed.cell_width -eq $startupFirst.cell_width -and $failed.cell_height -eq $startupFirst.cell_height)
    Require-Check 'failed_zoom_preserves_config_bytes' ([Linq.Enumerable]::SequenceEqual[byte]($configInitialBytes, $afterFailedBytes))
    (Get-Item -LiteralPath $configPath).IsReadOnly = $false
    $readonlySet = $false

    Invoke-Zoom $firstProcess.MainWindowHandle 'increase'
    $z1 = Wait-ZoomCount $stderrFirst 2
    Start-Sleep -Milliseconds 230
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[1]
    Require-Check 'first_ctrl_equal_saves_16_and_changes_metrics' ($z1.action -eq 'increase' -and $z1.saved -and $z1.previous_size -eq 15.0 -and $z1.requested_size -eq 16.0 -and $z1.size -eq 16.0 -and (Get-ConfigSize) -eq 16.0 -and ($z1.cell_width -gt $startupFirst.cell_width -or $z1.cell_height -gt $startupFirst.cell_height))

    Invoke-Zoom $firstProcess.MainWindowHandle 'increase'
    $z2 = Wait-ZoomCount $stderrFirst 3
    Start-Sleep -Milliseconds 230
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[2]
    Require-Check 'second_ctrl_equal_saves_17_and_enlarges_layout' ($z2.action -eq 'increase' -and $z2.saved -and $z2.previous_size -eq 16.0 -and $z2.requested_size -eq 17.0 -and $z2.size -eq 17.0 -and (Get-ConfigSize) -eq 17.0 -and ($z2.cell_width -gt $z1.cell_width -or $z2.cell_height -gt $z1.cell_height))

    Invoke-Zoom $firstProcess.MainWindowHandle 'decrease'
    $z3 = Wait-ZoomCount $stderrFirst 4
    Start-Sleep -Milliseconds 230
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[3]
    Require-Check 'ctrl_minus_saves_16_and_restores_16_metrics' ($z3.action -eq 'decrease' -and $z3.saved -and $z3.previous_size -eq 17.0 -and $z3.requested_size -eq 16.0 -and $z3.size -eq 16.0 -and (Get-ConfigSize) -eq 16.0 -and $z3.cell_width -eq $z1.cell_width -and $z3.cell_height -eq $z1.cell_height)

    Invoke-Zoom $firstProcess.MainWindowHandle 'shift-increase'
    $z4 = Wait-ZoomCount $stderrFirst 5
    Start-Sleep -Milliseconds 230
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[4]
    Require-Check 'ctrl_shift_equal_saves_17_and_restores_17_metrics' ($z4.action -eq 'increase' -and $z4.saved -and $z4.previous_size -eq 16.0 -and $z4.requested_size -eq 17.0 -and $z4.size -eq 17.0 -and $z4.cell_width -eq $z2.cell_width -and $z4.cell_height -eq $z2.cell_height)

    Invoke-Zoom $firstProcess.MainWindowHandle 'reset'
    $z5 = Wait-ZoomCount $stderrFirst 6
    Start-Sleep -Milliseconds 230
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[5]
    Require-Check 'ctrl_zero_resets_to_15_and_restores_default_metrics' ($z5.action -eq 'reset' -and $z5.saved -and $z5.previous_size -eq 17.0 -and $z5.requested_size -eq 15.0 -and $z5.size -eq 15.0 -and (Get-ConfigSize) -eq 15.0 -and $z5.cell_width -eq $startupFirst.cell_width -and $z5.cell_height -eq $startupFirst.cell_height)

    foreach ($step in @(1, 2, 3)) {
        Invoke-Zoom $firstProcess.MainWindowHandle 'increase'
        $zFinal = Wait-ZoomCount $stderrFirst (6 + $step)
    }
    Start-Sleep -Milliseconds 360
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[6]
    $eventsFirst = @(Get-ZoomEvents $stderrFirst)
    $script:result.zoom_events_first = $eventsFirst
    Require-Check 'final_three_increases_save_18_with_expected_metrics' ($zFinal.action -eq 'increase' -and $zFinal.saved -and $zFinal.previous_size -eq 17.0 -and $zFinal.requested_size -eq 18.0 -and $zFinal.size -eq 18.0 -and $zFinal.cell_width -gt $z2.cell_width -and $zFinal.cell_height -gt $z2.cell_height -and (Get-ConfigSize) -eq 18.0)

    Require-Focus $firstProcess.MainWindowHandle
    [RustShellFontZoomNative]::ChordExtended(0x11, 0x7B)
    $firstRaw = Wait-RawReport $reportPath
    $script:result.first_raw_report = $firstRaw
    Wait-Until { $null -eq (Get-Process -Id $probeFirst.Id -ErrorAction SilentlyContinue) } 5000 'first raw probe normal exit'
    [IO.File]::Copy($reportPath, $firstReportPath, $true)
    Wait-Until { $firstProcess.Refresh(); $firstProcess.MainWindowTitle -match '终端已退出' } 5000 'first raw probe exit title'
    Start-Sleep -Milliseconds 300
    Save-WindowShot $firstProcess.MainWindowHandle $shotNames[7]
    $firstAlive = $null -ne (Get-Process -Id $probeFirst.Id -ErrorAction SilentlyContinue)
    Require-Check 'zoom_shortcuts_did_not_reach_raw_child' ($null -eq (Get-Process -Id $probeFirst.Id -ErrorAction SilentlyContinue))
    Require-Check 'first_raw_keys_report_is_exact_sentinel' ($firstRaw -match '^KEYS_OK bytes=7 elapsed_ms=[0-9.]+ hex=1b5b32343b357e$')
    Require-Check 'first_probe_exited_before_app_close' (-not $firstAlive -and $firstProcess.MainWindowTitle -match '终端已退出')
    Require-Check 'zoom_saved_despite_readonly_failure_injected_earlier' (-not $readonlySet)

    $script:result.first_close_dialog = Stop-RustShell $firstProcess
    $script:result.first_exit_code = $firstProcess.ExitCode
    Require-Check 'first_desktop_exits_zero_without_forced_close' ($firstProcess.ExitCode -eq 0)
    $finalFirstBytes = [IO.File]::ReadAllBytes($configPath)
    Require-Check 'config_records_final_18_after_first_process' ((Get-ConfigSize) -eq 18.0 -and $null -eq (Get-Process -Id $firstProcess.Id -ErrorAction SilentlyContinue))
    Remove-Item -LiteralPath $reportPath, $readyPath -Force

    # ---- Second launch: same persisted settings must be used before input. ----
    $secondProcess = Start-Process -FilePath $exe -ArgumentList @('--config', $configPath) -WorkingDirectory $repoRoot -RedirectStandardOutput $stdoutSecond -RedirectStandardError $stderrSecond -PassThru
    $script:result.second_desktop_pid = $secondProcess.Id
    Wait-MainWindow $secondProcess 'second RustShell main window'
    Require-Check 'restart_creates_fresh_release_window' ($secondProcess.Id -ne $firstProcess.Id -and $secondProcess.MainWindowTitle -match 'RustShell')
    Require-Check 'restart_window_dpi_is_96' ([RustShellFontZoomNative]::GetDpiForWindow($secondProcess.MainWindowHandle) -eq 96)
    Wait-Until { $null -ne (Get-StartupEvent $stderrSecond) } 7000 'second startup font trace'
    $startupSecond = Get-StartupEvent $stderrSecond
    $script:result.startup_second = $startupSecond
    Wait-Until { Test-Path -LiteralPath $readyPath } 7000 'second raw keys probe ready'
    $probeSecond = Get-KeysProbe
    $script:result.second_probe_pid = $probeSecond.Id
    $ownedProbePids.Add($probeSecond.Id)
    Require-Check 'restart_starts_fresh_raw_probe' ($probeSecond.Id -ne $probeFirst.Id -and $probeSecond.Id -ne $secondProcess.Id)
    Require-Check 'restart_uses_saved_18_before_any_input' ($startupSecond.size -eq 18.0 -and $startupSecond.cell_width -eq $zFinal.cell_width -and $startupSecond.cell_height -eq $zFinal.cell_height)
    Require-Check 'startup_parses_18_as_larger_than_default_15' ($startupSecond.cell_width -gt $startupFirst.cell_width -and $startupSecond.cell_height -gt $startupFirst.cell_height)
    Start-Sleep -Milliseconds 1150
    [void][RustShellFontZoomNative]::Focus($secondProcess.MainWindowHandle)
    Start-Sleep -Milliseconds 350
    Save-WindowShot $secondProcess.MainWindowHandle $shotNames[8]

    Require-Focus $secondProcess.MainWindowHandle
    [RustShellFontZoomNative]::Chord(0x11, 0xBC)
    Wait-Until { (Read-SharedText $stderrSecond) -match '(?m)^\[rustshell:event\] settings open rows=10 selected=0 font="[^"]+"$' } 5000 'real Ctrl+, opening ten-row settings'
    Start-Sleep -Milliseconds 450
    Save-WindowShot $secondProcess.MainWindowHandle $shotNames[9]
    $secondEvents = @(Get-ZoomEvents $stderrSecond)
    $script:result.zoom_events_second = $secondEvents
    Require-Check 'real_ctrl_comma_opens_ten_row_settings_without_zoom' (@($secondEvents).Count -eq 0 -and @(($result.screenshots.Keys)).Count -eq 10)

    Require-Focus $secondProcess.MainWindowHandle
    [RustShellFontZoomNative]::Tap(0x1B, $false)
    Wait-Until { (Read-SharedText $stderrSecond) -match '(?m)^\[rustshell:event\] settings close$' } 5000 'real Escape closing settings'
    Start-Sleep -Milliseconds 200
    Require-Focus $secondProcess.MainWindowHandle
    [RustShellFontZoomNative]::ChordExtended(0x11, 0x7B)
    $secondRaw = Wait-RawReport $reportPath
    $script:result.second_raw_report = $secondRaw
    Wait-Until { $null -eq (Get-Process -Id $probeSecond.Id -ErrorAction SilentlyContinue) } 5000 'second raw probe normal exit'
    Wait-Until { $secondProcess.Refresh(); $secondProcess.MainWindowTitle -match '终端已退出' } 5000 'second raw probe exit title'
    $secondEvents = @(Get-ZoomEvents $stderrSecond)
    $script:result.zoom_events_second = $secondEvents
    Require-Check 'second_raw_keys_report_is_exact_sentinel' ($secondRaw -match '^KEYS_OK bytes=7 elapsed_ms=[0-9.]+ hex=1b5b32343b357e$')
    Require-Check 'restart_controls_produce_no_zoom_events' (@($secondEvents).Count -eq 0)

    $finalBytes = [IO.File]::ReadAllBytes($configPath)
    $script:result.final_config_sha256 = Get-BytesSha256 $finalBytes
    $script:result.final_font_size = Get-ConfigSize
    Require-Check 'restart_does_not_rewrite_saved_config' ([Linq.Enumerable]::SequenceEqual[byte]($finalFirstBytes, $finalBytes))
    $script:result.second_close_dialog = Stop-RustShell $secondProcess
    $script:result.second_exit_code = $secondProcess.ExitCode
    Require-Check 'second_desktop_exits_zero_without_forced_close' ($secondProcess.ExitCode -eq 0)
    Wait-Until { ($null -eq (Get-Process -Id $probeFirst.Id -ErrorAction SilentlyContinue)) -and ($null -eq (Get-Process -Id $probeSecond.Id -ErrorAction SilentlyContinue)) } 5000 'both raw children reaped'
    $script:result.children_reaped = $true

    $script:result.unexpected_stderr_first = @(Get-UnexpectedTrace $stderrFirst)
    $script:result.unexpected_stderr_second = @(Get-UnexpectedTrace $stderrSecond)
    $script:result.stdout_bytes_first = (Get-Item -LiteralPath $stdoutFirst).Length
    $script:result.stdout_bytes_second = (Get-Item -LiteralPath $stdoutSecond).Length
    Require-Check 'both_raw_children_reaped' ($script:result.children_reaped)
    Require-Check 'ten_release_gui_screenshots_saved' (@($script:result.screenshots.Keys).Count -eq 10 -and @($shotNames | Where-Object { -not (Test-Path -LiteralPath (Join-Path $outDir $_)) }).Count -eq 0)
    Require-Check 'clean_stdout_both_processes' ($script:result.stdout_bytes_first -eq 0 -and $script:result.stdout_bytes_second -eq 0)
    Require-Check 'no_unexpected_stderr_in_either_process' (@($script:result.unexpected_stderr_first).Count -eq 0 -and @($script:result.unexpected_stderr_second).Count -eq 0)
    $script:result.status = 'ok'
}
catch {
    $script:result.status = 'failed'
    $script:result.error = $_.Exception.Message
    throw
}
finally {
    if ($readonlySet -and (Test-Path -LiteralPath $configPath)) {
        try { (Get-Item -LiteralPath $configPath).IsReadOnly = $false } catch { $script:result.forced_close = $true }
    }
    foreach ($ownedProcess in @($firstProcess, $secondProcess)) {
        if ($null -ne $ownedProcess) {
            try {
                $ownedProcess.Refresh()
                if (-not $ownedProcess.HasExited) {
                    [void](Stop-RustShell $ownedProcess)
                }
            } catch {
                try { $ownedProcess.Kill(); $ownedProcess.WaitForExit(); $script:result.forced_close = $true } catch {}
            }
        }
    }
    foreach ($ownedProbePid in $ownedProbePids) {
        $left = Get-Process -Id $ownedProbePid -ErrorAction SilentlyContinue
        if ($left) {
            try { $left.Kill(); $left.WaitForExit(); $script:result.forced_close = $true } catch {}
        }
    }
    foreach ($entry in $oldEnv.GetEnumerator()) { [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process') }
    $script:result.completed_at = (Get-Date).ToString('o')
    [IO.File]::WriteAllText($resultPath, ($script:result | ConvertTo-Json -Depth 14) + "`n", $utf8)
}
[pscustomobject]@{
    timestamp = $script:result.timestamp; completed_at = $script:result.completed_at
    status = $script:result.status; error = $script:result.error
    dpi = $script:result.dpi; initial_font_size = $script:result.initial_font_size
    final_font_size = $script:result.final_font_size; first_probe_pid = $script:result.first_probe_pid
    second_probe_pid = $script:result.second_probe_pid; first_raw_report = $script:result.first_raw_report
    second_raw_report = $script:result.second_raw_report; exit_codes = @($script:result.first_exit_code, $script:result.second_exit_code)
    forced_close = $script:result.forced_close; children_reaped = $script:result.children_reaped
    unexpected_stderr = @($script:result.unexpected_stderr_first).Count + @($script:result.unexpected_stderr_second).Count
    checks_true = @($script:result.checks.Values | Where-Object { $_ }).Count; checks_total = @($script:result.checks.Keys).Count
} | ConvertTo-Json -Depth 8
