param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-gpui.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\gpui-chrome-trial')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$ownedNames = @(
    'settings.json', 'gpui-sample.ps1', 'gpui-input-ack.txt', 'gpui-stdout-1.txt', 'gpui-stderr-1.txt',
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
    '[Console]::WriteLine("RustShell GPUI / native terminal sample")',
    '[Console]::WriteLine("abcdefghijklmnopqrstuvwxyz 0123456789")',
    '[Console]::WriteLine()',
    'foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m        " + $esc + "[0m  ") }',
    '[Console]::WriteLine()',
    '[Console]::WriteLine()',
    '$ack = Join-Path $PSScriptRoot "gpui-input-ack.txt"',
    '$line = [Console]::ReadLine()',
    'if ($line -eq "gpuipass") { [IO.File]::WriteAllText($ack, $line) }',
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

$script:activeHwnd = [IntPtr]::Zero
$script:running = [Collections.Generic.List[object]]::new()
$result.method = 'RustShell GPUI release + isolated real pwsh fixture + native SendInput, mouse and PrintWindow; two independent rounds after the SpaceX-inspired redesign'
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
function Get-RegionColors([string]$Path, [int]$X, [int]$Y, [int]$Width, [int]$Height, [string[]]$Colors) {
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
        for ($yy = $Y; $yy -lt [Math]::Min($Y + $Height, $bitmap.Height); $yy++) {
            for ($xx = $X; $xx -lt [Math]::Min($X + $Width, $bitmap.Width); $xx++) {
                $pixel = $bitmap.GetPixel($xx, $yy)
                $key = "$($pixel.R),$($pixel.G),$($pixel.B)"
                if ($targets.ContainsKey($key)) { $counts[$targets[$key]]++ }
            }
        }
        return [pscustomobject]@{ width = $Width; height = $Height; colors = $counts }
    } finally { $bitmap.Dispose() }
}
function Invoke-SpaceXRound([int]$Number) {
    $prefix = "r$Number"
    $round = [ordered]@{}
    $result['rounds'] = @($result['rounds']) + @($round)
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
    Require-Check "${prefix}_gpui_starts_real_pty_child" (
        (Get-EventCount $err '^\[rustshell:gpui\] started profile=gpui-sample program=.* pid=\d+ size=80x24$') -eq 1)
    $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p.Id)" | Where-Object { $_.Name -like 'pwsh*' })
    Require-Check "${prefix}_single_fixture_child" ($children.Count -eq 1)
    $round.child_pid = if ($children.Count -eq 1) { [int]$children[0].ProcessId } else { $null }

    $wr0 = Get-ShellRect
    $client0 = Get-ShellClientRect
    $round.baseline_rect = [ordered]@{ x = $wr0.L; y = $wr0.T; width = $wr0.R - $wr0.L; height = $wr0.B - $wr0.T }
    $round.baseline_client = [ordered]@{ x = $client0.L; y = $client0.T; width = $client0.R - $client0.L; height = $client0.B - $client0.T }
    $baseline = Save-WindowShot $h "$prefix-01-terminal-black-editorial-chrome.png"
    $result.screenshots["${prefix}-baseline-printwindow"] = $baseline
    $round.baseline_pixels = Get-ImageColors $baseline @(
        '#000000', '#0a0a0a', '#3a3a3f', '#ffffff', '#f0f0fa', '#e06c75', '#98c379', '#e5c07b', '#61afef', '#c678dd', '#56b6c2', '#111821', '#223041', '#101720', '#6cc7ff'
    )
    Require-Check "${prefix}_terminal_renders_text_and_six_ansi_colors" (
        $round.baseline_pixels.colors['#000000'] -gt 500000 -and
        $round.baseline_pixels.colors['#f0f0fa'] -gt 500 -and
        @('#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2' | Where-Object { $round.baseline_pixels.colors[$_] -gt 1000 }).Count -eq 6)
    Require-Check "${prefix}_old_colored_chrome_is_gone" (
        $round.baseline_pixels.colors['#111821'] -eq 0 -and
        $round.baseline_pixels.colors['#223041'] -eq 0 -and
        $round.baseline_pixels.colors['#101720'] -eq 0 -and
        $round.baseline_pixels.colors['#6cc7ff'] -eq 0)
    $round.baseline_top_region = Get-RegionColors $baseline 0 0 $round.baseline_rect.width 64 @('#000000','#0a0a0a','#3a3a3f','#ffffff','#f0f0fa','#111821','#223041')
    $round.baseline_body_region = Get-RegionColors $baseline 24 80 800 100 @('#000000','#ffffff','#f0f0fa')
    Require-Check "${prefix}_black_heading_band_uses_white_and_cool_type_with_hairline" (
        $round.baseline_top_region.colors['#000000'] -gt 45000 -and
        $round.baseline_top_region.colors['#ffffff'] -gt 800 -and
        $round.baseline_top_region.colors['#f0f0fa'] -gt 100 -and
        $round.baseline_top_region.colors['#3a3a3f'] -gt 50 -and
        $round.baseline_top_region.colors['#0a0a0a'] -lt 100)

    $onscreen = Save-OnScreenWindowShot $h "$prefix-01a-terminal-onscreen.png"
    $result.screenshots["${prefix}-baseline-onscreen"] = $onscreen
    $screen = [Drawing.Bitmap]::new($onscreen)
    try {
        $samples = [ordered]@{}
        foreach ($point in @(@(500,0),@(500,4),@(500,20),@(500,38),@(500,60),@(500,62),@(500,63),@(500,64),@(500,72))) {
            $samples["$($point[0]),$($point[1])"] = Get-RgbHex $screen.GetPixel($point[0], $point[1])
        }
        $round.onscreen_samples = $samples
        $top = $screen.GetPixel(500, 0)
        Require-Check "${prefix}_actual_top_row_has_no_light_caption" ($top.R -lt 128 -and $top.G -lt 128 -and $top.B -lt 128)
    } finally { $screen.Dispose() }

    Wait-Until { [RustShellGpuiNative]::GetForegroundWindow() -eq $h } 2 'new GPUI window foreground'
    $round.foreground_without_internal_click = ([RustShellGpuiNative]::GetForegroundWindow() -eq $h)
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 520
    Wait-Log $err '^\[rustshell:gpui:event\] settings open rows=10$' 1 5
    $hotkeyShot = Save-WindowShot $h "$prefix-02-settings-open-by-hotkey.png"
    $result.screenshots["${prefix}-hotkey-open"] = $hotkeyShot
    Require-Check "${prefix}_hotkey_opens_settings_without_content_focus" ((Get-EventCount $err 'settings open rows=10') -eq 1)
    $round.modal_pixels = Get-ImageColors $hotkeyShot @('#000000','#0a0a0a','#f0f0fa','#ffffff','#3a3a3f','#101720','#141d28','#1b2c3e')
    Require-Check "${prefix}_flat_monochrome_settings_modal_is_visible" (
        $round.modal_pixels.colors['#0a0a0a'] -gt 100000 -and
        $round.modal_pixels.colors['#f0f0fa'] -gt 5000 -and
        $round.modal_pixels.colors['#ffffff'] -gt 500 -and
        $round.modal_pixels.colors['#101720'] -eq 0 -and
        $round.modal_pixels.colors['#141d28'] -eq 0 -and
        $round.modal_pixels.colors['#1b2c3e'] -eq 0)
    $adjustEventsBefore = Get-EventCount $err '^\[rustshell:gpui:event\] settings adjust '
    Tap-Shell 0x27 $true 520
    $adjustDeadline = (Get-Date).AddSeconds(1.6)
    while ((Get-EventCount $err '^\[rustshell:gpui:event\] settings adjust ') -le $adjustEventsBefore -and (Get-Date) -lt $adjustDeadline) {
        Start-Sleep -Milliseconds 100
    }
    if ((Get-EventCount $err '^\[rustshell:gpui:event\] settings adjust ') -le $adjustEventsBefore) {
        # A transient desktop focus loss can swallow system input before GPUI sees it.
        # Retry only when the real trace proves that no adjustment occurred.
        Focus-Shell
        Tap-Shell 0x27 $true 520
    }
    $expectedFont = 15 + $Number
    $fontPattern = '^\[rustshell:gpui:event\] settings adjust row=0 label=字号 value=' + $expectedFont + ' pt saved=true$'
    Wait-Log $err $fontPattern 1 5
    $state = Get-SettingsState
    $round.font_size_after_hotkey_open_right = $state.appearance.font_size
    Require-Check "${prefix}_hotkey_opened_modal_receives_keyboard_and_persists" ([Math]::Abs([double]$state.appearance.font_size - $expectedFont) -lt 0.0001)
    $result.screenshots["${prefix}-font-adjusted"] = Save-WindowShot $h "$prefix-04-settings-font-adjusted.png"
    Tap-Shell 0x1B
    Wait-Log $err '^\[rustshell:gpui:event\] settings close$' 1 5

    $settingsX = ($client0.R - $client0.L) - 256
    Click-ShellAt $settingsX 32
    $round.settings_click_hit_test = [RustShellGpuiNative]::HitTest($h, $client0.L + $settingsX, $client0.T + 32)
    Start-Sleep -Milliseconds 300
    Wait-Log $err '^\[rustshell:gpui:event\] settings open rows=10$' 2 5
    $mouseOpen = Save-WindowShot $h "$prefix-03-settings-open-by-mouse.png"
    $result.screenshots["${prefix}-mouse-open"] = $mouseOpen
    Require-Check "${prefix}_titlebar_outlined_settings_button_opens_real_modal" (
        (Get-EventCount $err 'settings open rows=10') -eq 2 -and $round.settings_click_hit_test -eq 1)
    Focus-Shell
    $result.screenshots["${prefix}-settings-open-by-mouse-onscreen"] = Save-OnScreenWindowShot $h "$prefix-03a-settings-open-by-mouse-onscreen.png"
    Tap-Shell 0x1B
    Wait-Log $err '^\[rustshell:gpui:event\] settings close$' 2 5

    Click-ShellFromRight 83 32
    $round.max_click_hit_test = $script:lastHitTest
    Wait-Until { [RustShellGpuiNative]::IsZoomed($h) } 2.5 'native maximize from titlebar button'
    Start-Sleep -Milliseconds 480
    $round.maximized = [RustShellGpuiNative]::IsZoomed($h)
    Require-Check "${prefix}_titlebar_maximize_button_maximizes_real_window" ($round.maximized -and $round.max_click_hit_test -eq 1)
    $result.screenshots["${prefix}-maximized"] = Save-WindowShot $h "$prefix-05-window-maximized.png"
    $maxRect = Get-ShellRect
    $maxClient = Get-ShellClientRect
    $round.maximized_rect = [ordered]@{ x = $maxRect.L; y = $maxRect.T; width = $maxRect.R - $maxRect.L; height = $maxRect.B - $maxRect.T }
    $round.maximized_client_rect = [ordered]@{ x = $maxClient.L; y = $maxClient.T; width = $maxClient.R - $maxClient.L; height = $maxClient.B - $maxClient.T }
    $result.screenshots["${prefix}-maximized-onscreen"] = Save-OnScreenWindowShot $h "$prefix-05a-maximized-onscreen.png"
    Click-ShellFromRight 83 32
    $round.restore_click_hit_test = $script:lastHitTest
    Wait-Until { -not [RustShellGpuiNative]::IsZoomed($h) } 2.5 'native restore from titlebar button'
    Start-Sleep -Milliseconds 480
    $round.restored_after_maximize = (-not [RustShellGpuiNative]::IsZoomed($h))
    $restoredRect = Get-ShellRect
    $round.restored_rect = [ordered]@{ x = $restoredRect.L; y = $restoredRect.T; width = $restoredRect.R - $restoredRect.L; height = $restoredRect.B - $restoredRect.T }
    Require-Check "${prefix}_maximize_button_toggles_back_to_same_normal_bounds" (
        $round.restored_after_maximize -and
        $restoredRect.L -eq $wr0.L -and $restoredRect.T -eq $wr0.T -and
        ($restoredRect.R - $restoredRect.L) -eq ($wr0.R - $wr0.L) -and ($restoredRect.B - $restoredRect.T) -eq ($wr0.B - $wr0.T))
    $result.screenshots["${prefix}-restored-from-maximize"] = Save-WindowShot $h "$prefix-06-window-restored.png"

    Click-ShellFromRight 125 32
    $round.minimize_click_hit_test = $script:lastHitTest
    Wait-Until { [RustShellGpuiNative]::IsIconic($h) } 2.5 'native minimize from titlebar button'
    $round.minimized = [RustShellGpuiNative]::IsIconic($h)
    Require-Check "${prefix}_titlebar_minimize_button_minimizes_real_window" $round.minimized
    [void][RustShellGpuiNative]::ShowWindow($h, 9)
    Wait-Until { -not [RustShellGpuiNative]::IsIconic($h) } 2.5 'window restored for further interaction'
    Start-Sleep -Milliseconds 320
    Focus-Shell
    $restoredShot = Save-WindowShot $h "$prefix-07-window-restored-from-minimize.png"
    $result.screenshots["${prefix}-restored-from-minimize"] = $restoredShot
    $round.restored_pixels = Get-RegionColors $restoredShot 0 0 $round.baseline_rect.width 64 @('#000000','#0a0a0a','#3a3a3f','#ffffff','#f0f0fa','#111821')
    Require-Check "${prefix}_minimized_window_restores_and_repaints_monochrome_chrome" (
        $round.restored_pixels.colors['#000000'] -gt 45000 -and
        $round.restored_pixels.colors['#ffffff'] -gt 800 -and
        $round.restored_pixels.colors['#111821'] -eq 0)

    Click-ShellAt $settingsX 32
    Start-Sleep -Milliseconds 300
    Wait-Log $err '^\[rustshell:gpui:event\] settings open rows=10$' 3 5
    Require-Check "${prefix}_settings_mouse_button_works_after_windows_restore" ((Get-EventCount $err 'settings open rows=10') -eq 3)
    $result.screenshots["${prefix}-mouse-open-after-restore"] = Save-WindowShot $h "$prefix-08-settings-after-restore.png"
    Tap-Shell 0x1B
    Wait-Log $err '^\[rustshell:gpui:event\] settings close$' 3 5
    $result.screenshots["${prefix}-after-settings-close"] = Save-WindowShot $h "$prefix-09-terminal-after-close.png"

    $round.settings_open_events = Get-EventCount $err '^\[rustshell:gpui:event\] settings open rows=10$'
    $round.settings_close_events = Get-EventCount $err '^\[rustshell:gpui:event\] settings close$'
    Require-Check "${prefix}_each_of_three_opens_closed_cleanly" ($round.settings_open_events -eq 3 -and $round.settings_close_events -eq 3)
    Click-ShellFromRight 41 32
    if (-not $p.WaitForExit(5000)) { throw 'Own GPUI child did not exit after real close-button click.' }
    $p.Refresh()
    $round.exit_code = $p.ExitCode
    Wait-Until { -not (Get-Process -Id $p.Id -ErrorAction SilentlyContinue) } 4 'round GPUI process gone'
    Start-Sleep -Milliseconds 400
    $childGone = $null -eq (Get-Process -Id $round.child_pid -ErrorAction SilentlyContinue)
    $round.child_gone = $childGone
    Require-Check "${prefix}_close_button_exits_zero_and_reaps_fixture" ($round.exit_code -eq 0 -and $childGone)
    $round.stdout_bytes = (Get-Item $out).Length
    $round.trace_lines = @(Get-GpuiTraces $err)
    $result['logs']["round$Number"] = $round.trace_lines
}

try {
    Invoke-SpaceXRound 1
    Invoke-SpaceXRound 2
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
    $json = $result | ConvertTo-Json -Depth 16
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($json + "`n"), $utf8)
    $errorText = if ($result.passed) { '' } else { $result['error'] }
    Write-Output ("gpui spacex smoke status={0} passed={1} checks={2} error={3}" -f $result.status, $result.passed, $result.checks.Count, $errorText)
}
if (-not $result.passed) { exit 1 }
