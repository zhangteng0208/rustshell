param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\theme-reset-trial')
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
    '[Console]::WriteLine("Theme role reset sample - semantic ANSI cells stay on screen.")',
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
function Get-HexTraces([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_.StartsWith('[rustshell:event] theme editor hex ') })
}
function Send-HexChord([int]$Modifier, [int]$VirtualKey) {
    if (-not [RustShellColorEditorNative]::Focus($script:activeHwnd)) { throw 'Could not refocus RustShell for hexadecimal text input.' }
    [RustShellColorEditorNative]::Chord([uint16]$Modifier, [uint16]$VirtualKey)
    Start-Sleep -Milliseconds 240
}
function Type-HexText([string]$Text) {
    foreach ($ch in $Text.ToCharArray()) {
        if ($ch -eq '#') { Send-HexChord 0xA0 0x33; continue }
        if (($ch -ge '0' -and $ch -le '9') -or ($ch -ge 'a' -and $ch -le 'f') -or ($ch -ge 'A' -and $ch -le 'F') -or $ch -eq 'G' -or $ch -eq 'Z') {
            Tap-Key ([int][char]([string]$ch).ToUpperInvariant())
            continue
        }
        throw "No virtual-key mapping for hex smoke character: $ch"
    }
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

function Get-ResetTraces([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_.StartsWith('[rustshell:event] theme editor reset ') })
}

$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$env:RUSTSHELL_TRACE_EVENTS = '1'
$firstProcess = $null
$secondProcess = $null
$samplePids = [Collections.Generic.List[int]]::new()
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI with controlled ANSI sample -> real keyboard -> custom color editor entry snapshot -> R restores one role at a time -> atomic save and GPU recolor -> rejected R inside a hexadecimal draft -> fresh process restart'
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
    $trackedColors = @('#000000', '#f0f0fa', '#e06c75', '#98c379', '#e5c07b', '#61afef', '#c678dd', '#56b6c2', '#fff0fa', '#e05c75', '#123456')
    $stdout1 = Join-Path $outDir 'desktop-stdout-1.txt'
    $stderr1 = Join-Path $outDir 'desktop-stderr-1.txt'
    $initialHash = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.initial_config_sha256 = $initialHash
    $firstProcess = Start-RustShell $stdout1 $stderr1
    $script:activeHwnd = $firstProcess.MainWindowHandle
    $firstChild = Get-SampleChild $firstProcess.Id
    $samplePids.Add([int]$firstChild.ProcessId)
    $result.sample_pids_first = $firstProcess.Id, [int]$firstChild.ProcessId
    if (-not [RustShellColorEditorNative]::Focus($firstProcess.MainWindowHandle)) { throw 'Could not focus first RustShell window.' }
    Start-Sleep -Milliseconds 500

    $shot = Save-WindowShot $firstProcess.MainWindowHandle '01-dark-terminal-baseline.png'
    $result.screenshots.dark_terminal = $shot
    $pxInitial = Get-ImageColors $shot $trackedColors
    $result.pixel_counts.dark_terminal_baseline = $pxInitial
    Require-Check 'dark_starts_with_black_terminal_surface' ($pxInitial.colors['#000000'] -gt 100000)
    Require-Check 'dark_renders_original_foreground_and_solid_ansi_blocks' ($pxInitial.colors['#f0f0fa'] -gt 100 -and $pxInitial.colors['#e06c75'] -gt 100 -and $pxInitial.colors['#98c379'] -gt 100 -and $pxInitial.colors['#e5c07b'] -gt 100)
    Require-Check 'dark_has_no_edit_or_reset_target_colors' ($pxInitial.colors['#fff0fa'] -eq 0 -and $pxInitial.colors['#e05c75'] -eq 0 -and $pxInitial.colors['#123456'] -eq 0)

    Open-SettingsSheet
    Save-WindowShot $firstProcess.MainWindowHandle '02-settings-twelve-rows.png' | Out-Null
    Tap-Key 0x23 $true
    Save-WindowShot $firstProcess.MainWindowHandle '03-settings-custom-colors-row-selected.png' | Out-Null
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor open selected=0 label="前景" channel=R color=#f0f0fa colors=20 visible=10' } 6 'theme editor opening on baseline foreground Red'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '04-editor-open-baseline-foreground.png' | Out-Null
    Require-Check 'settings_opens_editor_with_captured_baseline_without_writing' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $initialHash -and @(Get-ThemeApplied $stderr1).Count -eq 0 -and @(Get-ResetTraces $stderr1).Count -eq 0)

    Tap-Key 0x27 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor adjust index=0 label="前景" channel=R direction=1 requested=#fff0fa color=#fff0fa saved=true' -and @(Get-ThemeApplied $stderr1).Count -ge 1 -and (Get-SettingsState).appearance.theme.foreground -eq '#fff0fa' } 8 'Right adjusting foreground Red above the old upper byte'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '05-editor-foreground-adjusted.png' | Out-Null
    $afterForegroundEdit = Get-SettingsState
    $expectedForegroundEdit = Get-SettingsState
    $expectedForegroundEdit.appearance.theme.foreground = '#fff0fa'
    Require-Check 'foreground_adjustment_saves_only_that_role_and_keeps_dark_name' (($afterForegroundEdit | ConvertTo-Json -Depth 14 -Compress) -eq ($expectedForegroundEdit | ConvertTo-Json -Depth 14 -Compress) -and $afterForegroundEdit.appearance.theme.name -eq 'rustshell-dark')
    $baselineTheme = Get-SettingsState
    $baselineTheme.appearance.theme.foreground = '#f0f0fa'
    $baselineThemeJson = $baselineTheme.appearance.theme | ConvertTo-Json -Depth 12 -Compress
    $hashAfterForegroundEdit = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'foreground_adjustment_changes_initial_persisted_file' ($hashAfterForegroundEdit -ne $initialHash)
    $apps = @(Get-ThemeApplied $stderr1)
    Require-Check 'foreground_adjustment_commits_one_live_theme_with_changed_foreground' ($apps.Count -eq 1 -and $apps[0].foreground -eq 'fff0fa' -and $apps[0].background -eq '000000')

    Tap-Key 0x52
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor reset index=0 label="前景" requested=#f0f0fa color=#f0f0fa saved=true' -and @(Get-ThemeApplied $stderr1).Count -ge 2 -and (Get-SettingsState).appearance.theme.foreground -eq '#f0f0fa' } 8 'R resetting edited foreground to its entry color'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '06-editor-foreground-reset.png' | Out-Null
    $afterForegroundReset = Get-SettingsState
    $baselineSavedHash = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.baseline_after_foreground_reset_sha256 = $baselineSavedHash
    Require-Check 'first_reset_restores_the_entire_original_theme_json' (($afterForegroundReset.appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $baselineThemeJson -and $baselineSavedHash -ne $hashAfterForegroundEdit)
    $apps = @(Get-ThemeApplied $stderr1)
    $resets = @(Get-ResetTraces $stderr1)
    Require-Check 'first_reset_atomically_recolors_live_theme_to_original_foreground' ($apps.Count -eq 2 -and $apps[1].foreground -eq 'f0f0fa' -and $apps[1].background -eq '000000' -and $resets.Count -eq 1 -and $resets[0] -match '^\[rustshell:event\] theme editor reset index=0 label="前景" requested=#f0f0fa color=#f0f0fa saved=true$')

    Tap-Key 0x52
    Wait-Until { @(Get-ResetTraces $stderr1 | Where-Object { $_ -match '^\[rustshell:event\] theme editor reset unchanged index=0 label="前景" requested=#f0f0fa color=#f0f0fa saved=false written=false$' }).Count -ge 1 } 6 'second R reporting an unchanged foreground without writing'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '07-editor-foreground-repeat-reset-noop.png' | Out-Null
    $result.foreground_reset_noop_config_sha256 = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'repeated_reset_on_baseline_role_has_no_file_or_theme_event' ($result.foreground_reset_noop_config_sha256 -eq $baselineSavedHash -and @(Get-ThemeApplied $stderr1).Count -eq 2 -and @(Get-ResetTraces $stderr1).Count -eq 2)

    for ($i = 0; $i -lt 5; $i++) { Tap-Key 0x28 $true }
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=5 label="ANSI 1" channel=R color=#e06c75' } 6 'ANSI one selected for role reset tests'
    Tap-Key 0x09
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=5 label="ANSI 1" channel=G color=#e06c75' } 6 'ANSI one switched to Green channel'
    Tap-Key 0x25 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor adjust index=5 label="ANSI 1" channel=G direction=-1 requested=#e05c75 color=#e05c75 saved=true' -and @(Get-ThemeApplied $stderr1).Count -ge 3 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e05c75' } 8 'Left reducing ANSI one Green and saving'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '08-editor-ansi1-green-adjusted.png' | Out-Null
    Require-Check 'ansi_one_adjustment_is_third_live_commit_and_foreground_stays_restored' (@(Get-ThemeApplied $stderr1).Count -eq 3 -and (Get-SettingsState).appearance.theme.foreground -eq '#f0f0fa' -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e05c75')

    Tap-Key 0x28 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=6 label="ANSI 2" channel=G color=#98c379' } 6 'ANSI two selected with Green channel still active'
    Tap-Key 0x45
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex open index=6 label="ANSI 2" draft=Some\(""\) error=None\r?$') } 6 'E opening hexadecimal entry on ANSI two'
    Type-HexText '123456'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=6 label="ANSI 2" draft=Some\("123456"\) error=None\r?$') } 6 'six lowercase digits in the ANSI two draft'
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor hex applied index=6 label="ANSI 2" requested=#123456 color=#123456 saved=true' -and @(Get-ThemeApplied $stderr1).Count -ge 4 -and (Get-SettingsState).appearance.theme.palette[2] -eq '#123456' } 8 'Enter saving #123456 only on ANSI two'
    Start-Sleep -Milliseconds 220
    Save-WindowShot $firstProcess.MainWindowHandle '09-editor-ansi2-hex-applied.png' | Out-Null
    $twoEdited = Get-SettingsState
    $hashAfterTwoRoleEdits = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.after_two_role_edits_sha256 = $hashAfterTwoRoleEdits
    Require-Check 'two_distinct_roles_hold_new_colors_while_foreground_is_back_at_baseline' ($twoEdited.appearance.theme.foreground -eq '#f0f0fa' -and $twoEdited.appearance.theme.background -eq '#000000' -and $twoEdited.appearance.theme.palette[0] -eq '#17171b' -and $twoEdited.appearance.theme.palette[1] -eq '#e05c75' -and $twoEdited.appearance.theme.palette[2] -eq '#123456' -and $twoEdited.appearance.theme.palette[3] -eq '#e5c07b' -and $twoEdited.appearance.theme.name -eq 'rustshell-dark' -and $hashAfterTwoRoleEdits -ne $baselineSavedHash)
    Require-Check 'two_edits_add_two_live_commits_only' (@(Get-ThemeApplied $stderr1).Count -eq 4)

    Tap-Key 0x26 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=5 label="ANSI 1" channel=G color=#e05c75' } 6 'Up returning to edited ANSI one'
    Tap-Key 0x52
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor reset index=5 label="ANSI 1" requested=#e06c75 color=#e06c75 saved=true' -and @(Get-ThemeApplied $stderr1).Count -ge 5 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e06c75' } 8 'R restoring only ANSI one to its original red'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '10-editor-ansi1-reset-keeps-ansi2.png' | Out-Null
    $afterFirstRoleReset = Get-SettingsState
    $hashAfterFirstRoleReset = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $apps = @(Get-ThemeApplied $stderr1)
    Require-Check 'ansi_one_reset_keeps_foreground_and_ansi_two_edits_and_other_roles' ($afterFirstRoleReset.appearance.theme.palette[1] -eq '#e06c75' -and $afterFirstRoleReset.appearance.theme.palette[2] -eq '#123456' -and $afterFirstRoleReset.appearance.theme.foreground -eq '#f0f0fa' -and $afterFirstRoleReset.appearance.theme.background -eq '#000000' -and $afterFirstRoleReset.appearance.theme.palette[0] -eq '#17171b' -and $afterFirstRoleReset.appearance.theme.palette[3] -eq '#e5c07b' -and $afterFirstRoleReset.appearance.theme.name -eq 'rustshell-dark')
    Require-Check 'ansi_one_reset_is_fifth_commit_with_restored_red_and_retained_custom_hex' ($apps.Count -eq 5 -and $hashAfterFirstRoleReset -ne $hashAfterTwoRoleEdits)
    $result.after_ansi1_reset_sha256 = $hashAfterFirstRoleReset

    Tap-Key 0x28 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=6 label="ANSI 2" channel=G color=#123456' } 6 'Down returning to remaining edited ANSI two'
    Tap-Key 0x52
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor reset index=6 label="ANSI 2" requested=#98c379 color=#98c379 saved=true' -and @(Get-ThemeApplied $stderr1).Count -ge 6 -and (Get-SettingsState).appearance.theme.palette[2] -eq '#98c379' } 8 'R restoring remaining ANSI two to original green'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '11-editor-ansi2-reset-all-baseline.png' | Out-Null
    $afterAllRoleResets = Get-SettingsState
    $result.all_roles_restored_config_sha256 = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'second_role_reset_returns_every_theme_field_to_the_original_baseline' (($afterAllRoleResets.appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $baselineThemeJson -and $result.all_roles_restored_config_sha256 -eq $baselineSavedHash)
    $apps = @(Get-ThemeApplied $stderr1)
    $result.applied_theme_traces_first = @($apps | ForEach-Object { $_ })
    Require-Check 'last_role_reset_is_sixth_commit_with_original_green_and_dark_background' ($apps.Count -eq 6 -and $apps[5].foreground -eq 'f0f0fa' -and $apps[5].background -eq '000000' -and @(Get-ResetTraces $stderr1).Count -eq 4)

    Tap-Key 0x28 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=7 label="ANSI 3" channel=G color=#e5c07b' } 6 'ANSI three selected for draft R-key isolation'
    Tap-Key 0x45
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex open index=7 label="ANSI 3" draft=Some\(""\) error=None\r?$') } 6 'E opening a fresh draft on baseline ANSI three'
    Type-HexText '12'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=7 label="ANSI 3" draft=Some\("12"\) error=None\r?$') } 6 'two draft digits entered before pressing R'
    $resetsBeforeDraftR = @(Get-ResetTraces $stderr1).Count
    Tap-Key 0x52
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex reject index=7 label="ANSI 3" draft=Some\("12"\) error=Some\("仅可输入') } 6 'R rejected as a non-hex character while draft text has focus'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '12-editor-draft-r-key-rejected.png' | Out-Null
    Require-Check 'r_inside_draft_does_not_reset_role_or_write_theme' (@(Get-ResetTraces $stderr1).Count -eq $resetsBeforeDraftR -and @(Get-ThemeApplied $stderr1).Count -eq 6 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $baselineSavedHash -and (Get-SettingsState).appearance.theme.palette[3] -eq '#e5c07b')

    Tap-Key 0x1B
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex cancel index=7 label="ANSI 3" draft=None error=None\r?$') } 6 'Escape cancelling only the pending draft'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '13-editor-draft-cancelled.png' | Out-Null
    Require-Check 'draft_cancel_leaves_editor_and_restored_theme_untouched' (@(Get-ThemeApplied $stderr1).Count -eq 6 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $baselineSavedHash)
    Tap-Key 0x52
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor reset unchanged index=7 label="ANSI 3" requested=#e5c07b color=#e5c07b saved=false written=false' } 6 'R acting as unchanged reset again once draft is cancelled'
    Require-Check 'unchanged_role_reset_after_cancel_does_not_write_or_commit' (@(Get-ResetTraces $stderr1).Count -eq ($resetsBeforeDraftR + 1) -and @(Get-ThemeApplied $stderr1).Count -eq 6 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $baselineSavedHash)

    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match '(?m)^\[rustshell:event\] theme editor close\r?$' } 5 'Enter after cancelled draft returning to still-running settings'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '14-settings-after-role-resets.png' | Out-Null
    Require-Check 'closing_editor_does_not_write_or_commit' (-not $firstProcess.HasExited -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $baselineSavedHash -and @(Get-ThemeApplied $stderr1).Count -eq 6)
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 350
    $liveShot = Save-WindowShot $firstProcess.MainWindowHandle '15-terminal-live-restored-baseline.png'
    $pxLive = Get-ImageColors $liveShot $trackedColors
    $result.pixel_counts.live_terminal_after_resets = $pxLive
    Require-Check 'live_existing_cells_show_restored_foreground_and_original_ansi_colors' ($pxLive.colors['#f0f0fa'] -gt 100 -and $pxLive.colors['#e06c75'] -gt 100 -and $pxLive.colors['#98c379'] -gt 100 -and $pxLive.colors['#e5c07b'] -gt 100)
    Require-Check 'live_terminal_has_none_of_the_discarded_role_colors' ($pxLive.colors['#fff0fa'] -eq 0 -and $pxLive.colors['#e05c75'] -eq 0 -and $pxLive.colors['#123456'] -eq 0 -and $pxLive.colors['#000000'] -gt 100000)

    Stop-RustShell $firstProcess
    $result.first_exit_code = $firstProcess.ExitCode
    Require-Check 'first_process_exits_zero_without_forced_termination' ($firstProcess.ExitCode -eq 0)
    Require-Check 'first_sample_child_is_reaped' ($null -eq (Get-Process -Id $firstChild.ProcessId -ErrorAction SilentlyContinue))
    $result.first_unexpected_stderr = @(Get-UnexpectedTrace $stderr1)
    Require-Check 'first_process_has_no_unexpected_stderr' ($result.first_unexpected_stderr.Count -eq 0)
    $savedHash = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.final_config_sha256 = $savedHash
    Require-Check 'clean_shutdown_preserves_restored_baseline_bytes' ($savedHash -eq $baselineSavedHash -and @(Get-ThemeApplied $stderr1).Count -eq 6)

    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell $stdout2 $stderr2
    $script:activeHwnd = $secondProcess.MainWindowHandle
    $secondChild = Get-SampleChild $secondProcess.Id
    $samplePids.Add([int]$secondChild.ProcessId)
    $result.sample_pids_second = $secondProcess.Id, [int]$secondChild.ProcessId
    if (-not [RustShellColorEditorNative]::Focus($secondProcess.MainWindowHandle)) { throw 'Could not focus second RustShell window.' }
    Start-Sleep -Milliseconds 600
    $restartShot = Save-WindowShot $secondProcess.MainWindowHandle '16-restarted-baseline-terminal.png'
    $pxRestart = Get-ImageColors $restartShot $trackedColors
    $result.pixel_counts.restarted_terminal = $pxRestart
    Require-Check 'fresh_process_renders_original_dark_colors_after_saved_role_resets' ($pxRestart.colors['#f0f0fa'] -gt 100 -and $pxRestart.colors['#e06c75'] -gt 100 -and $pxRestart.colors['#98c379'] -gt 100 -and $pxRestart.colors['#e5c07b'] -gt 100 -and $pxRestart.colors['#000000'] -gt 100000)
    Require-Check 'fresh_process_has_none_of_the_discarded_edit_colors' ($pxRestart.colors['#fff0fa'] -eq 0 -and $pxRestart.colors['#e05c75'] -eq 0 -and $pxRestart.colors['#123456'] -eq 0)
    Require-Check 'restart_performs_no_theme_change_hex_draft_or_reset_before_input' (@(Get-ThemeApplied $stderr2).Count -eq 0 -and @(Get-HexTraces $stderr2).Count -eq 0 -and @(Get-ResetTraces $stderr2).Count -eq 0 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $baselineSavedHash)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor open selected=0 label="前景" channel=R color=#f0f0fa colors=20 visible=10' } 6 'restarted editor reading original foreground with fresh baseline'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '17-restarted-editor-baseline-open.png' | Out-Null
    for ($i = 0; $i -lt 5; $i++) { Tap-Key 0x28 $true }
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor select index=5 label="ANSI 1" channel=R color=#e06c75' } 6 'restarted editor showing original ANSI one baseline'
    Tap-Key 0x52
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor reset unchanged index=5 label="ANSI 1" requested=#e06c75 color=#e06c75 saved=false written=false' } 6 'restarted R acting as an unchanged baseline reset'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '18-restarted-editor-ansi1-noop-reset.png' | Out-Null
    Require-Check 'restarted_editor_reset_is_noop_without_write_or_theme_event' (@(Get-ResetTraces $stderr2).Count -eq 1 -and @(Get-ThemeApplied $stderr2).Count -eq 0 -and @(Get-HexTraces $stderr2).Count -eq 0 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $baselineSavedHash)
    Tap-Key 0x1B
    Tap-Key 0x1B
    Require-Check 'restarted_process_remains_running_after_leaving_editor_and_settings' (-not $secondProcess.HasExited)
    Stop-RustShell $secondProcess
    $result.second_exit_code = $secondProcess.ExitCode
    Require-Check 'second_process_exits_zero_without_forced_termination' ($secondProcess.ExitCode -eq 0)
    Require-Check 'second_sample_child_is_reaped' ($null -eq (Get-Process -Id $secondChild.ProcessId -ErrorAction SilentlyContinue))
    $result.second_unexpected_stderr = @(Get-UnexpectedTrace $stderr2)
    Require-Check 'second_process_has_no_unexpected_stderr' ($result.second_unexpected_stderr.Count -eq 0)
    Require-Check 'restart_and_noop_left_restored_configuration_bytes_identical' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $baselineSavedHash)
    Require-Check 'all_eighteen_screenshots_were_saved' (@(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File).Count -eq 18)
    $passed = $true
    $result.status = 'ok'
} catch {
    $failure = $_.Exception.Message
    $result.error_position = $_.InvocationInfo.PositionMessage
    $result.error_stack = $_.ScriptStackTrace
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
