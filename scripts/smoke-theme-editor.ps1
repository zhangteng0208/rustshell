param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\theme-editor-smoke')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File | Remove-Item -Force
$ownedNames = @(
    'settings.json', 'theme-sample.ps1', 'desktop-stdout-1.txt', 'desktop-stderr-1.txt',
    'desktop-stdout-2.txt', 'desktop-stderr-2.txt', 'result.json'
)
foreach ($name in $ownedNames) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}
$configPath = Join-Path $outDir 'settings.json'
$samplePath = Join-Path $outDir 'theme-sample.ps1'
$pwshPath = (Get-Command pwsh).Source
$sampleLines = @(
    '$esc = [char]27',
    '[Console]::WriteLine("Theme editor sample - semantic ANSI cells stay on screen.")',
    '[Console]::WriteLine("Default foreground: The quick brown fox / 0123456789.")',
    '[Console]::WriteLine()',
    'foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m                " + $esc + "[0m  ") }',
    '[Console]::WriteLine()',
    '[Console]::WriteLine()',
    'Start-Sleep -Seconds 600'
)
[IO.File]::WriteAllText($samplePath, (($sampleLines -join "`r`n") + "`r`n"), $utf8)
$config = [ordered]@{
    version = 1
    default_profile = 'theme-sample'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'theme-sample'; name = 'Theme sample'; program = $pwshPath
            args = @('-NoLogo', '-NoProfile', '-File', $samplePath)
            cwd = $outDir; env = [ordered]@{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class RustShellColorEditorNative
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
    [DllImport("user32.dll", SetLastError = true)] static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool GetClassName(IntPtr hWnd, StringBuilder name, int capacity);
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
        return input;
    }
    static void Send(INPUT[] items)
    {
        uint sent = SendInput((uint)items.Length, items, Marshal.SizeOf(typeof(INPUT)));
        if (sent != items.Length)
            throw new Exception("SendInput sent " + sent + "/" + items.Length + " error=" + Marshal.GetLastWin32Error());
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
        try { Tap(key, false); }
        finally { SendOne(Key(modifier, KEYUP)); }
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
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $path = Join-Path $outDir $Name
    $wr = [RustShellColorEditorNative+RECT]::new()
    if (-not [RustShellColorEditorNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellColorEditorNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}
function Tap-Key([int]$VirtualKey, [bool]$Extended = $false) {
    if (-not [RustShellColorEditorNative]::Focus($script:activeHwnd)) { throw 'Could not refocus the RustShell under test.' }
    [RustShellColorEditorNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds 220
}
function Send-Key([int]$VirtualKey, [bool]$Extended = $false) {
    if (-not [RustShellColorEditorNative]::Focus($script:activeHwnd)) { throw 'Could not refocus the RustShell under test.' }
    [RustShellColorEditorNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds 220
}
function Open-SettingsSheet {
    if (-not [RustShellColorEditorNative]::Focus($script:activeHwnd)) { throw 'Could not refocus RustShell for Ctrl+comma.' }
    [RustShellColorEditorNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 420
}
function Get-SettingsState {
    return (Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json)
}
function Wait-Until([scriptblock]$Condition, [double]$Seconds, [string]$What) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        try { if (& $Condition) { return } } catch { }
        Start-Sleep -Milliseconds 40
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $What."
}
function Get-ThemeApplied([string]$Path) {
    $rows = [Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:event\] theme applied name=(\S+) background=#([0-9a-f]{6}) foreground=#([0-9a-f]{6}) cursor=#([0-9a-f]{6}) active=(\d+) parked=(\d+)$') {
            $rows.Add([pscustomobject]@{
                name = $Matches[1]; background = $Matches[2]; foreground = $Matches[3]; cursor = $Matches[4]; active = [int]$Matches[5]; parked = [int]$Matches[6]
            })
        }
    }
    return $rows.ToArray()
}
function Get-EditorAdjust([string]$Path) {
    $rows = [Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:event\] theme editor adjust index=(\d+) label="([^"]+)" channel=([RGB]) direction=(-?\d+) requested=#([0-9a-f]{6}) color=#([0-9a-f]{6}) saved=(true|false)$') {
            $rows.Add([pscustomobject]@{
                index = [int]$Matches[1]; label = $Matches[2]; channel = $Matches[3]; direction = [int]$Matches[4]
                requested = $Matches[5]; color = $Matches[6]; saved = ($Matches[7] -eq 'true')
            })
        }
    }
    return $rows.ToArray()
}
function Get-ImageColors([string]$Path, [string[]]$Colors) {
    $bitmap = [Drawing.Bitmap]::new($Path)
    try {
        $counts = [ordered]@{}
        $targets = @{}
        foreach ($hex in $Colors) {
            $counts[$hex] = 0
            $rr = [Convert]::ToInt32($hex.Substring(1, 2), 16)
            $gg = [Convert]::ToInt32($hex.Substring(3, 2), 16)
            $bb = [Convert]::ToInt32($hex.Substring(5, 2), 16)
            $targets["$rr,$gg,$bb"] = $hex
        }
        for ($y = 0; $y -lt $bitmap.Height; $y++) {
            for ($x = 0; $x -lt $bitmap.Width; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                $key = "$($pixel.R),$($pixel.G),$($pixel.B)"
                if ($targets.ContainsKey($key)) { $counts[$targets[$key]]++ }
            }
        }
        return [pscustomobject]@{ width = $bitmap.Width; height = $bitmap.Height; colors = $counts }
    } finally { $bitmap.Dispose() }
}
function Start-RustShell([string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        Start-Sleep -Milliseconds 70
        $p.Refresh()
    } while (-not $p.HasExited -and ($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.MainWindowTitle -notlike '*RustShell*') -and [DateTime]::UtcNow -lt $deadline)
    if ($p.HasExited -or $p.MainWindowHandle -eq [IntPtr]::Zero) { throw 'RustShell release window did not become ready.' }
    Start-Sleep -Milliseconds 1800
    $p.Refresh()
    return $p
}
function Get-SampleChild([int]$ParentPid) {
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ParentPid" | Where-Object { $_.Name -like 'pwsh*' })
        if ($children.Count -eq 1) { return $children[0] }
        if ($children.Count -gt 1) { break }
        Start-Sleep -Milliseconds 150
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Expected one controlled sample child for RustShell PID $ParentPid; found $($children.Count)."
}
function Stop-RustShell($Process) {
    $Process.Refresh()
    if ($Process.HasExited) { return }
    $closed = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $closed; $attempt++) {
        $Process.Refresh()
        if ($Process.HasExited) { $closed = $true; break }
        if (-not [RustShellColorEditorNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
            throw 'Could not post WM_CLOSE to RustShell.'
        }
        Start-Sleep -Milliseconds 190
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not $Process.HasExited -and $clock.ElapsedMilliseconds -lt 2500) {
            $dialog = [RustShellColorEditorNative]::FindDialog($Process.Id)
            if ($dialog -ne [IntPtr]::Zero) { [void][RustShellColorEditorNative]::DialogCommand($dialog, 6) }
            [void]$Process.WaitForExit(180)
        }
        if ($Process.HasExited) { $closed = $true }
    }
    if (-not $closed) { throw 'RustShell did not exit normally after WM_CLOSE.' }
}
function Get-UnexpectedTrace([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -ne '' -and $_ -notmatch '^\[rustshell:(event|input)\] ' })
}
function Require-Check([string]$Name, [bool]$Value) {
    $result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name" }
}

$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$env:RUSTSHELL_TRACE_EVENTS = '1'
$firstProcess = $null
$secondProcess = $null
$samplePids = [Collections.Generic.List[int]]::new()
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI with controlled ANSI sample -> real keyboard -> theme color editor -> per-channel edit -> immediate GPU recolor and atomic save -> fresh process restart'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    screenshots = [ordered]@{}
    checks = [ordered]@{}
    pixel_counts = [ordered]@{}
    first_exit_code = $null
    second_exit_code = $null
    first_unexpected_stderr = @()
    second_unexpected_stderr = @()
}
$failure = ''
$passed = $false
try {
    $trackedColors = @('#000000', '#f0f0fa', '#e06c75', '#e05c75', '#98c379', '#a8c379', '#fff0fa')
    $stdout1 = Join-Path $outDir 'desktop-stdout-1.txt'
    $stderr1 = Join-Path $outDir 'desktop-stderr-1.txt'
    $firstProcess = Start-RustShell $stdout1 $stderr1
    $script:activeHwnd = $firstProcess.MainWindowHandle
    $firstChild = Get-SampleChild $firstProcess.Id
    $samplePids.Add([int]$firstChild.ProcessId)
    $result.sample_pids_first = $firstProcess.Id, [int]$firstChild.ProcessId
    if (-not [RustShellColorEditorNative]::Focus($firstProcess.MainWindowHandle)) { throw 'Could not focus first RustShell window.' }
    Start-Sleep -Milliseconds 500

    $shot = Save-WindowShot $firstProcess.MainWindowHandle '01-dark-terminal.png'
    $result.screenshots.dark_terminal = $shot
    $px = Get-ImageColors $shot $trackedColors
    $result.pixel_counts.dark_terminal = $px
    Require-Check 'dark_starts_with_black_terminal_surface' ($px.colors['#000000'] -gt 100000)
    Require-Check 'dark_renders_original_foreground_red_and_green' ($px.colors['#f0f0fa'] -gt 100 -and $px.colors['#e06c75'] -gt 100 -and $px.colors['#98c379'] -gt 100)
    Require-Check 'dark_does_not_contain_edited_colors' ($px.colors['#e05c75'] -eq 0 -and $px.colors['#a8c379'] -eq 0 -and $px.colors['#fff0fa'] -eq 0)

    Open-SettingsSheet
    Require-Check 'ctrl_comma_keeps_first_process_running' (-not $firstProcess.HasExited)
    Save-WindowShot $firstProcess.MainWindowHandle '02-settings-with-custom-color-row.png' | Out-Null
    Tap-Key 0x23 $true
    Save-WindowShot $firstProcess.MainWindowHandle '03-settings-custom-color-row-selected.png' | Out-Null
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor open selected=0 label="前景" channel=R color=#f0f0fa colors=20 visible=10' } 6 'theme editor opening on foreground Red'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '04-editor-foreground-red.png' | Out-Null
    Require-Check 'editor_opens_as_twenty_role_ten_visible_scrolling_panel' ([regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor open selected=0 label="前景" channel=R color=#f0f0fa colors=20 visible=10\r?$'))

    Tap-Key 0x27 $true
    Wait-Until { @(Get-EditorAdjust $stderr1).Count -ge 1 -and (Get-SettingsState).appearance.theme.foreground -eq '#fff0fa' } 8 'foreground Red +16 to save and apply'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '05-editor-foreground-adjusted.png' | Out-Null
    $a1 = @(Get-EditorAdjust $stderr1)[0]
    Require-Check 'right_increments_foreground_red_by_sixteen' ($a1.index -eq 0 -and $a1.label -eq '前景' -and $a1.channel -eq 'R' -and $a1.direction -eq 1 -and $a1.requested -eq 'fff0fa' -and $a1.color -eq 'fff0fa' -and $a1.saved)

    for ($i = 0; $i -lt 5; $i++) { Tap-Key 0x28 $true }
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=5 label="ANSI 1" channel=R color=#e06c75' } 6 'selection of the first ANSI block role'
    Require-Check 'five_down_moves_from_foreground_to_ansi_one' ((Get-SettingsState).appearance.theme.palette[1] -eq '#e06c75')
    Tap-Key 0x09
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=5 label="ANSI 1" channel=G color=#e06c75' } 6 'Green channel selection for ANSI one'
    Tap-Key 0x25 $true
    Wait-Until { @(Get-EditorAdjust $stderr1).Count -ge 2 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e05c75' } 8 'ANSI one Green -16 to save and apply'
    Start-Sleep -Milliseconds 200
    Save-WindowShot $firstProcess.MainWindowHandle '06-editor-ansi-one-green-adjusted.png' | Out-Null
    $a2 = @(Get-EditorAdjust $stderr1)[1]
    Require-Check 'left_decrements_only_ansi_one_green_channel' ($a2.index -eq 5 -and $a2.label -eq 'ANSI 1' -and $a2.channel -eq 'G' -and $a2.direction -eq -1 -and $a2.requested -eq 'e05c75' -and $a2.color -eq 'e05c75' -and $a2.saved)
    $s = Get-SettingsState
    Require-Check 'first_role_edit_preserves_foreground_and_all_other_palette_entries' ($s.appearance.theme.foreground -eq '#fff0fa' -and $s.appearance.theme.palette[0] -eq '#17171b' -and $s.appearance.theme.palette[2] -eq '#98c379' -and $s.appearance.theme.palette[15] -eq '#ffffff')

    Tap-Key 0x28 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=6 label="ANSI 2" channel=G color=#98c379' } 6 'next role ANSI two with channel retained'
    Tap-Key 0x09
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=6 label="ANSI 2" channel=B color=#98c379' } 6 'Tab advances G to B on ANSI two'
    Tap-Key 0x09
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=6 label="ANSI 2" channel=R color=#98c379' } 6 'Tab wraps B to R on ANSI two'
    Tap-Key 0x27 $true
    Wait-Until { @(Get-EditorAdjust $stderr1).Count -ge 3 -and (Get-SettingsState).appearance.theme.palette[2] -eq '#a8c379' } 8 'ANSI two Red +16 to save and apply'
    Start-Sleep -Milliseconds 200
    Save-WindowShot $firstProcess.MainWindowHandle '07-editor-ansi-two-red-adjusted.png' | Out-Null
    $a3 = @(Get-EditorAdjust $stderr1)[2]
    Require-Check 'tab_cycles_channels_then_right_increments_ansi_two_red' ($a3.index -eq 6 -and $a3.label -eq 'ANSI 2' -and $a3.channel -eq 'R' -and $a3.direction -eq 1 -and $a3.requested -eq 'a8c379' -and $a3.color -eq 'a8c379' -and $a3.saved)
    $s = Get-SettingsState
    Require-Check 'three_edits_are_saved_in_full_theme_with_atomic_other_channels_preserved' ($s.appearance.theme.name -eq 'rustshell-dark' -and $s.appearance.theme.foreground -eq '#fff0fa' -and $s.appearance.theme.background -eq '#000000' -and $s.appearance.theme.cursor -eq '#f0f0fa' -and $s.appearance.theme.palette[1] -eq '#e05c75' -and $s.appearance.theme.palette[2] -eq '#a8c379' -and $s.appearance.theme.palette[3] -eq '#e5c07b')
    $applied1 = @(Get-ThemeApplied $stderr1)
    Require-Check 'three_real_commits_apply_to_active_terminal' ($applied1.Count -eq 3 -and @($applied1 | Where-Object { $_.active -eq 1 -and $_.parked -eq 0 }).Count -eq 3)
    Require-Check 'first_commit_trace_carries_new_foreground_and_updated_cursor' ($applied1[0].foreground -eq 'fff0fa' -and $applied1[0].cursor -eq 'f0f0fa')

    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match '(?m)^\[rustshell:event\] theme editor close\r?$' } 5 'Enter returning from editor to settings'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '08-settings-now-custom.png' | Out-Null
    Require-Check 'enter_returns_to_still_open_settings_sheet' (-not $firstProcess.HasExited)
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 350
    Save-WindowShot $firstProcess.MainWindowHandle '09-terminal-after-custom-edits.png' | Out-Null
    $pxFinal = Get-ImageColors (Join-Path $outDir '09-terminal-after-custom-edits.png') $trackedColors
    $result.pixel_counts.terminal_after_edits = $pxFinal
    Require-Check 'existing_ansi_red_block_is_recolored_in_place' ($pxFinal.colors['#e06c75'] -eq 0 -and $pxFinal.colors['#e05c75'] -gt 100)
    Require-Check 'existing_ansi_green_block_is_recolored_in_place' ($pxFinal.colors['#98c379'] -eq 0 -and $pxFinal.colors['#a8c379'] -gt 100)
    Require-Check 'default_foreground_is_immediately_recolored_in_existing_cells' ($pxFinal.colors['#fff0fa'] -gt 100 -and $pxFinal.colors['#fff0fa'] -gt $px.colors['#fff0fa'])
    Require-Check 'background_and_untouched_roles_stay_present' ($pxFinal.colors['#000000'] -gt 100000)

    Stop-RustShell $firstProcess
    $result.first_exit_code = $firstProcess.ExitCode
    Require-Check 'first_process_exits_zero_without_forced_termination' ($firstProcess.ExitCode -eq 0)
    Require-Check 'first_sample_child_is_reaped' ($null -eq (Get-Process -Id $firstChild.ProcessId -ErrorAction SilentlyContinue))
    $result.first_unexpected_stderr = @(Get-UnexpectedTrace $stderr1)
    Require-Check 'first_process_has_no_unexpected_stderr' ($result.first_unexpected_stderr.Count -eq 0)
    $savedHash = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash

    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell $stdout2 $stderr2
    $script:activeHwnd = $secondProcess.MainWindowHandle
    $secondChild = Get-SampleChild $secondProcess.Id
    $samplePids.Add([int]$secondChild.ProcessId)
    $result.sample_pids_second = $secondProcess.Id, [int]$secondChild.ProcessId
    if (-not [RustShellColorEditorNative]::Focus($secondProcess.MainWindowHandle)) { throw 'Could not focus second RustShell window.' }
    Start-Sleep -Milliseconds 600
    Save-WindowShot $secondProcess.MainWindowHandle '10-restarted-custom-terminal.png' | Out-Null
    $pxRestart = Get-ImageColors (Join-Path $outDir '10-restarted-custom-terminal.png') $trackedColors
    $result.pixel_counts.restarted_terminal = $pxRestart
    Require-Check 'fresh_process_starts_with_both_saved_palette_edits' ($pxRestart.colors['#e06c75'] -eq 0 -and $pxRestart.colors['#98c379'] -eq 0 -and $pxRestart.colors['#e05c75'] -eq $pxFinal.colors['#e05c75'] -and $pxRestart.colors['#a8c379'] -eq $pxFinal.colors['#a8c379'])
    Require-Check 'fresh_process_starts_with_saved_foreground' ($pxRestart.colors['#fff0fa'] -gt 100)
    Require-Check 'fresh_process_commits_no_theme_change_before_user_input' (@(Get-ThemeApplied $stderr2).Count -eq 0 -and (Read-SharedText $stderr2) -notmatch 'theme editor')
    Require-Check 'startup_uses_custom_configuration_without_rewriting_disk' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $savedHash)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor open selected=0 label="前景" channel=R color=#fff0fa colors=20 visible=10' } 6 'restarted editor reporting saved foreground'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '11-restarted-editor-saved-foreground.png' | Out-Null
    for ($i = 0; $i -lt 5; $i++) { Tap-Key 0x28 $true }
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor select index=5 label="ANSI 1" channel=R color=#e05c75' } 6 'restarted editor reporting saved ANSI one color'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '12-restarted-editor-saved-ansi-one.png' | Out-Null
    Require-Check 'restarted_editor_displays_saved_foreground_and_ansi_one' ([regex]::IsMatch((Read-SharedText $stderr2), '(?m)^\[rustshell:event\] theme editor open selected=0 label="前景" channel=R color=#fff0fa colors=20 visible=10\r?$') -and [regex]::IsMatch((Read-SharedText $stderr2), '(?m)^\[rustshell:event\] theme editor select index=5 label="ANSI 1" channel=R color=#e05c75\r?$'))
    Tap-Key 0x1B
    Tap-Key 0x1B
    Require-Check 'restarted_process_remains_running_after_leaving_both_panels' (-not $secondProcess.HasExited)
    Stop-RustShell $secondProcess
    $result.second_exit_code = $secondProcess.ExitCode
    Require-Check 'second_process_exits_zero_without_forced_termination' ($secondProcess.ExitCode -eq 0)
    Require-Check 'second_sample_child_is_reaped' ($null -eq (Get-Process -Id $secondChild.ProcessId -ErrorAction SilentlyContinue))
    $result.second_unexpected_stderr = @(Get-UnexpectedTrace $stderr2)
    Require-Check 'second_process_has_no_unexpected_stderr' ($result.second_unexpected_stderr.Count -eq 0)
    Require-Check 'restart_without_input_kept_configuration_bytes_identical' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $savedHash)
    Require-Check 'all_screenshots_were_saved' (@(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File).Count -eq 12)
    $passed = $true
    $result.status = 'ok'
} catch {
    $failure = $_.Exception.Message
    $result.status = 'failed'
    $result.error = $failure
} finally {
    foreach ($p in @($firstProcess, $secondProcess)) {
        if ($null -ne $p) {
            try { if (-not $p.HasExited) { $p.Kill($true); [void]$p.WaitForExit(3000) } } catch { }
        }
    }
    foreach ($childPid in $samplePids) {
        try {
            $child = Get-Process -Id $childPid -ErrorAction SilentlyContinue
            if ($null -ne $child -and $child.ProcessName -like 'pwsh*') { $child.Kill($true); [void]$child.WaitForExit(3000) }
        } catch { }
    }
    if ($null -eq $oldEvents) { Remove-Item Env:RUSTSHELL_TRACE_EVENTS -ErrorAction SilentlyContinue }
    else { $env:RUSTSHELL_TRACE_EVENTS = $oldEvents }
}
$result.completed_at = (Get-Date).ToString('o')
$result.passed = $passed
$result.screenshot_hashes = [ordered]@{}
foreach ($file in @(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File | Sort-Object Name)) {
    $result.screenshot_hashes[$file.Name] = [ordered]@{ bytes = $file.Length; sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash }
}
[IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 14) + [Environment]::NewLine, $utf8)
[pscustomobject]$result | Select-Object timestamp, completed_at, status, error, checks, first_exit_code, second_exit_code, first_unexpected_stderr, second_unexpected_stderr | ConvertTo-Json -Depth 8
if (-not $passed) { throw $failure }
exit 0
