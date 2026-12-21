param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\theme-settings-smoke')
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
    '[Console]::WriteLine("Theme sample - semantic ANSI cells stay on screen.")',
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

public static class RustShellThemeNative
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
        SendOne(Key(key, 0));
        SendOne(Key(key, KEYUP));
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
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $path = Join-Path $outDir $Name
    $wr = [RustShellThemeNative+RECT]::new()
    if (-not [RustShellThemeNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellThemeNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}
function Tap-Key([int]$VirtualKey, [bool]$Extended = $false) {
    if (-not [RustShellThemeNative]::Focus($script:activeHwnd)) { throw 'Could not refocus the RustShell under test.' }
    [RustShellThemeNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds 220
}
function Open-SettingsSheet {
    if (-not [RustShellThemeNative]::Focus($script:activeHwnd)) { throw 'Could not refocus RustShell for Ctrl+comma.' }
    [RustShellThemeNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 420
}
function Get-ThemeEvents([string]$Path) {
    $rows = [Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:event\] theme applied name=(\S+) background=#([0-9a-f]{6}) foreground=#([0-9a-f]{6}) cursor=#([0-9a-f]{6}) active=(\d+) parked=(\d+)$') {
            $rows.Add([pscustomobject]@{
                name = $Matches[1]; background = $Matches[2]; foreground = $Matches[3]; cursor = $Matches[4]
                active = [int]$Matches[5]; parked = [int]$Matches[6]
            })
        }
    }
    return $rows.ToArray()
}
function Get-SettingsState {
    return (Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json)
}
function Wait-ThemeState([string]$Name, [string]$Background, [string]$Foreground, [string]$Cursor, [string]$TracePath, [int]$EventCount) {
    $deadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        try {
            $candidate = Get-SettingsState
            $theme = $candidate.appearance.theme
            if ($theme.name -eq $Name -and $theme.background -ceq $Background -and $theme.foreground -ceq $Foreground -and $theme.cursor -ceq $Cursor) {
                $events = @(Get-ThemeEvents $TracePath)
                if ($events.Count -ge $EventCount) {
                    $last = $events[$EventCount - 1]
                    if ($last.name -eq $Name -and $last.background -eq $Background.TrimStart('#') -and $last.foreground -eq $Foreground.TrimStart('#') -and $last.cursor -eq $Cursor.TrimStart('#') -and $last.active -eq 1 -and $last.parked -eq 0) {
                        return [pscustomobject]@{ theme = $theme; event = $last; palette = @($theme.palette) }
                    }
                }
            }
        } catch { }
        Start-Sleep -Milliseconds 35
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed-out waiting for saved and applied theme $Name ($Background)."
}
function Get-ImageColors([string]$Path, [string[]]$Colors) {
    $bitmap = [Drawing.Bitmap]::new($Path)
    try {
        $counts = [ordered]@{}
        foreach ($hex in $Colors) { $counts[$hex] = 0 }
        $r = [Convert]::ToInt32($Colors[0].Substring(1, 2), 16)
        $g = [Convert]::ToInt32($Colors[0].Substring(3, 2), 16)
        $b = [Convert]::ToInt32($Colors[0].Substring(5, 2), 16)
        for ($y = 0; $y -lt $bitmap.Height; $y++) {
            for ($x = 0; $x -lt $bitmap.Width; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                if ($pixel.R -eq $r -and $pixel.G -eq $g -and $pixel.B -eq $b) { $counts[$Colors[0]]++ }
            }
        }
        # The dominant background is checked above. Count the other colors
        # with one pass per channel value to keep the PowerShell loop bounded.
        $targets = @{}
        foreach ($hex in $Colors) {
            $rr = [Convert]::ToInt32($hex.Substring(1, 2), 16)
            $gg = [Convert]::ToInt32($hex.Substring(3, 2), 16)
            $bb = [Convert]::ToInt32($hex.Substring(5, 2), 16)
            $key = "$rr,$gg,$bb"
            if (-not $targets.ContainsKey($key)) { $targets[$key] = $hex }
        }
        for ($y = 0; $y -lt $bitmap.Height; $y++) {
            for ($x = 0; $x -lt $bitmap.Width; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                $key = "$($pixel.R),$($pixel.G),$($pixel.B)"
                if ($targets.ContainsKey($key)) {
                    $hex = $targets[$key]
                    if ($hex -ne $Colors[0]) { $counts[$hex]++ }
                }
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
function Stop-RustShell($Process, [string]$StderrPath) {
    $Process.Refresh()
    if ($Process.HasExited) { return }
    $closed = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $closed; $attempt++) {
        $Process.Refresh()
        if ($Process.HasExited) { $closed = $true; break }
        if (-not [RustShellThemeNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
            throw 'Could not post WM_CLOSE to RustShell.'
        }
        Start-Sleep -Milliseconds 190
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not $Process.HasExited -and $clock.ElapsedMilliseconds -lt 2500) {
            $dialog = [RustShellThemeNative]::FindDialog($Process.Id)
            if ($dialog -ne [IntPtr]::Zero) { [void][RustShellThemeNative]::DialogCommand($dialog, 6) }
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
    method = 'release GUI with controlled ANSI foreground/background cells -> native keyboard -> settings -> immediate recolor -> persistence -> restart'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    sample_program = $pwshPath
    sample_script = $samplePath
    screenshots = [ordered]@{}
    checks = [ordered]@{}
    theme_events = @()
    pixel_counts = [ordered]@{}
    first_exit_code = $null
    second_exit_code = $null
    first_unexpected_stderr = @()
    second_unexpected_stderr = @()
}
$failure = ''
$passed = $false
try {
    $darkColors = @('#000000', '#f0f0fa', '#e06c75', '#98c379', '#e5c07b', '#61afef', '#c678dd', '#56b6c2')
    $lightColors = @('#f7f4ed', '#202631', '#a32638', '#246b34', '#785200', '#175ca8', '#7d3590', '#006a73')
    $contrastColors = @('#000000', '#ffffff', '#ff6b6b', '#65ff7a', '#ffff55', '#7fb3ff', '#ff7aff', '#55ffff')
    $allColors = @($darkColors + $lightColors + $contrastColors | Sort-Object -Unique)
    $stdout1 = Join-Path $outDir 'desktop-stdout-1.txt'
    $stderr1 = Join-Path $outDir 'desktop-stderr-1.txt'
    $firstProcess = Start-RustShell $stdout1 $stderr1
    $script:activeHwnd = $firstProcess.MainWindowHandle
    $firstChild = Get-SampleChild $firstProcess.Id
    $samplePids.Add([int]$firstChild.ProcessId)
    $result.sample_pids_first = $firstProcess.Id, [int]$firstChild.ProcessId
    if (-not [RustShellThemeNative]::Focus($firstProcess.MainWindowHandle)) { throw 'Could not focus first RustShell window.' }
    Start-Sleep -Milliseconds 500

    $shot = Save-WindowShot $firstProcess.MainWindowHandle '01-dark-terminal.png'
    $result.screenshots.dark_terminal = $shot
    $px = Get-ImageColors $shot $allColors
    $result.pixel_counts.dark_terminal = $px
    Require-Check 'dark_starts_with_black_terminal_surface' ($px.colors['#000000'] -gt 100000)
    foreach ($hex in $darkColors[1..7]) { Require-Check "dark_renders_semantic_$hex" ($px.colors[$hex] -gt 100) }
    Require-Check 'dark_does_not_show_light_background' ($px.colors['#f7f4ed'] -eq 0)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    $result.screenshots.dark_settings = Save-WindowShot $firstProcess.MainWindowHandle '02-dark-settings.png'
    Require-Check 'settings_opens_without_changing_theme' (@(Get-ThemeEvents $stderr1).Count -eq 0)

    Tap-Key 0x27 $true
    $saved = Wait-ThemeState 'rustshell-light' '#f7f4ed' '#202631' '#202631' $stderr1 1
    $result.light_palette = $saved.palette
    $result.screenshots.light_settings = Save-WindowShot $firstProcess.MainWindowHandle '03-light-settings.png'
    $px = Get-ImageColors $result.screenshots.light_settings $allColors
    $result.pixel_counts.light_settings = $px
    Require-Check 'light_is_saved_and_applied_with_full_palette' (@($saved.palette).Count -eq 16)
    Require-Check 'light_settings_recolors_existing_cells_in_place' ($px.colors['#f7f4ed'] -gt 50000 -and $px.colors['#202631'] -gt 100)
    foreach ($hex in $lightColors[2..7]) { Require-Check "light_overlay_palette_$hex" ($px.colors[$hex] -gt 100) }
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 240
    $result.screenshots.light_terminal = Save-WindowShot $firstProcess.MainWindowHandle '04-light-terminal.png'
    $px = Get-ImageColors $result.screenshots.light_terminal $allColors
    $result.pixel_counts.light_terminal = $px
    Require-Check 'light_terminal_uses_light_background_and_semantic_colors' ($px.colors['#f7f4ed'] -gt 100000 -and $px.colors['#202631'] -gt 100 -and $px.colors['#a32638'] -gt 100 -and $px.colors['#246b34'] -gt 100 -and $px.colors['#175ca8'] -gt 100)
    Require-Check 'light_terminal_does_not_retain_dark_red' ($px.colors['#e06c75'] -eq 0)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x27 $true
    $saved = Wait-ThemeState 'rustshell-contrast' '#000000' '#ffffff' '#ffff55' $stderr1 2
    $result.screenshots.contrast_settings = Save-WindowShot $firstProcess.MainWindowHandle '05-contrast-settings.png'
    $px = Get-ImageColors $result.screenshots.contrast_settings $allColors
    $result.pixel_counts.contrast_settings = $px
    Require-Check 'high_contrast_saves_white_foreground_yellow_cursor' ($saved.theme.cursor -eq '#ffff55' -and $saved.palette[1] -eq '#ff6b6b' -and $saved.palette[2] -eq '#65ff7a')
    Require-Check 'high_contrast_overlay_recolors_existing_cells' ($px.colors['#000000'] -gt 50000 -and $px.colors['#ffffff'] -gt 100 -and $px.colors['#ff6b6b'] -gt 100 -and $px.colors['#65ff7a'] -gt 100)
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 240
    $result.screenshots.contrast_terminal = Save-WindowShot $firstProcess.MainWindowHandle '06-contrast-terminal.png'
    $px = Get-ImageColors $result.screenshots.contrast_terminal $allColors
    $result.pixel_counts.contrast_terminal = $px
    Require-Check 'high_contrast_terminal_is_black_with_white_foreground' ($px.colors['#000000'] -gt 100000 -and $px.colors['#ffffff'] -gt 100)
    foreach ($hex in $contrastColors[2..7]) { Require-Check "contrast_terminal_semantic_$hex" ($px.colors[$hex] -gt 100) }
    Require-Check 'contrast_terminal_does_not_retain_dark_palette' ($px.colors['#e06c75'] -eq 0 -and $px.colors['#98c379'] -eq 0)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x27 $true
    $saved = Wait-ThemeState 'rustshell-dark' '#000000' '#f0f0fa' '#f0f0fa' $stderr1 3
    $result.screenshots.dark_again_settings = Save-WindowShot $firstProcess.MainWindowHandle '07-dark-again-settings.png'
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 240
    $result.screenshots.dark_again_terminal = Save-WindowShot $firstProcess.MainWindowHandle '08-dark-again-terminal.png'
    $px = Get-ImageColors $result.screenshots.dark_again_terminal $allColors
    $result.pixel_counts.dark_again_terminal = $px
    Require-Check 'dark_preset_restores_original_background_and_palette' ($px.colors['#000000'] -gt 100000 -and $px.colors['#e06c75'] -gt 100 -and $px.colors['#98c379'] -gt 100 -and $px.colors['#f7f4ed'] -eq 0)

    # Leave Contrast on disk for the fresh process; the startup itself must
    # resolve the persisted values, without a theme-applied trace from this process.
    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x25 $true
    $saved = Wait-ThemeState 'rustshell-contrast' '#000000' '#ffffff' '#ffff55' $stderr1 4
    Tap-Key 0x1B
    Stop-RustShell $firstProcess $stderr1
    $firstProcess.Refresh()
    $result.first_exit_code = $firstProcess.ExitCode
    $result.first_unexpected_stderr = @(Get-UnexpectedTrace $stderr1)
    Require-Check 'first_process_exits_zero' ($result.first_exit_code -eq 0)
    Require-Check 'first_stderr_contains_only_runtime_trace' ($result.first_unexpected_stderr.Count -eq 0)
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    while ((Get-Process -Id $firstChild.ProcessId -ErrorAction SilentlyContinue) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 50 }
    Require-Check 'first_sample_child_reaped' ($null -eq (Get-Process -Id $firstChild.ProcessId -ErrorAction SilentlyContinue))
    $events1 = @(Get-ThemeEvents $stderr1)
    Require-Check 'first_process_records_middle_contrast_dark_and_resaved_contrast' ($events1.Count -eq 4 -and $events1[0].name -eq 'rustshell-light' -and $events1[1].name -eq 'rustshell-contrast' -and $events1[2].name -eq 'rustshell-dark' -and $events1[3].name -eq 'rustshell-contrast')
    $result.first_theme_events = $events1

    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell $stdout2 $stderr2
    $script:activeHwnd = $secondProcess.MainWindowHandle
    $secondChild = Get-SampleChild $secondProcess.Id
    $samplePids.Add([int]$secondChild.ProcessId)
    $result.sample_pids_second = $secondProcess.Id, [int]$secondChild.ProcessId
    if (-not [RustShellThemeNative]::Focus($secondProcess.MainWindowHandle)) { throw 'Could not focus restarted RustShell window.' }
    Start-Sleep -Milliseconds 500
    $result.screenshots.restarted_contrast_terminal = Save-WindowShot $secondProcess.MainWindowHandle '09-restarted-contrast-terminal.png'
    $px = Get-ImageColors $result.screenshots.restarted_contrast_terminal $allColors
    $result.pixel_counts.restarted_contrast_terminal = $px
    Require-Check 'restart_resolves_saved_contrast_without_new_theme_event' (@(Get-ThemeEvents $stderr2).Count -eq 0 -and $px.colors['#000000'] -gt 100000 -and $px.colors['#ffffff'] -gt 100 -and $px.colors['#ff6b6b'] -gt 100 -and $px.colors['#65ff7a'] -gt 100 -and $px.colors['#ffff55'] -gt 100 -and $px.colors['#e06c75'] -eq 0)
    Open-SettingsSheet
    Tap-Key 0x23 $true
    $result.screenshots.restarted_contrast_settings = Save-WindowShot $secondProcess.MainWindowHandle '10-restarted-contrast-settings.png'

    Tap-Key 0x25 $true
    $saved = Wait-ThemeState 'rustshell-light' '#f7f4ed' '#202631' '#202631' $stderr2 1
    $result.screenshots.restarted_light_settings = Save-WindowShot $secondProcess.MainWindowHandle '11-restarted-light-settings.png'
    $px = Get-ImageColors $result.screenshots.restarted_light_settings $allColors
    $result.pixel_counts.restarted_light_settings = $px
    Require-Check 'reverse_navigation_on_restart_switches_to_light' ($px.colors['#f7f4ed'] -gt 50000 -and $px.colors['#a32638'] -gt 100 -and $px.colors['#202631'] -gt 100)
    Tap-Key 0x27 $true
    $saved = Wait-ThemeState 'rustshell-contrast' '#000000' '#ffffff' '#ffff55' $stderr2 2
    $result.screenshots.restarted_contrast_final_settings = Save-WindowShot $secondProcess.MainWindowHandle '12-restarted-contrast-final-settings.png'
    Tap-Key 0x1B
    Stop-RustShell $secondProcess $stderr2
    $secondProcess.Refresh()
    $result.second_exit_code = $secondProcess.ExitCode
    $result.second_unexpected_stderr = @(Get-UnexpectedTrace $stderr2)
    Require-Check 'second_process_exits_zero' ($result.second_exit_code -eq 0)
    Require-Check 'second_stderr_contains_only_runtime_trace' ($result.second_unexpected_stderr.Count -eq 0)
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    while ((Get-Process -Id $secondChild.ProcessId -ErrorAction SilentlyContinue) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 50 }
    Require-Check 'second_sample_child_reaped' ($null -eq (Get-Process -Id $secondChild.ProcessId -ErrorAction SilentlyContinue))
    $events2 = @(Get-ThemeEvents $stderr2)
    Require-Check 'restart_records_only_new_interactive_theme_changes' ($events2.Count -eq 2 -and $events2[0].name -eq 'rustshell-light' -and $events2[1].name -eq 'rustshell-contrast')
    $result.second_theme_events = $events2
    Require-Check 'twelve_gui_screenshots_exist' (@(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File).Count -eq 12)
    $final = Get-SettingsState
    $result.final_theme = $final.appearance.theme
    Require-Check 'final_saved_config_is_high_contrast' ($final.appearance.theme.name -eq 'rustshell-contrast' -and $final.appearance.theme.foreground -eq '#ffffff' -and $final.appearance.theme.cursor -eq '#ffff55' -and @($final.appearance.theme.palette)[1] -eq '#ff6b6b' -and @($final.appearance.theme.palette)[2] -eq '#65ff7a')
    $passed = $true
    $result.status = 'ok'
} catch {
    $failure = $_.Exception.Message
    $result.status = 'error'
    $result.error = $failure
} finally {
    foreach ($p in @($firstProcess, $secondProcess)) {
        if ($null -ne $p) {
            try { $p.Refresh(); if (-not $p.HasExited) { $p.Kill($true); [void]$p.WaitForExit(3000) } } catch { }
        }
    }
    foreach ($childPid in $samplePids) {
        try { $child = Get-Process -Id $childPid -ErrorAction SilentlyContinue; if ($null -ne $child -and $child.ProcessName -like 'pwsh*') { $child.Kill($true); [void]$child.WaitForExit(3000) } } catch { }
    }
    if ($null -eq $oldEvents) { Remove-Item Env:RUSTSHELL_TRACE_EVENTS -ErrorAction SilentlyContinue } else { $env:RUSTSHELL_TRACE_EVENTS = $oldEvents }
}
$result.completed_at = (Get-Date).ToString('o')
$result.passed = $passed
[IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 14) + [Environment]::NewLine, $utf8)
[pscustomobject]$result | Select-Object timestamp, completed_at, status, error, checks, first_exit_code, second_exit_code, first_unexpected_stderr, second_unexpected_stderr | ConvertTo-Json -Depth 8
if (-not $passed) { throw $failure }
exit 0
