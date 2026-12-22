param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-gpui.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\gpui-drag-trial')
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

function Start-Gpui([string]$Executable, [string]$OutDir, [string]$ConfigPath, [string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $Executable -ArgumentList @('--config', ('"' + $ConfigPath + '"')) -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    $script:appProcess = $p
    $script:appPid = $p.Id
    $ready = Wait-Until 15000 {
        $p.Refresh()
        return (-not $p.HasExited -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -like '*RustShell GPUI*')
    }
    return $ready
}

function Stop-Gpui {
    $p = $script:appProcess
    $p.Refresh()
    if ($p.HasExited) { $script:appExitCode = $p.ExitCode; return $p.ExitCode }
    $closed = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $closed; $attempt++) {
        $p.Refresh()
        if ($p.HasExited) { break }
        if (-not [RustShellGpuiNative]::PostMessage($p.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Could not post WM_CLOSE to GPUI.' }
        $closed = $p.WaitForExit(3000)
    }
    if (-not $closed) { throw 'GPUI did not exit normally after WM_CLOSE.' }
    $script:appExitCode = $p.ExitCode
    return $p.ExitCode
}

function Require-Check([string]$Name, [bool]$Value, [string]$Detail) {
    $script:result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name ($Detail)" }
}

function Convert-Rect($Rect) {
    return [ordered]@{ Left = [int]$Rect.L; Top = [int]$Rect.T; Right = [int]$Rect.R; Bottom = [int]$Rect.B; Width = [int]($Rect.R - $Rect.L); Height = [int]($Rect.B - $Rect.T) }
}
# Alpha.6 chrome regression. The native input and screenshot helpers above
# are shared with the earlier GUI smoke tests; this tail is specific to the
# simplified title bar and is copied into scripts/smoke-gpui-alpha6.ps1.
$ErrorActionPreference = 'Stop'
$script:appProcess = $null
$script:ownedShellPid = $null
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class RustShellGpuiRecovery {
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint attach, uint attachTo, bool enabled);
    [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr window);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr window);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] static extern void keybd_event(byte virtualKey, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", SetLastError = true)] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint flags);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X; public int Y; }
    public static bool RaiseTopmost(IntPtr target) {
        ShowWindow(target, 9);
        bool raised = SetWindowPos(target, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
        System.Threading.Thread.Sleep(160);
        return raised && IsWindowVisible(target);
    }
    public static bool OwnsPoint(IntPtr target, int screenX, int screenY) {
        IntPtr hit = WindowFromPoint(new POINT { X = screenX, Y = screenY });
        return hit == target || GetAncestor(hit, 2) == target;
    }
    public static bool Recover(IntPtr target) {
        IntPtr foreground = GetForegroundWindow();
        uint ignored;
        uint current = GetCurrentThreadId();
        uint foregroundThread = GetWindowThreadProcessId(foreground, out ignored);
        uint targetThread = GetWindowThreadProcessId(target, out ignored);
        bool joinedForeground = AttachThreadInput(current, foregroundThread, true);
        bool joinedTarget = AttachThreadInput(current, targetThread, true);
        try {
            // An injected Alt transition permits foreground transfer when the
            // desktop shell or another app owns the active input queue.
            keybd_event(0x12, 0, 0, UIntPtr.Zero);
            keybd_event(0x12, 0, 2, UIntPtr.Zero);
            ShowWindow(target, 9);
            BringWindowToTop(target);
            SetForegroundWindow(target);
            SetFocus(target);
            System.Threading.Thread.Sleep(240);
            return GetForegroundWindow() == target;
        } finally {
            if (joinedTarget) AttachThreadInput(current, targetThread, false);
            if (joinedForeground) AttachThreadInput(current, foregroundThread, false);
        }
    }
}
'@
# Multi-pane release acceptance harness. This tail is appended to the real
# Win32 input helpers from smoke-gpui-alpha6.ps1 to build the checked-in script.
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class RustShellPaneKeys {
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    static bool Extended(byte vk) { return vk >= 0x21 && vk <= 0x28; }
    static void Down(byte vk) { keybd_event(vk, 0, Extended(vk) ? 1u : 0u, UIntPtr.Zero); Thread.Sleep(42); }
    static void Up(byte vk) { keybd_event(vk, 0, Extended(vk) ? 3u : 2u, UIntPtr.Zero); Thread.Sleep(42); }
    public static void Chord(byte[] mods, byte key) {
        foreach (byte m in mods) Down(m);
        try { Down(key); Up(key); } finally { for (int i = mods.Length - 1; i >= 0; i--) Up(mods[i]); }
    }
    public static void Word(string text) {
        foreach (char ch in text) {
            byte vk = (byte)(char.IsLetter(ch) ? char.ToUpperInvariant(ch) : ch);
            Down(vk); Up(vk); Thread.Sleep(80);
        }
    }
    public static void Wheel(int delta) {
        mouse_event(0x0800, 0, 0, unchecked((uint)delta), UIntPtr.Zero); Thread.Sleep(100);
    }
}
'@

$script:paneOut = $outDir
$resultPath = Join-Path $outDir 'result.json'
$script:checks = [ordered]@{}
$script:roundLog = $null
$script:roundPrefix = ''
$script:activeRound = $null

function Assert-PaneForeground([IntPtr]$h) {
    for ($i = 0; $i -lt 12; $i++) {
        if ([RustShellGpuiNative]::GetForegroundWindow() -eq $h) { return }
        if ([RustShellGpuiRecovery]::Recover($h)) {
            Start-Sleep -Milliseconds 150
            if ([RustShellGpuiNative]::GetForegroundWindow() -eq $h) { return }
        }
        [void][RustShellGpuiNative]::Focus($h)
    }
    throw "Foreground was not our owned window: $([RustShellGpuiNative]::GetForegroundWindow()) vs $h"
}
function Tap-PaneKey([IntPtr]$h, [byte]$vk) {
    Assert-PaneForeground $h
    [RustShellPaneKeys]::Chord(@(), $vk)
    Start-Sleep -Milliseconds 100
}
function Chord-PaneKey([IntPtr]$h, [byte[]]$mods, [byte]$vk) {
    Assert-PaneForeground $h
    [RustShellPaneKeys]::Chord($mods, $vk)
    Start-Sleep -Milliseconds 180
}
function Click-Pane([IntPtr]$h, [int]$L, [int]$T, [int]$X, [int]$Y) {
    Assert-PaneForeground $h
    [RustShellGpuiNative]::ClickAt($L + $X, $T + $Y)
    Start-Sleep -Milliseconds 300
}
function Type-PaneLine([IntPtr]$h, [string]$text) {
    Assert-PaneForeground $h
    [RustShellPaneKeys]::Word($text)
    [RustShellPaneKeys]::Chord(@(), 0x0D)
    Start-Sleep -Milliseconds 500
}
function Get-PaneTrace([string]$pattern) {
    return @([regex]::Matches((Get-Log $script:roundLog), $pattern)).Count
}
function Get-AckLines([int]$shellPid) {
    $path = Join-Path $script:roundAckDir "ack-$shellPid.txt"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return @() }
    $text = [IO.File]::ReadAllText($path)
    return @($text -split '\r?\n' | Where-Object { $_.Length -gt 0 })
}
function Wait-AckLine([int]$shellPid, [string]$expected) {
    $ok = Wait-Until 8000 { @(Get-AckLines $shellPid) -contains $expected }
    if (-not $ok) { throw "Shell $shellPid missed acknowledged input '$expected': $((Get-AckLines $shellPid) -join ', ')" }
}
function Check-Pane([string]$name, [bool]$condition, [string]$detail = '') {
    $key = "$($script:roundPrefix)_$name"
    if (-not $condition) { throw "Check failed [$key]: $detail" }
    $script:checks[$key] = $true
}
function Save-PaneShot([IntPtr]$h, [string]$name) {
    [void](Save-WindowShot $h $script:paneOut $name)
    $path = Join-Path $script:paneOut $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Screenshot was not saved: $name" }
    $script:activeRound.screenshots += $name
}
function Wait-OwnedShellGone([int]$shellPid) {
    $process = $script:ownedShells[$shellPid]
    $gone = Wait-Until 6000 {
        $process.Refresh()
        return [bool]$process.HasExited
    }
    if (-not $gone) { throw "Owned shell $shellPid was not reaped" }
}
function Test-OwnedShellAlive([int]$shellPid) {
    $process = $script:ownedShells[$shellPid]
    $process.Refresh()
    return -not $process.HasExited
}
function Write-PaneResult {
    [IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 16), $utf8)
}

$result = [ordered]@{
    schema = 1
    name = 'rustshell-gpui-panes'
    started_at = (Get-Date).ToString('o')
    executable = $exe
    executable_bytes = (Get-Item -LiteralPath $exe).Length
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    isolated_config = $configPath
    input_method = 'Windows SendInput and keybd_event: real mouse input, modifier chords and typed terminal lines'
    checks = $script:checks
    rounds = [ordered]@{}
    screenshots = @()
    status = 'running'
    passed = $false
}

function Invoke-PaneRound([int]$round) {
    $script:roundPrefix = "r$round"
    $script:roundAckDir = Join-Path $outDir "r$round-acks"
    if (Test-Path -LiteralPath $script:roundAckDir) {
        Remove-Item -LiteralPath $script:roundAckDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $script:roundAckDir -Force | Out-Null
    $helper = Join-Path $outDir "r$round-helper.ps1"
    $script:roundLog = Join-Path $outDir "r$round-stderr.txt"
    $stdout = Join-Path $outDir "r$round-stdout.txt"
    foreach ($old in @($helper, $script:roundLog, $stdout)) {
        if (Test-Path -LiteralPath $old -PathType Leaf) { Remove-Item -LiteralPath $old -Force }
    }
    Get-ChildItem -LiteralPath $outDir -Filter "r$round-*.png" -File -ErrorAction SilentlyContinue | Remove-Item -Force

    @'
param([string]$AckDir)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$id = [string]$PID
$enc = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText((Join-Path $AckDir "ready-$id.txt"), $id, $enc)
[Console]::WriteLine("RUSTSHELL PANE $id READY")
0..69 | ForEach-Object { [Console]::WriteLine(("ROW {0:D2}  abcdefghijklmnopqrstuvwxyz 0123456789" -f $_)) }
[Console]::Out.Flush()
[Console]::Write("pane-$id> ")
while ($null -ne ($line = [Console]::ReadLine())) {
    [IO.File]::AppendAllText((Join-Path $AckDir "ack-$id.txt"), ($line + "`n"), $enc)
    [Console]::WriteLine("ECHO[$id] $line")
    [Console]::Write("pane-$id> ")
    [Console]::Out.Flush()
}
'@ | Set-Content -LiteralPath $helper -Encoding utf8
    $cfg = [ordered]@{
        version = 1
        default_profile = 'pane-release'
        auto_discover_profiles = $false
        profiles = @([ordered]@{
            id = 'pane-release'; name = 'Pane Release Fixture'; program = $pwshPath
            args = @('-NoLogo', '-NoProfile', '-File', $helper, '-AckDir', $script:roundAckDir)
            cwd = $outDir; env = [ordered]@{}
        })
        appearance = [ordered]@{ font_family = 'JetBrains Mono'; font_size = 16.0; line_height = 1.35; padding = 8.0 }
        terminal = [ordered]@{
            scrollback = 10000; cursor_style = 'block'; cursor_blink = $false
            copy_on_select = $false; right_click_paste = $true
        }
    }
    [IO.File]::WriteAllText($configPath, ($cfg | ConvertTo-Json -Depth 12), $utf8)
    $configHashBefore = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
    $script:ownedShells = @{}
    $r = [ordered]@{
        number = $round
        started_at = (Get-Date).ToString('o')
        executable = $exe
        isolated_config = $configPath
        client_rect = $null
        window_rect = $null
        shells = [ordered]@{}
        actions = @()
        checks = $script:checks
        screenshots = @()
        config_unchanged = $false
        exit_code = $null
        stdout_bytes = $null
        stdout_sha256 = $null
        stderr_bytes = $null
        stderr_sha256 = $null
        error = $null
        completed_at = $null
    }
    $script:activeRound = $r
    $result.rounds[[string]$round] = $r
    $p = $null
    try {
        if (-not (Start-Gpui $exe $outDir $configPath $stdout $script:roundLog)) { throw 'Application launch was not dispatched' }
        $p = $script:appProcess
        $h = $p.MainWindowHandle
        $wr = New-Object RustShellGpuiNative+RECT
        if (-not [RustShellGpuiNative]::GetWindowRect($h, [ref]$wr)) { throw 'GetWindowRect failed for the owned window.' }
        $r.window_rect = Convert-Rect $wr
        $c = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
        $r.client_rect = $c
        if (-not (Wait-Until 7000 { (Get-Log $script:roundLog) -match 'started profile=pane-release .*?pid=(\d+)' })) {
            throw "Fixture did not start: $(Get-Log $script:roundLog)"
        }
        $m = [regex]::Match((Get-Log $script:roundLog), 'started profile=pane-release .*?pid=(\d+)')
        $shell1 = [int]$m.Groups[1].Value
        $script:ownedShells[$shell1] = Get-Process -Id $shell1 -ErrorAction Stop
        $r.shells.pane1 = $shell1
        $ready1 = Wait-Until 9000 { Test-Path -LiteralPath (Join-Path $script:roundAckDir "ready-$shell1.txt") -PathType Leaf }
        Check-Pane 'single_pty_ready' $ready1 "shell $shell1"
        Check-Pane 'initial_layout_114x29' ((Get-PaneTrace 'layout cols=114 rows=29 cell_width=9\.600 line_height=21\.600') -eq 1) 'single full-size terminal'
        $r.actions += 'launched isolated real PowerShell fixture'
        Start-Sleep -Milliseconds 1100
        Save-PaneShot $h "r$round-01-single.png"
        $CA = @(0x11, 0x12)
        $CAS = @(0x11, 0x12, 0x10)

        Chord-PaneKey $h $CA 0x0D
        $split1 = Wait-Until 6000 { (Get-PaneTrace 'pane_split axis=horizontal pane=\d+ total=2') -eq 1 }
        Check-Pane 'mouse_free_horizontal_split' $split1 'Ctrl+Alt+Enter'
        $m = [regex]::Match((Get-Log $script:roundLog), 'pane_spawned pane=2 profile=pane-release pid=(\d+)')
        if (-not $m.Success) { throw 'Second pane PID was not logged' }
        $shell2 = [int]$m.Groups[1].Value
        $script:ownedShells[$shell2] = Get-Process -Id $shell2 -ErrorAction Stop
        $r.shells.pane2 = $shell2
        Check-Pane 'split_creates_distinct_pty' ($shell1 -ne $shell2) "$shell1 / $shell2"
        $ready2 = Wait-Until 9000 { Test-Path -LiteralPath (Join-Path $script:roundAckDir "ready-$shell2.txt") -PathType Leaf }
        Check-Pane 'second_pty_ready' $ready2 "shell $shell2"
        Check-Pane 'two_independent_layouts' (((Get-PaneTrace 'pane_layout pane=1 cols=56 rows=29 x=560\.0 y=656\.0') -eq 1) -and ((Get-PaneTrace 'pane_layout pane=2 cols=56 rows=29 x=560\.0 y=656\.0') -eq 1)) 'two equal columns'
        $r.actions += 'Ctrl+Alt+Enter -> horizontal split, independent layout'
        Start-Sleep -Milliseconds 1300
        Save-PaneShot $h "r$round-02-two-columns.png"

        Click-Pane $h $c.Left $c.Top 180 360
        Check-Pane 'mouse_focus_left' ((Get-PaneTrace 'pane_focus pane=1 total=2') -eq 1) 'real click into left pane'
        Type-PaneLine $h 'leftmouse'
        Wait-AckLine $shell1 'leftmouse'
        $rightBefore = @(Get-AckLines $shell2)
        Check-Pane 'left_mouse_input_isolated' ((-not ($rightBefore -contains 'leftmouse')) -and (@(Get-AckLines $shell1) -contains 'leftmouse')) 'first shell owns input'
        $r.actions += 'mouse activated left, typed leftmouse into PTY 1'

        Click-Pane $h $c.Left $c.Top 850 360
        Check-Pane 'mouse_focus_right' ((Get-PaneTrace 'pane_focus pane=2 total=2') -eq 1) 'real click into right pane'
        Type-PaneLine $h 'rightmouse'
        Wait-AckLine $shell2 'rightmouse'
        Check-Pane 'right_mouse_input_isolated' ((-not (@(Get-AckLines $shell1) -contains 'rightmouse')) -and (@(Get-AckLines $shell2) -contains 'rightmouse')) 'second shell owns input'
        $r.actions += 'mouse activated right, typed rightmouse into PTY 2'

        Chord-PaneKey $h $CA 0x25
        Start-Sleep -Milliseconds 250
        Check-Pane 'keyboard_focus_left' ((Get-PaneTrace 'pane_focus_requested direction=left pane=1') -eq 1) 'Ctrl+Alt+Left'
        Type-PaneLine $h 'leftkeys'
        Wait-AckLine $shell1 'leftkeys'
        Chord-PaneKey $h $CA 0x27
        Start-Sleep -Milliseconds 250
        Check-Pane 'keyboard_focus_right' ((Get-PaneTrace 'pane_focus_requested direction=right pane=2') -eq 1) 'Ctrl+Alt+Right'
        Type-PaneLine $h 'rightkeys'
        Wait-AckLine $shell2 'rightkeys'
        Check-Pane 'keyboard_input_routed_to_each_pty' (((@(Get-AckLines $shell1)) -join ',') -eq 'leftmouse,leftkeys' -and ((@(Get-AckLines $shell2)) -join ',') -eq 'rightmouse,rightkeys') 'separate acknowledgements'
        $r.actions += 'Ctrl+Alt+Left/Right moved keyboard focus; leftkeys/rightkeys acknowledged by respective shells'

        Save-PaneShot $h "r$round-03-before-wheel.png"
        [System.Windows.Forms.Cursor]::Position = [Drawing.Point]::new($c.Left + 180, $c.Top + 360)
        Start-Sleep -Milliseconds 160
        [RustShellPaneKeys]::Wheel(120)
        Start-Sleep -Milliseconds 450
        Save-PaneShot $h "r$round-04-left-wheel.png"
        Check-Pane 'wheel_routed_to_left_without_focus_change' (((Get-PaneTrace 'pane_scroll pane=1 lines=3') -eq 1) -and ((Get-PaneTrace 'pane_focus pane=1 total=2') -eq 1)) 'positive wheel over left pane'
        [System.Windows.Forms.Cursor]::Position = [Drawing.Point]::new($c.Left + 850, $c.Top + 360)
        Start-Sleep -Milliseconds 160
        [RustShellPaneKeys]::Wheel(120)
        Start-Sleep -Milliseconds 450
        Save-PaneShot $h "r$round-05-right-wheel.png"
        Check-Pane 'wheel_routed_to_right_without_focus_change' (((Get-PaneTrace 'pane_scroll pane=2 lines=3') -eq 1) -and ((Get-PaneTrace 'pane_focus pane=2 total=2') -eq 1)) 'positive wheel over right pane'
        Type-PaneLine $h 'afterwheel'
        Wait-AckLine $shell2 'afterwheel'
        Check-Pane 'wheel_preserves_active_pty' ((-not (@(Get-AckLines $shell1) -contains 'afterwheel')) -and (@(Get-AckLines $shell2) -contains 'afterwheel')) 'active right pane still receives text'
        $r.actions += 'positive wheel over left and right; routed to each pane without changing active focus'

        [RustShellGpuiNative]::DragFrom($c.Left + 560, $c.Top + 350, -120, 0, 10)
        Start-Sleep -Milliseconds 550
        Save-PaneShot $h "r$round-06-divider-dragged.png"
        $dragDone = Wait-Until 1800 { (Get-PaneTrace 'pane_drag_end split=1 ratio=') -eq 1 }
        Check-Pane 'divider_drag_completed' $dragDone 'real left-button drag of horizontal divider'
        $m = [regex]::Match((Get-Log $script:roundLog), 'pane_drag_end split=1 ratio=(\d+\.\d+)')
        $dragRatio = if ($m.Success) { [double]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture) } else { 0.0 }
        Check-Pane 'divider_drag_changes_ratio' ($dragRatio -gt 0.20 -and $dragRatio -lt 0.49) "ratio=$dragRatio"
        Check-Pane 'drag_relayouts_both_panes' (((Get-PaneTrace 'pane_layout pane=1 cols=44 rows=29 x=440\.0 y=656\.0') -eq 1) -and ((Get-PaneTrace 'pane_layout pane=2 cols=69 rows=29 x=680\.0 y=656\.0') -eq 1)) 'moved divider to 440px: PTY columns recomputed'
        $r.actions += 'mouse dragged divider left; layout changed to 44 and 69 columns'

        Chord-PaneKey $h $CA 0x45
        Start-Sleep -Milliseconds 400
        Save-PaneShot $h "r$round-07-equalized.png"
        Check-Pane 'equalize_after_drag' ((Get-PaneTrace 'pane_equalize splits=1') -eq 1) 'Ctrl+Alt+E'
        Check-Pane 'equalized_geometry_restored' ((Get-PaneTrace 'pane_layout pane=1 cols=56 rows=29 x=560\.0 y=656\.0') -eq 2) 'both columns 56 again'
        $r.actions += 'Ctrl+Alt+E restored equal columns'

        Chord-PaneKey $h $CAS 0x25
        Start-Sleep -Milliseconds 500
        Save-PaneShot $h "r$round-08-keyboard-resized.png"
        Check-Pane 'keyboard_resize_horizontal' ((Get-PaneTrace 'pane_resize direction=left split=1 ratio=0\.4500') -eq 1) 'Ctrl+Alt+Shift+Left'
        Check-Pane 'keyboard_resize_recomputes_columns' (((Get-PaneTrace 'pane_layout pane=1 cols=50 rows=29 x=504\.0 y=656\.0') -eq 1) -and ((Get-PaneTrace 'pane_layout pane=2 cols=62 rows=29 x=616\.0 y=656\.0') -eq 1)) '50 and 62 columns'
        $r.actions += 'Ctrl+Alt+Shift+Left resized split to 0.45 with real PTY column recompute'
        Chord-PaneKey $h $CA 0x45
        Start-Sleep -Milliseconds 350
        Check-Pane 'second_equalize' ((Get-PaneTrace 'pane_equalize splits=1') -eq 2 -and (Get-PaneTrace 'pane_layout pane=1 cols=56 rows=29 x=560\.0 y=656\.0') -eq 3) 'reset before nested split'

        Chord-PaneKey $h $CAS 0x0D
        $split2 = Wait-Until 6000 { (Get-PaneTrace 'pane_split axis=vertical pane=\d+ total=3') -eq 1 }
        Check-Pane 'nested_vertical_split' $split2 'Ctrl+Alt+Shift+Enter while right pane active'
        $m = [regex]::Match((Get-Log $script:roundLog), 'pane_spawned pane=3 profile=pane-release pid=(\d+)')
        if (-not $m.Success) { throw 'Third pane PID was not logged' }
        $shell3 = [int]$m.Groups[1].Value
        $script:ownedShells[$shell3] = Get-Process -Id $shell3 -ErrorAction Stop
        $r.shells.pane3 = $shell3
        Check-Pane 'third_pane_distinct_pty' (($shell3 -ne $shell1) -and ($shell3 -ne $shell2)) "$shell1 / $shell2 / $shell3"
        $ready3 = Wait-Until 9000 { Test-Path -LiteralPath (Join-Path $script:roundAckDir "ready-$shell3.txt") -PathType Leaf }
        Check-Pane 'third_pty_ready' $ready3 "shell $shell3"
        Check-Pane 'nested_tree_geometry' (((Get-PaneTrace 'pane_layout pane=2 cols=56 rows=14 x=560\.0 y=328\.0') -eq 1) -and ((Get-PaneTrace 'pane_layout pane=3 cols=56 rows=14 x=560\.0 y=328\.0') -eq 1)) 'two right-hand panes each 56x14'
        $r.actions += 'Ctrl+Alt+Shift+Enter -> vertical split of right pane only; third independent PTY'
        Start-Sleep -Milliseconds 1300
        Save-PaneShot $h "r$round-09-nested-three-panes.png"

        Type-PaneLine $h 'bottomnew'
        Wait-AckLine $shell3 'bottomnew'
        Check-Pane 'new_third_pane_is_active' ((-not (@(Get-AckLines $shell1) -contains 'bottomnew')) -and (-not (@(Get-AckLines $shell2) -contains 'bottomnew'))) 'bottomnew reached only third shell'
        Chord-PaneKey $h $CA 0x26
        Start-Sleep -Milliseconds 250
        Check-Pane 'nested_keyboard_focus_up' ((Get-PaneTrace 'pane_focus_requested direction=up pane=2') -eq 1) 'Ctrl+Alt+Up'
        Type-PaneLine $h 'topkeys'
        Wait-AckLine $shell2 'topkeys'
        Chord-PaneKey $h $CA 0x28
        Start-Sleep -Milliseconds 250
        Check-Pane 'nested_keyboard_focus_down' ((Get-PaneTrace 'pane_focus_requested direction=down pane=3') -eq 1) 'Ctrl+Alt+Down'
        Type-PaneLine $h 'bottomkeys'
        Wait-AckLine $shell3 'bottomkeys'
        Check-Pane 'nested_directional_input_isolated' ((-not (@(Get-AckLines $shell1) -contains 'topkeys') -and -not (@(Get-AckLines $shell1) -contains 'bottomkeys')) -and ((@(Get-AckLines $shell2)) -contains 'topkeys') -and ((@(Get-AckLines $shell3)) -contains 'bottomkeys')) 'top/bottom acknowledgements'
        $r.actions += 'nested Ctrl+Alt+Up/Down focused top/bottom; topkeys/bottomkeys acknowledged by PTYs 2/3'

        Chord-PaneKey $h $CAS 0x26
        Start-Sleep -Milliseconds 500
        Save-PaneShot $h "r$round-10-nested-resized.png"
        Check-Pane 'keyboard_resize_nested' ((Get-PaneTrace 'pane_resize direction=up split=2 ratio=0\.4500') -eq 1) 'Ctrl+Alt+Shift+Up on nested split'
        Check-Pane 'nested_resize_recomputes_rows' (((Get-PaneTrace 'pane_layout pane=2 cols=56 rows=12 x=560\.0 y=295\.2') -eq 1) -and ((Get-PaneTrace 'pane_layout pane=3 cols=56 rows=15 x=560\.0 y=360\.8') -eq 1)) 'rows became 12 / 15'
        $r.actions += 'Ctrl+Alt+Shift+Up moved nested split; rows became 12 and 15'
        Chord-PaneKey $h $CA 0x45
        Start-Sleep -Milliseconds 350
        Check-Pane 'equalize_nested_split' ((Get-PaneTrace 'pane_equalize splits=2') -eq 1 -and (Get-PaneTrace 'pane_layout pane=2 cols=56 rows=14 x=560\.0 y=328\.0') -eq 2 -and (Get-PaneTrace 'pane_layout pane=3 cols=56 rows=14 x=560\.0 y=328\.0') -eq 2) 'Equalize acts on ancestor of active pane only'
        Save-PaneShot $h "r$round-10b-nested-equalized.png"
        $r.actions += 'second Ctrl+Alt+E equalized only nested right-hand split'

        Chord-PaneKey $h $CA 0x5A
        Start-Sleep -Milliseconds 550
        Save-PaneShot $h "r$round-11-zoomed.png"
        Check-Pane 'zoom_active_pane' (((Get-PaneTrace 'pane_zoom zoomed=true pane=3 total=3') -eq 1) -and ((Get-PaneTrace 'pane_layout pane=3 cols=114 rows=29 x=1120\.0 y=656\.0') -eq 1)) 'Ctrl+Alt+Z hides siblings and resizes bottom PTY to whole window'
        $r.actions += 'Ctrl+Alt+Z zoomed third pane to full window, cols 114 rows 29'
        Type-PaneLine $h 'zoomedtyped'
        Wait-AckLine $shell3 'zoomedtyped'
        Check-Pane 'zoomed_pty_receives_input' ((-not (@(Get-AckLines $shell1) -contains 'zoomedtyped')) -and (-not (@(Get-AckLines $shell2) -contains 'zoomedtyped'))) 'zoomedtyped reached only third shell'
        Chord-PaneKey $h $CA 0x5A
        Start-Sleep -Milliseconds 550
        Save-PaneShot $h "r$round-12-restored.png"
        Check-Pane 'unzoom_restores_tree' (((Get-PaneTrace 'pane_zoom zoomed=false pane=3 total=3') -eq 1) -and ((Get-PaneTrace 'pane_layout pane=3 cols=56 rows=14 x=560\.0 y=328\.0') -eq 3)) 'tree restored to three panes'
        $r.actions += 'Ctrl+Alt+Z restored three-pane tree; third PTY acknowledged zoomedtyped'

        Assert-PaneForeground $h
        [RustShellGpuiNative]::Chord([uint16]0x11, [uint16]0xBC)
        Start-Sleep -Milliseconds 550
        Save-PaneShot $h "r$round-13-settings-over-split.png"
        $settings = Wait-Until 1800 { (Get-PaneTrace 'settings open rows=10') -eq 1 }
        Check-Pane 'settings_modal_opens_over_split' $settings 'real Ctrl+,'
        $closedBefore = Get-PaneTrace 'pane_closed pane='
        $splitBefore = Get-PaneTrace 'pane_split axis='
        Chord-PaneKey $h $CA 0x57
        Start-Sleep -Milliseconds 300
        Check-Pane 'modal_blocks_pane_close' (($closedBefore -eq (Get-PaneTrace 'pane_closed pane=')) -and (Test-OwnedShellAlive $shell3)) 'Ctrl+Alt+W while settings open'
        $focusBefore = Get-PaneTrace 'pane_focus_requested direction='
        Chord-PaneKey $h $CAS 0x0D
        Start-Sleep -Milliseconds 250
        Check-Pane 'modal_blocks_pane_split' (($splitBefore -eq (Get-PaneTrace 'pane_split axis=')) -and ($focusBefore -eq (Get-PaneTrace 'pane_focus_requested direction='))) 'Ctrl+Alt+Shift+Enter while settings open'
        Tap-PaneKey $h 0x1B
        Start-Sleep -Milliseconds 400
        Check-Pane 'escape_closes_modal_only' ((Get-PaneTrace 'settings close') -eq 1 -and (Test-OwnedShellAlive $shell3)) 'modal closes, active PTY still running'
        $r.actions += 'Ctrl+, opened modal over split; pane close/split chords suppressed; Escape closed only modal'

        Chord-PaneKey $h $CA 0x57
        Start-Sleep -Milliseconds 600
        Save-PaneShot $h "r$round-14-after-close-bottom.png"
        $closed3 = Wait-Until 1800 { (Get-PaneTrace 'pane_closed pane=3 remaining=2 active=2') -eq 1 }
        Check-Pane 'close_active_bottom_pane' $closed3 'first Ctrl+Alt+W closes pane 3 only'
        Wait-OwnedShellGone $shell3
        Check-Pane 'closed_pane_pty_reaped' (-not (Test-OwnedShellAlive $shell3)) "shell $shell3 exited"
        Check-Pane 'other_ptys_survive_first_close' ((Test-OwnedShellAlive $shell1) -and (Test-OwnedShellAlive $shell2)) 'shells 1 and 2 still alive'
        $refit = Wait-Until 2200 { (Get-PaneTrace 'pane_layout pane=2 cols=56 rows=29 x=560\.0 y=656\.0') -eq 4 }
        Check-Pane 'close_refits_remaining_panes' $refit 'remaining right pane fills column with 29 rows'
        $r.actions += 'first Ctrl+Alt+W closed pane 3, reaped its PTY, refitted pane 2, kept panes 1/2 alive'

        Chord-PaneKey $h $CA 0x57
        Start-Sleep -Milliseconds 600
        Save-PaneShot $h "r$round-15-last-pane.png"
        $closed2 = Wait-Until 1800 { (Get-PaneTrace 'pane_closed pane=2 remaining=1 active=1') -eq 1 }
        Check-Pane 'close_right_pane' $closed2 'second Ctrl+Alt+W closes pane 2 only'
        Wait-OwnedShellGone $shell2
        Check-Pane 'second_closed_pty_reaped' (-not (Test-OwnedShellAlive $shell2)) "shell $shell2 exited"
        Check-Pane 'last_pty_survives_second_close' ((Test-OwnedShellAlive $shell1) -and (-not $p.HasExited)) 'shell 1 and window still alive'
        Check-Pane 'single_remaining_geometry' ((Get-PaneTrace 'pane_layout pane=1 cols=56 rows=29 x=560\.0 y=656\.0') -eq 3) 'closing right sibling gives surviving pane the full cell without duplicate legacy log'
        $r.actions += 'second Ctrl+Alt+W closed pane 2 and reaped its PTY; pane 1 and window survived'

        $traceBeforeLast = Get-Log $script:roundLog
        Chord-PaneKey $h $CA 0x57
        $exited = $p.WaitForExit(7000)
        if (-not $exited) { throw 'Last Ctrl+Alt+W did not close the real application window' }
        $r.exit_code = $p.ExitCode
        Wait-OwnedShellGone $shell1
        $finalLog = Get-Log $script:roundLog
        Check-Pane 'last_close_exits_window_zero' ($p.HasExited -and $p.ExitCode -eq 0) "exit=$($p.ExitCode)"
        Check-Pane 'last_close_logged' ($finalLog -match 'window control=close') 'WM_CLOSE from last Ctrl+Alt+W'
        Check-Pane 'last_pty_reaped_on_exit' (-not (Test-OwnedShellAlive $shell1)) "shell $shell1 exited"
        Check-Pane 'all_owned_shells_reaped' ((-not (Test-OwnedShellAlive $shell1)) -and (-not (Test-OwnedShellAlive $shell2)) -and (-not (Test-OwnedShellAlive $shell3))) 'three fixture PowerShell processes gone'
        $r.actions += 'third Ctrl+Alt+W at last pane closed the window normally; final shell reaped'
        Start-Sleep -Milliseconds 250

        Check-Pane 'no_pane_errors_in_diagnostics' (@([regex]::Matches($finalLog, '(?i)panicked at|thread .* panicked|failed to (?:spawn|initialize)')).Count -eq 0) 'no panic/spawn diagnostic'
        Check-Pane 'stdout_is_empty' ((Get-Item -LiteralPath $stdout).Length -eq 0) 'GUI stdout contains no diagnostic text'
        $configHashAfter = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash
        Check-Pane 'config_bytes_preserved' ($configHashBefore -eq $configHashAfter) 'no settings change in this split test'
        $r.config_unchanged = ($configHashBefore -eq $configHashAfter)
        $r.stdout_bytes = (Get-Item -LiteralPath $stdout).Length
        $r.stdout_sha256 = (Get-FileHash -LiteralPath $stdout -Algorithm SHA256).Hash.ToLowerInvariant()
        $r.stderr_bytes = (Get-Item -LiteralPath $script:roundLog).Length
        $r.stderr_sha256 = (Get-FileHash -LiteralPath $script:roundLog -Algorithm SHA256).Hash.ToLowerInvariant()
        $script:activeRound = $r
        $result.screenshots += $r.screenshots
    }
    catch {
        $r.error = $_.Exception.Message
        $result.status = 'failed'
        $result.passed = $false
        throw
    }
    finally {
        if ($null -ne $p) {
            $p.Refresh()
            if (-not $p.HasExited) {
                try { [void](Stop-Gpui) } catch { $r.actions += "cleanup window warning: $($_.Exception.Message)" }
            }
        }
        if ($null -ne $script:ownedShells) {
            foreach ($entry in $script:ownedShells.GetEnumerator()) {
                try {
                    $entry.Value.Refresh()
                    if (-not $entry.Value.HasExited -and $entry.Value.ProcessName -eq 'pwsh') {
                        Stop-Process -Id $entry.Key -Force -ErrorAction Stop
                        $r.actions += "cleanup killed owned fixture shell $($entry.Key)"
                    }
                } catch { $r.actions += "cleanup shell $($entry.Key) warning: $($_.Exception.Message)" }
            }
        }
        $r.completed_at = (Get-Date).ToString('o')
        if ($r.error -eq $null -and $result.status -eq 'running') {
            $r.stderr_bytes = (Get-Item -LiteralPath $script:roundLog).Length
            $r.stderr_sha256 = (Get-FileHash -LiteralPath $script:roundLog -Algorithm SHA256).Hash.ToLowerInvariant()
        }
    }
}

$failure = $null
try {
    foreach ($round in 1..2) {
        Invoke-PaneRound $round
    }
    $result.status = 'ok'
    $result.passed = $true
}
catch {
    $failure = $_
    $result.status = 'failed'
    $result.passed = $false
    $result['error'] = $failure.Exception.Message
}
finally {
    $result.completed_at = (Get-Date).ToString('o')
    $result['checks_true'] = @($script:checks.Values | Where-Object { $_ }).Count
    $result['checks_total'] = $script:checks.Count
    Write-PaneResult
}
if ($null -ne $failure) {
    Write-Error $failure
    exit 1
}
Write-Output "PANES_OK rounds=2 checks=$($result.checks_true)/$($result.checks_total) screenshots=$($result.screenshots.Count) exe=$exe"
Write-Output ([IO.File]::ReadAllText($resultPath))
