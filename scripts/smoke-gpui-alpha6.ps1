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
$result = [ordered]@{
    schema = 1
    name = 'rustshell-gpui-alpha6-chrome'
    started_at = (Get-Date).ToString('o')
    executable = $exe
    executable_bytes = (Get-Item -LiteralPath $exe).Length
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    isolated_config = $configPath
    input_method = 'Windows SendInput: real mouse clicks and drag, keyboard Ctrl+comma, Escape and terminal text'
    checks = [ordered]@{}
    rounds = [ordered]@{}
    screenshots = @()
    status = 'running'
    passed = $false
}

function Get-SharedDigest([string]$Path) {
    $bytes = $utf8.GetBytes((Read-SharedText $Path))
    return ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))).ToLowerInvariant()
}

function Get-TraceCount([string]$Path, [string]$Pattern) {
    return [int]([regex]::Matches((Get-Log $Path), $Pattern)).Count
}

function Save-RoundShot {
    param([IntPtr]$Handle, [int]$Number, [string]$Suffix)
    $name = "r$Number-$Suffix.png"
    Save-WindowShot -Handle $Handle -OutDir $outDir -FileName $name
    $script:result.screenshots += $name
    $script:result.rounds[[string]$Number].screenshots += $name
    return $name
}

function Assert-OwnedForeground([IntPtr]$Handle) {
    for ($attempt = 0; $attempt -lt 8; $attempt++) {
        if ([RustShellGpuiNative]::GetForegroundWindow() -eq $Handle) { return }
        if ([RustShellGpuiRecovery]::Recover($Handle)) {
            Start-Sleep -Milliseconds 150
            if ([RustShellGpuiNative]::GetForegroundWindow() -eq $Handle) { return }
        }
        [void][RustShellGpuiNative]::Focus($Handle)
        Start-Sleep -Milliseconds 240
    }
    if ([RustShellGpuiNative]::GetForegroundWindow() -ne $Handle) {
        $foreground = [RustShellGpuiNative]::GetForegroundWindow()
        $fgProcess = Get-Process | Where-Object { $_.MainWindowHandle -eq $foreground } | Select-Object -First 1
        $fgName = if ($null -ne $fgProcess) { "$($fgProcess.ProcessName) pid=$($fgProcess.Id) title=[$($fgProcess.MainWindowTitle)]" } else { "hwnd=$foreground" }
        throw "The owned RustShell window did not hold the foreground for real input (owned=$Handle foreground=$fgName)."
    }
}

function Invoke-OwnedClick {
    param([IntPtr]$Handle, [int]$Left, [int]$Top, [int]$RelativeX, [int]$RelativeY)
    Assert-OwnedMouseTarget $Handle ($Left + $RelativeX) ($Top + $RelativeY)
    [RustShellGpuiNative]::ClickAt($Left + $RelativeX, $Top + $RelativeY)
    Start-Sleep -Milliseconds 140
}

function Assert-OwnedMouseTarget([IntPtr]$Handle, [int]$X, [int]$Y) {
    for ($attempt = 0; $attempt -lt 3; $attempt++) {
        if ([RustShellGpuiNative]::GetForegroundWindow() -eq $Handle) { return }
        [void][RustShellGpuiRecovery]::Recover($Handle)
        Start-Sleep -Milliseconds 120
        if ([RustShellGpuiNative]::GetForegroundWindow() -eq $Handle) { return }
        if ([RustShellGpuiRecovery]::RaiseTopmost($Handle) -and [RustShellGpuiRecovery]::OwnsPoint($Handle, $X, $Y)) {
            Write-Host "real_mouse_target=owned_topmost hwnd=$($Handle.ToInt64()) screen=$X,$Y"
            return
        }
    }
    throw "Neither the owned window nor its real-mouse target was available at $X,$Y (hwnd=$($Handle.ToInt64()))."
}

function Invoke-OwnedTap {
    param([IntPtr]$Handle, [int]$VirtualKey)
    Assert-OwnedForeground $Handle
    [RustShellGpuiNative]::Tap([uint16]$VirtualKey, $false)
}

function Invoke-Alpha6Round {
    param([int]$Number)
    $round = [ordered]@{
        number = $Number
        started_at = (Get-Date).ToString('o')
        instances = @()
        screenshots = @()
    }
    $script:result.rounds[[string]$Number] = $round
    $stderr1 = Join-Path $outDir "alpha6-stderr-$Number-1.txt"
    $stdout1 = Join-Path $outDir "alpha6-stdout-$Number-1.txt"
    $stderr2 = Join-Path $outDir "alpha6-stderr-$Number-2.txt"
    $stdout2 = Join-Path $outDir "alpha6-stdout-$Number-2.txt"
    foreach ($owned in @($stderr1, $stdout1, $stderr2, $stdout2, $ackPath, $receivedPath)) {
        if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
    }
    $script:ownedShellPid = $null
    try {
        # First instance: real clicks/keys/drag and the custom close control.
        if (-not (Start-Gpui $exe $outDir $configPath $stdout1 $stderr1)) { throw 'RustShell did not create its main window.' }
        $p = $script:appProcess
        $h = $p.MainWindowHandle
        Require-Check "r${Number}_real_shell_ready" (Wait-Until 8000 { (Test-Path -LiteralPath $readyPath) -and (Get-Log $stderr1) -match 'layout cols=' -and (Get-Log $stderr1) -match 'started profile=gpui-sample .* pid=\d+' }) 'fixture ready and layout measured'
        $startLog = Get-Log $stderr1
        if ($startLog -notmatch 'started profile=gpui-sample .* pid=(\d+)') { throw 'Could not identify the fixture shell PID.' }
        $script:ownedShellPid = [int]$Matches[1]
        $initial = Get-WindowRect $h
        $client = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
        $instance1 = [ordered]@{
            child_pid = $p.Id; shell_pid = $script:ownedShellPid; window_handle = $h.ToInt64()
            started_at = (Get-Date).ToString('o'); window_title = $p.MainWindowTitle
            initial_rect = $initial; client_rect = $client; close_method = 'clicked custom titlebar close control'
        }
        $round.instances += $instance1
        Assert-OwnedForeground $h
        Start-Sleep -Milliseconds 240
        [void](Get-Log $stderr1)
        $firstShot = Save-RoundShot $h $Number 'i1-terminal-clean-header'
        Require-Check "r${Number}_real_window_foreground_before_input" ([RustShellGpuiNative]::GetForegroundWindow() -eq $h) 'owned foreground'

        # At the default 1120 px client width: controls occupy 3*34 + 2*8 + 24
        # = 142 px; SETTINGS is 132 px wide with a 20 px right margin.
        $settingsX = $client.Width - 142 - 20 - 66
        $instance1.settings_click_relative = [ordered]@{ x = $settingsX; y = 32 }
        $hit = [RustShellGpuiNative]::HitTest($h, $client.Left + $settingsX, $client.Top + 32)
        $instance1.settings_hit_test = $hit
        Invoke-OwnedClick $h $client.Left $client.Top $settingsX 32
        Require-Check "r${Number}_mouse_settings_opens_modal" (Wait-Until 2200 { (Get-TraceCount $stderr1 'settings open rows=10') -eq 1 }) 'mouse click on simplified SETTINGS pill'
        Start-Sleep -Milliseconds 180
        [void](Save-RoundShot $h $Number 'i1-settings-open-by-mouse')
        Invoke-OwnedTap $h 0x1B
        Require-Check "r${Number}_escape_closes_modal" (Wait-Until 1800 { (Get-TraceCount $stderr1 'settings close') -eq 1 }) 'Escape closed modal'
        Start-Sleep -Milliseconds 200
        [void](Save-RoundShot $h $Number 'i1-terminal-after-mouse-settings')

        Assert-OwnedForeground $h
        [RustShellGpuiNative]::Chord([uint16]0x11, [uint16]0xBC)
        Require-Check "r${Number}_keyboard_shortcut_still_opens_modal" (Wait-Until 2200 { (Get-TraceCount $stderr1 'settings open rows=10') -eq 2 }) 'Ctrl+comma still opens settings'
        Start-Sleep -Milliseconds 140
        [void](Save-RoundShot $h $Number 'i1-settings-open-by-keyboard')
        Invoke-OwnedTap $h 0x1B
        Require-Check "r${Number}_escape_after_shortcut_closes" (Wait-Until 1800 { (Get-TraceCount $stderr1 'settings close') -eq 2 }) 'second Escape restored terminal'
        Start-Sleep -Milliseconds 160

        # Real terminal input after closing the sheet, acknowledged by the fixture.
        foreach ($vk in @(0x47, 0x50, 0x55, 0x49, 0x50, 0x41, 0x53, 0x53)) {
            Invoke-OwnedTap $h $vk
            Start-Sleep -Milliseconds 300
        }
        Invoke-OwnedTap $h 0x0D
        $acked = Wait-Until 3500 { (Test-Path -LiteralPath $receivedPath) }
        Start-Sleep -Milliseconds 170
        [void](Save-RoundShot $h $Number 'i1-terminal-input-acknowledged')
        $received = if (Test-Path -LiteralPath $receivedPath) { Read-SharedText $receivedPath } else { '<no line>' }
        Require-Check "r${Number}_terminal_still_receives_real_keys" ($acked -and $received -ceq 'gpuipass' -and (Test-Path -LiteralPath $ackPath)) "received=[$received]"

        # Close through the real custom titlebar button while this owned window
        # still holds focus after typed input.
        Invoke-OwnedClick $h $client.Left $client.Top ($client.Width - 41) 32
        $exited = $p.WaitForExit(5000)
        Require-Check "r${Number}_custom_close_exits_cleanly" ($exited -and $p.ExitCode -eq 0) 'real titlebar close control'
        $instance1.exit_code = $p.ExitCode
        $instance1.child_gone = $exited
        $shellGone = Wait-Until 5000 { $null -eq (Get-Process -Id $script:ownedShellPid -ErrorAction SilentlyContinue) }
        Require-Check "r${Number}_fixture_shell_reaped" $shellGone 'controlled pwsh exited'
        Start-Sleep -Milliseconds 180
        $instance1.stdout_bytes = (Get-Item -LiteralPath $stdout1).Length
        $instance1.stderr_bytes = (Get-Item -LiteralPath $stderr1).Length
        $instance1.stderr_sha256 = Get-SharedDigest $stderr1
        $instance1.finished_at = (Get-Date).ToString('o')
        $script:ownedShellPid = $null
        Require-Check "r${Number}_first_stdout_empty" ($instance1.stdout_bytes -eq 0) 'unexpected stdout'
        $trace1 = Get-Log $stderr1
        Require-Check "r${Number}_expected_console_traces_only" ($trace1 -notmatch '(?i)panicked|thread .* panicked|update check_failed|error:') 'unexpected error trace'

        # Fresh second process, same config: launch, exercise the remaining
        # blank drag surface, take a post-drag capture, then close normally.
        $configHashAfterFirst = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if (-not (Start-Gpui $exe $outDir $configPath $stdout2 $stderr2)) { throw 'RustShell did not create its restarted window.' }
        $p2 = $script:appProcess
        $h2 = $p2.MainWindowHandle
        Require-Check "r${Number}_restart_loads_real_fixture" (Wait-Until 8000 { (Get-Log $stderr2) -match 'layout cols=' -and (Get-Log $stderr2) -match 'started profile=gpui-sample .* pid=\d+' }) 'second process layout and real shell'
        $log2 = Get-Log $stderr2
        if ($log2 -notmatch 'started profile=gpui-sample .* pid=(\d+)') { throw 'Could not identify restarted fixture shell PID.' }
        $script:ownedShellPid = [int]$Matches[1]
        $client2 = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h2))
        Assert-OwnedMouseTarget $h2 ($client2.Left + 650) ($client2.Top + 32)
        Start-Sleep -Milliseconds 250
        [void](Save-RoundShot $h2 $Number 'i2-restarted-clean-header')
        $beforeDrag = Get-WindowRect $h2
        $beforeDragCount = Get-TraceCount $stderr2 'window control=drag native_queued=true'
        $dragDispatched = [RustShellGpuiNative]::DragFrom($client2.Left + 650, $client2.Top + 32, 48, 32, 8)
        $dragMoved = Wait-Until 2000 {
            $now = Get-WindowRect $h2
            return ($now.Left -eq ($beforeDrag.Left + 48) -and $now.Top -eq ($beforeDrag.Top + 32) -and $now.Width -eq $beforeDrag.Width -and $now.Height -eq $beforeDrag.Height)
        }
        $afterDrag = Get-WindowRect $h2
        $afterDragCount = Get-TraceCount $stderr2 'window control=drag native_queued=true'
        Start-Sleep -Milliseconds 180
        [void](Save-RoundShot $h2 $Number 'i2-after-titlebar-drag')
        Require-Check "r${Number}_blank_titlebar_drag_still_moves_window" ($dragDispatched -and $dragMoved -and $afterDragCount -gt $beforeDragCount) 'expected native movement +48,+32 with the same window size'
        $instance2 = [ordered]@{
            child_pid = $p2.Id; shell_pid = $script:ownedShellPid; window_handle = $h2.ToInt64()
            started_at = (Get-Date).ToString('o'); window_title = $p2.MainWindowTitle
            initial_rect = $beforeDrag; client_rect = $client2; close_method = 'normal WM_CLOSE after real titlebar drag'
            drag = [ordered]@{ dispatched = $dragDispatched; before = $beforeDrag; after = $afterDrag; native_events_before = $beforeDragCount; native_events_after = $afterDragCount }
        }
        $round.instances += $instance2
        $exit2 = Stop-Gpui
        Require-Check "r${Number}_restart_closes_normally" ($exit2 -eq 0) 'normal WM_CLOSE exit'
        $instance2.exit_code = $exit2
        $instance2.child_gone = $p2.HasExited
        Require-Check "r${Number}_restarted_fixture_shell_reaped" (Wait-Until 5000 { $null -eq (Get-Process -Id $script:ownedShellPid -ErrorAction SilentlyContinue) }) 'restarted controlled shell exited'
        $instance2.stdout_bytes = (Get-Item -LiteralPath $stdout2).Length
        $instance2.stderr_bytes = (Get-Item -LiteralPath $stderr2).Length
        $instance2.stderr_sha256 = Get-SharedDigest $stderr2
        $instance2.finished_at = (Get-Date).ToString('o')
        $script:ownedShellPid = $null
        Require-Check "r${Number}_second_stdout_empty" ($instance2.stdout_bytes -eq 0) 'unexpected stdout'
        $configHashAfterSecond = (Get-FileHash -LiteralPath $configPath -Algorithm SHA256).Hash.ToLowerInvariant()
        $instance2.isolated_config_unchanged = ($configHashAfterFirst -eq $configHashAfterSecond)
        Require-Check "r${Number}_read_only_round_preserves_config" $instance2.isolated_config_unchanged 'opening the modal and ordinary terminal input changed no settings'
        $round.completed_at = (Get-Date).ToString('o')
    } finally {
        $script:appProcess.Refresh()
        if (-not $script:appProcess.HasExited) { [void](Stop-Gpui) }
        if ($null -ne $script:ownedShellPid -and (Get-Process -Id $script:ownedShellPid -ErrorAction SilentlyContinue)) {
            Stop-Process -Id $script:ownedShellPid -Force -ErrorAction SilentlyContinue
        }
        $script:ownedShellPid = $null
    }
}

try {
    # Keep a blinking caret out of deterministic capture comparisons while
    # retaining a real underscore cursor and UTF-8 terminal output.
    $configData = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json -AsHashtable
    $configData['appearance'] = [ordered]@{ font_family = 'JetBrains Mono'; font_size = 16.0; line_height = 1.35; padding = 12.0 }
    $configData['terminal'] = [ordered]@{ scrollback = 10000; cursor_style = 'underline'; cursor_blink = $false; copy_on_select = $false; right_click_paste = $true }
    [IO.File]::WriteAllText($configPath, ($configData | ConvertTo-Json -Depth 12), $utf8)

    $sampleLines = @(
        '[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)',
        '$esc = [char]27',
        '$ack = Join-Path $PSScriptRoot "gpui-input-ack.txt"',
        '$ready = Join-Path $PSScriptRoot "alpha6-ready.txt"',
        '[IO.File]::WriteAllText($ready, "READY")',
        '[Console]::WriteLine("RustShell alpha.6 / clean titlebar regression")',
        '[Console]::WriteLine("alpha beta gamma delta 0123456789")',
        'foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m        " + $esc + "[0m  ") }',
        '[Console]::WriteLine(); [Console]::WriteLine()',
        '[Console]::Write("PS E:\RustShell> ")',
        '$line = [Console]::ReadLine()',
        '[IO.File]::WriteAllText((Join-Path $PSScriptRoot "alpha6-received.txt"), $line, [Text.UTF8Encoding]::new($false))',
        'if ($line -eq "gpuipass") { [IO.File]::WriteAllText($ack, $line, [Text.UTF8Encoding]::new($false)) }',
        'Start-Sleep -Seconds 600'
    )
    [IO.File]::WriteAllText($samplePath, (($sampleLines -join "`r`n") + "`r`n"), $utf8)
    $readyPath = Join-Path $outDir 'alpha6-ready.txt'
    $ackPath = Join-Path $outDir 'gpui-input-ack.txt'
    $receivedPath = Join-Path $outDir 'alpha6-received.txt'
    if (Test-Path -LiteralPath $readyPath) { Remove-Item -LiteralPath $readyPath -Force }

    $versionPath = Join-Path $outDir 'version.txt'
    $versionProcess = Start-Process -FilePath $exe -ArgumentList '--version' -Wait -PassThru -RedirectStandardOutput $versionPath
    $version = (Get-Content -LiteralPath $versionPath -Raw).Trim()
    $result.version = $version
    Require-Check 'version_is_alpha6' ($versionProcess.ExitCode -eq 0 -and $version -eq 'RustShell GPUI 0.1.0-alpha.6') $version

    Invoke-Alpha6Round 1
    Invoke-Alpha6Round 2
    $bad = @($result.checks.GetEnumerator() | Where-Object { -not $_.Value })
    if ($bad.Count -ne 0) { throw 'One or more real-input checks failed.' }
    $result.completed_at = (Get-Date).ToString('o')
    $result.checks_total = $result.checks.Count
    $result.checks_true = @($result.checks.GetEnumerator() | Where-Object { $_.Value }).Count
    $result.png_files = @($result.screenshots).Count
    $result.status = 'ok'
    $result.passed = $true
} catch {
    $script:runFailure = $_.Exception.Message
    $result.completed_at = (Get-Date).ToString('o')
    $result.error = $script:runFailure
    $result.status = 'failed'
    $result.passed = $false
    $result.checks_total = $result.checks.Count
    $result.checks_true = @($result.checks.GetEnumerator() | Where-Object { $_.Value -eq $true }).Count
} finally {
    if ($null -ne $script:appProcess) {
        $script:appProcess.Refresh()
        if (-not $script:appProcess.HasExited) {
            try { [void](Stop-Gpui) } catch { }
        }
    }
    $hashes = [ordered]@{}
    foreach ($name in $result.screenshots) {
        $path = Join-Path $outDir $name
        $hashes[$name] = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    $result.screenshot_hashes = $hashes
    $resultPath = Join-Path $outDir 'result.json'
    [IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 16), $utf8)
}
Write-Output "status=$($result.status) passed=$($result.passed) checks=$($result.checks_true)/$($result.checks_total) png=$(@($result.screenshots).Count)"
if (-not $result.passed) { throw "alpha.6 GUI smoke failed: $($result.error)" }
