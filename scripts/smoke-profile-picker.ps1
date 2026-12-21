[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',
    [string]$Probe = 'target\release\rustshell-pty-probe.exe',
    [string]$ResultDirectory = 'target\profile-picker-smoke'
)

# Release GUI smoke for the in-window new-tab profile picker. The driver sends
# real keyboard input to a release build, proves navigation and cancellation,
# then confirms a non-default profile and duplicates that active tab. Alpha uses
# a raw-input sentinel probe, so no clipboard or interactive shell retries are
# involved. Beta's focus-tabs probe gives each confirmed/duplicated terminal its
# own PID-named ready marker.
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
$cmdPath = if ($env:ComSpec) { $env:ComSpec } else { Join-Path $env:SystemRoot 'System32\cmd.exe' }
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'profile-picker-config.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'profile-picker-result.json'
$reportsDirectory = Join-Path $ResultDirectory 'reports'
$alphaReportPath = Join-Path $ResultDirectory 'alpha-keys.txt'
foreach ($path in @($configPath, $stderrPath, $stdoutPath, $resultPath, $alphaReportPath, "$alphaReportPath.ready")) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}
if (Test-Path -LiteralPath $reportsDirectory) {
    $resolvedReports = (Resolve-Path -LiteralPath $reportsDirectory).Path
    if (-not $resolvedReports.StartsWith($ResultDirectory + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Refusing to clean a reports directory outside the result directory.'
    }
    Remove-Item -LiteralPath $resolvedReports -Recurse -Force
}
New-Item -ItemType Directory -Path $reportsDirectory -Force | Out-Null
Get-ChildItem -LiteralPath $ResultDirectory -Filter '*.png' -File | Remove-Item -Force

$config = [ordered]@{
    version = 1
    default_profile = 'alpha'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'alpha'; name = 'Alpha probe'; program = $probePath
            args = @('keys', $alphaReportPath); cwd = $repoRoot; env = [ordered]@{}
        },
        [ordered]@{
            id = 'beta'; name = 'Beta probe'; program = $probePath
            args = @('focus-tabs', $reportsDirectory); cwd = $repoRoot; env = [ordered]@{}
        },
        [ordered]@{
            id = 'gamma'; name = 'Gamma cmd'; program = $cmdPath
            args = @('/D', '/Q'); cwd = $repoRoot; env = [ordered]@{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellProfilePickerNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class RustShellProfilePickerNative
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
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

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
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hWnd, StringBuilder text, int max);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);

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
    public static void CharacterX() { Tap(0x58); }
    public static void ArrowDown() { TapExtended(0x28); }
    public static void ArrowUp() { TapExtended(0x26); }
    public static void Home() { TapExtended(0x24); }
    public static void End() { TapExtended(0x23); }

    public static void Modified(ushort[] modifiers, ushort key)
    {
        foreach (ushort modifier in modifiers) { Key(modifier, 0); Thread.Sleep(55); }
        Key(key, 0); Thread.Sleep(50); Key(key, KEYUP); Thread.Sleep(55);
        for (int i = modifiers.Length - 1; i >= 0; --i) { Key(modifiers[i], KEYUP); Thread.Sleep(55); }
    }
    public static void NewPicker() { Modified(new ushort[] { 0x11, 0xA0 }, 0x4E); }
    public static void NewTab() { Modified(new ushort[] { 0x11, 0xA0 }, 0x54); }
    public static void AltOne() { Modified(new ushort[] { 0x12 }, 0x31); }
    public static void FinishAlphaKeys()
    {
        Key(0x11, 0);
        Thread.Sleep(55);
        Key(0x7B, EXTENDED);
        Thread.Sleep(50);
        Key(0x7B, EXTENDED | KEYUP);
        Thread.Sleep(55);
        Key(0x11, KEYUP);
        Thread.Sleep(55);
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
function Get-ReportLines([string]$Path) {
    $text = Read-SharedText $Path
    if ($text -eq '') { return @() }
    return @($text -split "`r?`n" | Where-Object { $_ -ne '' })
}
function Wait-Until([scriptblock]$Condition, [int]$TimeoutMs, [string]$Description) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $TimeoutMs) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 35
    }
    throw "Timed out after $TimeoutMs ms waiting for $Description."
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $rect = [RustShellProfilePickerNative+RECT]::new()
    if (-not [RustShellProfilePickerNative]::GetWindowRect($Handle, [ref]$rect)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($rect.R - $rect.L, $rect.B - $rect.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellProfilePickerNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save((Join-Path $ResultDirectory $Name), [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}
function Require-Focus {
    if (-not [RustShellProfilePickerNative]::Focus($script:hwnd)) {
        throw 'Could not bring the release RustShell window to the foreground.'
    }
}
function Get-WindowTitle {
    $script:process.Refresh()
    return $script:process.MainWindowTitle
}

$script:process = $null
$script:hwnd = [IntPtr]::Zero
$checks = [ordered]@{}
$events = @()
$expectedEvents = @()
$readyPids = @()
$alphaProbePid = $null
$betaFirstPid = $null
$betaDuplicatePid = $null
$oldEnv = @{}
$forcedClose = $false
$exitCode = $null
$windowDpi = $null
$errorMessage = ''
$childrenReaped = $false
$startedAt = [DateTimeOffset]::Now
$ownedPids = [System.Collections.Generic.List[int]]::new()
$screenShots = [System.Collections.Generic.List[object]]::new()

function Get-PickerTrace {
    $items = [System.Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $stderrPath) -split "`r?`n")) {
        if ($line -notmatch '^\[rustshell:event\] profile_picker ') { continue }
        $payload = ($line -split 'profile_picker ', 2)[1]
        if ($payload -match '^open count=(\d+) selected=(\d+)$') {
            $items.Add([ordered]@{ kind = 'open'; count = [int]$Matches[1]; selected = [int]$Matches[2] })
        } elseif ($payload -match '^select=(\d+)$') {
            $items.Add([ordered]@{ kind = 'select'; selected = [int]$Matches[1] })
        } elseif ($payload -match '^confirm=(\d+)$') {
            $items.Add([ordered]@{ kind = 'confirm'; selected = [int]$Matches[1] })
        } elseif ($payload -eq 'cancel') {
            $items.Add([ordered]@{ kind = 'cancel' })
        } else {
            throw "Unexpected picker trace: $line"
        }
    }
    return $items.ToArray()
}
function Wait-TraceCount([int]$Count) {
    Wait-Until { @(Get-PickerTrace).Count -ge $Count } 2800 "picker trace count $Count"
    Start-Sleep -Milliseconds 220
    if (@(Get-PickerTrace).Count -ne $Count) { throw "Unexpected extra picker events while waiting for count $Count." }
}
function Invoke-OpenPicker([int]$BeforeCount) {
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        Require-Focus
        [RustShellProfilePickerNative]::NewPicker()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($clock.ElapsedMilliseconds -lt 1000) {
            if (@(Get-PickerTrace).Count -gt $BeforeCount) {
                Start-Sleep -Milliseconds 260
                return
            }
            Start-Sleep -Milliseconds 35
        }
    }
    throw "A real Ctrl+Shift+N did not open the picker from trace count $BeforeCount."
}
function Send-TracedKey([scriptblock]$SendKey, [int]$TargetCount, [string]$Description) {
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        Require-Focus
        & $SendKey
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($clock.ElapsedMilliseconds -lt 800) {
            if (@(Get-PickerTrace).Count -ge $TargetCount) { Wait-TraceCount $TargetCount; return }
            Start-Sleep -Milliseconds 35
        }
    }
    throw "Real key input was not observed for $Description (expected picker trace count $TargetCount)."
}
function Get-ReadyProbePids {
    return @(Get-ChildItem -LiteralPath $reportsDirectory -Filter 'focus-*.txt.ready' -File |
        ForEach-Object {
            if ($_.Name -match '^focus-(\d+)\.txt\.ready$') { [int]$Matches[1] }
        } | Sort-Object)
}
function Test-Check([string]$Name, [bool]$Value) {
    $script:checks[$Name] = $Value
    return $Value
}
function Require-Check([string]$Name, [bool]$Value) {
    if (-not (Test-Check $Name $Value)) { throw "Check failed: $Name" }
}
function Save-EvidenceShot([string]$Name) {
    Save-WindowShot $script:hwnd $Name
    $script:screenShots.Add([ordered]@{ name = $Name; title = Get-WindowTitle })
}

try {
    foreach ($name in @('RUSTSHELL_TRACE_EVENTS', 'RUSTSHELL_TRACE_INPUT')) {
        $oldEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
        [Environment]::SetEnvironmentVariable($name, '1', 'Process')
    }
    $script:process = Start-Process -FilePath $desktopPath -ArgumentList @('--config', $configPath) `
        -WorkingDirectory $repoRoot -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath -PassThru
    $process = $script:process
    Wait-Until { $p = Get-Process -Id $process.Id -ErrorAction SilentlyContinue; if ($p) { $p.Refresh() }; $p -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -match 'RustShell' } 9000 'RustShell main window'
    $process.Refresh()
    $script:hwnd = $process.MainWindowHandle
    if ($script:hwnd -eq [IntPtr]::Zero) { throw 'RustShell did not expose a main window.' }
    # Sample while the window is alive; querying after close returns zero.
    $windowDpi = [RustShellProfilePickerNative]::GetDpiForWindow($script:hwnd)
    Require-Check 'release_window_created' ($process.MainWindowTitle -match 'RustShell')
    Require-Check 'window_dpi_reported' ($windowDpi -ne $null -and $windowDpi -gt 0)
    Start-Sleep -Milliseconds 1750

    Wait-Until { Test-Path -LiteralPath "${alphaReportPath}.ready" -PathType Leaf } 6000 'initial Alpha raw-keys probe ready marker'
    $alphaProbes = @(Get-Process -Name 'rustshell-pty-probe' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -ieq $probePath })
    if ($alphaProbes.Count -ne 1) { throw "Expected one initial Alpha raw-keys probe process, found $($alphaProbes.Count)." }
    $alphaProbePid = $alphaProbes[0].Id
    $ownedPids.Add($alphaProbePid)
    Require-Check 'alpha_raw_probe_started_and_awaits_input' ((Get-Process -Id $alphaProbePid -ErrorAction SilentlyContinue) -ne $null -and -not (Test-Path -LiteralPath $alphaReportPath))
    Require-Check 'no_profile_spawned_before_picker' (@(Get-ReadyProbePids).Count -eq 0)

    Invoke-OpenPicker 0
    Wait-TraceCount 1
    $events = @(Get-PickerTrace)
    Require-Check 'shortcut_opens_three_profiles_with_current_selected' ($events[0].kind -eq 'open' -and $events[0].count -eq 3 -and $events[0].selected -eq 0)
    Save-EvidenceShot '01-picker-open-alpha.png'

    Send-TracedKey { [RustShellProfilePickerNative]::ArrowDown() } 2 'ArrowDown toward Beta'
    Save-EvidenceShot '02-picker-beta-selected.png'
    Send-TracedKey { [RustShellProfilePickerNative]::ArrowDown() } 3 'ArrowDown toward Gamma'
    Save-EvidenceShot '03-picker-gamma-selected.png'
    Send-TracedKey { [RustShellProfilePickerNative]::ArrowDown() } 4 'ArrowDown wrapping to Alpha'
    Send-TracedKey { [RustShellProfilePickerNative]::End() } 5 'End selecting Gamma'
    Send-TracedKey { [RustShellProfilePickerNative]::Home() } 6 'Home selecting Alpha'
    Send-TracedKey { [RustShellProfilePickerNative]::ArrowUp() } 7 'ArrowUp wrapping to Gamma'
    Require-Focus
    [RustShellProfilePickerNative]::CharacterX()
    Start-Sleep -Milliseconds 260
    $eventsDuringX = @(Get-PickerTrace)
    $allStderrDuringX = (Read-SharedText $stderrPath) -split "`r?`n"
    $xPressed = @($allStderrDuringX | Where-Object { $_ -match '^\[rustshell:input\] key state=Pressed .*code=Code\(KeyX\)' -and $_ -match 'logical=Character\("x"\)' }).Count -gt 0
    Require-Check 'printable_x_delivered_to_window' $xPressed
    Require-Check 'printable_x_does_not_change_picker_or_spawn' ($eventsDuringX.Count -eq 7 -and @(Get-ReadyProbePids).Count -eq 0)

    Send-TracedKey { [RustShellProfilePickerNative]::Escape() } 8 'Escape cancelling picker'
    $events = @(Get-PickerTrace)
    Require-Check 'escape_cancels_without_confirm' ($events[7].kind -eq 'cancel' -and @($events | Where-Object { $_.kind -eq 'confirm' }).Count -eq 0)
    Require-Check 'cancel_spawns_no_probe' (@(Get-ReadyProbePids).Count -eq 0)

    Start-Sleep -Milliseconds 300
    Save-EvidenceShot '04-after-cancel-alpha-recovered.png'
    Require-Check 'ignored_character_not_queued_in_original_shell' (-not (Test-Path -LiteralPath $alphaReportPath))

    # Ctrl+F12 is a raw-input probe sentinel. After cancellation it must reach
    # the original Alpha terminal, and its complete report must consist only of
    # that seven-byte sentinel: the swallowed X must not have been queued there.
    $alphaFinished = $false
    for ($attempt = 0; $attempt -lt 6 -and -not $alphaFinished; $attempt++) {
        Require-Focus
        [RustShellProfilePickerNative]::FinishAlphaKeys()
        $finishClock = [Diagnostics.Stopwatch]::StartNew()
        while ($finishClock.ElapsedMilliseconds -lt 1800) {
            if (Test-Path -LiteralPath $alphaReportPath -PathType Leaf) { $alphaFinished = $true; break }
            Start-Sleep -Milliseconds 40
        }
    }
    if (-not $alphaFinished) { throw 'The original Alpha raw-input probe did not finish after Ctrl+F12.' }
    $alphaReport = Read-SharedText $alphaReportPath
    $alphaKeysOnlySentinel = $alphaReport -match '^KEYS_OK bytes=7 elapsed_ms=\d+(?:\.\d+)? hex=1b5b32343b357e$'
    Require-Check 'alpha_keys_report_contains_only_sentinel_after_cancel' $alphaKeysOnlySentinel
    Wait-Until { (Get-WindowTitle) -like '终端已退出*' } 4500 'original Alpha terminal exited after its probe reported'

    Invoke-OpenPicker 8
    Wait-TraceCount 9
    $events = @(Get-PickerTrace)
    Require-Check 'reopen_on_alpha_starts_at_alpha' ($events[8].kind -eq 'open' -and $events[8].selected -eq 0)
    Send-TracedKey { [RustShellProfilePickerNative]::ArrowDown() } 10 'select Beta for confirmation'
    Require-Focus
    [RustShellProfilePickerNative]::Enter()
    Wait-TraceCount 11
    $events = @(Get-PickerTrace)
    Require-Check 'enter_confirms_beta_index_one' ($events[10].kind -eq 'confirm' -and $events[10].selected -eq 1)
    Wait-Until { @(Get-ReadyProbePids).Count -eq 1 } 6000 'first Beta probe ready marker'
    $readyPids = @(Get-ReadyProbePids)
    $betaFirstPid = $readyPids[0]
    $ownedPids.Add($betaFirstPid)
    Start-Sleep -Milliseconds 350
    $firstProbe = Get-Process -Id $betaFirstPid -ErrorAction SilentlyContinue
    Require-Check 'confirmed_beta_spawns_real_probe_process' ($firstProbe -ne $null -and [IO.Path]::GetFullPath($firstProbe.Path) -ieq $probePath)
    Require-Check 'original_alpha_tab_preserved_after_probe_finished' ((Read-SharedText $alphaReportPath) -eq $alphaReport)
    Save-EvidenceShot '05-beta-confirmed-new-tab.png'

    Invoke-OpenPicker 11
    Wait-TraceCount 12
    $events = @(Get-PickerTrace)
    Require-Check 'reopen_from_beta_preselects_active_profile' ($events[11].kind -eq 'open' -and $events[11].count -eq 3 -and $events[11].selected -eq 1)
    Save-EvidenceShot '06-picker-prefers-current-beta.png'
    Send-TracedKey { [RustShellProfilePickerNative]::Escape() } 13 'Escape cancelling the Beta reopen'
    $events = @(Get-PickerTrace)
    Require-Check 'beta_cancel_keeps_probe_and_alpha_unchanged' ($events[12].kind -eq 'cancel' -and @(Get-ReadyProbePids).Count -eq 1 -and (Get-Process -Id $betaFirstPid -ErrorAction SilentlyContinue) -ne $null)

    $duplicated = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $duplicated; $attempt++) {
        Require-Focus
        [RustShellProfilePickerNative]::NewTab()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($clock.ElapsedMilliseconds -lt 1800) {
            if (@(Get-ReadyProbePids).Count -gt 1) { $duplicated = $true; break }
            Start-Sleep -Milliseconds 40
        }
    }
    if (-not $duplicated) { throw 'A real Ctrl+Shift+T did not spawn a second Beta probe from the active non-default profile.' }
    $readyPids = @(Get-ReadyProbePids)
    Require-Check 'duplicate_tab_uses_probe_not_default_pwsh' ($readyPids.Count -eq 2)
    $betaDuplicatePid = @($readyPids | Where-Object { $_ -ne $betaFirstPid })[0]
    $ownedPids.Add($betaDuplicatePid)
    Start-Sleep -Milliseconds 450
    $secondProbe = Get-Process -Id $betaDuplicatePid -ErrorAction SilentlyContinue
    Require-Check 'duplicate_beta_is_distinct_real_probe_process' ($betaDuplicatePid -ne $betaFirstPid -and $secondProbe -ne $null -and [IO.Path]::GetFullPath($secondProbe.Path) -ieq $probePath)
    Require-Check 'both_beta_tabs_are_alive' ((Get-Process -Id $betaFirstPid -ErrorAction SilentlyContinue) -ne $null -and (Get-Process -Id $betaDuplicatePid -ErrorAction SilentlyContinue) -ne $null)
    Require-Check 'duplication_adds_no_picker_event' (@(Get-PickerTrace).Count -eq 13)
    Save-EvidenceShot '07-duplicated-beta-independent-tab.png'

    $alphaSelected = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $alphaSelected; $attempt++) {
        Require-Focus
        [RustShellProfilePickerNative]::AltOne()
        $selectClock = [Diagnostics.Stopwatch]::StartNew()
        while ($selectClock.ElapsedMilliseconds -lt 1100) {
            if ((Get-WindowTitle) -like '终端已退出*') { $alphaSelected = $true; break }
            Start-Sleep -Milliseconds 40
        }
    }
    if (-not $alphaSelected) { throw 'A real Alt+1 did not return to the original Alpha tab.' }
    Start-Sleep -Milliseconds 280
    Save-EvidenceShot '08-alpha-original-tab-preserved.png'
    $events = @(Get-PickerTrace)
    $expectedEvents = @(
        [ordered]@{ kind = 'open'; count = 3; selected = 0 },
        [ordered]@{ kind = 'select'; selected = 1 },
        [ordered]@{ kind = 'select'; selected = 2 },
        [ordered]@{ kind = 'select'; selected = 0 },
        [ordered]@{ kind = 'select'; selected = 2 },
        [ordered]@{ kind = 'select'; selected = 0 },
        [ordered]@{ kind = 'select'; selected = 2 },
        [ordered]@{ kind = 'cancel' },
        [ordered]@{ kind = 'open'; count = 3; selected = 0 },
        [ordered]@{ kind = 'select'; selected = 1 },
        [ordered]@{ kind = 'confirm'; selected = 1 },
        [ordered]@{ kind = 'open'; count = 3; selected = 1 },
        [ordered]@{ kind = 'cancel' }
    )
    $traceMatches = ($events.Count -eq $expectedEvents.Count)
    if ($traceMatches) {
        for ($i = 0; $i -lt $events.Count; $i++) {
            if (($events[$i] | ConvertTo-Json -Compress) -ne ($expectedEvents[$i] | ConvertTo-Json -Compress)) { $traceMatches = $false; break }
        }
    }
    Require-Check 'picker_trace_matches_navigation_cancel_confirm_and_preselection' $traceMatches
    $savedShots = @($screenShots | Where-Object { Test-Path -LiteralPath (Join-Path $ResultDirectory $_.name) }).Count
    Require-Check 'eight_gui_evidence_screenshots_saved' ($savedShots -eq 8)

    if (-not [RustShellProfilePickerNative]::PostMessage($script:hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
        throw 'Could not post WM_CLOSE to RustShell.'
    }
    Start-Sleep -Milliseconds 190
    $closeClock = [Diagnostics.Stopwatch]::StartNew()
    while (-not $process.HasExited -and $closeClock.ElapsedMilliseconds -lt 10000) {
        $dialog = [RustShellProfilePickerNative]::FindDialog($process.Id)
        if ($dialog -ne [IntPtr]::Zero) { [void][RustShellProfilePickerNative]::DialogCommand($dialog, 6) }
        [void]$process.WaitForExit(220)
    }
    if (-not $process.HasExited) { throw 'RustShell did not exit after the real close-confirmation dialog.' }
    $process.WaitForExit()
    $exitCode = $process.ExitCode
    Require-Check 'release_exit_zero_without_forced_close' ($exitCode -eq 0)
    $reapClock = [Diagnostics.Stopwatch]::StartNew()
    while ($reapClock.ElapsedMilliseconds -lt 3000) {
        $remaining = @($ownedPids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue } | Select-Object -Unique)
        if ($remaining.Count -eq 0) { $childrenReaped = $true; break }
        Start-Sleep -Milliseconds 70
    }
    Require-Check 'alpha_and_both_probe_children_reaped' $childrenReaped

    $stderrText = Read-SharedText $stderrPath
    $unexpected = [System.Collections.Generic.List[string]]::new()
    foreach ($line in ($stderrText -split "`r?`n")) {
        if ($line -eq '') { continue }
        if ($line.StartsWith('[rustshell:event] ') -or $line.StartsWith('[rustshell:input] ')) { continue }
        $unexpected.Add($line)
    }
    Require-Check 'stderr_contains_only_runtime_trace_and_keyboard_diagnostics' ($unexpected.Count -eq 0)
} catch {
    $errorMessage = $_.Exception.Message
} finally {
    foreach ($name in @('RUSTSHELL_TRACE_EVENTS', 'RUSTSHELL_TRACE_INPUT')) {
        if ($oldEnv.ContainsKey($name)) { [Environment]::SetEnvironmentVariable($name, $oldEnv[$name], 'Process') }
    }
    $processToClean = $script:process
    if ($processToClean -ne $null) {
        try {
            if (-not $processToClean.HasExited) {
                $forcedClose = $true
                $processToClean.Kill()
                [void]$processToClean.WaitForExit(4000)
                $exitCode = $processToClean.ExitCode
            } else {
                $processToClean.WaitForExit()
                if ($exitCode -eq $null) { $exitCode = $processToClean.ExitCode }
            }
        } catch { }
    }
    foreach ($id in @($ownedPids | Select-Object -Unique)) {
        $remainingProcess = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($remainingProcess -ne $null) { try { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } catch { } }
    }
}

$allChecksPassed = $checks.Count -gt 0 -and @($checks.Values | Where-Object { -not $_ }).Count -eq 0
$passed = ($errorMessage -eq '' -and $allChecksPassed -and -not $forcedClose)
$eventsOutput = @(Get-PickerTrace)
$stderrFinal = Read-SharedText $stderrPath
$unexpectedFinal = @($stderrFinal -split "`r?`n" | Where-Object {
    $_ -ne '' -and -not $_.StartsWith('[rustshell:event] ') -and -not $_.StartsWith('[rustshell:input] ')
})
$result = [ordered]@{
    timestamp = $startedAt.ToString('o')
    status = if ($passed) { 'ok' } else { 'error' }
    error = $errorMessage
    checks = $checks
    expected_events = $expectedEvents
    actual_events = $eventsOutput
    alpha_keys_report = (Read-SharedText $alphaReportPath)
    alpha_ready_marker = (Test-Path -LiteralPath "${alphaReportPath}.ready" -PathType Leaf)
    pids = [ordered]@{
        alpha_probe = $alphaProbePid
        beta_probe_first = $betaFirstPid
        beta_probe_duplicate = $betaDuplicatePid
    }
    dpi = $windowDpi
    screenshots = $screenShots
    ready_markers = @(Get-ChildItem -LiteralPath $reportsDirectory -Filter 'focus-*.txt.ready' -File | ForEach-Object { $_.Name })
    desktop_exit_code = $exitCode
    desktop_forced_close = $forcedClose
    children_reaped = $childrenReaped
    unexpected_stderr = @($unexpectedFinal)
    stderr = $stderrFinal
    stdout = Read-SharedText $stdoutPath
    executable_sha256 = (Get-FileHash -LiteralPath $desktopPath -Algorithm SHA256).Hash
    probe_sha256 = (Get-FileHash -LiteralPath $probePath -Algorithm SHA256).Hash
    config = [ordered]@{
        default_profile = 'alpha'
        profiles = @(
            [ordered]@{ id = 'alpha'; name = 'Alpha probe'; program = $probePath; args = @('keys', $alphaReportPath) },
            [ordered]@{ id = 'beta'; name = 'Beta probe'; program = $probePath },
            [ordered]@{ id = 'gamma'; name = 'Gamma cmd'; program = $cmdPath }
        )
    }
}
[IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 12) + [Environment]::NewLine, $utf8)
[pscustomobject]$result | Select-Object timestamp, status, error, checks, pids, desktop_exit_code, desktop_forced_close, children_reaped, unexpected_stderr | ConvertTo-Json -Depth 8
if (-not $passed) { exit 1 }
exit 0
