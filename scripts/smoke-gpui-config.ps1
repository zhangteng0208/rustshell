param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-gpui.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\gpui-config-smoke')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null

# Native SendInput / PrintWindow helpers shared with the alpha.6 GUI harness.
# Input is sent only to the owned foreground process created below.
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
    public static bool DragFrom(int x, int y, int dx, int dy, int steps)
    {
        if (steps <= 0) throw new ArgumentOutOfRangeException("steps");
        POINT previous;
        if (!GetCursorPos(out previous)) throw new InvalidOperationException("GetCursorPos failed before drag");
        bool buttonDown = false;
        try
        {
            if (!SetCursorPos(x - 18, y)) throw new InvalidOperationException("SetCursorPos approach failed");
            Thread.Sleep(160);
            if (!SetCursorPos(x, y)) throw new InvalidOperationException("SetCursorPos start failed");
            Thread.Sleep(220);
            mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
            buttonDown = true;
            Thread.Sleep(220);
            for (int i = 1; i <= steps; i++)
            {
                int px = (int)Math.Round(x + dx * (double)i / steps);
                int py = (int)Math.Round(y + dy * (double)i / steps);
                if (!SetCursorPos(px, py)) throw new InvalidOperationException("SetCursorPos move failed");
                Thread.Sleep(42);
            }
            Thread.Sleep(220);
            mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
            buttonDown = false;
            Thread.Sleep(380);
            return true;
        }
        finally
        {
            if (buttonDown) mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
            SetCursorPos(previous.X, previous.Y);
        }
    }
    public static void DoubleClickAt(int x, int y)
    {
        POINT previous;
        if (!GetCursorPos(out previous)) throw new InvalidOperationException("GetCursorPos failed before double click");
        try
        {
            if (!SetCursorPos(x - 12, y - 4) || !SetCursorPos(x, y)) throw new InvalidOperationException("SetCursorPos failed for double click");
            Thread.Sleep(180);
            mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(42);
            mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(78);
            mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(42);
            mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(360);
        }
        finally { SetCursorPos(previous.X, previous.Y); }
    }
}
'@
Add-Type -AssemblyName System.Windows.Forms

function Get-WindowRect {
    param([IntPtr]$Handle)
    $rect = New-Object RustShellGpuiNative+RECT
    if (-not [RustShellGpuiNative]::GetWindowRect($Handle, [ref]$rect)) { throw "GetWindowRect failed for $Handle" }
    return [ordered]@{ Left = [int]$rect.L; Top = [int]$rect.T; Right = [int]$rect.R; Bottom = [int]$rect.B; Width = [int]($rect.R - $rect.L); Height = [int]($rect.B - $rect.T) }
}

function Get-Log {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    return (Read-SharedText $Path)
}

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try {
        $reader = [IO.StreamReader]::new($stream, [Text.UTF8Encoding]::new($false), $false)
        try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}

function Wait-Until([int]$TimeoutMs, [scriptblock]$Condition) {
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    do {
        try { if (& $Condition) { return $true } } catch { }
        Start-Sleep -Milliseconds 65
    } while ([DateTime]::UtcNow -lt $deadline)
    return $false
}

function Save-WindowShot([IntPtr]$Handle, [string]$OutDir, [string]$FileName) {
    $wr = [RustShellGpuiNative+RECT]::new()
    if (-not [RustShellGpuiNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed for screenshot.' }
    $actualWidth = $wr.R - $wr.L
    $actualHeight = $wr.B - $wr.T
    $bitmap = [Drawing.Bitmap]::new($actualWidth, $actualHeight)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellGpuiNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save((Join-Path $OutDir $FileName), [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

function Get-SharedDigest([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

function Require-Check([string]$Name, [bool]$Value, [string]$Detail) {
    $script:result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name ($Detail)" }
}

function Start-Gpui([string]$Executable, [string]$OutDir, [string]$ConfigPath, [string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $Executable -ArgumentList @('--config', ('"' + $ConfigPath + '"')) -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    $script:appProcess = $p
    return Wait-Until 15000 {
        $p.Refresh()
        return (-not $p.HasExited -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -like '*RustShell GPUI*')
    }
}
function Stop-Gpui {
    $p = $script:appProcess
    $p.Refresh()
    if ($p.HasExited) { return $p.ExitCode }
    $closed = $false
    Start-Sleep -Milliseconds 180
    for ($attempt = 0; $attempt -lt 6 -and -not $closed; $attempt++) {
        $p.Refresh()
        if ($p.HasExited) { $closed = $true; break }
        if ($attempt % 2 -eq 0) {
            if (-not $p.CloseMainWindow()) { throw 'Could not request the owned GPUI window to close.' }
        } else {
            if (-not [RustShellGpuiNative]::PostMessage($p.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Could not post WM_CLOSE to GPUI.' }
        }
        $closed = $p.WaitForExit(3500)
        if (-not $closed) { Start-Sleep -Milliseconds 250 }
    }
    if (-not $closed) { throw 'GPUI did not exit normally after WM_CLOSE.' }
    return $p.ExitCode
}

# Real-window configuration regression. Everything is confined to this
# process pair, a caller-owned result directory, and an explicit --config.
$ErrorActionPreference = 'Stop'
$script:appProcess = $null
$script:openedEditor = $null
$startedAt = (Get-Date).ToString('o')
$configPath = Join-Path $outDir 'config.toml'
$stdout1 = Join-Path $outDir 'stdout-1.txt'
$stderr1 = Join-Path $outDir 'stderr-1.txt'
$stdout2 = Join-Path $outDir 'stdout-2.txt'
$stderr2 = Join-Path $outDir 'stderr-2.txt'
$ackPath = Join-Path $outDir 'alive-while-invalid.txt'
$script:result = [ordered]@{
    schema = 1
    name = 'rustshell-gpui-config-file-smoke'
    started_at = $startedAt
    executable = $exe
    executable_bytes = (Get-Item -LiteralPath $exe).Length
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    isolated_config = $configPath
    input_method = 'Real owned-window SendInput shortcuts plus terminal clipboard paste; external file edits on disk; isolated TOML and --config only'
    checks = [ordered]@{}
    observations = [ordered]@{}
    screenshots = @()
    status = 'running'
    passed = $false
    finished_at = $null
}

function Get-TraceCount([string]$Path, [string]$Pattern) {
    return ([regex]::Matches((Get-Log $Path), $Pattern)).Count
}
function Wait-Trace([string]$Path, [string]$Pattern, [int]$Minimum, [int]$TimeoutMs = 8000) {
    return Wait-Until $TimeoutMs { (Get-TraceCount $Path $Pattern) -ge $Minimum }
}
function Set-Fixture([string]$From, [string]$To) {
    $text = Read-SharedText $configPath
    if (-not $text.Contains($From)) { throw "Fixture edit did not find [$From] in $configPath" }
    [IO.File]::WriteAllText($configPath, $text.Replace($From, $To), $utf8)
}
function Measure-Color([string]$Image, [string]$Hex) {
    $bitmap = [Drawing.Bitmap]::new($Image)
    $expected = [Drawing.ColorTranslator]::FromHtml($Hex).ToArgb()
    $count = 0
    $sampled = 0
    try {
        for ($y = 0; $y -lt $bitmap.Height; $y += 2) {
            for ($x = 0; $x -lt $bitmap.Width; $x += 2) {
                if ($bitmap.GetPixel($x, $y).ToArgb() -eq $expected) { $count++ }
                $sampled++
            }
        }
    } finally { $bitmap.Dispose() }
    return [ordered]@{ rgb = $Hex; sampled_pixels = $sampled; matching_pixels = $count }
}
function Measure-ConfigGlyph([string]$Image, [int]$Left = 868, [int]$Right = 902) {
    # The first title-bar capture is 1136 px wide. These interior rectangles
    # exclude the capsule borders and isolate each white vector glyph.
    $bitmap = [Drawing.Bitmap]::new($Image)
    $nonzero = 0; $bright = 0; $white = 0; $neutral = $true
    $minX = 1136; $minY = 729; $maxX = -1; $maxY = -1
    try {
        for ($y = 20; $y -lt 47; $y++) {
            for ($x = $Left; $x -lt $Right; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                if ([Math]::Min($pixel.R, [Math]::Min($pixel.G, $pixel.B)) -gt 0) {
                    $nonzero++
                    if ([Math]::Min($pixel.R, [Math]::Min($pixel.G, $pixel.B)) -ge 128) { $bright++ }
                    if ($pixel.R -eq 255 -and $pixel.G -eq 255 -and $pixel.B -eq 255) { $white++ }
                    if ($pixel.R -ne $pixel.G -or $pixel.G -ne $pixel.B) { $neutral = $false }
                    $minX = [Math]::Min($minX, $x); $maxX = [Math]::Max($maxX, $x)
                    $minY = [Math]::Min($minY, $y); $maxY = [Math]::Max($maxY, $y)
                }
            }
        }
    } finally { $bitmap.Dispose() }
    return [ordered]@{ nonzero_pixels = $nonzero; bright_pixels = $bright; pure_white_pixels = $white; all_neutral = $neutral; bounds = @($minX, $minY, $maxX, $maxY) }
}
function Save-HoverShot([string]$Name) {
    # GPUI paints its native tooltip as a separate overlay. PrintWindow omits
    # it, so capture the visible pixels of this owned window from the desktop.
    $p = $script:appProcess; $p.Refresh()
    if ([RustShellGpuiNative]::IsIconic($p.MainWindowHandle)) { [void][RustShellGpuiNative]::ShowWindow($p.MainWindowHandle, 9); Start-Sleep -Milliseconds 450 }
    $wr = [RustShellGpuiNative+RECT]::new()
    if (-not [RustShellGpuiNative]::GetWindowRect($p.MainWindowHandle, [ref]$wr)) { throw 'GetWindowRect failed for hover capture.' }
    $w = [int]($wr.R - $wr.L); $h = [int]($wr.B - $wr.T)
    $bitmap = [Drawing.Bitmap]::new($w, $h)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $path = Join-Path $outDir $Name
    try {
        $graphics.CopyFromScreen([int]$wr.L, [int]$wr.T, 0, 0, [Drawing.Size]::new($w, $h))
        $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
    $bytes = (Get-Item -LiteralPath $path).Length
    Require-Check ("capture_bytes_" + $Name) ($bytes -gt 15000) "bytes=$bytes"
    $script:result.screenshots += [ordered]@{ file = $Name; bytes = $bytes; sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }
    return $path
}
function Save-ConfigShot([string]$Name) {
    $p = $script:appProcess
    $p.Refresh()
    Require-Check ("capture_" + $Name) (-not $p.HasExited -and $p.MainWindowHandle -ne [IntPtr]::Zero) 'owned app must be alive'
    $path = Join-Path $outDir $Name
    $bytes = 0
    for ($attempt = 0; $attempt -lt 6 -and $bytes -le 15000; $attempt++) {
        # The desktop is shared. Restore our owned window if outside input
        # minimized it; minimized HWNDs yield an empty, tiny PrintWindow frame.
        if ([RustShellGpuiNative]::IsIconic($p.MainWindowHandle)) {
            [void][RustShellGpuiNative]::ShowWindow($p.MainWindowHandle, 9)
            Start-Sleep -Milliseconds 450
        }
        [void][RustShellGpuiNative]::Focus($p.MainWindowHandle)
        Start-Sleep -Milliseconds 280
        Save-WindowShot -Handle $p.MainWindowHandle -OutDir $outDir -FileName $Name
        $bytes = (Get-Item -LiteralPath $path).Length
    }
    Require-Check ("capture_bytes_" + $Name) ($bytes -gt 2000) "bytes=$bytes"
    $script:result.screenshots += [ordered]@{ file = $Name; bytes = $bytes; sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }
    return $path
}
function Send-TerminalCommand([IntPtr]$Handle, [string]$Command, [string]$Ack, [string]$Token) {
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        if (-not [RustShellGpuiNative]::Focus($Handle)) { throw 'Owned terminal did not receive foreground focus.' }
        Set-Clipboard -Value $Command
        Start-Sleep -Milliseconds 130
        [RustShellGpuiNative]::Chord(0x11, 0x56)
        Start-Sleep -Milliseconds 180
        [RustShellGpuiNative]::Tap(0x0D, $false)
        if (Wait-Until 5000 { (Test-Path -LiteralPath $Ack) -and ([IO.File]::ReadAllText($Ack) -eq $Token) }) { return $true }
        if ($attempt -eq 1) {
            [RustShellGpuiNative]::Chord(0x11, 0x43)
            Start-Sleep -Milliseconds 250
        }
    }
    return $false
}
function Close-Owned([string]$Label) {
    $p = $script:appProcess
    if ($null -eq $p) { return }
    $exit = Stop-Gpui
    $script:appProcess = $null
    Require-Check "${Label}_normal_exit_zero" ($exit -eq 0) "exit=$exit"
    return [ordered]@{ exit_code = $exit; stderr_sha256 = Get-SharedDigest (Join-Path $outDir "stderr-$Label.txt") }
}

$savedClipboard = $null
$clipboardSaved = $false
$exitFromFailure = $false
try {
    foreach ($name in @('config.toml', 'result.json', 'stdout-1.txt', 'stderr-1.txt', 'stdout-2.txt', 'stderr-2.txt', 'alive-while-invalid.txt')) {
        $candidate = Join-Path $outDir $name
        if (Test-Path -LiteralPath $candidate) { Remove-Item -LiteralPath $candidate -Force }
    }
    Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File | Remove-Item -Force
    Require-Check 'starts_without_existing_config' (-not (Test-Path -LiteralPath $configPath)) 'isolated target must begin with no TOML'
    $launched = Start-Gpui $exe $outDir $configPath $stdout1 $stderr1
    Require-Check 'first_launch_window' $launched 'owned app should create a titled GPUI window'
    $p = $script:appProcess
    $p.Refresh()
    $handle = $p.MainWindowHandle
    Require-Check 'towards_toml_first_run_creates_file' (Wait-Until 5000 { (Test-Path -LiteralPath $configPath) -and ((Get-Item -LiteralPath $configPath).Length -gt 500) }) 'default TOML should be materialized once'
    $created = Read-SharedText $configPath
    $checks = [ordered]@{
        header_and_sections = ($created.StartsWith('# RustShell 配置文件') -and $created.Contains('[appearance]') -and $created.Contains('[appearance.theme]') -and $created.Contains('[terminal]') -and $created.Contains('[starship]') -and $created.Contains('[[profiles]]'))
        typed_toml_not_json = ($created -match '(?m)^version = 1\r?$' -and -not $created.TrimStart().StartsWith('{'))
        defaults_present = ($created.Contains('font_size = 15.0') -and $created.Contains('background = "#000000"') -and $created.Contains('cursor_blink = false'))
        clean_float_spelling = ($created -match '(?m)^line_height = 1\.34\r?$' -and -not $created.Contains('1.340000033378601'))
        chinese_comments_complete = (@($created -split "\r?\n" | Where-Object { $_.Trim().StartsWith('#') -and $_.Trim() -ne '#' -and $_ -notmatch '[\u4e00-\u9fff]' }).Count -eq 0 -and @($created -split "\r?\n" | Where-Object { $_.Trim().StartsWith('#') -and $_.Trim() -ne '#' }).Count -ge 35)
        chinese_field_guidance = ($created.Contains('# 终端字号（逻辑像素）。') -and $created.Contains('# 默认终端配置的 `id`；') -and $created.Contains('# 要启动的可执行文件路径，支持 `%变量名%` 环境变量引用。'))
        no_legacy_english_guide = (-not $created.Contains('# RustShell configuration') -and -not $created.Contains('# Edit this file and save.'))
    }
    foreach ($key in $checks.Keys) { Require-Check ("created_" + $key) $checks[$key] 'generated starter must be complete TOML' }
    [void](Wait-Until 5000 {
        $script:initialLog = Get-Log $stderr1
        $script:initialLog -match '\[rustshell:gpui\] layout cols='
    })
    $initialLog = [string]$script:initialLog
    $initialNotice = [regex]::Match($initialLog, '\[rustshell:gpui\] layout cols=(\d+) rows=(\d+) cell_width=([\d.]+) line_height=([\d.]+)')
    Require-Check 'initial_layout_observed' $initialNotice.Success 'real frame must report its terminal geometry'
    $initialWidth = [double]$initialNotice.Groups[3].Value
    $script:result.observations.initial_layout = [ordered]@{ cols = [int]$initialNotice.Groups[1].Value; rows = [int]$initialNotice.Groups[2].Value; cell_width = $initialWidth; line_height = [double]$initialNotice.Groups[4].Value }
    $shot = Save-ConfigShot '01-created-default.png'
    $configGlyph = Measure-ConfigGlyph $shot
    $updateGlyph = Measure-ConfigGlyph $shot 925 952
    $script:result.observations.config_button = [ordered]@{ kind = 'embedded SVG sliders'; label_text = $false; pixels = $configGlyph }
    $script:result.observations.update_button = [ordered]@{ kind = 'embedded SVG circular refresh arrows'; label_text = $false; pixels = $updateGlyph }
    Require-Check 'config_button_is_icon_only_three_sliders' ($configGlyph.nonzero_pixels -ge 180 -and $configGlyph.bright_pixels -ge 140 -and $configGlyph.pure_white_pixels -ge 20 -and $configGlyph.all_neutral -and $configGlyph.bounds[0] -ge 865 -and $configGlyph.bounds[2] -le 905) "glyph=$($configGlyph | ConvertTo-Json -Compress)"
    Require-Check 'update_button_is_icon_only_circular_arrows' ($updateGlyph.nonzero_pixels -ge 150 -and $updateGlyph.bright_pixels -ge 110 -and $updateGlyph.pure_white_pixels -ge 20 -and $updateGlyph.all_neutral -and $updateGlyph.bounds[0] -ge 925 -and $updateGlyph.bounds[2] -le 953) "glyph=$($updateGlyph | ConvertTo-Json -Compress)"
    # Hover each real title-bar button and capture its native GPUI tooltip.
    Require-Check 'titlebar_hover_focus' ([RustShellGpuiNative]::Focus($handle)) 'owned window must have foreground focus for real hover'
    $idleWhite = (Measure-Color $shot '#ffffff').matching_pixels
    $clientRect = [RustShellGpuiNative]::GetClientScreenRect($handle)
    $hoverX = [int]($clientRect.R - 256); $hoverY = [int]($clientRect.T + 36)
    [System.Windows.Forms.Cursor]::Position = [Drawing.Point]::new($hoverX - 12, $hoverY + 5)
    Start-Sleep -Milliseconds 140
    [System.Windows.Forms.Cursor]::Position = [Drawing.Point]::new($hoverX, $hoverY)
    Start-Sleep -Milliseconds 1250
    $settingsHover = Save-HoverShot '07-settings-hover.png'
    $settingsWhite = (Measure-Color $settingsHover '#ffffff').matching_pixels
    Require-Check 'settings_hover_reveals_white_tooltip' ($settingsWhite -gt ($idleWhite + 1400)) "idleWhite=$idleWhite hoverWhite=$settingsWhite"
    $hoverX = [int]($clientRect.R - 196)
    [System.Windows.Forms.Cursor]::Position = [Drawing.Point]::new($hoverX - 10, $hoverY)
    Start-Sleep -Milliseconds 1250
    $updateHover = Save-HoverShot '08-update-hover.png'
    $updateWhite = (Measure-Color $updateHover '#ffffff').matching_pixels
    Require-Check 'update_hover_reveals_white_tooltip' ($updateWhite -gt ($idleWhite + 1400)) "idleWhite=$idleWhite hoverWhite=$updateWhite"
    [System.Windows.Forms.Cursor]::Position = [Drawing.Point]::new([int]$clientRect.L + 400, [int]$clientRect.T + 250)
    Start-Sleep -Milliseconds 700
    $afterHover = Save-HoverShot '09-hover-dismissed.png'
    $dismissedWhite = (Measure-Color $afterHover '#ffffff').matching_pixels
    Require-Check 'hover_tooltip_dismisses_when_pointer_leaves' ($dismissedWhite -lt ($idleWhite + 1400)) "idleWhite=$idleWhite dismissedWhite=$dismissedWhite"
    $script:result.observations.tooltips = [ordered]@{ idle_white_sampled = $idleWhite; settings_hover_white_sampled = $settingsWhite; update_hover_white_sampled = $updateWhite; dismissed_white_sampled = $dismissedWhite; expected_settings = '设置 / 打开 config.toml，修改外观、终端和 Starship；保存后自动应用 / Ctrl + ,'; expected_update_idle = '检查更新 / 从 GitHub Releases 检查新版本' }
    $black = Measure-Color $shot '#000000'
    $blue = Measure-Color $shot '#123456'
    $orange = Measure-Color $shot '#fe7715'
    Require-Check 'initial_default_black_canvas' ($black.matching_pixels -gt 20000 -and $blue.matching_pixels -lt 100) "black=$($black.matching_pixels) blue=$($blue.matching_pixels)"
    $initialBlackCount = $black.matching_pixels
    $script:result.observations.initial_palette = [ordered]@{ black = $black; target_blue = $blue; error_orange = $orange }

    # A valid hand edit is applied by the live watcher, without any app-owned save.
    $reloaded = Get-TraceCount $stderr1 'config reloaded'
    Set-Fixture 'font_size = 15.0' 'font_size = 21.0'
    Set-Fixture 'background = "#000000"' 'background = "#123456"'
    Require-Check 'valid_hand_edit_reloaded' (Wait-Trace $stderr1 'config reloaded' ($reloaded + 1) 7000) 'live watcher should accept the complete edit'
    Start-Sleep -Milliseconds 900
    $firstReload = Get-Log $stderr1
    $liveNotice = [regex]::Match($firstReload, '\[rustshell:gpui:event\] config reloaded appearance_changed=true terminal_changed=false starship_changed=false profiles_changed=false active_profile=\S+ preset=off font=Cascadia Mono size=21\.0')
    Require-Check 'appearance_live_trace_size21' $liveNotice.Success 'reload trace should report the changed appearance only'
    $shot = Save-ConfigShot '02-valid-live-appearance.png'
    $black = Measure-Color $shot '#000000'
    $blue21 = Measure-Color $shot '#123456'
    Require-Check 'live_theme_visible_blue' ($blue21.matching_pixels -gt 20000) "sampled blue pixels=$($blue21.matching_pixels)"
    Require-Check 'live_theme_replaced_black_terminal' ($black.matching_pixels -lt ($initialBlackCount / 4)) "sampled black pixels=$($black.matching_pixels); default=$initialBlackCount (remaining black is neutral title-bar chrome)"
    $script:result.observations.valid_live_palette = [ordered]@{ black = $black; target_blue = $blue21 }

    # Break the TOML. The last valid appearance must stay on screen and the PTY
    # must stay usable; the failure is a non-modal strip.
    $failedStart = Get-TraceCount $stderr1 'config reload_failed active_unchanged=true'
    Set-Fixture 'font_size = 21.0' 'font_size = "huge"'
    Require-Check 'invalid_hand_edit_rejected' (Wait-Trace $stderr1 'config reload_failed active_unchanged=true' ($failedStart + 1) 7000) 'watcher must report invalid config'
    Start-Sleep -Milliseconds 500
    Require-Check 'invalid_trace_names_type_and_retains_settings' ((Get-Log $stderr1) -match 'config reload_failed active_unchanged=true error=invalid setting: invalid configuration.*font_size') 'invalid type should identify the field'
    $shot = Save-ConfigShot '03-invalid-keeps-last-valid.png'
    $blueInvalid = Measure-Color $shot '#123456'
    $orangeError = Measure-Color $shot '#fe7715'
    Require-Check 'invalid_keeps_blue_live_theme' ($blueInvalid.matching_pixels -gt 20000) "sampled blue pixels=$($blueInvalid.matching_pixels)"
    Require-Check 'invalid_shows_orange_status_strip' ($orangeError.matching_pixels -gt 500) "sampled logo-orange pixels=$($orangeError.matching_pixels)"
    Require-Check 'ack_file_absent_before_terminal_probe' (-not (Test-Path -LiteralPath $ackPath)) 'probe must start clean'
    $savedClipboard = Get-Clipboard -Raw
    $clipboardSaved = $true
    $ackForward = $ackPath.Replace('\', '/').Replace("'", "''")
    $command = "Set-Content -LiteralPath '$ackForward' 'alive' -NoNewline"
    Require-Check 'pty_accepts_real_input_while_config_invalid' (Send-TerminalCommand $handle $command $ackPath 'alive') 'real terminal should execute despite the invalid disk snapshot'
    $script:result.observations.terminal_while_invalid = [ordered]@{ ack_file = $ackPath; content = (Read-SharedText $ackPath); command = $command }

    # Repair the same file. It applies live, clears the error once healthy,
    # and never asks the app to rewrite the user's document.
    $reloaded = Get-TraceCount $stderr1 'config reloaded'
    Set-Fixture 'font_size = "huge"' 'font_size = 23.0'
    Require-Check 'repaired_hand_edit_reloaded' (Wait-Trace $stderr1 'config reloaded' ($reloaded + 1) 7000) 'watcher should recover after a valid save'
    Start-Sleep -Milliseconds 750
    Require-Check 'repaired_trace_size23' ((Get-Log $stderr1) -match 'config reloaded appearance_changed=true .*size=23\.0') 'repair should apply new font size'
    $shot = Save-ConfigShot '04-repaired-success.png'
    $blue23 = Measure-Color $shot '#123456'
    Require-Check 'repaired_keeps_blue_live_theme' ($blue23.matching_pixels -gt 20000) "sampled blue pixels=$($blue23.matching_pixels)"
    $digestBefore = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Require-Check 'nonmodal_success_notice_clears' (Wait-Until 5500 { $script:appProcess.Refresh(); -not $script:appProcess.HasExited }) 'owned app remains healthy while notice expires'
    Start-Sleep -Milliseconds 800
    $shot = Save-ConfigShot '05-notice-cleared.png'
    $orangeClear = Measure-Color $shot '#fe7715'
    Require-Check 'error_strip_disappears_after_recovery' ($orangeError.matching_pixels -gt ($orangeClear.matching_pixels + 400)) "error=$($orangeError.matching_pixels) cleared=$($orangeClear.matching_pixels)"
    $script:result.observations.error_and_recovery_palette = [ordered]@{ black = $black; blue_after_21 = $blue21; blue_while_invalid = $blueInvalid; blue_after_23 = $blue23; orange_error = $orangeError; orange_after_clear = $orangeClear }
    $first = Close-Owned '1'
    Require-Check 'config_bytes_not_rewritten_by_app' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash.ToLowerInvariant() -eq $digestBefore) 'live reload must leave the edited file untouched'
    $finalGood = Read-SharedText $configPath
    Require-Check 'repaired_disk_document_persisted' ($finalGood.Contains('font_size = 23.0') -and $finalGood.Contains('background = "#123456"'))

    # A cold start reads the same file; no app state or defaults are involved.
    $launched = Start-Gpui $exe $outDir $configPath $stdout2 $stderr2
    Require-Check 'restart_window' $launched 'owned app should restart with persisted TOML'
    $p = $script:appProcess
    $p.Refresh()
    $handle = $p.MainWindowHandle
    $restartLog = $null
    [void](Wait-Until 45000 { $script:restartLog = Get-Log $stderr2; $script:restartLog -match '\[rustshell:gpui\] layout cols=' })
    $restartNotice = [regex]::Match([string]$script:restartLog, '\[rustshell:gpui\] layout cols=(\d+) rows=(\d+) cell_width=([\d.]+) line_height=([\d.]+)')
    Require-Check 'restart_layout_observed' $restartNotice.Success 'restart should render its terminal'
    $restartWidth = [double]$restartNotice.Groups[3].Value
    Require-Check 'restart_reads_larger_font' ($restartWidth -gt ($initialWidth + 0.5)) "initial cell_width=$initialWidth restarted cell_width=$restartWidth"
    $script:result.observations.restart_layout = [ordered]@{ cols = [int]$restartNotice.Groups[1].Value; rows = [int]$restartNotice.Groups[2].Value; cell_width = $restartWidth; line_height = [double]$restartNotice.Groups[4].Value }
    Start-Sleep -Milliseconds 700
    $shot = Save-ConfigShot '06-restart-persisted.png'
    $black2 = Measure-Color $shot '#000000'
    $blueRestart = Measure-Color $shot '#123456'
    $orangeRestart = Measure-Color $shot '#fe7715'
    Require-Check 'restart_draws_persisted_blue_theme' ($blueRestart.matching_pixels -gt 20000 -and $black2.matching_pixels -lt ($initialBlackCount / 4)) "blue=$($blueRestart.matching_pixels) black=$($black2.matching_pixels)"
    $script:result.observations.restart_palette = [ordered]@{ black = $black2; target_blue = $blueRestart; error_orange = $orangeRestart }
    Require-Check 'restart_has_no_error_strip' ($orangeRestart.matching_pixels -lt 1000) "orange=$($orangeRestart.matching_pixels)"
    Require-Check 'restart_does_not_rewrite_toml' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash.ToLowerInvariant() -eq $digestBefore) 'a valid config remains user-owned'

    # The icon-only button must open the external editor on the TOML path,
    # not a settings overlay. Click its real on-screen capsule, not its glyph.
    # Guard the operator's Notepad: only run this probe when no existing instance
    # could receive a new tab; the observed new process is closed normally.
    $existingNotepad = @(Get-Process -Name notepad -ErrorAction SilentlyContinue)
    if ($existingNotepad.Count -eq 0) {
        $focusOk = $false
        $clickAttempts = 0
        for ($attempt = 1; $attempt -le 3 -and $null -eq $script:openedEditor; $attempt++) {
            if (-not [RustShellGpuiNative]::Focus($handle)) { Start-Sleep -Milliseconds 350; continue }
            $focusOk = $true
            Start-Sleep -Milliseconds 220
            $clientRect = [RustShellGpuiNative]::GetClientScreenRect($handle)
            $configClickX = [int]($clientRect.R - 256)
            $configClickY = [int]($clientRect.T + 36)
            [RustShellGpuiNative]::ClickAt($configClickX, $configClickY)
            $clickAttempts++
            [void](Wait-Until 2600 {
                $candidate = Get-Process -Name notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1
                if ($null -ne $candidate) { $script:openedEditor = $candidate; return $true }
                return $false
            })
            # The app logs the owned editor PID before Notepad exposes its first
            # native window. Let that legitimate startup finish before any retry.
            if ($null -eq $script:openedEditor -and (Get-Log $stderr2) -match 'config editor_opened path=') {
                [void](Wait-Until 5000 {
                    $candidate = Get-Process -Name notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1
                    if ($null -ne $candidate) { $script:openedEditor = $candidate; return $true }
                    return $false
                })
            }
            if ($null -eq $script:openedEditor) { Start-Sleep -Milliseconds 450 }
        }
        $script:result.observations.config_icon_click = [ordered]@{ attempts = $clickAttempts; focus_confirmed = $focusOk }
        Require-Check 'owned_window_focus_for_config_icon' $focusOk 'terminal app must own foreground before icon click'
        $editor = $script:openedEditor
        Require-Check 'config_icon_click_spawns_notepad_window' ($null -ne $editor) 'expected a new Notepad window from the icon click'
        # Win11 Notepad first shows its dormant surface; focusing it completes loading the CLI document.
        [void][RustShellGpuiNative]::Focus($editor.MainWindowHandle)
        [void](Wait-Until 7000 { $editor.Refresh(); $editor.MainWindowTitle -like '*config.toml*' })
        Require-Check 'config_icon_opens_toml_in_external_editor' ($null -ne $editor -and $editor.MainWindowTitle -like '*config.toml*') 'expected a new Notepad window for config.toml'
        $script:result.observations.external_editor = [ordered]@{ trigger = 'icon click'; name = 'notepad'; pid = $editor.Id; title = $editor.MainWindowTitle; target = $configPath }
        [void]$editor.CloseMainWindow()
        Require-Check 'owned_editor_closes_normally' ($editor.WaitForExit(5000)) 'owned Notepad should close without a save prompt'
        $script:openedEditor = $null
        Require-Check 'config_app_still_running_after_editor_closes' (-not $p.HasExited) 'external editor is independent'
    } else {
        $script:result.observations.external_editor = [ordered]@{ skipped = 'an existing Notepad process could receive user documents; operator instance left untouched' }
    }
    # Hover does not run a check. Exercise the separate refresh-arrow button
    # with a real click, then require the updater's own start log. Never confirm
    # a download or installation prompt in this smoke test.
    Require-Check 'update_click_focus' ([RustShellGpuiNative]::Focus($handle)) 'owned window must own focus for update click'
    Start-Sleep -Milliseconds 200
    $clientRect = [RustShellGpuiNative]::GetClientScreenRect($handle)
    $updateBefore = Get-TraceCount $stderr2 'update check_started'
    [RustShellGpuiNative]::ClickAt([int]($clientRect.R - 196), [int]($clientRect.T + 36))
    Require-Check 'update_icon_click_starts_real_check' (Wait-Trace $stderr2 'update check_started current=0\.1\.0-alpha\.9' ($updateBefore + 1) 7000) 'the refresh icon must trigger an update check'
    $script:result.observations.update_icon_click = [ordered]@{ check_started_events = $updateBefore + 1; current_version = '0.1.0-alpha.9'; no_install_confirmed = $true }
    $p = $script:appProcess
    $second = Close-Owned '2'
    $script:result.observations.starts = [ordered]@{ first = $first; second = $second }
    Require-Check 'stdout_one_empty' ((Get-Item -LiteralPath $stdout1).Length -eq 0) 'stdout should stay empty'
    Require-Check 'stdout_two_empty' ((Get-Item -LiteralPath $stdout2).Length -eq 0) 'stdout should stay empty'
    $allLogs = (Get-Log $stderr1) + "`n" + (Get-Log $stderr2)
    Require-Check 'logs_have_no_warnings_panics_or_probe_failure' ($allLogs -notmatch '\[WARN\]|\[ERROR\]|panicked|probe_failed|preset_apply_failed|save_failed|probe_start_failed|timed out') 'logs must be clean'
    Require-Check 'app_loaded_the_edited_file_again' ((Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash.ToLowerInvariant() -eq $digestBefore)
    $script:result.checks_passed = @($script:result.checks.Values | Where-Object { $_ }).Count
    $script:result.status = 'completed'
    $script:result.passed = $true
    $checksumOk = $true
} catch {
    $exitFromFailure = $true
    $script:result.status = 'failed'
    $script:result.error = $_.Exception.Message
    throw
} finally {
    if ($clipboardSaved) {
        try {
            if ($null -eq $savedClipboard) { Set-Clipboard -Value '' } else { Set-Clipboard -Value ([string]$savedClipboard) }
        } catch { Write-Warning "Could not restore text clipboard: $_" }
    }
    if ($null -ne $script:appProcess) {
        try {
            $p = $script:appProcess
            $p.Refresh()
            if (-not $p.HasExited) {
                $null = $p.CloseMainWindow()
                if (-not $p.WaitForExit(5000)) { $null = $p.CloseMainWindow(); [void]$p.WaitForExit(3000) }
            }
        } catch { Write-Warning "Could not close owned app after failure: $_" }
    }
    if ($null -ne $script:openedEditor) {
        try {
            $editor = $script:openedEditor
            $editor.Refresh()
            if (-not $editor.HasExited -and $editor.MainWindowHandle -ne [IntPtr]::Zero) {
                [void]$editor.CloseMainWindow()
                [void]$editor.WaitForExit(5000)
            }
        } catch { Write-Warning "Could not close owned editor after failure: $_" }
    }
    $script:result.finished_at = (Get-Date).ToString('o')
    if ($exitFromFailure) {
        $script:result.checks_passed = @($script:result.checks.Values | Where-Object { $_ -eq $true }).Count
    }
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($script:result | ConvertTo-Json -Depth 12), $utf8)
}

if (-not $checksumOk) { throw 'Unexpected internal state.' }
Write-Output "RustShell config smoke passed: $($script:result.checks_passed) checks."
