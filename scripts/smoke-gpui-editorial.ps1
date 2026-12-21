
param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-gpui.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\gpui-editorial-trial')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$ownedNames = @(
    'settings.json', 'gpui-sample.ps1', 'gpui-stdout-1.txt', 'gpui-stderr-1.txt',
    'gpui-stdout-2.txt', 'gpui-stderr-2.txt', 'result.json'
)
foreach ($name in $ownedNames) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}
Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File | Remove-Item -Force
$configPath = Join-Path $outDir 'settings.json'
$samplePath = Join-Path $outDir 'gpui-sample.ps1'
$pwshPath = (Get-Command pwsh).Source
$sampleLines = @(
    '$esc = [char]27',
    '[Console]::WriteLine("RustShell GPUI / warm editorial terminal")',
    '[Console]::WriteLine("abcdefghijklmnopqrstuvwxyz 0123456789")',
    '[Console]::WriteLine()',
    'foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m        " + $esc + "[0m  ") }',
    '[Console]::WriteLine()',
    '[Console]::WriteLine()',
    'Start-Sleep -Seconds 600'
)
[IO.File]::WriteAllText($samplePath, (($sampleLines -join "`r`n") + "`r`n"), $utf8)
$config = [ordered]@{
    version = 1
    default_profile = 'gpui-sample'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'gpui-sample'; name = 'GPUI Fixture'; program = $pwshPath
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

public static class RustShellGpuiNative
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
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError = true)] static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    public static RECT GetClientScreenRect(IntPtr hWnd)
    {
        RECT client;
        POINT origin = new POINT();
        if (!GetClientRect(hWnd, out client) || !ClientToScreen(hWnd, ref origin))
            throw new Exception("Could not resolve the window's client bounds.");
        return new RECT { L = origin.X, T = origin.Y, R = origin.X + client.R, B = origin.Y + client.B };
    }
    public static int HitTest(IntPtr hWnd, int screenX, int screenY)
    {
        IntPtr lParam = new IntPtr(((screenY & 0xffff) << 16) | (screenX & 0xffff));
        return SendMessage(hWnd, 0x0084, IntPtr.Zero, lParam).ToInt32();
    }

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
    static void SendOne(INPUT item)
    {
        uint sent = SendInput(1, new INPUT[] { item }, Marshal.SizeOf(typeof(INPUT)));
        if (sent != 1)
            throw new Exception("SendInput sent " + sent + "/1 error=" + Marshal.GetLastWin32Error());
        Thread.Sleep(80);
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
    public static void ClickAt(int x, int y)
    {
        POINT oldCursor;
        if (!GetCursorPos(out oldCursor)) throw new Exception("GetCursorPos failed before click.");
        // Move through neighbouring pixels as a hand would. GPUI updates its
        // hit-test cache from mouse moves; a single cursor teleport directly
        // into a native caption button would be classified before that update.
        if (!SetCursorPos(x - 16, y - 4) || !SetCursorPos(x - 8, y - 2) || !SetCursorPos(x, y))
            throw new Exception("SetCursorPos failed for click.");
        Thread.Sleep(160);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(85);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(190);
        SetCursorPos(oldCursor.X, oldCursor.Y);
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
function Wait-Until([scriptblock]$Condition, [double]$Seconds, [string]$What) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        try { if (& $Condition) { return } } catch { }
        Start-Sleep -Milliseconds 60
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $What."
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $path = Join-Path $outDir $Name
    $wr = [RustShellGpuiNative+RECT]::new()
    if (-not [RustShellGpuiNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellGpuiNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}
function Focus-Shell {
    if (-not [RustShellGpuiNative]::Focus($script:activeHwnd)) { throw 'Could not focus the GPUI shell under test.' }
}
function Tap-Shell([int]$VirtualKey, [bool]$Extended = $false, [int]$WaitMs = 360) {
    Focus-Shell
    [RustShellGpuiNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds $WaitMs
}
function Send-OpenSettings {
    Focus-Shell
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 480
}
function Get-SettingsState { return (Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json) }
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
function Get-GpuiTraces([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -ne '' })
}
function Wait-Log([string]$Path, [string]$Pattern, [int]$Minimum = 1, [double]$Seconds = 8) {
    Wait-Until { (@((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -match $Pattern }).Count -ge $Minimum) } $Seconds "log pattern $Pattern ($Minimum occurrences)"
}
function Type-Ascii([string]$Text) {
    foreach ($ch in $Text.ToUpperInvariant().ToCharArray()) {
        if ($ch -lt 'A' -or $ch -gt 'Z') { throw "No virtual-key mapping for $ch." }
        Tap-Shell ([int]$ch) $false 90
    }
    Tap-Shell 0x0D $false 300
}
function Start-Gpui([string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    Wait-Until {
        $p.Refresh()
        return (-not $p.HasExited -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -like '*RustShell GPUI*')
    } 15 'GPUI window and title'
    Start-Sleep -Milliseconds 1300
    $p.Refresh()
    return $p
}
function Stop-Gpui($Process) {
    $Process.Refresh()
    if ($Process.HasExited) { return $Process.ExitCode }
    $closed = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $closed; $attempt++) {
        $Process.Refresh()
        if ($Process.HasExited) { break }
        if (-not [RustShellGpuiNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
            throw 'Could not post WM_CLOSE to GPUI.'
        }
        $closed = $Process.WaitForExit(3000)
    }
    if (-not $closed) { throw 'GPUI did not exit normally after WM_CLOSE.' }
    return $Process.ExitCode
}

$script:activeHwnd = [IntPtr]::Zero
$script:running = [Collections.Generic.List[object]]::new()
$result = [ordered]@{
    timestamp = [DateTimeOffset]::Now.ToString('o')
    method = 'RustShell GPUI release + isolated real pwsh fixture + native SendInput and real mouse clicks + PrintWindow and on-screen capture; two independent rounds'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    screenshots = [ordered]@{}
    checks = [ordered]@{}
    rounds = @()
    logs = [ordered]@{}
}
function Require-Check([string]$Name, [bool]$Value) {
    $result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name" }
}
function Get-ShellRect {
    $wr = [RustShellGpuiNative+RECT]::new()
    if (-not [RustShellGpuiNative]::GetWindowRect($script:activeHwnd, [ref]$wr)) {
        throw 'GetWindowRect failed.'
    }
    return $wr
}
function Get-ShellClientRect {
    return [RustShellGpuiNative]::GetClientScreenRect($script:activeHwnd)
}
function Click-ShellAt([int]$RelativeX, [int]$RelativeY) {
    Focus-Shell
    $wr = Get-ShellClientRect
    [RustShellGpuiNative]::ClickAt($wr.L + $RelativeX, $wr.T + $RelativeY)
}
function Click-ShellFromRight([int]$FromRight, [int]$RelativeY) {
    Focus-Shell
    $wr = Get-ShellClientRect
    $x = $wr.R - $FromRight
    $y = $wr.T + $RelativeY
    [RustShellGpuiNative]::ClickAt($x, $y)
    $script:lastHitTest = [RustShellGpuiNative]::HitTest($script:activeHwnd, $x, $y)
}
function Save-OnScreenWindowShot([IntPtr]$Handle, [string]$Name) {
    if ([RustShellGpuiNative]::GetForegroundWindow() -ne $Handle) {
        throw 'The shell is not foreground; refusing to save another window as on-screen evidence.'
    }
    $wr = [RustShellGpuiNative+RECT]::new()
    if (-not [RustShellGpuiNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $width = $wr.R - $wr.L
    $height = $wr.B - $wr.T
    $path = Join-Path $outDir $Name
    $bitmap = [Drawing.Bitmap]::new($width, $height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($wr.L, $wr.T, 0, 0, [Drawing.Size]::new($width, $height))
    } finally { $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}
function Get-RgbHex([Drawing.Color]$Color) {
    return '#{0:x2}{1:x2}{2:x2}' -f $Color.R, $Color.G, $Color.B
}
function Get-EventCount([string]$Path, [string]$Pattern) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -match $Pattern }).Count
}

# Styled checks deliberately target the new warm palette. The former cold-blue
# colors and native white caption are negative controls, not expected pixels.
$warm = @(
    '#181715', '#252320', '#cc785c', '#a9583e', '#faf9f5', '#a09d96', '#ffffff',
    '#efe9de', '#f5f0e8', '#e8e0d2', '#141413', '#3d3d3a', '#6c6a64', '#5db872', '#c64545',
    '#000000', '#f0f0fa', '#e06c75', '#98c379', '#e5c07b', '#61afef', '#c678dd', '#56b6c2',
    '#111821', '#101720', '#141d28', '#1b2c3e', '#f3f3f3'
)
$script:activeHwnd = [IntPtr]::Zero
$script:running = [Collections.Generic.List[object]]::new()
$result = [ordered]@{
    timestamp = [DateTimeOffset]::Now.ToString('o')
    method = 'RustShell GPUI release + isolated real pwsh fixture + native SendInput and real mouse clicks + PrintWindow and on-screen capture; two independent rounds'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    screenshots = [ordered]@{}
    checks = [ordered]@{}
    palette_counts = [ordered]@{}
    rounds = @()
    logs = [ordered]@{}
}
function Require-Check([string]$Name, [bool]$Value) {
    $result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name" }
}
function Focus-Shell {
    # Activation can briefly race a freshly spawned process. Retry without ever
    # injecting text or faking event output; SendInput below is real desktop input.
    for ($attempt = 0; $attempt -lt 6; $attempt++) {
        if ([RustShellGpuiNative]::GetForegroundWindow() -eq $script:activeHwnd) { return }
        [void][RustShellGpuiNative]::Focus($script:activeHwnd)
        Start-Sleep -Milliseconds 140
    }
    if ([RustShellGpuiNative]::GetForegroundWindow() -ne $script:activeHwnd) {
        throw 'Could not focus the GPUI shell under test.'
    }
}
function Get-ShellRect {
    $wr = [RustShellGpuiNative+RECT]::new()
    if (-not [RustShellGpuiNative]::GetWindowRect($script:activeHwnd, [ref]$wr)) { throw 'GetWindowRect failed.' }
    return $wr
}
function Get-RectRecord($Rect) {
    return [ordered]@{ x = $Rect.L; y = $Rect.T; width = $Rect.R - $Rect.L; height = $Rect.B - $Rect.T }
}
function Get-EventCount([string]$Path, [string]$Pattern) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -match $Pattern }).Count
}
function Sample-Pixels([string]$Path, [object[]]$Points) {
    $bitmap = [Drawing.Bitmap]::new($Path)
    try {
        $samples = [ordered]@{}
        foreach ($point in $Points) {
            $pixel = $bitmap.GetPixel([int]$point[0], [int]$point[1])
            $samples["$($point[0]),$($point[1])"] = '#{0:x2}{1:x2}{2:x2}' -f $pixel.R, $pixel.G, $pixel.B
        }
        return $samples
    } finally { $bitmap.Dispose() }
}
function Save-OnScreenFromActive([IntPtr]$Handle, [string]$Name) {
    # Do not restore a maximized window here: it is already foreground after
    # the real click, and an on-screen capture must never be synthesized.
    if ([RustShellGpuiNative]::GetForegroundWindow() -ne $Handle) {
        throw 'The shell is not foreground; refusing to save another window as on-screen evidence.'
    }
    $wr = [RustShellGpuiNative]::GetClientScreenRect($Handle)
    $width = $wr.R - $wr.L
    $height = $wr.B - $wr.T
    $path = Join-Path $outDir $Name
    $bitmap = [Drawing.Bitmap]::new($width, $height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($wr.L, $wr.T, 0, 0, [Drawing.Size]::new($width, $height))
    } finally { $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}

function Invoke-EditorialRound([int]$Number) {
    $prefix = "r$Number"
    $round = [ordered]@{}
    $out = Join-Path $outDir "gpui-stdout-$Number.txt"
    $err = Join-Path $outDir "gpui-stderr-$Number.txt"
    $p = Start-Gpui $out $err
    $script:running.Add($p)
    $script:activeHwnd = $p.MainWindowHandle
    $h = $script:activeHwnd
    $round.pid = $p.Id
    $round.title = $p.MainWindowTitle
    Wait-Log $err '^\[rustshell:gpui\] layout ' 1 8
    Wait-Log $err '^\[rustshell:gpui\] started ' 1 8
    Require-Check "${prefix}_real_gpui_window_starts_pty_child" (
        $p.MainWindowTitle -like '*RustShell GPUI*' -and
        (Get-EventCount $err '^\[rustshell:gpui\] started profile=gpui-sample program=.* pid=\d+ size=80x24$') -eq 1)
    $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p.Id)" | Where-Object { $_.Name -like 'pwsh*' })
    Require-Check "${prefix}_single_fixture_child" ($children.Count -eq 1)
    $round.child_pid = if ($children.Count -eq 1) { [int]$children[0].ProcessId } else { $null }

    $baselineRect = Get-ShellRect
    $baselineClient = Get-ShellClientRect
    $round.baseline_window_rect = Get-RectRecord $baselineRect
    $round.baseline_client_rect = Get-RectRecord $baselineClient
    Focus-Shell
    Start-Sleep -Milliseconds 260
    $baseline = Save-OnScreenFromActive $h "$prefix-01-terminal-warm-titlebar-onscreen.png"
    $result.screenshots["${prefix}-baseline-onscreen"] = $baseline
    $pixels = Get-ImageColors $baseline $warm
    $result.palette_counts["${prefix}-baseline"] = $pixels
    $round.baseline_pixels = $pixels
    Require-Check "${prefix}_onscreen_client_is_full_1120x720_reference" ($pixels.width -eq 1120 -and $pixels.height -eq 720)
    Require-Check "${prefix}_terminal_renders_text_and_six_ansi_colors" (
        $pixels.colors['#000000'] -gt 500000 -and $pixels.colors['#f0f0fa'] -gt 500 -and
        @('#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2' | Where-Object { $pixels.colors[$_] -gt 1000 }).Count -eq 6)
    Require-Check "${prefix}_warm_dark_titlebar_uses_new_palette" (
        $pixels.colors['#181715'] -gt 40000 -and $pixels.colors['#252320'] -gt 3000 -and
        $pixels.colors['#cc785c'] -gt 500 -and $pixels.colors['#a9583e'] -gt 1500 -and
        $pixels.colors['#faf9f5'] -gt 100 -and $pixels.colors['#a09d96'] -gt 100 -and
        $pixels.colors['#ffffff'] -gt 50)
    Require-Check "${prefix}_old_cold_chrome_and_native_light_strip_are_gone" (
        $pixels.colors['#111821'] -eq 0 -and $pixels.colors['#101720'] -eq 0 -and
        $pixels.colors['#141d28'] -eq 0 -and $pixels.colors['#1b2c3e'] -eq 0 -and
        $pixels.colors['#f3f3f3'] -eq 0)
    $topSamples = Sample-Pixels $baseline @(@(500,0),@(500,20),@(500,60),@(500,63),@(500,64))
    $round.titlebar_onscreen_samples = $topSamples
    Require-Check "${prefix}_actual_first_row_is_warm_header_not_a_white_caption" (
        $topSamples['500,0'] -eq '#181715' -and $topSamples['500,20'] -eq '#181715' -and
        $topSamples['500,60'] -eq '#181715' -and $topSamples['500,63'] -eq '#2f2e2c' -and
        $topSamples['500,64'] -eq '#000000')

    $timer = [Diagnostics.Stopwatch]::StartNew()
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Wait-Log $err '^\[rustshell:gpui:event\] settings open rows=10$' 1 5
    $timer.Stop()
    $round.hotkey_open_ms = $timer.ElapsedMilliseconds
    Require-Check "${prefix}_ctrl_comma_opens_settings_without_prior_click" (
        $round.hotkey_open_ms -lt 2500 -and (Get-EventCount $err '^\[rustshell:gpui:event\] settings open rows=10$') -eq 1)
    Start-Sleep -Milliseconds 320
    $hotkeyShot = Save-OnScreenFromActive $h "$prefix-02-settings-open-by-hotkey-onscreen.png"
    $result.screenshots["${prefix}-hotkey-open-onscreen"] = $hotkeyShot
    $hotPixels = Get-ImageColors $hotkeyShot $warm
    $result.palette_counts["${prefix}-hotkey-modal"] = $hotPixels
    $round.hotkey_modal_pixels = $hotPixels
    Require-Check "${prefix}_hotkey_shows_real_warm_modal_and_dims_terminal" (
        $hotPixels.colors['#faf9f5'] -gt 100000 -and $hotPixels.colors['#efe9de'] -gt 1000 -and
        $hotPixels.colors['#f5f0e8'] -gt 300 -and $hotPixels.colors['#cc785c'] -gt 50 -and
        $hotPixels.colors['#000000'] -lt ($pixels.colors['#000000'] - 200000) -and
        $hotPixels.colors['#111821'] -eq 0 -and $hotPixels.colors['#f3f3f3'] -eq 0)

    Tap-Shell 0x27 $true 380
    $expectedFont = 15 + $Number
    $fontPattern = '^\[rustshell:gpui:event\] settings adjust row=0 label=字号 value=' + $expectedFont + ' pt saved=true$'
    Wait-Log $err $fontPattern 1 5
    $state = Get-SettingsState
    $round.font_size_after_hotkey_open_right = $state.appearance.font_size
    Require-Check "${prefix}_hotkey_modal_receives_keyboard_and_persists" ($state.appearance.font_size -eq $expectedFont)
    $adjusted = Save-OnScreenFromActive $h "$prefix-03-settings-font-adjusted-onscreen.png"
    $result.screenshots["${prefix}-font-adjusted-onscreen"] = $adjusted
    Tap-Shell 0x1B 0 380
    Wait-Log $err '^\[rustshell:gpui:event\] settings close$' 1 5

    $wr = Get-ShellClientRect
    [RustShellGpuiNative]::ClickAt($wr.R - 190, $wr.T + 32)
    Start-Sleep -Milliseconds 360
    Wait-Log $err '^\[rustshell:gpui:event\] settings open rows=10$' 2 5
    $mouseShot = Save-OnScreenFromActive $h "$prefix-04-settings-open-by-mouse-onscreen.png"
    $result.screenshots["${prefix}-mouse-open-onscreen"] = $mouseShot
    $mousePixels = Get-ImageColors $mouseShot $warm
    $result.palette_counts["${prefix}-mouse-modal"] = $mousePixels
    Require-Check "${prefix}_clicking_warm_settings_button_opens_same_real_modal" (
        (Get-EventCount $err '^\[rustshell:gpui:event\] settings open rows=10$') -eq 2 -and
        $mousePixels.colors['#faf9f5'] -gt 100000 -and $mousePixels.colors['#efe9de'] -gt 1000 -and
        $mousePixels.colors['#111821'] -eq 0 -and $mousePixels.colors['#f3f3f3'] -eq 0)
    Tap-Shell 0x27 $true 380
    Wait-Log $err ('settings adjust row=0 label=字号 value=' + ($expectedFont + 1) + ' pt saved=true') 1 5
    $state = Get-SettingsState
    Require-Check "${prefix}_mouse_opened_modal_receives_keyboard_and_persists" ($state.appearance.font_size -eq ($expectedFont + 1))
    Tap-Shell 0x1B 0 380
    Wait-Log $err '^\[rustshell:gpui:event\] settings close$' 2 5
    Start-Sleep -Milliseconds 220
    $closedShot = Save-OnScreenFromActive $h "$prefix-05-terminal-after-settings-closed-onscreen.png"
    $result.screenshots["${prefix}-terminal-after-close-onscreen"] = $closedShot
    $closedPixels = Get-ImageColors $closedShot $warm
    $result.palette_counts["${prefix}-after-close"] = $closedPixels
    Require-Check "${prefix}_escaping_settings_restores_warm_terminal_chrome" (
        $closedPixels.colors['#181715'] -gt 40000 -and $closedPixels.colors['#faf9f5'] -lt 1000 -and
        $closedPixels.colors['#000000'] -gt 500000)

    $wr = Get-ShellClientRect
    $script:lastHitTest = [RustShellGpuiNative]::HitTest($h, $wr.R - 74, $wr.T + 32)
    $round.maximize_control_hit_test = $script:lastHitTest
    [RustShellGpuiNative]::ClickAt($wr.R - 74, $wr.T + 32)
    Wait-Until { [RustShellGpuiNative]::IsZoomed($h) } 3 'custom maximize button'
    Start-Sleep -Milliseconds 520
    $round.maximized = [RustShellGpuiNative]::IsZoomed($h)
    Require-Check "${prefix}_custom_maximize_button_really_maximizes" (
        $round.maximized -and (Get-EventCount $err 'window control=toggle-maximize action=maximize was_maximized=false native_queued=true') -eq 1)
    $maxShot = Save-OnScreenFromActive $h "$prefix-06-window-maximized-onscreen.png"
    $result.screenshots["${prefix}-maximized-onscreen"] = $maxShot
    $maxPixels = Get-ImageColors $maxShot $warm
    $result.palette_counts["${prefix}-maximized"] = $maxPixels
    $round.maximized_pixels = $maxPixels
    $maxRect = Get-ShellRect
    $round.maximized_window_rect = Get-RectRecord $maxRect
    Require-Check "${prefix}_maximized_window_keeps_warm_chrome_not_a_new_native_caption" (
        $maxPixels.width -gt 1120 -and $maxPixels.height -gt 720 -and
        $maxPixels.colors['#181715'] -gt 80000 -and $maxPixels.colors['#faf9f5'] -gt 100 -and
        $maxPixels.colors['#f3f3f3'] -eq 0 -and
        (Sample-Pixels $maxShot @(@(500,0),@(501,0)))['500,0'] -eq '#181715')

    $wr = Get-ShellClientRect
    [RustShellGpuiNative]::ClickAt($wr.R - 74, $wr.T + 32)
    Wait-Until { -not [RustShellGpuiNative]::IsZoomed($h) } 3 'custom restore button'
    Start-Sleep -Milliseconds 520
    $restoredRect = Get-ShellRect
    $round.restored_window_rect = Get-RectRecord $restoredRect
    Require-Check "${prefix}_custom_maximize_button_restores_original_normal_bounds" (
        -not [RustShellGpuiNative]::IsZoomed($h) -and
        (Get-EventCount $err 'window control=toggle-maximize action=restore was_maximized=true native_queued=true') -eq 1 -and
        $restoredRect.L -eq $baselineRect.L -and $restoredRect.T -eq $baselineRect.T -and
        ($restoredRect.R - $restoredRect.L) -eq ($baselineRect.R - $baselineRect.L) -and
        ($restoredRect.B - $restoredRect.T) -eq ($baselineRect.B - $baselineRect.T))
    $restoredShot = Save-OnScreenFromActive $h "$prefix-07-window-restored-from-maximize-onscreen.png"
    $result.screenshots["${prefix}-restored-from-maximize-onscreen"] = $restoredShot
    $restoredPixels = Get-ImageColors $restoredShot $warm
    $result.palette_counts["${prefix}-restored-from-maximize"] = $restoredPixels
    Require-Check "${prefix}_restored_window_repaints_warm_titlebar_and_terminal" (
        $restoredPixels.colors['#181715'] -gt 40000 -and $restoredPixels.colors['#a9583e'] -gt 1500 -and
        $restoredPixels.colors['#000000'] -gt 500000 -and $restoredPixels.colors['#f3f3f3'] -eq 0)

    $wr = Get-ShellClientRect
    [RustShellGpuiNative]::ClickAt($wr.R - 116, $wr.T + 32)
    Wait-Until { [RustShellGpuiNative]::IsIconic($h) } 3 'custom minimize button'
    $round.minimized = [RustShellGpuiNative]::IsIconic($h)
    Require-Check "${prefix}_custom_minimize_button_really_minimizes" (
        $round.minimized -and (Get-EventCount $err '^\[rustshell:gpui:event\] window control=minimize$') -eq 1)
    [void][RustShellGpuiNative]::ShowWindow($h, 9)
    Wait-Until { -not [RustShellGpuiNative]::IsIconic($h) } 3 'window restored after minimize'
    Start-Sleep -Milliseconds 300
    Focus-Shell
    $afterMin = Save-OnScreenFromActive $h "$prefix-08-window-restored-from-minimize-onscreen.png"
    $result.screenshots["${prefix}-restored-from-minimize-onscreen"] = $afterMin
    $minPixels = Get-ImageColors $afterMin $warm
    $result.palette_counts["${prefix}-restored-from-minimize"] = $minPixels
    Require-Check "${prefix}_minimized_window_restores_and_receives_pointer_and_keys" (
        $minPixels.colors['#181715'] -gt 40000 -and $minPixels.colors['#000000'] -gt 500000 -and
        $minPixels.colors['#f3f3f3'] -eq 0)

    $wr = Get-ShellClientRect
    [RustShellGpuiNative]::ClickAt($wr.R - 190, $wr.T + 32)
    Start-Sleep -Milliseconds 340
    Wait-Log $err '^\[rustshell:gpui:event\] settings open rows=10$' 3 5
    $round.settings_open_events = Get-EventCount $err '^\[rustshell:gpui:event\] settings open rows=10$'
    Require-Check "${prefix}_settings_button_still_opens_modal_after_all_window_controls" ($round.settings_open_events -eq 3)
    $result.screenshots["${prefix}-settings-open-after-window-controls-onscreen"] = Save-OnScreenFromActive $h "$prefix-09-settings-open-after-window-controls-onscreen.png"
    Tap-Shell 0x1B 0 380
    Wait-Log $err '^\[rustshell:gpui:event\] settings close$' 3 5
    $round.settings_close_events = Get-EventCount $err '^\[rustshell:gpui:event\] settings close$'
    Require-Check "${prefix}_all_three_modal_sessions_closed_normally" ($round.settings_close_events -eq 3)

    [RustShellGpuiNative]::ClickAt($wr.R - 32, $wr.T + 32)
    if (-not $p.WaitForExit(5000)) { throw 'Own GPUI process did not exit after real custom close-button click.' }
    $p.Refresh()
    $round.exit_code = $p.ExitCode
    Wait-Until { -not (Get-Process -Id $p.Id -ErrorAction SilentlyContinue) } 4 'round GPUI process gone'
    Start-Sleep -Milliseconds 350
    $childGone = $null -eq (Get-Process -Id $round.child_pid -ErrorAction SilentlyContinue)
    $round.child_gone = $childGone
    $round.stdout_bytes = (Get-Item $out).Length
    $round.stderr_bytes = (Get-Item $err).Length
    Require-Check "${prefix}_custom_close_button_exits_zero_and_reaps_fixture" ($round.exit_code -eq 0 -and $childGone)
    $round.trace_lines = @(Get-GpuiTraces $err)
    $result.logs["round$Number"] = $round.trace_lines
    $result.rounds = @($result.rounds) + @($round)
}

try {
    Invoke-EditorialRound 1
    Invoke-EditorialRound 2
    $result.status = 'ok'
    $result.passed = $true
} catch {
    $result.status = 'failed'
    $result.passed = $false
    $result.error = $_.Exception.Message
    $result.error_position = $_.InvocationInfo.PositionMessage
    $cleanupIndex = 0
    foreach ($running in @($script:running)) {
        try {
            if (-not $running.HasExited) {
                $running.Refresh()
                if (-not $running.HasExited -and $running.MainWindowHandle -ne [IntPtr]::Zero) { [void](Stop-Gpui $running) }
            }
        } catch { $result["cleanup_error_$cleanupIndex"] = $_.Exception.Message }
        $cleanupIndex++
    }
} finally {
    $result.completed_at = [DateTimeOffset]::Now.ToString('o')
    $result.screenshot_hashes = [ordered]@{}
    foreach ($shot in $result.screenshots.Values) {
        if (Test-Path -LiteralPath $shot) {
            $bytes = [IO.File]::ReadAllBytes($shot)
            $hash = [Security.Cryptography.SHA256]::HashData($bytes)
            $result.screenshot_hashes[[IO.Path]::GetFileName($shot)] = [ordered]@{ bytes = $bytes.Length; sha256 = [Convert]::ToHexString($hash) }
        }
    }
    $json = $result | ConvertTo-Json -Depth 18
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($json + "`n"), $utf8)
    $errorText = if ($result.passed) { '' } else { $result['error'] }
    Write-Output ("gpui editorial smoke status={0} passed={1} checks={2} error={3}" -f $result.status, $result.passed, $result.checks.Count, $errorText)
}
if (-not $result.passed) { exit 1 }

