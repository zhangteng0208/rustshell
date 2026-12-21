param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\theme-history-trial')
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
        Thread.Sleep(120);
        try { Tap(key, false); }
        finally { Thread.Sleep(120); SendOne(Key(modifier, KEYUP)); }
    }
    public static void Chord3(ushort first, ushort second, ushort key)
    {
        SendOne(Key(first, 0));
        try
        {
            Thread.Sleep(120);
            SendOne(Key(second, 0));
            try { Thread.Sleep(120); Tap(key, false); Thread.Sleep(120); }
            finally { SendOne(Key(second, KEYUP)); Thread.Sleep(120); }
        }
        finally { SendOne(Key(first, KEYUP)); }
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
    Start-Sleep -Milliseconds 160
    [RustShellColorEditorNative]::Chord([uint16]$Modifier, [uint16]$VirtualKey)
    Start-Sleep -Milliseconds 300
}
function Send-HexRedoShift {
    if (-not [RustShellColorEditorNative]::Focus($script:activeHwnd)) { throw 'Could not refocus RustShell for Ctrl+Shift+Z.' }
    Start-Sleep -Milliseconds 160
    [RustShellColorEditorNative]::Chord3(0x11, 0x10, 0x5A)
    Start-Sleep -Milliseconds 300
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
function Get-HistoryActionTraces([string]$Path, [string]$Action) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_.StartsWith("[rustshell:event] theme editor history action=$Action ") })
}
function Get-ThemeRecords([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_.StartsWith('[rustshell:event] theme editor history record ') })
}
function Get-ThemeHexTraces([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_.StartsWith('[rustshell:event] theme editor hex ') })
}

$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$env:RUSTSHELL_TRACE_EVENTS = '1'
function Has-Line([string]$Path, [string]$Expected) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -eq $Expected }).Count -gt 0
}
function Get-HistoryEventLines([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_.StartsWith('[rustshell:event] theme editor history ') })
}
function Get-OpenCount([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_.StartsWith('[rustshell:event] theme editor open ') }).Count
}
$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$env:RUSTSHELL_TRACE_EVENTS = '1'
$firstProcess = $null
$secondProcess = $null
$lockedConfig = $false
$samplePids = [Collections.Generic.List[int]]::new()
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI with controlled ANSI sample -> real keyboard edits -> whole-theme undo/redo through atomic save and live recolor -> read-only save rejection -> branching edit -> ignored history chord in hex draft -> reopen/restart fresh history'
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
    $trackedColors = @('#000000', '#f0f0fa', '#e06c75', '#98c379', '#e5c07b', '#61afef', '#c678dd', '#56b6c2', '#fff0fa', '#001000', '#e07c75', '#e05c75', '#123456')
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
    Require-Check 'dark_has_no_edit_background_or_mid_red_colors' ($pxInitial.colors['#fff0fa'] -eq 0 -and $pxInitial.colors['#001000'] -eq 0 -and $pxInitial.colors['#e07c75'] -eq 0 -and $pxInitial.colors['#e05c75'] -eq 0 -and $pxInitial.colors['#123456'] -eq 0)

    # The minimal initial config has no materialized appearance section yet.
    # Capture the normalized theme after edit one, then derive the original and
    # every expected whole-theme state from that normalized snapshot.
    Open-SettingsSheet
    Save-WindowShot $firstProcess.MainWindowHandle '02-settings-twelve-rows.png' | Out-Null
    Tap-Key 0x23 $true
    Save-WindowShot $firstProcess.MainWindowHandle '03-settings-custom-colors-row-selected.png' | Out-Null
    Tap-Key 0x0D
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor open selected=0 label="前景" channel=R color=#f0f0fa colors=20 visible=10' } 6 'theme editor opening on baseline foreground Red'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '04-editor-history-zero-open.png' | Out-Null
    Require-Check 'opening_editor_captures_baseline_with_zero_history_and_no_write' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $initialHash -and @(Get-ThemeApplied $stderr1).Count -eq 0 -and @(Get-ThemeRecords $stderr1).Count -eq 0 -and @(Get-HistoryEventLines $stderr1).Count -eq 0)

    Tap-Key 0x27 $true
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor adjust index=0 label="前景" channel=R direction=1 requested=#fff0fa color=#fff0fa saved=true' -and @(Get-ThemeApplied $stderr1).Count -eq 1 -and (Get-SettingsState).appearance.theme.foreground -eq '#fff0fa' } 8 'edit one: foreground Red +16'
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor history record source=adjust undo=1 redo=0 foreground=#fff0fa background=#000000 ansi1=#e06c75 name="rustshell-dark"' } 6 'recording edit one'
    Start-Sleep -Milliseconds 180
    $shotB = Save-WindowShot $firstProcess.MainWindowHandle '05-editor-foreground-edited.png'
    $hashB = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_edit1 = $hashB
    $themeB = (Get-SettingsState).appearance.theme
    $themeBJson = $themeB | ConvertTo-Json -Depth 12 -Compress
    $themeA = $themeBJson | ConvertFrom-Json
    $themeA.foreground = '#f0f0fa'
    $themeAJson = $themeA | ConvertTo-Json -Depth 12 -Compress
    $themeC = $themeAJson | ConvertFrom-Json
    $themeC.foreground = '#fff0fa'
    $themeC.background = '#001000'
    $themeD = $themeAJson | ConvertFrom-Json
    $themeD.foreground = '#fff0fa'
    $themeD.background = '#001000'
    $themeD.palette[1] = '#e07c75'
    $themeE = $themeAJson | ConvertFrom-Json
    $themeE.foreground = '#fff0fa'
    $themeE.background = '#001000'
    $themeE.palette[1] = '#e05c75'
    $themeF = $themeAJson | ConvertFrom-Json
    $themeF.foreground = '#fff0fa'
    $themeF.background = '#001000'
    $themeF.palette[1] = '#123456'
    $themeCJson = $themeC | ConvertTo-Json -Depth 12 -Compress
    $themeDJson = $themeD | ConvertTo-Json -Depth 12 -Compress
    $themeEJson = $themeE | ConvertTo-Json -Depth 12 -Compress
    $themeFJson = $themeF | ConvertTo-Json -Depth 12 -Compress

    Require-Check 'first_committed_edit_is_whole_theme_b_with_one_undo_entry' ((Get-SettingsState).appearance.theme.foreground -eq '#fff0fa' -and $hashB -ne $initialHash -and @(Get-ThemeRecords $stderr1).Count -eq 1)

    Tap-Key 0x28 $true
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor select index=1 label="背景" channel=R color=#000000' } 6 'background selected with Red channel'
    Tap-Key 0x09
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor select index=1 label="背景" channel=G color=#000000' } 6 'background switched to Green channel'
    Tap-Key 0x27 $true
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor adjust index=1 label="背景" channel=G direction=1 requested=#001000 color=#001000 saved=true' -and @(Get-ThemeApplied $stderr1).Count -eq 2 -and (Get-SettingsState).appearance.theme.background -eq '#001000' } 8 'edit two: background Green +16'
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor history record source=adjust undo=2 redo=0 foreground=#fff0fa background=#001000 ansi1=#e06c75 name="rustshell-dark"' } 6 'recording edit two'
    Start-Sleep -Milliseconds 180
    $shotC = Save-WindowShot $firstProcess.MainWindowHandle '06-editor-background-edited.png'
    $hashC = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_edit2 = $hashC
    Require-Check 'second_committed_edit_is_whole_theme_c_with_two_undo_entries' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeCJson -and $hashC -ne $hashB -and @(Get-ThemeRecords $stderr1).Count -eq 2)

    for ($i = 0; $i -lt 4; $i++) { Tap-Key 0x28 $true }
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor select index=5 label="ANSI 1" channel=G color=#e06c75' } 6 'ANSI one selected with Green channel'
    Tap-Key 0x27 $true
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor adjust index=5 label="ANSI 1" channel=G direction=1 requested=#e07c75 color=#e07c75 saved=true' -and @(Get-ThemeApplied $stderr1).Count -eq 3 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e07c75' } 8 'edit three: ANSI one Green +16'
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor history record source=adjust undo=3 redo=0 foreground=#fff0fa background=#001000 ansi1=#e07c75 name="rustshell-dark"' } 6 'recording edit three'
    Start-Sleep -Milliseconds 220
    $shotD = Save-WindowShot $firstProcess.MainWindowHandle '07-editor-three-edits.png' | Out-Null
    $hashD = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_edit3 = $hashD
    Require-Check 'third_committed_edit_keeps_prior_roles_in_whole_theme_d_and_three_undo_entries' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeDJson -and $hashD -ne $hashC -and @(Get-ThemeRecords $stderr1).Count -eq 3)

    Send-HexChord 0x11 0x5A
    $undoOne = '[rustshell:event] theme editor history action=undo saved=true written=true undo=2 redo=1 foreground=#fff0fa background=#001000 ansi1=#e06c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $undoOne -and @(Get-ThemeApplied $stderr1).Count -eq 4 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e06c75' } 8 'first Ctrl+Z undoing only ANSI one commit'
    Start-Sleep -Milliseconds 180
    $shotUndoOne = Save-WindowShot $firstProcess.MainWindowHandle '08-editor-first-undo.png'
    $hashUndoOne = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_first_undo = $hashUndoOne
    $result.pixel_counts.editor_after_first_undo = Get-ImageColors $shotUndoOne $trackedColors
    Require-Check 'first_undo_restores_exact_whole_theme_c_retaining_foreground_and_background_edits' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeCJson -and $hashUndoOne -eq $hashC -and @(Get-ThemeRecords $stderr1).Count -eq 3)

    Set-ItemProperty -LiteralPath $configPath -Name IsReadOnly -Value $true
    $lockedConfig = $true
    Require-Check 'test_can_arm_read_only_save_failure_in_isolated_config' ((Get-Item -LiteralPath $configPath).IsReadOnly -and $configPath.StartsWith($outDir, [StringComparison]::OrdinalIgnoreCase))
    Send-HexChord 0x11 0x5A
    $failedUndo = '[rustshell:event] theme editor history action=undo saved=false written=false undo=2 redo=1 foreground=#fff0fa background=#001000 ansi1=#e06c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $failedUndo } 8 'Ctrl+Z reporting a rejected read-only save without moving history'
    Start-Sleep -Milliseconds 200
    $shotFailed = Save-WindowShot $firstProcess.MainWindowHandle '09-editor-undo-save-failed.png'
    $result.pixel_counts.editor_after_failed_undo = Get-ImageColors $shotFailed $trackedColors
    $hashAfterFailed = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_failed_undo = $hashAfterFailed
    Require-Check 'failed_undo_keeps_theme_c_disk_bytes_history_cursor_and_does_not_emit_theme_applied' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeCJson -and $hashAfterFailed -eq $hashC -and @(Get-ThemeApplied $stderr1).Count -eq 4 -and @(Get-ThemeRecords $stderr1).Count -eq 3 -and @(Get-HistoryActionTraces $stderr1 'undo').Count -eq 2)
    Require-Check 'undo_and_failed_undo_screenshots_keep_theme_c_green_tint_and_reverted_original_red' ($result.pixel_counts.editor_after_failed_undo.colors['#001000'] -gt 100000 -and $result.pixel_counts.editor_after_failed_undo.colors['#fff0fa'] -gt 0 -and $result.pixel_counts.editor_after_failed_undo.colors['#e06c75'] -gt 0 -and $result.pixel_counts.editor_after_failed_undo.colors['#e07c75'] -eq 0 -and $result.pixel_counts.editor_after_first_undo.colors['#001000'] -eq $result.pixel_counts.editor_after_failed_undo.colors['#001000'] -and $result.pixel_counts.editor_after_first_undo.colors['#fff0fa'] -eq $result.pixel_counts.editor_after_failed_undo.colors['#fff0fa'] -and $result.pixel_counts.editor_after_first_undo.colors['#e06c75'] -eq $result.pixel_counts.editor_after_failed_undo.colors['#e06c75'])

    Set-ItemProperty -LiteralPath $configPath -Name IsReadOnly -Value $false
    $lockedConfig = $false
    Start-Sleep -Milliseconds 220
    Send-HexChord 0x11 0x5A
    $undoTwo = '[rustshell:event] theme editor history action=undo saved=true written=true undo=1 redo=2 foreground=#fff0fa background=#000000 ansi1=#e06c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $undoTwo -and @(Get-ThemeApplied $stderr1).Count -eq 5 -and (Get-SettingsState).appearance.theme.background -eq '#000000' } 8 'second Ctrl+Z restoring theme B after writable again'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '10-editor-second-undo.png' | Out-Null
    $hashUndoTwo = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_second_undo = $hashUndoTwo
    Require-Check 'second_undo_restores_exact_whole_theme_b_while_foreground_remains_custom' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeBJson -and $hashUndoTwo -eq $hashB)

    Send-HexChord 0x11 0x59
    $redoOne = '[rustshell:event] theme editor history action=redo saved=true written=true undo=2 redo=1 foreground=#fff0fa background=#001000 ansi1=#e06c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $redoOne -and @(Get-ThemeApplied $stderr1).Count -eq 6 -and (Get-SettingsState).appearance.theme.background -eq '#001000' } 8 'Ctrl+Y redoing C'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '11-editor-redo-ctrl-y.png' | Out-Null
    Require-Check 'ctrl_y_redo_restores_exact_theme_c_bytes' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeCJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashC)

    Send-HexRedoShift
    $redoTwo = '[rustshell:event] theme editor history action=redo saved=true written=true undo=3 redo=0 foreground=#fff0fa background=#001000 ansi1=#e07c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $redoTwo -and @(Get-ThemeApplied $stderr1).Count -eq 7 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e07c75' } 8 'Ctrl+Shift+Z redoing D'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '12-editor-redo-ctrl-shift-z.png' | Out-Null
    Require-Check 'ctrl_shift_z_redo_restores_exact_theme_d_bytes_and_empties_redo' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeDJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashD)

    Send-HexChord 0x11 0x59
    $noopRedoD = '[rustshell:event] theme editor history action=redo unchanged=true saved=false written=false undo=3 redo=0'
    Wait-Until { Has-Line $stderr1 $noopRedoD } 6 'redo exhausted reporting no target'
    Require-Check 'redo_at_newest_is_inert_without_file_theme_record_or_history_movement' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashD -and @(Get-ThemeApplied $stderr1).Count -eq 7 -and @(Get-ThemeRecords $stderr1).Count -eq 3 -and @((Read-SharedText $stderr1) -split "`r?`n" | Where-Object { $_.StartsWith('[rustshell:event] theme editor history action=redo ') }).Count -eq 3)

    Send-HexChord 0x11 0x5A
    $undoForBranch = '[rustshell:event] theme editor history action=undo saved=true written=true undo=2 redo=1 foreground=#fff0fa background=#001000 ansi1=#e06c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $undoForBranch -and @(Get-ThemeApplied $stderr1).Count -eq 8 } 8 'undoing to C before creating alternate branch'
    Require-Check 'pre_branch_undo_is_back_at_c_with_d_saved_for_redo' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeCJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashC)
    Tap-Key 0x25 $true
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor adjust index=5 label="ANSI 1" channel=G direction=-1 requested=#e05c75 color=#e05c75 saved=true' -and @(Get-ThemeApplied $stderr1).Count -eq 9 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e05c75' } 8 'new Left edit branching from C to E'
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor history record source=adjust undo=3 redo=0 foreground=#fff0fa background=#001000 ansi1=#e05c75 name="rustshell-dark"' } 6 'recording branch edit and clearing redo'
    Start-Sleep -Milliseconds 220
    Save-WindowShot $firstProcess.MainWindowHandle '13-editor-branch-new-edit.png' | Out-Null
    $hashE = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_branch_edit = $hashE
    Require-Check 'new_edit_after_undo_saves_distinct_whole_theme_e_and_discards_old_redo_branch' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeEJson -and $hashE -ne $hashD -and @(Get-ThemeRecords $stderr1).Count -eq 4)
    Send-HexChord 0x11 0x59
    $noopRedoBranch = '[rustshell:event] theme editor history action=redo unchanged=true saved=false written=false undo=3 redo=0'
    Wait-Until { @((Read-SharedText $stderr1) -split "`r?`n" | Where-Object { $_ -eq $noopRedoBranch }).Count -ge 2 } 6 'Ctrl+Y has no old D branch to redo after E'
    Require-Check 'redo_after_branch_is_inert_and_does_not_revive_d' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeEJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashE -and @(Get-ThemeApplied $stderr1).Count -eq 9)

    Send-HexChord 0x11 0x5A
    Wait-Until { Has-Line $stderr1 $undoForBranch -and @(Get-ThemeApplied $stderr1).Count -eq 10 } 8 'undoing from E back to C'
    Send-HexChord 0x11 0x59
    $redoBranch = '[rustshell:event] theme editor history action=redo saved=true written=true undo=3 redo=0 foreground=#fff0fa background=#001000 ansi1=#e05c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $redoBranch -and @(Get-ThemeApplied $stderr1).Count -eq 11 } 8 'Ctrl+Y redoing E rather than discarded D'
    Require-Check 'redo_returns_to_new_branch_e_not_the_abandoned_d' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeEJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashE)

    Tap-Key 0x45
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex open index=5 label="ANSI 1" draft=Some\(""\) error=None\r?$') } 6 'opening a hex draft on E'
    Type-HexText '12'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=5 label="ANSI 1" draft=Some\("12"\) error=None\r?$') } 6 'two digits in the active draft'
    $historyBeforeDraftUndo = @(Get-HistoryEventLines $stderr1).Count
    $hexBeforeDraftUndo = @(Get-ThemeHexTraces $stderr1).Count
    $recordsBeforeDraftUndo = @(Get-ThemeRecords $stderr1).Count
    Send-HexChord 0x11 0x5A
    Start-Sleep -Milliseconds 350
    $shotDraft = Save-WindowShot $firstProcess.MainWindowHandle '14-editor-draft-ignores-history-chord.png'
    $result.screenshots.draft_ignores_history_chord = $shotDraft
    $result.pixel_counts.editor_draft_before_submit = Get-ImageColors $shotDraft $trackedColors
    Require-Check 'ctrl_z_inside_hex_draft_is_ignored_without_history_theme_or_draft_change' (@(Get-HistoryEventLines $stderr1).Count -eq $historyBeforeDraftUndo -and @(Get-ThemeHexTraces $stderr1).Count -eq $hexBeforeDraftUndo -and @(Get-ThemeRecords $stderr1).Count -eq $recordsBeforeDraftUndo -and @(Get-ThemeApplied $stderr1).Count -eq 11 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashE -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e05c75')

    Type-HexText '3456'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=5 label="ANSI 1" draft=Some\("123456"\) error=None\r?$') } 6 'completing six digits after the ignored chord'
    Tap-Key 0x0D
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor hex applied index=5 label="ANSI 1" requested=#123456 color=#123456 saved=true' -and @(Get-ThemeApplied $stderr1).Count -eq 12 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#123456' } 8 'submitting #123456 as edit F'
    Wait-Until { Has-Line $stderr1 '[rustshell:event] theme editor history record source=hex undo=4 redo=0 foreground=#fff0fa background=#001000 ansi1=#123456 name="rustshell-dark"' } 6 'recording the committed hex edit'
    Start-Sleep -Milliseconds 220
    $shotF = Save-WindowShot $firstProcess.MainWindowHandle '15-editor-draft-hex-submitted.png'
    $result.screenshots.hex_submitted = $shotF
    $hashF = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $result.sha256_after_hex_submit = $hashF
    Require-Check 'hex_submit_after_draft_chord_saves_theme_f_with_four_undo_entries_and_no_redo' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeFJson -and $hashF -ne $hashE -and @(Get-ThemeRecords $stderr1).Count -eq 5)
    Send-HexChord 0x11 0x5A
    $undoHex = '[rustshell:event] theme editor history action=undo saved=true written=true undo=3 redo=1 foreground=#fff0fa background=#001000 ansi1=#e05c75 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $undoHex -and @(Get-ThemeApplied $stderr1).Count -eq 13 } 8 'undoing the hex commit back to E'
    Require-Check 'undo_after_hex_submit_returns_previous_branch_e_bytes' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeEJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashE)
    Send-HexChord 0x11 0x59
    $redoHex = '[rustshell:event] theme editor history action=redo saved=true written=true undo=4 redo=0 foreground=#fff0fa background=#001000 ansi1=#123456 name="rustshell-dark"'
    Wait-Until { Has-Line $stderr1 $redoHex -and @(Get-ThemeApplied $stderr1).Count -eq 14 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#123456' } 8 'redoing the committed hex edit to F'
    Require-Check 'redo_returns_exact_final_theme_f_bytes' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeFJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashF)

    Tap-Key 0x0D
    Wait-Until { @((Read-SharedText $stderr1) -split "`r?`n" | Where-Object { $_ -eq '[rustshell:event] theme editor close' }).Count -ge 1 } 5 'Enter closing editor while settings remains open'
    Start-Sleep -Milliseconds 180
    Tap-Key 0x0D
    $reopenLine = '[rustshell:event] theme editor open selected=0 label="前景" channel=R color=#fff0fa colors=20 visible=10'
    Wait-Until { @((Read-SharedText $stderr1) -split "`r?`n" | Where-Object { $_ -eq $reopenLine }).Count -ge 1 } 6 'reopening editor with F as new entry baseline'
    Start-Sleep -Milliseconds 180
    Send-HexChord 0x11 0x5A
    $freshUndoNoop = '[rustshell:event] theme editor history action=undo unchanged=true saved=false written=false undo=0 redo=0'
    Wait-Until { Has-Line $stderr1 $freshUndoNoop } 6 'fresh reopened editor reporting empty undo history'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '16-editor-reopened-fresh-zero-history.png' | Out-Null
    Require-Check 'closing_and_reopening_discards_history_so_ctrl_z_keeps_f_and_does_not_write' (((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeFJson -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashF -and @(Get-ThemeApplied $stderr1).Count -eq 14 -and @(Get-ThemeRecords $stderr1).Count -eq 5)
    Tap-Key 0x0D
    Start-Sleep -Milliseconds 150
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 350
    $liveShot = Save-WindowShot $firstProcess.MainWindowHandle '17-terminal-live-final.png'
    $result.screenshots.live_terminal_final = $liveShot
    $pxLive = Get-ImageColors $liveShot $trackedColors
    $result.pixel_counts.live_terminal_final = $pxLive
    Require-Check 'live_terminal_renders_final_foreground_green_tinted_background_and_recolored_ansi_one' ($pxLive.colors['#fff0fa'] -gt 100 -and $pxLive.colors['#001000'] -gt 100000 -and $pxLive.colors['#123456'] -gt 100 -and $pxLive.colors['#98c379'] -gt 100 -and $pxLive.colors['#e5c07b'] -gt 100)
    Require-Check 'live_terminal_has_no_discarded_red_intermediate_and_no_longer_uses_black_as_the_terminal_surface' ($pxLive.colors['#e06c75'] -eq 0 -and $pxLive.colors['#e07c75'] -eq 0 -and $pxLive.colors['#e05c75'] -eq 0 -and $pxLive.colors['#000000'] -lt 30000)

    Stop-RustShell $firstProcess
    $result.first_exit_code = $firstProcess.ExitCode
    Require-Check 'first_process_exits_zero_without_forced_termination' ($firstProcess.ExitCode -eq 0)
    Require-Check 'first_sample_child_is_reaped' ($null -eq (Get-Process -Id $firstChild.ProcessId -ErrorAction SilentlyContinue))
    $result.first_unexpected_stderr = @(Get-UnexpectedTrace $stderr1)
    Require-Check 'first_process_has_no_unexpected_stderr_apart_from_expected_failed_save_diagnostics' ($result.first_unexpected_stderr.Count -eq 0)
    Require-Check 'clean_shutdown_preserves_final_theme_f_bytes_and_exact_commit_count' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashF -and @(Get-ThemeApplied $stderr1).Count -eq 14)
    $result.history_event_lines_first = @(Get-HistoryEventLines $stderr1 | ForEach-Object { $_ })
    $result.record_event_lines_first = @(Get-ThemeRecords $stderr1 | ForEach-Object { $_ })

    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell $stdout2 $stderr2
    $script:activeHwnd = $secondProcess.MainWindowHandle
    $secondChild = Get-SampleChild $secondProcess.Id
    $samplePids.Add([int]$secondChild.ProcessId)
    $result.sample_pids_second = $secondProcess.Id, [int]$secondChild.ProcessId
    if (-not [RustShellColorEditorNative]::Focus($secondProcess.MainWindowHandle)) { throw 'Could not focus second RustShell window.' }
    Start-Sleep -Milliseconds 600
    $restartShot = Save-WindowShot $secondProcess.MainWindowHandle '18-restarted-final-terminal.png'
    $result.screenshots.restarted_terminal = $restartShot
    $pxRestart = Get-ImageColors $restartShot $trackedColors
    $result.pixel_counts.restarted_terminal = $pxRestart
    Require-Check 'fresh_process_renders_persisted_theme_f_after_restart' ($pxRestart.colors['#fff0fa'] -gt 100 -and $pxRestart.colors['#001000'] -gt 100000 -and $pxRestart.colors['#123456'] -gt 100 -and $pxRestart.colors['#98c379'] -gt 100 -and $pxRestart.colors['#e5c07b'] -gt 100)
    Require-Check 'restarted_process_has_no_discarded_red_pixels_and_only_chrome_sized_exact_black' ($pxRestart.colors['#e06c75'] -eq 0 -and $pxRestart.colors['#e07c75'] -eq 0 -and $pxRestart.colors['#e05c75'] -eq 0 -and $pxRestart.colors['#000000'] -lt 30000)
    Require-Check 'restart_performs_no_theme_edit_history_action_before_input_and_keeps_config_bytes' (@(Get-ThemeApplied $stderr2).Count -eq 0 -and @(Get-HistoryEventLines $stderr2).Count -eq 0 -and @(Get-ThemeRecords $stderr2).Count -eq 0 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashF)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x0D
    Wait-Until { @((Read-SharedText $stderr2) -split "`r?`n" | Where-Object { $_ -eq '[rustshell:event] theme editor open selected=0 label="前景" channel=R color=#fff0fa colors=20 visible=10' }).Count -ge 1 } 6 'restarted editor opening on persisted theme F with new session state'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '19-restarted-editor-fresh-zero-history.png' | Out-Null
    Send-HexChord 0x11 0x59
    $freshRedoNoop = '[rustshell:event] theme editor history action=redo unchanged=true saved=false written=false undo=0 redo=0'
    Wait-Until { Has-Line $stderr2 $freshRedoNoop } 6 'restarted editor reporting empty redo history'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '20-restarted-editor-redo-noop.png' | Out-Null
    Send-HexChord 0x11 0x5A
    Wait-Until { Has-Line $stderr2 $freshUndoNoop } 6 'restarted editor reporting empty undo history'
    Require-Check 'restarted_editor_history_starts_empty_and_both_chords_are_inert_without_write_or_new_theme' (@(Get-HistoryEventLines $stderr2).Count -eq 2 -and @(Get-ThemeApplied $stderr2).Count -eq 0 -and @(Get-ThemeRecords $stderr2).Count -eq 0 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashF -and ((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeFJson)
    $result.applied_theme_traces_first = @(Get-ThemeApplied $stderr1 | ForEach-Object { $_ })
    $result.history_event_lines_second = @(Get-HistoryEventLines $stderr2 | ForEach-Object { $_ })
    Tap-Key 0x1B
    Tap-Key 0x1B
    Require-Check 'restarted_process_remains_running_after_leaving_editor_and_settings' (-not $secondProcess.HasExited)
    Stop-RustShell $secondProcess
    $result.second_exit_code = $secondProcess.ExitCode
    Require-Check 'second_process_exits_zero_without_forced_termination' ($secondProcess.ExitCode -eq 0)
    Require-Check 'second_sample_child_is_reaped' ($null -eq (Get-Process -Id $secondChild.ProcessId -ErrorAction SilentlyContinue))
    $result.second_unexpected_stderr = @(Get-UnexpectedTrace $stderr2)
    Require-Check 'second_process_has_no_unexpected_stderr' ($result.second_unexpected_stderr.Count -eq 0)
    $result.final_config_sha256 = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'final_config_remains_theme_f_after_restart_and_closed_editor' ($result.final_config_sha256 -eq $hashF -and ((Get-SettingsState).appearance.theme | ConvertTo-Json -Depth 12 -Compress) -eq $themeFJson)
    Require-Check 'all_twenty_screenshots_were_saved' (@(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File).Count -eq 20)
    $passed = $true
    $result.status = 'ok'
} catch {
    $failure = $_.Exception.Message
    $result.error_position = $_.InvocationInfo.PositionMessage
    $result.error_stack = $_.ScriptStackTrace
    $result.status = 'failed'
    $result.error = $failure
} finally {
    if ($lockedConfig -and (Test-Path -LiteralPath $configPath)) {
        try { Set-ItemProperty -LiteralPath $configPath -Name IsReadOnly -Value $false } catch { }
    }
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
[IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 16) + [Environment]::NewLine, $utf8)
[pscustomobject]$result | Select-Object timestamp, completed_at, status, error, checks, first_exit_code, second_exit_code, first_unexpected_stderr, second_unexpected_stderr | ConvertTo-Json -Depth 8
if (-not $passed) { throw $failure }
exit 0
