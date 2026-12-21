param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\theme-hex-trial')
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
    '[Console]::WriteLine("Hex color input sample - semantic ANSI cells stay on screen.")',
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

$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$env:RUSTSHELL_TRACE_EVENTS = '1'
$firstProcess = $null
$secondProcess = $null
$samplePids = [Collections.Generic.List[int]]::new()
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI with controlled ANSI sample -> real keyboard -> custom color editor -> direct hexadecimal drafts (six digits, leading hash, shorthand, uppercase, rejected characters, invalid length, backspace recovery, unchanged submit, navigation suspension, cancel) -> immediate GPU recolor and atomic save -> fresh process restart'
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
    $trackedColors = @('#000000', '#f0f0fa', '#20c0d0', '#e06c75', '#33aa66', '#98c379', '#abcdef', '#e5c07b')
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

    $shot = Save-WindowShot $firstProcess.MainWindowHandle '01-dark-terminal.png'
    $result.screenshots.dark_terminal = $shot
    $px = Get-ImageColors $shot $trackedColors
    $result.pixel_counts.dark_terminal = $px
    Require-Check 'dark_starts_with_black_terminal_surface' ($px.colors['#000000'] -gt 100000)
    Require-Check 'dark_renders_original_foreground_red_and_green' ($px.colors['#f0f0fa'] -gt 100 -and $px.colors['#e06c75'] -gt 100 -and $px.colors['#98c379'] -gt 100)
    Require-Check 'dark_has_none_of_the_three_typed_custom_colors' ($px.colors['#20c0d0'] -eq 0 -and $px.colors['#33aa66'] -eq 0 -and $px.colors['#abcdef'] -eq 0)

    Open-SettingsSheet
    Save-WindowShot $firstProcess.MainWindowHandle '02-settings-twelve-rows.png' | Out-Null
    Tap-Key 0x23 $true
    Save-WindowShot $firstProcess.MainWindowHandle '03-settings-custom-color-row-selected.png' | Out-Null
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor open selected=0 label="前景" channel=R color=#f0f0fa colors=20 visible=10' } 6 'theme editor opening on foreground Red'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '04-editor-foreground-red.png' | Out-Null
    Require-Check 'twelve_row_settings_opens_the_twenty_role_editor' ([regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor open selected=0 label="前景" channel=R color=#f0f0fa colors=20 visible=10\r?$'))
    Require-Check 'opening_the_editor_does_not_rewrite_config' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $initialHash)
    Require-Check 'opening_the_editor_does_not_commit_a_theme' (@(Get-ThemeApplied $stderr1).Count -eq 0)

    Tap-Key 0x45
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex open index=0 label="前景" draft=Some\(""\) error=None\r?$') } 6 'plain E opening a blank foreground hex draft'
    Save-WindowShot $firstProcess.MainWindowHandle '05-hex-entry-open-empty.png' | Out-Null
    Require-Check 'plain_e_opens_blank_draft_for_selected_role_without_saving' (@(Get-HexTraces $stderr1).Count -eq 1 -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $initialHash -and @(Get-ThemeApplied $stderr1).Count -eq 0)

    Type-HexText '20C0D0'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=0 label="前景" draft=Some\("20c0d0"\) error=None\r?$') } 6 'six uppercase hex digits normalizing into foreground draft'
    Save-WindowShot $firstProcess.MainWindowHandle '06-hex-six-digit-draft.png' | Out-Null
    Require-Check 'uppercase_draft_is_normalized_but_not_yet_written' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $initialHash -and @(Get-ThemeApplied $stderr1).Count -eq 0 -and @(Get-HexTraces $stderr1 | Where-Object { $_ -match ' hex draft index=0 ' }).Count -eq 6)

    Tap-Key 0x0D
    Wait-Until { @([regex]::Matches((Read-SharedText $stderr1), 'theme editor hex applied index=0 label="前景" requested=#20c0d0 color=#20c0d0 saved=true')).Count -ge 1 -and @(Get-ThemeApplied $stderr1).Count -ge 1 -and (Get-SettingsState).appearance.theme.foreground -eq '#20c0d0' } 8 'Enter atomically saving canonical six-digit foreground'
    Start-Sleep -Milliseconds 220
    Save-WindowShot $firstProcess.MainWindowHandle '07-editor-after-six-digit-applied.png' | Out-Null
    $afterFirst = Get-SettingsState
    $expectedFirst = Get-SettingsState
    $expectedFirst.appearance.theme.foreground = '#20c0d0'
    $firstActualJson = $afterFirst | ConvertTo-Json -Depth 14 -Compress
    $firstExpectedJson = $expectedFirst | ConvertTo-Json -Depth 14 -Compress
    $firstThemeName = $afterFirst.appearance.theme.name
    Require-Check 'six_digit_foreground_is_canonical_and_only_that_field_changed' ($firstActualJson -eq $firstExpectedJson -and $firstThemeName -eq 'rustshell-dark')
    $appliedFirst = @(Get-ThemeApplied $stderr1)
    Require-Check 'first_typed_submit_commits_one_active_theme_and_preserves_cursor' ($appliedFirst.Count -eq 1 -and $appliedFirst[0].foreground -eq '20c0d0' -and $appliedFirst[0].cursor -eq 'f0f0fa')
    $hashAfterFirst = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'six_digit_save_changed_persisted_file_once' ($hashAfterFirst -ne $initialHash)

    Tap-Key 0x45
    Wait-Until { @(Get-HexTraces $stderr1 | Where-Object { $_ -match ' hex open index=0 label="前景" draft=Some\(""\) error=None$' }).Count -ge 2 } 6 'E reopening blank entry for an unchanged-value check'
    Type-HexText '20C0D0'
    Wait-Until { @(Get-HexTraces $stderr1 | Where-Object { $_ -match ' hex draft index=0 label="前景" draft=Some\("20c0d0"\) error=None$' }).Count -ge 2 } 6 'typing canonical-equivalent uppercase again'
    Save-WindowShot $firstProcess.MainWindowHandle '08-hex-unchanged-draft-ready.png' | Out-Null
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor hex unchanged index=0 label="前景" requested=#20c0d0 color=#20c0d0 saved=false written=false' } 6 'unchanged Enter avoiding a write'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '09-editor-after-unchanged-submit.png' | Out-Null
    Require-Check 'canonical_equivalent_submit_is_unchanged_without_write_or_theme_event' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashAfterFirst -and @(Get-ThemeApplied $stderr1).Count -eq 1)
    Require-Check 'unchanged_submit_clears_the_draft_back_to_browsing' ([regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex unchanged index=0 label="前景" requested=#20c0d0 color=#20c0d0 saved=false written=false\r?$'))

    for ($i = 0; $i -lt 5; $i++) { Tap-Key 0x28 $true }
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=5 label="ANSI 1" channel=R color=#e06c75' } 6 'selection of ANSI one for typed color tests'
    Tap-Key 0x71
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex open index=5 label="ANSI 1" draft=Some\(""\) error=None\r?$') } 6 'F2 opening a blank draft for ANSI one'
    Type-HexText '#12G'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex reject index=5 label="ANSI 1" draft=Some\("#12"\) error=Some\("仅可输入') } 6 'non-hex G rejected without modifying the draft'
    Save-WindowShot $firstProcess.MainWindowHandle '10-hex-rejected-character-error.png' | Out-Null
    Require-Check 'hash_prefix_digits_accepted_and_bad_letter_rejected_in_place' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashAfterFirst -and @(Get-ThemeApplied $stderr1).Count -eq 1)
    Tap-Key 0x0D
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex rejected index=5 label="ANSI 1" draft=Some\("#12"\) reason="请输入 3 或 6 位十六进制色值"\r?$') } 6 'Enter rejecting a two-digit draft'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '11-hex-invalid-length-error.png' | Out-Null
    Require-Check 'invalid_length_remains_open_and_leaves_theme_and_file_untouched' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashAfterFirst -and @(Get-ThemeApplied $stderr1).Count -eq 1 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#e06c75')

    for ($i = 0; $i -lt 3; $i++) { Tap-Key 0x08 }
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=5 label="ANSI 1" draft=Some\(""\) error=None\r?$') } 6 'three Backspaces clearing the invalid draft and its error'
    Type-HexText '3A6'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=5 label="ANSI 1" draft=Some\("3a6"\) error=None\r?$') } 6 'three-digit shorthand draft normalized'
    Save-WindowShot $firstProcess.MainWindowHandle '12-hex-shorthand-draft.png' | Out-Null
    Require-Check 'backspace_recovery_and_three_digit_draft_still_do_not_write' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashAfterFirst -and @(Get-ThemeApplied $stderr1).Count -eq 1)
    Tap-Key 0x0D
    Wait-Until { @([regex]::Matches((Read-SharedText $stderr1), 'theme editor hex applied index=5 label="ANSI 1" requested=#33aa66 color=#33aa66 saved=true')).Count -ge 1 -and @(Get-ThemeApplied $stderr1).Count -ge 2 -and (Get-SettingsState).appearance.theme.palette[1] -eq '#33aa66' } 8 'Enter expanding shorthand to #33aa66 and saving ANSI one'
    Start-Sleep -Milliseconds 220
    Save-WindowShot $firstProcess.MainWindowHandle '13-editor-after-shorthand-applied.png' | Out-Null
    $afterSecond = Get-SettingsState
    Require-Check 'three_digit_submit_expands_to_opaque_canonical_color_only_on_ansi_one' ($afterSecond.appearance.theme.palette[1] -eq '#33aa66' -and $afterSecond.appearance.theme.foreground -eq '#20c0d0' -and $afterSecond.appearance.theme.palette[0] -eq '#17171b' -and $afterSecond.appearance.theme.palette[2] -eq '#98c379')
    $appliedSecond = @(Get-ThemeApplied $stderr1)
    Require-Check 'shorthand_is_second_successful_commit_and_invalid_attempt_added_none' ($appliedSecond.Count -eq 2 -and $appliedSecond[1].background -eq '000000')
    $hashAfterSecond = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'second_successful_submit_changes_persisted_bytes' ($hashAfterSecond -ne $hashAfterFirst)

    Tap-Key 0x28 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=6 label="ANSI 2" channel=R color=#98c379' } 6 'ANSI two selected for six-letter draft with navigation blocked'
    Tap-Key 0x45
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex open index=6 label="ANSI 2" draft=Some\(""\) error=None\r?$') } 6 'E opening draft on ANSI two'
    Type-HexText 'abcde'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=6 label="ANSI 2" draft=Some\("abcde"\) error=None\r?$') } 6 'five lowercase letters in ANSI two draft'
    $hexBeforeIgnored = @(Get-HexTraces $stderr1).Count
    $selectBeforeIgnored = @([regex]::Matches((Read-SharedText $stderr1), '\[rustshell:event\] theme editor select ')).Count
    Tap-Key 0x27 $true
    Tap-Key 0x09
    Start-Sleep -Milliseconds 350
    Save-WindowShot $firstProcess.MainWindowHandle '14-draft-navigation-blocked.png' | Out-Null
    Require-Check 'arrows_and_tab_do_not_change_role_channel_or_write_during_draft' (@(Get-HexTraces $stderr1).Count -eq $hexBeforeIgnored -and @([regex]::Matches((Read-SharedText $stderr1), '\[rustshell:event\] theme editor select ')).Count -eq $selectBeforeIgnored -and -not [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor adjust ') -and (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashAfterSecond -and @(Get-ThemeApplied $stderr1).Count -eq 2)
    Tap-Key 0x46
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=6 label="ANSI 2" draft=Some\("abcdef"\) error=None\r?$') } 6 'sixth letter completes six-digit ANSI two draft'
    Tap-Key 0x0D
    Wait-Until { @([regex]::Matches((Read-SharedText $stderr1), 'theme editor hex applied index=6 label="ANSI 2" requested=#abcdef color=#abcdef saved=true')).Count -ge 1 -and @(Get-ThemeApplied $stderr1).Count -ge 3 -and (Get-SettingsState).appearance.theme.palette[2] -eq '#abcdef' } 8 'Enter saving six-letter #abcdef on ANSI two'
    Start-Sleep -Milliseconds 220
    Save-WindowShot $firstProcess.MainWindowHandle '15-editor-after-six-letter-applied.png' | Out-Null
    $afterThird = Get-SettingsState
    Require-Check 'third_submit_updates_only_ansi_two_and_preserves_prior_typed_colors' ($afterThird.appearance.theme.palette[2] -eq '#abcdef' -and $afterThird.appearance.theme.foreground -eq '#20c0d0' -and $afterThird.appearance.theme.palette[1] -eq '#33aa66' -and $afterThird.appearance.theme.palette[3] -eq '#e5c07b' -and @(Get-ThemeApplied $stderr1).Count -eq 3)
    $hashAfterThird = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'third_successful_submit_changes_persisted_bytes_again' ($hashAfterThird -ne $hashAfterSecond)

    Tap-Key 0x28 $true
    Wait-Until { (Read-SharedText $stderr1) -match 'theme editor select index=7 label="ANSI 3" channel=R color=#e5c07b' } 6 'ANSI three selected for cancel test'
    Tap-Key 0x45
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex open index=7 label="ANSI 3" draft=Some\(""\) error=None\r?$') } 6 'E opening a pending draft on ANSI three'
    Type-HexText '#ab'
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex draft index=7 label="ANSI 3" draft=Some\("#ab"\) error=None\r?$') } 6 'pending incomplete #ab draft on ANSI three'
    Save-WindowShot $firstProcess.MainWindowHandle '16-cancel-pending-draft.png' | Out-Null
    Tap-Key 0x1B
    Wait-Until { [regex]::IsMatch((Read-SharedText $stderr1), '(?m)^\[rustshell:event\] theme editor hex cancel index=7 label="ANSI 3" draft=None error=None\r?$') } 6 'Escape cancelling only the text draft'
    Start-Sleep -Milliseconds 200
    Save-WindowShot $firstProcess.MainWindowHandle '17-editor-after-draft-cancel.png' | Out-Null
    Require-Check 'cancel_leaves_editor_open_and_theme_file_and_applied_count_untouched' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $hashAfterThird -and (Get-SettingsState).appearance.theme.palette[3] -eq '#e5c07b' -and @(Get-ThemeApplied $stderr1).Count -eq 3)
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr1) -match '(?m)^\[rustshell:event\] theme editor close\r?$' } 5 'Enter after cancelled draft returning to settings'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $firstProcess.MainWindowHandle '18-settings-after-typed-color-saves.png' | Out-Null
    Require-Check 'second_enter_after_cancel_returns_to_still_running_settings' (-not $firstProcess.HasExited)
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 350
    Save-WindowShot $firstProcess.MainWindowHandle '19-terminal-after-typed-color-edits.png' | Out-Null
    $pxFinal = Get-ImageColors (Join-Path $outDir '19-terminal-after-typed-color-edits.png') $trackedColors
    $result.pixel_counts.terminal_after_typed_edits = $pxFinal
    Require-Check 'existing_cells_rerender_with_new_foreground_exact_rgb' ($pxFinal.colors['#20c0d0'] -gt 100)
    Require-Check 'existing_ansi_one_and_two_blocks_use_new_exact_rgb_values' ($pxFinal.colors['#e06c75'] -eq 0 -and $pxFinal.colors['#33aa66'] -gt 100 -and $pxFinal.colors['#98c379'] -eq 0 -and $pxFinal.colors['#abcdef'] -gt 100 -and $pxFinal.colors['#e5c07b'] -gt 100)
    Require-Check 'terminal_background_remains_black_after_hex_edits' ($pxFinal.colors['#000000'] -gt 100000)

    Stop-RustShell $firstProcess
    $result.first_exit_code = $firstProcess.ExitCode
    Require-Check 'first_process_exits_zero_without_forced_termination' ($firstProcess.ExitCode -eq 0)
    Require-Check 'first_sample_child_is_reaped' ($null -eq (Get-Process -Id $firstChild.ProcessId -ErrorAction SilentlyContinue))
    $result.first_unexpected_stderr = @(Get-UnexpectedTrace $stderr1)
    Require-Check 'first_process_has_no_unexpected_stderr' ($result.first_unexpected_stderr.Count -eq 0)
    $savedHash = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    Require-Check 'clean_shutdown_preserves_final_hex_edits_on_disk' ($savedHash -eq $hashAfterThird)

    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell $stdout2 $stderr2
    $script:activeHwnd = $secondProcess.MainWindowHandle
    $secondChild = Get-SampleChild $secondProcess.Id
    $samplePids.Add([int]$secondChild.ProcessId)
    $result.sample_pids_second = $secondProcess.Id, [int]$secondChild.ProcessId
    if (-not [RustShellColorEditorNative]::Focus($secondProcess.MainWindowHandle)) { throw 'Could not focus second RustShell window.' }
    Start-Sleep -Milliseconds 600
    Save-WindowShot $secondProcess.MainWindowHandle '20-restarted-typed-colors-terminal.png' | Out-Null
    $pxRestart = Get-ImageColors (Join-Path $outDir '20-restarted-typed-colors-terminal.png') $trackedColors
    $result.pixel_counts.restarted_terminal = $pxRestart
    Require-Check 'fresh_process_starts_with_exact_saved_typed_colors' ($pxRestart.colors['#20c0d0'] -eq $pxFinal.colors['#20c0d0'] -and $pxRestart.colors['#33aa66'] -eq $pxFinal.colors['#33aa66'] -and $pxRestart.colors['#98c379'] -eq 0 -and $pxRestart.colors['#abcdef'] -eq $pxFinal.colors['#abcdef'])
    Require-Check 'fresh_process_replaces_old_foreground_color_except_saved_cursor_role' ($pxRestart.colors['#20c0d0'] -gt 100 -and $pxRestart.colors['#e06c75'] -eq 0 -and $pxRestart.colors['#f0f0fa'] -gt 0 -and $pxRestart.colors['#f0f0fa'] -lt $px.colors['#f0f0fa'])
    Require-Check 'fresh_process_commits_no_theme_change_before_user_input' (@(Get-ThemeApplied $stderr2).Count -eq 0 -and @(Get-HexTraces $stderr2).Count -eq 0)
    Require-Check 'startup_uses_saved_directed_hex_colors_without_rewriting_disk' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $savedHash)

    Open-SettingsSheet
    Tap-Key 0x23 $true
    Tap-Key 0x0D
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor open selected=0 label="前景" channel=R color=#20c0d0 colors=20 visible=10' } 6 'restarted editor reporting saved typed foreground'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '21-restarted-editor-typed-foreground.png' | Out-Null
    for ($i = 0; $i -lt 5; $i++) { Tap-Key 0x28 $true }
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor select index=5 label="ANSI 1" channel=R color=#33aa66' } 6 'restarted editor reporting saved typed ANSI one shorthand expansion'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '22-restarted-editor-typed-ansi-one.png' | Out-Null
    Tap-Key 0x28 $true
    Wait-Until { (Read-SharedText $stderr2) -match 'theme editor select index=6 label="ANSI 2" channel=R color=#abcdef' } 6 'restarted editor reporting saved typed ANSI two six-digit value'
    Start-Sleep -Milliseconds 180
    Save-WindowShot $secondProcess.MainWindowHandle '23-restarted-editor-typed-ansi-two.png' | Out-Null
    $rawSecond = Read-SharedText $stderr2
    Require-Check 'restarted_editor_reads_back_all_three_typed_values' ([regex]::IsMatch($rawSecond, '(?m)^\[rustshell:event\] theme editor open selected=0 label="前景" channel=R color=#20c0d0 colors=20 visible=10\r?$') -and [regex]::IsMatch($rawSecond, '(?m)^\[rustshell:event\] theme editor select index=5 label="ANSI 1" channel=R color=#33aa66\r?$') -and [regex]::IsMatch($rawSecond, '(?m)^\[rustshell:event\] theme editor select index=6 label="ANSI 2" channel=R color=#abcdef\r?$'))
    Require-Check 'restarted_browsing_makes_no_hex_draft_or_theme_change' (@(Get-HexTraces $stderr2).Count -eq 0 -and @(Get-ThemeApplied $stderr2).Count -eq 0)
    Tap-Key 0x1B
    Tap-Key 0x1B
    Require-Check 'restarted_process_remains_running_after_leaving_editor_and_settings' (-not $secondProcess.HasExited)
    Stop-RustShell $secondProcess
    $result.second_exit_code = $secondProcess.ExitCode
    Require-Check 'second_process_exits_zero_without_forced_termination' ($secondProcess.ExitCode -eq 0)
    Require-Check 'second_sample_child_is_reaped' ($null -eq (Get-Process -Id $secondChild.ProcessId -ErrorAction SilentlyContinue))
    $result.second_unexpected_stderr = @(Get-UnexpectedTrace $stderr2)
    Require-Check 'second_process_has_no_unexpected_stderr' ($result.second_unexpected_stderr.Count -eq 0)
    Require-Check 'restart_and_browse_kept_persisted_configuration_bytes_identical' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash -eq $savedHash)
    Require-Check 'all_twenty_three_screenshots_were_saved' (@(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File).Count -eq 23)
    $result.final_config_sha256 = $savedHash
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
