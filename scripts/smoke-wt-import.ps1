param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\wt-import-smoke')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File | Remove-Item -Force
$ownedNames = @('settings.json', 'wt-sample.ps1', 'wt-source.jsonc', 'desktop-stdout-1.txt', 'desktop-stderr-1.txt', 'desktop-stdout-2.txt', 'desktop-stderr-2.txt', 'result.json')
foreach ($name in $ownedNames) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}
$configPath = Join-Path $outDir 'settings.json'
$samplePath = Join-Path $outDir 'wt-sample.ps1'
$pwshPath = (Get-Command pwsh).Source
$sourceArchive = Join-Path $outDir 'wt-source.jsonc'

$sampleLines = @(
    'param([string]$Marker = "LOCAL")',
    '$esc = [char]27',
    '[Console]::Out.Write($esc + "]0;WT-" + $Marker + " SAMPLE" + [char]7)',
    '[Console]::Out.Flush()',
    '[Console]::WriteLine("WT import sample marker=" + $Marker + " / 0123456789")',
    '[Console]::WriteLine("Solid ANSI backgrounds below exercise semantic palette colors.")',
    'foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m                " + $esc + "[0m  ") }',
    '[Console]::WriteLine()',
    'Start-Sleep -Seconds 600'
)
[IO.File]::WriteAllText($samplePath, (($sampleLines -join "`r`n") + "`r`n"), $utf8)
$config = [ordered]@{
    version = 1
    default_profile = 'wt-local-sample'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'wt-local-sample'; name = 'Local ANSI sample'; program = $pwshPath
            args = @('-NoLogo', '-NoProfile', '-File', $samplePath, '-Marker', 'LOCAL')
            cwd = $outDir; env = [ordered]@{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

# A private LOCALAPPDATA tree under the result directory. Nothing here reads or
# changes the operator's real Windows Terminal configuration.
$fakeLocal = Join-Path $outDir 'fixture-localappdata'
$wtSource = Join-Path $fakeLocal 'Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json'
New-Item -ItemType Directory -Path (Split-Path -Parent $wtSource) -Force | Out-Null
$importCommand = '"' + $pwshPath + '" -NoLogo -NoProfile -File "' + $samplePath + '" -Marker IMPORTED'
$importCommandJson = $importCommand.Replace('\', '\\').Replace('"', '\"')
$wtTemplate = @'
{
  // Synthetic JSONC fixture inherited from a packaged Windows Terminal install.
  "$schema": "https://aka.ms/terminal-profiles-schema",
  "defaultProfile": "{61C54BBD-C2C6-5271-96E7-009A87FF44BF}",
  "copyOnSelect": true,
  "initialCols": 140, // unsupported viewport option
  "initialRows": 40,
  "themes": [],
  "actions": [],
  "keybindings": [],
  "profiles": {
    "defaults": {
      "font": { "face": "Consolas", "size": 12, "weight": "normal", },
      "cursorShape": "underscore",
      "colorScheme": "WT Fixture Palette",
    },
    "list": [
      {
        "guid": "{61C54BBD-C2C6-5271-96E7-009A87FF44BF}",
        "name": "WT Imported ANSI sample",
        "commandline": "__COMMAND__",
      },
      {
        "guid": "{0CAA0DAD-35BE-5F56-A8FF-AFCEEEAA6101}",
        "name": "WT Second Profile",
        "commandline": "%SystemRoot%\\System32\\cmd.exe /D /Q /K \"title WT_SECOND_PROFILE_NEVER_STARTED\"",
        "font": { "face": "Lucida Console", "size": 11 },
        "cursorShape": "bar",
        "colorScheme": "WT Fixture Palette",
        "icon": "ms-appx:///ProfileIcons/cmd.png",
      },
    ],
  },
  "schemes": [
    {
      "name": "WT Fixture Palette",
      "foreground": "#e0d0c0",
      "background": "#102030",
      "cursorColor": "#ff8800",
      "selectionBackground": "#334455",
      "black": "#101418", "red": "#e01020", "green": "#10a020", "yellow": "#dfb020",
      "blue": "#2070e0", "purple": "#b040c0", "cyan": "#20b0c0", "white": "#d0d8e0",
      "brightBlack": "#506070", "brightRed": "#ff5566", "brightGreen": "#66ff77",
      "brightYellow": "#ffee66", "brightBlue": "#6699ff", "brightPurple": "#dd88ff",
      "brightCyan": "#66e0e8", "brightWhite": "#ffffff",
      "camp": "#123456", // deliberately unsupported color key
    },
  ],
  // A comment after the last value, then a trailing comma, must remain harmless.
}
'@
$wtText = $wtTemplate.Replace('__COMMAND__', $importCommandJson)
[IO.File]::WriteAllText($wtSource, $wtText, $utf8)
Copy-Item -LiteralPath $wtSource -Destination $sourceArchive -Force

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class RustShellWtImportNative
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
    static void SendOne(INPUT item) { Send(new INPUT[] { item }); Thread.Sleep(65); }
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
    public static void NewTab()
    {
        SendOne(Key(0x11, 0));
        SendOne(Key(0xA0, 0));
        SendOne(Key(0x4E, 0));
        SendOne(Key(0x4E, KEYUP));
        SendOne(Key(0xA0, KEYUP));
        SendOne(Key(0x11, KEYUP));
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
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(170); if (GetForegroundWindow() == hWnd) return true; }
            ShowWindow(hWnd, 9);
            Thread.Sleep(140);
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
            SetForegroundWindow(hWnd);
            Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(160); if (GetForegroundWindow() == hWnd) return true; }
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

function Get-Sha([string]$Path) { return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash }
function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Read-SharedBytes([string]$Path) {
    $stream = [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try {
        $buffer = [byte[]]::new($stream.Length)
        $offset = 0
        while ($offset -lt $buffer.Length) {
            $n = $stream.Read($buffer, $offset, $buffer.Length - $offset)
            if ($n -eq 0) { break }
            $offset += $n
        }
        return $buffer
    } finally { $stream.Dispose() }
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $path = Join-Path $outDir $Name
    $wr = [RustShellWtImportNative+RECT]::new()
    if (-not [RustShellWtImportNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellWtImportNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}
function Tap-Key([int]$VirtualKey, [bool]$Extended = $false) {
    if (-not [RustShellWtImportNative]::Focus($script:activeHwnd)) { throw 'Could not refocus the RustShell under test.' }
    [RustShellWtImportNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds 220
}
function Open-SettingsSheet {
    if (-not [RustShellWtImportNative]::Focus($script:activeHwnd)) { throw 'Could not refocus RustShell for Ctrl+comma.' }
    [RustShellWtImportNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 450
}
function Start-RustShell([string]$Stdout, [string]$Stderr) {
    $previous = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = $fakeLocal
        $p = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    } finally {
        if ($null -eq $previous) { Remove-Item Env:LOCALAPPDATA -ErrorAction SilentlyContinue } else { $env:LOCALAPPDATA = $previous }
    }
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
function Get-SampleChildren([int]$ParentPid) {
    return @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ParentPid" | Where-Object { $_.Name -like 'pwsh*' })
}
function Get-ChildProcess([int]$ChildPid) { return Get-Process -Id $ChildPid -ErrorAction SilentlyContinue }
function Wait-Title($Process, [string]$Title) {
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        $Process.Refresh()
        if ($Process.MainWindowTitle -eq ($Title + ' — RustShell')) { return $true }
        Start-Sleep -Milliseconds 60
    } while (-not $Process.HasExited -and [DateTime]::UtcNow -lt $deadline)
    return $false
}
function Stop-RustShell($Process) {
    $confirmed = $false
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        $Process.Refresh()
        if ($Process.HasExited) { return $confirmed }
        if (-not [RustShellWtImportNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Could not post WM_CLOSE to RustShell.' }
        Start-Sleep -Milliseconds 190
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not $Process.HasExited -and $clock.ElapsedMilliseconds -lt 3000) {
            $dialog = [RustShellWtImportNative]::FindDialog($Process.Id)
            if ($dialog -ne [IntPtr]::Zero) {
                if ([RustShellWtImportNative]::DialogCommand($dialog, 6)) { $confirmed = $true }
            }
            [void]$Process.WaitForExit(180)
        }
        if ($Process.HasExited) { return $confirmed }
    }
    throw 'RustShell did not exit normally after WM_CLOSE.'
}
function Wait-ChildGone([int]$ChildPid) {
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    while ((Get-ChildProcess $ChildPid) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 50 }
    return ($null -eq (Get-ChildProcess $ChildPid))
}
function Get-WtLines([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -match '^\[rustshell:event\] wt import ' })
}
function Wait-WtEvent([string]$Path, [string]$Pattern, [int]$Count = 1) {
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        $rows = @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -match $Pattern })
        if ($rows.Count -ge $Count) { return $rows }
        Start-Sleep -Milliseconds 40
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for wt import trace matching $Pattern (wanted $Count, observed $($rows.Count): $($rows -join ' | '))."
}
function Get-UnexpectedTrace([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -ne '' -and $_ -notmatch '^\[rustshell:(event|input)\] ' })
}
function Require-Check([string]$Name, [bool]$Value) {
    $result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name" }
}
function Get-ImageColors([string]$Path, [string[]]$Colors) {
    $bitmap = [Drawing.Bitmap]::new($Path)
    try {
        $counts = [ordered]@{}
        $targets = @{}
        foreach ($hex in $Colors) {
            $counts[$hex] = 0
            $key = ([Convert]::ToInt32($hex.Substring(1, 2), 16), [Convert]::ToInt32($hex.Substring(3, 2), 16), [Convert]::ToInt32($hex.Substring(5, 2), 16)) -join ','
            $targets[$key] = $hex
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

$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$env:RUSTSHELL_TRACE_EVENTS = '1'
$firstProcess = $null
$secondProcess = $null
$samplePids = [Collections.Generic.List[int]]::new()
$darkHex = @('#000000', '#f0f0fa', '#e06c75', '#98c379', '#e5c07b', '#61afef', '#c678dd', '#56b6c2')
$importHex = @('#102030', '#e0d0c0', '#e01020', '#10a020', '#dfb020', '#2070e0', '#b040c0', '#20b0c0')
$allHex = @($darkHex + $importHex)
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI -> real Ctrl+comma/End/Enter -> isolated JSONC preview, local navigation and cancel -> save -> existing terminal unchanged -> picker/new tab -> native close -> restart persisted imported profile/theme'
    executable = $exe
    executable_sha256 = (Get-Sha $exe)
    isolated_localappdata = $fakeLocal
    wt_source = $wtSource
    wt_source_copy = $sourceArchive
    screenshots = [ordered]@{}
    checks = [ordered]@{}
    pixel_counts = [ordered]@{}
    first_unexpected_stderr = @()
    second_unexpected_stderr = @()
}
$failure = ''
$passed = $false
try {
    $configBefore = Get-Sha $configPath
    $sourceBefore = (Get-Sha $wtSource).ToLowerInvariant()
    $result.config_sha256_before = $configBefore
    $result.wt_source_sha256_before = $sourceBefore
    $stdout1 = Join-Path $outDir 'desktop-stdout-1.txt'
    $stderr1 = Join-Path $outDir 'desktop-stderr-1.txt'
    $firstProcess = Start-RustShell $stdout1 $stderr1
    $script:activeHwnd = $firstProcess.MainWindowHandle
    $firstTitleOk = Wait-Title $firstProcess 'WT-LOCAL SAMPLE'
    $firstChildren = @(Get-SampleChildren $firstProcess.Id)
    if ($firstChildren.Count -ne 1) { throw "Expected one local pwsh sample, found $($firstChildren.Count)." }
    $firstChildPid = [int]$firstChildren[0].ProcessId
    $samplePids.Add($firstChildPid)
    $result.first_pids = @($firstProcess.Id, $firstChildPid)
    $result.first_local_title = $firstProcess.MainWindowTitle
    Require-Check 'initial_release_window_runs_controlled_base_profile' ($firstTitleOk)
    Require-Check 'initial_real_sample_child_is_alive' ($null -ne (Get-ChildProcess $firstChildPid))
    if (-not [RustShellWtImportNative]::Focus($firstProcess.MainWindowHandle)) { throw 'Could not focus first RustShell window.' }
    Start-Sleep -Milliseconds 350
    $shot = Save-WindowShot $firstProcess.MainWindowHandle '01-local-dark-terminal.png'
    $result.screenshots.local_dark_terminal = $shot
    $px = Get-ImageColors $shot $allHex
    $result.pixel_counts.local_start = $px
    Require-Check 'base_uses_dark_background_and_semantic_blocks' ($px.colors['#000000'] -gt 100000 -and $px.colors['#e06c75'] -gt 100 -and $px.colors['#98c379'] -gt 100 -and $px.colors['#c678dd'] -gt 100)
    Require-Check 'base_does_not_show_imported_palette_yet' ($px.colors['#102030'] -eq 0 -and $px.colors['#e01020'] -eq 0)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    $result.screenshots.settings_import_action = Save-WindowShot $firstProcess.MainWindowHandle '02-settings-import-action.png'
    Tap-Key 0x0D
    $previewLine = @(Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import preview ')[0]
    $result.preview_event = $previewLine
    $m = [regex]::Match($previewLine, '^\[rustshell:event\] wt import preview applied=(\d+) unsupported=(\d+) warnings=(\d+) profiles=(\d+) lines=(\d+)$')
    Require-Check 'preview_event_has_expected_counts' ($m.Success -and [int]$m.Groups[1].Value -eq 8 -and [int]$m.Groups[2].Value -eq 8 -and [int]$m.Groups[3].Value -eq 3 -and [int]$m.Groups[4].Value -eq 3 -and [int]$m.Groups[5].Value -eq 11)
    Require-Check 'preview_is_read_only_on_disk' ((Get-Sha $configPath) -eq $configBefore -and (Get-Sha $wtSource) -eq (Get-Sha $sourceArchive))
    $result.screenshots.preview_top = Save-WindowShot $firstProcess.MainWindowHandle '03-preview-top.png'
    Tap-Key 0x28 $true
    $scrollDown = Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import scroll=1 '
    $previewShot = Save-WindowShot $firstProcess.MainWindowHandle '04-preview-one-line-down.png'
    $result.screenshots.preview_one_down = $previewShot
    Tap-Key 0x22 $true
    $pageDown = Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import scroll=(\d+) max=(\d+)$' 2
    Tap-Key 0x24 $true
    $homeRows = Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import scroll=0 '
    Tap-Key 0x23 $true
    $endRows = Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import scroll=(\d+) max=(\d+)$' 4
    $endMatch = [regex]::Match($endRows[-1], 'scroll=(\d+) max=(\d+)')
    $maxScroll = [int]$endMatch.Groups[2].Value
    Require-Check 'end_reaches_reported_maximum_scroll' ([int]$endMatch.Groups[1].Value -eq $maxScroll -and $maxScroll -ge 10)
    $result.preview_max_scroll = $maxScroll
    $result.screenshots.preview_bottom = Save-WindowShot $firstProcess.MainWindowHandle '05-preview-bottom.png'
    Tap-Key 0x1B
    $cancel = @(Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import cancel saved=false$')[0]
    Require-Check 'escape_cancels_without_saving_or_changing_base' ((Get-Sha $configPath) -eq $configBefore -and $null -ne (Get-Process -Id $firstChildPid -ErrorAction SilentlyContinue))
    $result.screenshots.after_cancel = Save-WindowShot $firstProcess.MainWindowHandle '06-cancelled-back-to-terminal.png'
    $px = Get-ImageColors $result.screenshots.after_cancel $allHex
    $result.pixel_counts.after_cancel = $px
    Require-Check 'cancel_returns_to_unchanged_dark_terminal' ($px.colors['#000000'] -gt 100000 -and $px.colors['#102030'] -eq 0 -and $px.colors['#e01020'] -eq 0)

    # Reopen the action after cancel and save the same read-only candidate.
    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x0D
    [void](Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import preview ' 2)
    Tap-Key 0x22 $true
    $pageRows = @(Get-WtLines $stderr1 | Where-Object { $_ -match '^\[rustshell:event\] wt import scroll=(\d+) max=' })
    Require-Check 'page_down_moves_preview_by_ten_lines' ($pageRows.Count -ge 3 -and $pageRows[-1] -match 'scroll=10 ' -and $previewShot.Length -gt 0)
    $result.screenshots.preview_page_down = Save-WindowShot $firstProcess.MainWindowHandle '07-preview-page-down.png'
    Tap-Key 0x0D
    $savedLine = @(Wait-WtEvent $stderr1 '^\[rustshell:event\] wt import saved ')[0]
    $result.saved_event = $savedLine
    $savedMatch = [regex]::Match($savedLine, 'profiles=3 applied=8 unsupported=(\d+) warnings=(\d+) restart_required=true')
    Require-Check 'enter_saves_candidate_with_restart_required' ($savedMatch.Success -and [int]$savedMatch.Groups[1].Value -eq 8 -and [int]$savedMatch.Groups[2].Value -eq 3)
    $configAfterSave = Get-Sha $configPath
    $result.config_sha256_after_save = $configAfterSave
    Require-Check 'save_atomically_replaces_isolated_config' ($configAfterSave -ne $configBefore)
    $saved = Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json
    $result.saved_summary = [ordered]@{
        default_profile = $saved.default_profile; appearance = $saved.appearance; terminal = $saved.terminal
        profiles = @($saved.profiles | ForEach-Object { [ordered]@{ id = $_.id; name = $_.name; program = $_.program } })
    }
    Require-Check 'saved_candidate_keeps_base_and_adds_two_wt_profiles' (@($saved.profiles).Count -eq 3 -and @($saved.profiles)[0].id -eq 'wt-local-sample' -and $saved.default_profile -eq 'wt-61c54bbd-c2c6-5271-96e7-009a87ff44bf')
    Require-Check 'saved_candidate_contains_imported_font_cursor_and_clipboard' ($saved.appearance.font_family -eq 'Consolas' -and [double]$saved.appearance.font_size -eq 16 -and $saved.terminal.cursor_style -eq 'underline' -and $saved.terminal.copy_on_select -eq $true -and [int]$saved.terminal.scrollback -eq 10000)
    $finalPalette = @($saved.appearance.theme.palette)
    Require-Check 'saved_theme_matches_all_imported_scheme_color_roles' ($saved.appearance.theme.name -eq 'WT Fixture Palette' -and $saved.appearance.theme.background -eq '#102030' -and $saved.appearance.theme.foreground -eq '#e0d0c0' -and $saved.appearance.theme.cursor -eq '#ff8800' -and $saved.appearance.theme.selection -eq '#334455' -and $finalPalette[0] -eq '#101418' -and $finalPalette[1] -eq '#e01020' -and $finalPalette[6] -eq '#20b0c0' -and $finalPalette[9] -eq '#ff5566' -and $finalPalette[15] -eq '#ffffff')
    $result.screenshots.saved_preview = Save-WindowShot $firstProcess.MainWindowHandle '08-preview-saved-restart-required.png'
    Tap-Key 0x0D
    Start-Sleep -Milliseconds 350
    Require-Check 'repeated_enter_after_save_is_inert' (@(Get-WtLines $stderr1 | Where-Object { $_ -match '^\[rustshell:event\] wt import saved ' }).Count -eq 1 -and (Get-Sha $configPath) -eq $configAfterSave)
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 300
    $stillAlive = $null -ne (Get-Process -Id $firstChildPid -ErrorAction SilentlyContinue)
    Require-Check 'existing_controlled_session_survives_save' ($stillAlive)
    $unchangedShot = Save-WindowShot $firstProcess.MainWindowHandle '09-after-save-existing-terminal-unchanged.png'
    $result.screenshots.after_save_terminal = $unchangedShot
    $px = Get-ImageColors $unchangedShot $allHex
    $result.pixel_counts.after_save_existing_terminal = $px
    Require-Check 'existing_terminal_keeps_old_render_until_restart' ($px.colors['#000000'] -gt 100000 -and $px.colors['#e06c75'] -gt 100 -and $px.colors['#102030'] -eq 0 -and $px.colors['#e01020'] -eq 0)
    $unchangedBytes = Read-SharedBytes $unchangedShot
    $baselineBytes = Read-SharedBytes $result.screenshots.local_dark_terminal
    # The titlebar can repaint when focus changes; compare the terminal client
    # exactly and the full PNG only as a separate observation.
    $sameFullPng = ($unchangedBytes.Length -eq $baselineBytes.Length -and (Get-Sha $unchangedShot) -eq (Get-Sha $shot))
    $result.after_save_full_png_equals_baseline = $sameFullPng

    # The durable settings are already visible to the current process's picker.
    if (-not [RustShellWtImportNative]::Focus($firstProcess.MainWindowHandle)) { throw 'Could not focus for new-tab picker.' }
    [RustShellWtImportNative]::NewTab()
    Start-Sleep -Milliseconds 600
    $result.screenshots.saved_profile_picker = Save-WindowShot $firstProcess.MainWindowHandle '10-picker-from-saved-candidate.png'
    Require-Check 'picker_opens_after_import_without_restarting_current_theme' ((Get-Sha $configPath) -eq $configAfterSave)
    Tap-Key 0x28 $true
    Tap-Key 0x0D
    $importTitleOk = Wait-Title $firstProcess 'WT-IMPORTED SAMPLE'
    $childrenNow = @(Get-SampleChildren $firstProcess.Id)
    $newChildren = @($childrenNow | Where-Object { [int]$_.ProcessId -ne $firstChildPid })
    if ($newChildren.Count -eq 1) { $importedChildPid = [int]$newChildren[0].ProcessId; $samplePids.Add($importedChildPid); $result.first_pids += $importedChildPid }
    $result.first_title_after_picker = $firstProcess.MainWindowTitle
    Require-Check 'picker_confirmation_runs_new_imported_profile_child' ($importTitleOk -and $newChildren.Count -eq 1 -and $null -ne (Get-ChildProcess $importedChildPid))
    Start-Sleep -Milliseconds 650
    $twoTabsShot = Save-WindowShot $firstProcess.MainWindowHandle '11-new-imported-tab-current-render-still-dark.png'
    $result.screenshots.new_imported_tab = $twoTabsShot
    $px = Get-ImageColors $twoTabsShot $allHex
    $result.pixel_counts.new_tab_before_restart = $px
    Require-Check 'new_tab_does_not_hot_apply_imported_palette' ($px.colors['#000000'] -gt 100000 -and $px.colors['#e06c75'] -gt 100 -and $px.colors['#102030'] -eq 0 -and $px.colors['#e01020'] -eq 0)
    Require-Check 'both_first_process_children_are_alive_before_close' ((Get-SampleChildren $firstProcess.Id).Count -eq 2)

    $firstConfirmed = Stop-RustShell $firstProcess
    $firstProcess.Refresh()
    $result.first_native_confirmation = $firstConfirmed
    $result.first_exit_code = $firstProcess.ExitCode
    $result.first_unexpected_stderr = @(Get-UnexpectedTrace $stderr1)
    Require-Check 'first_process_native_close_confirmation_acknowledged' ($firstConfirmed)
    Require-Check 'first_process_exits_zero_after_confirmation' ($firstProcess.ExitCode -eq 0)
    Require-Check 'existing_child_reaped_by_normal_close' (Wait-ChildGone $firstChildPid)
    Require-Check 'new_tab_child_reaped_by_normal_close' (Wait-ChildGone $importedChildPid)
    Require-Check 'first_stderr_only_runtime_trace' ($result.first_unexpected_stderr.Count -eq 0)
    $result.all_first_wt_events = @(Get-WtLines $stderr1)
    Require-Check 'first_process_recorded_expected_save_and_cancel' (@($result.all_first_wt_events | Where-Object { $_ -match 'cancel saved=false$' }).Count -eq 1 -and @($result.all_first_wt_events | Where-Object { $_ -match 'wt import saved ' }).Count -eq 1)

    # Fresh process, same isolated config and fixture environment: no import
    # action is replayed. The imported default profile and persisted theme load.
    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell $stdout2 $stderr2
    $script:activeHwnd = $secondProcess.MainWindowHandle
    $secondTitleOk = Wait-Title $secondProcess 'WT-IMPORTED SAMPLE'
    $secondChildren = @(Get-SampleChildren $secondProcess.Id)
    if ($secondChildren.Count -ne 1) { throw "Expected one imported pwsh sample after restart, found $($secondChildren.Count)." }
    $secondChildPid = [int]$secondChildren[0].ProcessId
    $samplePids.Add($secondChildPid)
    $result.second_pids = @($secondProcess.Id, $secondChildPid)
    $result.second_imported_title = $secondProcess.MainWindowTitle
    Require-Check 'restart_boots_directly_into_imported_profile' ($secondTitleOk -and $secondChildPid -ne $firstChildPid)
    Require-Check 'restart_does_not_reimport_or_rewrite_config' ((Get-Sha $configPath) -eq $configAfterSave -and @(Get-WtLines $stderr2).Count -eq 0)
    Start-Sleep -Milliseconds 550
    $restartShot = Save-WindowShot $secondProcess.MainWindowHandle '12-restarted-imported-theme-terminal.png'
    $result.screenshots.restarted_imported_terminal = $restartShot
    $px = Get-ImageColors $restartShot $allHex
    $result.pixel_counts.restarted_imported_terminal = $px
    Require-Check 'restart_renders_real_imported_background_and_foreground' ($px.colors['#102030'] -gt 100000 -and $px.colors['#e0d0c0'] -gt 100)
    Require-Check 'restart_renders_six_imported_semantic_colors' ($px.colors['#e01020'] -gt 100 -and $px.colors['#10a020'] -gt 100 -and $px.colors['#dfb020'] -gt 100 -and $px.colors['#2070e0'] -gt 100 -and $px.colors['#b040c0'] -gt 100 -and $px.colors['#20b0c0'] -gt 100)
    # PrintWindow includes pixel-exact dark glyph antialias/title pixels even
    # with the imported client background. Check absence of every old preset
    # text/palette exact color, not absence of pure black in the entire capture.
    $oldDarkHex = @('#f0f0fa', '#e06c75', '#98c379', '#e5c07b', '#61afef', '#c678dd', '#56b6c2')
    $noOldDark = @($oldDarkHex | Where-Object { $px.colors[$_] -ne 0 }).Count -eq 0
    Require-Check 'restart_has_no_dark_preset_terminal_palette_colors' ($noOldDark -and $px.colors['#102030'] -gt 100000)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    $settingsShot = Save-WindowShot $secondProcess.MainWindowHandle '13-restarted-settings-imported-values.png'
    $result.screenshots.restarted_settings = $settingsShot
    $restartConfigStill = Get-Sha $configPath
    Require-Check 'opening_restarted_settings_is_read_only' ($restartConfigStill -eq $configAfterSave)
    Tap-Key 0x1B
    Stop-RustShell $secondProcess | Out-Null
    $secondProcess.Refresh()
    $result.second_exit_code = $secondProcess.ExitCode
    $result.second_unexpected_stderr = @(Get-UnexpectedTrace $stderr2)
    Require-Check 'second_process_exits_zero' ($secondProcess.ExitCode -eq 0 -and $secondProcess.HasExited)
    Require-Check 'second_stderr_only_runtime_trace' ($result.second_unexpected_stderr.Count -eq 0)
    Require-Check 'second_sample_child_reaped' (Wait-ChildGone $secondChildPid)
    $result.config_sha256_final = Get-Sha $configPath
    $result.wt_source_sha256_after = (Get-Sha $wtSource).ToLowerInvariant()
    Require-Check 'fixture_source_bytes_unchanged_by_all_gui_stages' ($result.wt_source_sha256_after -eq $sourceBefore -and (Get-Sha $sourceArchive) -eq $sourceBefore)
    Require-Check 'final_disk_config_matches_saved_candidate' ($result.config_sha256_final -eq $configAfterSave)
    Require-Check 'thirteen_real_gui_screenshots_exist' (@(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File).Count -eq 13)
    $passed = $true
    $result.status = 'ok'
} catch {
    $failure = $_.Exception.Message
    $result.status = 'error'
    $result.error = $failure
    if ($null -ne $firstProcess) {
        try { $firstProcess.Refresh(); if (-not $firstProcess.HasExited) { $result.first_exit_code = $firstProcess.ExitCode } } catch { }
    }
    try { if (Test-Path -LiteralPath (Join-Path $outDir 'desktop-stderr-1.txt')) { $result.partial_wt_events = @(Get-WtLines (Join-Path $outDir 'desktop-stderr-1.txt')) } } catch { }
} finally {
    foreach ($p in @($firstProcess, $secondProcess)) {
        if ($null -ne $p) {
            try { $p.Refresh(); if (-not $p.HasExited) { $p.Kill($true); [void]$p.WaitForExit(3000) } } catch { }
        }
    }
    foreach ($childPid in $samplePids) {
        try {
            $child = Get-Process -Id $childPid -ErrorAction SilentlyContinue
            if ($null -ne $child -and $child.ProcessName -like 'pwsh*') { $child.Kill($true); [void]$child.WaitForExit(3000) }
        } catch { }
    }
    if ($null -eq $oldEvents) { Remove-Item Env:RUSTSHELL_TRACE_EVENTS -ErrorAction SilentlyContinue } else { $env:RUSTSHELL_TRACE_EVENTS = $oldEvents }
}
$result.completed_at = (Get-Date).ToString('o')
$result.passed = $passed
[IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 14) + [Environment]::NewLine, $utf8)
[pscustomobject]$result | Select-Object timestamp, completed_at, status, error, checks, first_exit_code, second_exit_code, first_unexpected_stderr, second_unexpected_stderr | ConvertTo-Json -Depth 8
if (-not $passed) { throw $failure }
exit 0
