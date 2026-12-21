[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',
    [string]$Probe = 'target\release\rustshell-pty-probe.exe',
    [string]$ResultDirectory = 'target\font-settings-smoke'
)

# Release GUI smoke for the eighth settings row. One real ConPTY sample stays
# alive across two RustShell processes using the same config. The first process
# proves atomic-save rollback (read-only destination), two real font rebuilds,
# inert Enter, closing the sheet and persisted restart. No clipboard is used.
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
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'font-settings-config.json'
$initialPath = Join-Path $ResultDirectory 'font-settings-initial.json'
$stderrFirst = Join-Path $ResultDirectory 'desktop-first-stderr.txt'
$stdoutFirst = Join-Path $ResultDirectory 'desktop-first-stdout.txt'
$stderrSecond = Join-Path $ResultDirectory 'desktop-second-stderr.txt'
$stdoutSecond = Join-Path $ResultDirectory 'desktop-second-stdout.txt'
$screenReport = Join-Path $ResultDirectory 'screen-probe.txt'
$resultPath = Join-Path $ResultDirectory 'font-settings-result.json'
$ownedPaths = @(
    $configPath, $initialPath, $stderrFirst, $stdoutFirst, $stderrSecond, $stdoutSecond,
    $screenReport, "$screenReport.ready", "$screenReport.batch", $resultPath
)
foreach ($path in $ownedPaths) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}
Get-ChildItem -LiteralPath $ResultDirectory -Filter '*.png' -File | Remove-Item -Force

$initialConfigText = [ordered]@{
    version = 1
    default_profile = 'sample'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'sample'; name = 'Font sample'; program = $probePath
            args = @('scrollback', $screenReport, '70', '1'); cwd = $repoRoot; env = [ordered]@{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $initialConfigText, $utf8)
[IO.File]::WriteAllText($initialPath, $initialConfigText, $utf8)

if (-not ('RustShellFontSettingsNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class RustShellFontSettingsNative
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
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint mapType);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll", SetLastError = true)] public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hWnd, StringBuilder name, int capacity);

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

    const uint EXTENDED = 0x0001;
    const uint KEYUP = 0x0002;

    static void Key(ushort vk, uint flags)
    {
        INPUT input = new INPUT();
        input.type = 1;
        input.u.ki.wVk = vk;
        input.u.ki.dwFlags = flags;
        if ((flags & EXTENDED) != 0) input.u.ki.wScan = (ushort)MapVirtualKey(vk, 0);
        INPUT[] batch = new INPUT[] { input };
        if (SendInput(1, batch, Marshal.SizeOf(typeof(INPUT))) != 1)
            throw new InvalidOperationException("SendInput did not dispatch the key.");
    }
    public static void Tap(ushort vk) { Key(vk, 0); Thread.Sleep(45); Key(vk, KEYUP); Thread.Sleep(70); }
    public static void TapExtended(ushort vk) { Key(vk, EXTENDED); Thread.Sleep(45); Key(vk, EXTENDED | KEYUP); Thread.Sleep(70); }
    public static void Enter() { Tap(0x0D); }
    public static void Escape() { Tap(0x1B); }
    public static void ArrowRight() { TapExtended(0x27); }
    public static void End() { TapExtended(0x23); }
    public static void OpenSettings()
    {
        Key(0x11, 0); Thread.Sleep(55);
        Tap(0xBC);
        Key(0x11, KEYUP); Thread.Sleep(55);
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
}
Add-Type -AssemblyName System.Drawing
$invariant = [Globalization.CultureInfo]::InvariantCulture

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
function Wait-Until([scriptblock]$Condition, [int]$TimeoutMs, [string]$Description) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $TimeoutMs) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 35
    }
    throw "Timed out after $TimeoutMs ms waiting for $Description."
}
function Get-ScreenShotBytes([IntPtr]$Handle) {
    $rect = [RustShellFontSettingsNative+RECT]::new()
    if (-not [RustShellFontSettingsNative]::GetWindowRect($Handle, [ref]$rect)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($rect.R - $rect.L, $rect.B - $rect.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try {
        if (-not [RustShellFontSettingsNative]::PrintWindow($Handle, $dc, 2)) { throw 'PrintWindow failed.' }
    } finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $stream = [IO.MemoryStream]::new()
    try {
        $bitmap.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
        return $stream.ToArray()
    } finally { $stream.Dispose(); $bitmap.Dispose() }
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $bytes = Get-ScreenShotBytes $Handle
    $path = Join-Path $ResultDirectory $Name
    [IO.File]::WriteAllBytes($path, $bytes)
    $sha = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
    $script:screenShots.Add([ordered]@{ name = $Name; bytes = $bytes.Length; sha256 = $sha })
}
function Get-FontLayouts([string]$Path) {
    $items = [System.Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -notmatch '^\[rustshell:event\] font (startup|saved|rollback) family="([^"]+)" (.*)$') { continue }
        $kind = $Matches[1]; $family = $Matches[2]; $rest = $Matches[3]
        $entry = [ordered]@{ kind = $kind; family = $family }
        if ($rest -match 'cell_width=([0-9.]+)') { $entry.cell_width = [double]::Parse($Matches[1], $invariant) }
        if ($rest -match 'cell_height=([0-9.]+)') { $entry.cell_height = [double]::Parse($Matches[1], $invariant) }
        if ($rest -match 'installed=(\d+)') { $entry.installed = [int]$Matches[1] }
        if ($rest -match 'restored=(true|false)') { $entry.restored = ($Matches[1] -eq 'true') }
        $items.Add([pscustomobject]$entry)
    }
    return $items.ToArray()
}
function Get-SettingsTrace([string]$Path) {
    $items = [System.Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:event\] settings open rows=(\d+) selected=(\d+) font="([^"]+)"$') {
            $items.Add([pscustomobject]@{ kind = 'open'; rows = [int]$Matches[1]; selected = [int]$Matches[2]; font = $Matches[3] })
        } elseif ($line -eq '[rustshell:event] settings close') {
            $items.Add([pscustomobject]@{ kind = 'close' })
        }
    }
    return $items.ToArray()
}
function Get-FontInventory([string]$Path) {
    $names = [System.Collections.Generic.List[string]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:event\] font available index=(\d+) name="([^"]+)"$') {
            if ([int]$Matches[1] -ne $names.Count) { throw "Non-contiguous font inventory at index $($Matches[1])." }
            $names.Add($Matches[2])
        }
    }
    return $names.ToArray()
}
function Require-Focus {
    if (-not [RustShellFontSettingsNative]::Focus($script:hwnd)) {
        throw 'Could not bring the release RustShell window to the foreground.'
    }
}
function Get-WindowTitle {
    $script:process.Refresh()
    return $script:process.MainWindowTitle
}
function Test-Check([string]$Name, [bool]$Value) {
    $script:checks[$Name] = $Value
    return $Value
}
function Require-Check([string]$Name, [bool]$Value) {
    if (-not (Test-Check $Name $Value)) { throw "Check failed: $Name" }
}
function Wait-MainWindow([Diagnostics.Process]$Process, [string]$Description) {
    Wait-Until {
        $p = Get-Process -Id $Process.Id -ErrorAction SilentlyContinue
        if ($p) { $p.Refresh() }
        $p -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -match 'RustShell'
    } 10000 $Description
    $Process.Refresh()
    $script:hwnd = $Process.MainWindowHandle
    if ($script:hwnd -eq [IntPtr]::Zero) { throw 'RustShell did not expose a main window.' }
}
function Get-LayoutList([string]$Path) { return @(Get-FontLayouts $Path) }
function Wait-LayoutCount([string]$Path, [int]$Count) {
    Wait-Until { @(Get-FontLayouts $Path).Count -ge $Count } 10000 "font layout event $Count"
    Start-Sleep -Milliseconds 420
}
function Open-SettingsSheet([Diagnostics.Process]$Process) {
    $tracePath = if ($Process.Id -eq $firstProcess.Id) { $stderrFirst } else { $stderrSecond }
    $before = @(Get-SettingsTrace $tracePath).Count
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        Require-Focus
        [RustShellFontSettingsNative]::OpenSettings()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($clock.ElapsedMilliseconds -lt 1200) {
            if (@(Get-SettingsTrace $tracePath).Count -gt $before) { Start-Sleep -Milliseconds 300; return }
            Start-Sleep -Milliseconds 35
        }
    }
    throw 'Real Ctrl+, did not open the settings sheet.'
}
function Get-ProbeProcess {
    $items = @(Get-Process -Name 'rustshell-pty-probe' -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $probePath })
    if ($items.Count -ne 1) { throw "Expected one release sample probe, found $($items.Count)." }
    return $items[0]
}
function Close-RunningApp([Diagnostics.Process]$Process) {
    if (-not [RustShellFontSettingsNative]::PostMessage($script:hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
        throw 'Could not post WM_CLOSE to RustShell.'
    }
    Start-Sleep -Milliseconds 190
    $seenDialog = $false
    $closeClock = [Diagnostics.Stopwatch]::StartNew()
    while (-not $Process.HasExited -and $closeClock.ElapsedMilliseconds -lt 10000) {
        $dialog = [RustShellFontSettingsNative]::FindDialog($Process.Id)
        if ($dialog -ne [IntPtr]::Zero) {
            $seenDialog = $true
            [void][RustShellFontSettingsNative]::DialogCommand($dialog, 6)
        }
        [void]$Process.WaitForExit(220)
    }
    if (-not $Process.HasExited) { throw 'RustShell did not exit after the real close-confirmation dialog.' }
    $Process.WaitForExit()
    return $seenDialog
}

$script:process = $null
$script:hwnd = [IntPtr]::Zero
$checks = [ordered]@{}
$screenShots = [System.Collections.Generic.List[object]]::new()
$oldEnv = @{}
$ownedPids = [System.Collections.Generic.List[int]]::new()
$firstProcess = $null
$secondProcess = $null
$firstProbePid = $null
$secondProbePid = $null
$firstExitCode = $null
$secondExitCode = $null
$forcedClose = $false
$readonlySet = $false
$originalAttributes = $null
$windowDpi = $null
$firstCloseDialog = $false
$secondCloseDialog = $false
$fontsAvailable = @()
$errorMessage = ''
$childrenReaped = $false
$startedAt = [DateTimeOffset]::Now
$configAfterFailure = ''
$configBeforeInertEnter = ''
$configAfterInertEnter = ''
$layoutsFirst = @()
$layoutsSecond = @()
$settled = ''

try {
    $existing = @(Get-Process -Name 'rustshell-desktop','rustshell-pty-probe' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -ieq $desktopPath -or $_.Path -ieq $probePath })
    if ($existing.Count -ne 0) { throw 'A release RustShell or probe process is already running; refusing an ambiguous GUI smoke run.' }
    foreach ($name in @('RUSTSHELL_TRACE_EVENTS', 'RUSTSHELL_TRACE_INPUT')) {
        $oldEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, '1', 'Process')
    }

    # ---- First launch: default fallback -> rollback -> two saved families. ----
    $firstProcess = Start-Process -FilePath $desktopPath -ArgumentList @('--config', $configPath) `
        -WorkingDirectory $repoRoot -RedirectStandardOutput $stdoutFirst -RedirectStandardError $stderrFirst -PassThru
    $script:process = $firstProcess
    $ownedPids.Add($firstProcess.Id)
    Wait-MainWindow $firstProcess 'first RustShell main window'
    $windowDpi = [RustShellFontSettingsNative]::GetDpiForWindow($script:hwnd)
    Require-Check 'first_release_window_created' ($firstProcess.MainWindowTitle -match 'RustShell')
    Require-Check 'first_window_dpi_reported' ($windowDpi -ne $null -and $windowDpi -gt 0)
    Wait-LayoutCount $stderrFirst 1
    $firstProbe = Get-ProbeProcess
    $firstProbePid = $firstProbe.Id
    $ownedPids.Add($firstProbePid)
    Require-Check 'initial_real_conpty_probe_started' ($firstProbePid -ne $firstProcess.Id)
    Wait-Until { (Read-SharedText $stderrFirst) -match 'pty received_bytes=[1-9]' } 5000 'initial PTY output'
    Start-Sleep -Milliseconds 1600
    $fontsAvailable = @(Get-FontInventory $stderrFirst)
    $ordinalSorted = [string[]]$fontsAvailable.Clone()
    [Array]::Sort($ordinalSorted, [StringComparer]::Ordinal)
    Require-Check 'font_inventory_is_sorted_unique_and_nontrivial' ($fontsAvailable.Count -ge 3 -and (@($fontsAvailable | Select-Object -Unique).Count -eq $fontsAvailable.Count) -and (($fontsAvailable -join "`n") -ceq ($ordinalSorted -join "`n")))
    Require-Check 'inventory_contains_standard_serif_and_sans_monospace_faces' (($fontsAvailable -ccontains 'Consolas') -and ($fontsAvailable -ccontains 'Courier New'))
    $layoutsFirst = @(Get-FontLayouts $stderrFirst)
    $baseline = $layoutsFirst[0]
    Require-Check 'startup_reports_configured_default_and_measured_layout' ($baseline.kind -eq 'startup' -and $baseline.family -ceq 'Cascadia Mono' -and $baseline.cell_width -gt 0 -and $baseline.cell_height -gt 0 -and $baseline.installed -eq $fontsAvailable.Count)
    Save-WindowShot $script:hwnd '01-baseline-default-terminal.png'

    Open-SettingsSheet $firstProcess
    $opened = @(Get-SettingsTrace $stderrFirst)
    Require-Check 'real_ctrl_comma_opens_eight_row_sheet_on_default_font' ($opened.Count -eq 1 -and $opened[0].kind -eq 'open' -and $opened[0].rows -eq 8 -and $opened[0].selected -eq 0 -and $opened[0].font -ceq 'Cascadia Mono')
    Require-Focus
    [RustShellFontSettingsNative]::End()
    Start-Sleep -Milliseconds 350
    Save-WindowShot $script:hwnd '02-settings-font-row-default.png'

    # A real save failure must leave both the previous renderer and document
    # untouched. On Windows renaming over a read-only destination is rejected.
    $originalAttributes = [IO.File]::GetAttributes($configPath)
    [IO.File]::SetAttributes($configPath, $originalAttributes -bor [IO.FileAttributes]::ReadOnly)
    $readonlySet = $true
    Require-Focus
    [RustShellFontSettingsNative]::ArrowRight()
    Wait-LayoutCount $stderrFirst 2
    $layoutsFirst = @(Get-FontLayouts $stderrFirst)
    $rollback = $layoutsFirst[1]
    Require-Check 'real_right_attempt_reports_save_failure_and_restores_default' ($rollback.kind -eq 'rollback' -and $rollback.family -ceq 'Cascadia Mono' -and $rollback.restored -and $rollback.cell_width -eq $baseline.cell_width -and $rollback.cell_height -eq $baseline.cell_height)
    $configAfterFailure = [IO.File]::ReadAllText($configPath)
    Require-Check 'failed_atomic_save_preserves_config_bytes' ($configAfterFailure -ceq $initialConfigText -and (Test-Path -LiteralPath $configPath))
    Save-WindowShot $script:hwnd '03-save-failed-readonly-rollback.png'
    [IO.File]::SetAttributes($configPath, $originalAttributes)
    $readonlySet = $false

    Require-Focus
    [RustShellFontSettingsNative]::ArrowRight()
    Wait-LayoutCount $stderrFirst 3
    $layoutsFirst = @(Get-FontLayouts $stderrFirst)
    $consolas = $layoutsFirst[2]
    Require-Check 'first_writable_right_saves_and_applies_installed_consolas' ($consolas.kind -eq 'saved' -and $consolas.family -ceq 'Consolas' -and $consolas.cell_width -gt 0 -and $consolas.cell_height -gt 0)
    $savedConsolas = Get-Content -Raw -LiteralPath $configPath -Encoding UTF8 | ConvertFrom-Json
    Require-Check 'first_saved_config_records_consolas' ($savedConsolas.appearance.font_family -ceq 'Consolas')
    Save-WindowShot $script:hwnd '04-settings-font-consolas.png'

    Require-Focus
    [RustShellFontSettingsNative]::ArrowRight()
    Wait-LayoutCount $stderrFirst 4
    $layoutsFirst = @(Get-FontLayouts $stderrFirst)
    $courier = $layoutsFirst[3]
    Require-Check 'second_real_right_saves_and_applies_courier_new_with_distinct_metrics' ($courier.kind -eq 'saved' -and $courier.family -ceq 'Courier New' -and $courier.cell_width -gt 0 -and $courier.cell_width -ne $consolas.cell_width)
    $savedCourier = Get-Content -Raw -LiteralPath $configPath -Encoding UTF8 | ConvertFrom-Json
    Require-Check 'second_saved_config_records_courier_new' ($savedCourier.appearance.font_family -ceq 'Courier New')
    Save-WindowShot $script:hwnd '05-settings-font-courier-new.png'

    $configBeforeInertEnter = [IO.File]::ReadAllText($configPath)
    Require-Focus
    [RustShellFontSettingsNative]::Enter()
    Start-Sleep -Milliseconds 850
    $configAfterInertEnter = [IO.File]::ReadAllText($configPath)
    $afterEnterLayouts = @(Get-FontLayouts $stderrFirst)
    Require-Check 'enter_on_font_row_is_inert_without_save_or_rebuild' ($afterEnterLayouts.Count -eq 4 -and $configAfterInertEnter -ceq $configBeforeInertEnter -and $savedCourier.appearance.font_family -ceq 'Courier New')

    Require-Focus
    [RustShellFontSettingsNative]::Escape()
    Wait-Until { @(Get-SettingsTrace $stderrFirst | Where-Object { $_.kind -eq 'close' }).Count -eq 1 } 2500 'settings close trace'
    Start-Sleep -Milliseconds 420
    Save-WindowShot $script:hwnd '06-applied-courier-new-terminal.png'

    $firstCloseDialog = Close-RunningApp $firstProcess
    $firstExitCode = $firstProcess.ExitCode
    Wait-Until { -not (Get-Process -Id $firstProbePid -ErrorAction SilentlyContinue) } 5000 'first probe reaped'
    Require-Check 'first_process_exits_zero_without_forced_close' (($firstExitCode -eq 0) -and -not $forcedClose)
    Require-Check 'first_sample_child_reaped' (-not (Get-Process -Id $firstProbePid -ErrorAction SilentlyContinue))
    Require-Check 'first_native_close_confirmation_acknowledged' $firstCloseDialog

    # ---- Second launch: only the persisted config/file should select the font. ----
    $script:hwnd = [IntPtr]::Zero
    $secondProcess = Start-Process -FilePath $desktopPath -ArgumentList @('--config', $configPath) `
        -WorkingDirectory $repoRoot -RedirectStandardOutput $stdoutSecond -RedirectStandardError $stderrSecond -PassThru
    $script:process = $secondProcess
    $ownedPids.Add($secondProcess.Id)
    Wait-MainWindow $secondProcess 'restarted RustShell main window'
    Wait-LayoutCount $stderrSecond 1
    $secondProbe = Get-ProbeProcess
    $secondProbePid = $secondProbe.Id
    $ownedPids.Add($secondProbePid)
    Require-Check 'restart_creates_fresh_real_probe_pid' ($secondProbePid -ne $firstProbePid -and $secondProbePid -ne $secondProcess.Id)
    Wait-Until { (Read-SharedText $stderrSecond) -match 'pty received_bytes=[1-9]' } 5000 'restarted PTY output'
    Start-Sleep -Milliseconds 1700
    $layoutsSecond = @(Get-FontLayouts $stderrSecond)
    $restart = $layoutsSecond[0]
    Require-Check 'restart_uses_saved_courier_new_before_any_input' ($layoutsSecond.Count -eq 1 -and $restart.kind -eq 'startup' -and $restart.family -ceq 'Courier New' -and $restart.cell_width -eq $courier.cell_width -and $restart.cell_height -eq $courier.cell_height -and $restart.installed -eq $fontsAvailable.Count)
    Save-WindowShot $script:hwnd '07-restarted-courier-new-terminal.png'

    Open-SettingsSheet $secondProcess
    $openedSecond = @(Get-SettingsTrace $stderrSecond)
    Require-Check 'restarted_settings_reports_eight_rows_and_saved_font' ($openedSecond.Count -eq 1 -and $openedSecond[0].kind -eq 'open' -and $openedSecond[0].rows -eq 8 -and $openedSecond[0].font -ceq 'Courier New')
    Require-Focus
    [RustShellFontSettingsNative]::End()
    Start-Sleep -Milliseconds 350
    Save-WindowShot $script:hwnd '08-restarted-settings-font-persisted.png'
    Require-Focus
    [RustShellFontSettingsNative]::Escape()
    Wait-Until { @(Get-SettingsTrace $stderrSecond | Where-Object { $_.kind -eq 'close' }).Count -eq 1 } 2500 'restarted settings close trace'
    $secondCloseDialog = Close-RunningApp $secondProcess
    $secondExitCode = $secondProcess.ExitCode
    Wait-Until { -not (Get-Process -Id $secondProbePid -ErrorAction SilentlyContinue) } 5000 'second probe reaped'
    Require-Check 'second_process_exits_zero_without_forced_close' (($secondExitCode -eq 0) -and -not $forcedClose)
    Require-Check 'second_sample_child_reaped' (-not (Get-Process -Id $secondProbePid -ErrorAction SilentlyContinue))
    Require-Check 'second_native_close_confirmation_acknowledged' $secondCloseDialog
    $expectedShots = @(
        '01-baseline-default-terminal.png', '02-settings-font-row-default.png',
        '03-save-failed-readonly-rollback.png', '04-settings-font-consolas.png',
        '05-settings-font-courier-new.png', '06-applied-courier-new-terminal.png',
        '07-restarted-courier-new-terminal.png', '08-restarted-settings-font-persisted.png'
    )
    Require-Check 'eight_release_gui_screenshots_saved' ($screenShots.Count -eq $expectedShots.Count -and @($screenShots | Where-Object { -not (Test-Path -LiteralPath (Join-Path $ResultDirectory $_.name) -PathType Leaf) }).Count -eq 0)
    Require-Check 'panel_before_and_after_saved_font_are_distinct_bitmaps' ($screenShots[3].sha256 -ne $screenShots[4].sha256 -and $screenShots[1].sha256 -ne $screenShots[4].sha256)
    $settled = 'attempted'
}
catch {
    $errorMessage = $_.Exception.Message
}
finally {
    if ($readonlySet -and $configPath -and (Test-Path -LiteralPath $configPath) -and $null -ne $originalAttributes) {
        try { [IO.File]::SetAttributes($configPath, $originalAttributes) } catch { }
    }
    foreach ($candidate in @($firstProcess, $secondProcess)) {
        if ($null -ne $candidate) {
            try {
                $candidate.Refresh()
                if (-not $candidate.HasExited) {
                    $forcedClose = $true
                    Stop-Process -Id $candidate.Id -Force -ErrorAction SilentlyContinue
                }
            } catch { }
        }
    }
    foreach ($id in @($ownedPids | Select-Object -Unique)) {
        $alive = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($null -ne $alive) {
            $forcedClose = $true
            try { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } catch { }
        }
    }
    Start-Sleep -Milliseconds 350
    $childrenReaped = @($ownedPids | Select-Object -Unique | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count -eq 0
    foreach ($key in $oldEnv.Keys) {
        [Environment]::SetEnvironmentVariable($key, $oldEnv[$key], 'Process')
    }
}

$allChecksPassed = $checks.Count -gt 0 -and @($checks.Values | Where-Object { -not $_ }).Count -eq 0
$passed = ($errorMessage -eq '' -and $allChecksPassed -and -not $forcedClose -and $childrenReaped)
$stderrSummary = @((Read-SharedText $stderrFirst), (Read-SharedText $stderrSecond))
$unexpected = @()
foreach ($text in $stderrSummary) {
    $unexpected += @($text -split "`r?`n" | Where-Object {
        $_ -ne '' -and -not $_.StartsWith('[rustshell:event] ') -and -not $_.StartsWith('[rustshell:input] ')
    })
}
if ($null -eq $layoutsFirst) { $layoutsFirst = @() }
if ($null -eq $layoutsSecond) { $layoutsSecond = @() }
$result = [ordered]@{
    timestamp = $startedAt.ToString('o')
    status = if ($passed) { 'ok' } else { 'error' }
    error = $errorMessage
    method = 'release GUI; real SendInput Ctrl+,/End/Right/Enter/Esc; live read-only save failure; atomic config; graceful WM_CLOSE; restart same config; raw renderer layout and fontdb inventory traces'
    checks = $checks
    fonts_available = @($fontsAvailable)
    layout_events_first = @($layoutsFirst)
    layout_events_second = @($layoutsSecond)
    settings_trace_first = @(Get-SettingsTrace $stderrFirst)
    settings_trace_second = @(Get-SettingsTrace $stderrSecond)
    config_after_failure_matches_initial = ($configAfterFailure -ceq $initialConfigText)
    inert_enter_config_unchanged = ($configAfterInertEnter -ceq $configBeforeInertEnter -and $configAfterInertEnter -ne '')
    pids = [ordered]@{ first_app = if ($firstProcess) { $firstProcess.Id } else { $null }; first_probe = $firstProbePid; second_app = if ($secondProcess) { $secondProcess.Id } else { $null }; second_probe = $secondProbePid }
    dpi = $windowDpi
    screenshots = @($screenShots)
    first_exit_code = $firstExitCode
    second_exit_code = $secondExitCode
    first_close_confirmation_acknowledged = $firstCloseDialog
    second_close_confirmation_acknowledged = $secondCloseDialog
    forced_close = $forcedClose
    children_reaped = $childrenReaped
    unexpected_stderr = @($unexpected)
    final_font_family = if (Test-Path -LiteralPath $configPath) { $finalDocument = Get-Content -Raw -LiteralPath $configPath -Encoding UTF8 | ConvertFrom-Json; $appearance = $finalDocument.PSObject.Properties['appearance']; if ($appearance -and $appearance.Value) { $appearance.Value.font_family } else { $null } } else { $null }
    executable_sha256 = (Get-FileHash -LiteralPath $desktopPath -Algorithm SHA256).Hash
    probe_sha256 = (Get-FileHash -LiteralPath $probePath -Algorithm SHA256).Hash
    initial_config_sha256 = (Get-FileHash -LiteralPath $initialPath -Algorithm SHA256).Hash
    final_config_sha256 = if (Test-Path -LiteralPath $configPath) { (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash } else { $null }
    completed_at = [DateTimeOffset]::Now.ToString('o')
}
[IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 14) + [Environment]::NewLine, $utf8)
[pscustomobject]$result | Select-Object timestamp, status, error, checks, fonts_available, pids, first_exit_code, second_exit_code, forced_close, children_reaped, unexpected_stderr, final_font_family | ConvertTo-Json -Depth 10
if (-not $passed) { exit 1 }
exit 0
