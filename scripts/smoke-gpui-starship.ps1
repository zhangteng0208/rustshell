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
    # A foreground IME or a just-captured frame can delay normal close delivery.
    # Alternate the framework close request and WM_CLOSE; never force-kill here.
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

# Alpha.8 Starship and SpaceX prompt smoke. The native-input and capture helpers
# above are shared with the alpha.6 GUI regression. Every input below is sent
# to our own process; user profiles, registry values and installed binaries
# are never modified by this harness.
$ErrorActionPreference = 'Stop'
$script:appProcess = $null
$script:shellPids = [Collections.Generic.List[int]]::new()
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class RustShellStarshipKeys {
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    static bool Extended(byte vk) { return vk >= 0x21 && vk <= 0x28; }
    static void Down(byte vk) { keybd_event(vk, 0, Extended(vk) ? 1u : 0u, UIntPtr.Zero); Thread.Sleep(42); }
    static void Up(byte vk) { keybd_event(vk, 0, Extended(vk) ? 3u : 2u, UIntPtr.Zero); Thread.Sleep(42); }
    public static void ReleaseModifiers() {
        for (int attempt = 0; attempt < 3; attempt++) {
            keybd_event(0x11, 0, 2u, UIntPtr.Zero);
            keybd_event(0x12, 0, 2u, UIntPtr.Zero);
            keybd_event(0x10, 0, 2u, UIntPtr.Zero);
            keybd_event(0x5B, 0, 2u, UIntPtr.Zero);
            keybd_event(0x5C, 0, 2u, UIntPtr.Zero);
            Thread.Sleep(72);
        }
    }
    public static void Chord(byte[] mods, byte key) {
        foreach (byte m in mods) Down(m);
        try { Down(key); Up(key); } finally { for (int i = mods.Length - 1; i >= 0; i--) Up(mods[i]); }
    }
    public static void Type(string text) {
        ReleaseModifiers();
        foreach (char ch in text) {
            if (char.IsLetter(ch)) Down((byte)char.ToUpperInvariant(ch));
            else if (char.IsDigit(ch)) Down((byte)ch);
            else if (ch == ' ') Down(0x20);
            else if (ch == '.') Down(0xBE);
            else if (ch == '-') Down(0xBD);
            else if (ch == '>') { Down(0x10); Down(0xBE); Up(0xBE); Up(0x10); }
            else if (ch == '$') { Down(0x10); Down(0x34); Up(0x34); Up(0x10); }
            else if (ch == ':') { Down(0x10); Down(0xBA); Up(0xBA); Up(0x10); }
            else throw new ArgumentException("Unsupported synthetic test character");
            Up(char.IsLetter(ch) ? (byte)char.ToUpperInvariant(ch) : ch == ' ' ? (byte)0x20 : ch == '.' ? (byte)0xBE : ch == '-' ? (byte)0xBD : (byte)ch);
        }
    }
}
'@
# SendInput Enter can occasionally be dropped after PrintWindow captures. Retry only
# while the expected choice has not been recorded; stop immediately once it commits.
function Send-EnterForSettingsChoice {
    param([string]$LogPath, [string]$Pattern, [int]$Target = 1, [int]$Attempts = 4)
    for ($attempt = 0; $attempt -lt $Attempts; $attempt++) {
        [RustShellGpuiNative]::Tap(0x0D, $false)
        if (Wait-TraceCount $LogPath $Pattern $Target 900) { return $true }
        Start-Sleep -Milliseconds 120
    }
    return $false
}
function Wait-TraceCount([string]$LogPath, [string]$Pattern, [int]$Minimum = 1, [int]$TimeoutMs = 8000) {
    return Wait-Until $TimeoutMs { (Get-TraceCount $LogPath $Pattern) -ge $Minimum }
}
function Assert-Trace([string]$LogPath, [string]$Pattern, [int]$Minimum = 1) {
    $count = Get-TraceCount $LogPath $Pattern
    Require-Check "trace_${Pattern}_occurrences" ($count -ge $Minimum) "expected at least $Minimum; saw $count in $LogPath"
}
function Assert-OurForeground([IntPtr]$Handle) {
    for ($i = 0; $i -lt 10; $i++) {
        if ([RustShellGpuiNative]::GetForegroundWindow() -eq $Handle) { return }
        [void][RustShellGpuiRecovery]::Recover($Handle)
        Start-Sleep -Milliseconds 100
    }
    if ([RustShellGpuiNative]::GetForegroundWindow() -ne $Handle) { throw 'The owned RustShell window did not hold foreground for synthetic input.' }
}
function Save-StarShot([IntPtr]$Handle, [string]$Directory, [string]$Name, [string]$ResultRelative) {
    Save-WindowShot -Handle $Handle -OutDir $Directory -FileName $Name
    $path = Join-Path $Directory $Name
    Require-Check ("capture_" + $Name) ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path).Length -gt 2000)) 'screenshot must contain a rendered frame'
    $script:result.screenshots += [ordered]@{ file = $ResultRelative; bytes = (Get-Item -LiteralPath $path).Length; sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }
}
function Get-OwnedShellPids([string]$LogPath) {
    $found = @()
    foreach ($line in ((Get-Log $LogPath) -split "`n")) {
        if ($line -match '\[rustshell:gpui\] started profile=starship-ui .* pid=(\d+)') { $found += [int]$Matches[1] }
        elseif ($line -match '\[rustshell:gpui:event\] pane_spawned pane=\d+ profile=starship-ui pid=(\d+)') { $found += [int]$Matches[1] }
    }
    return @($found | Sort-Object -Unique)
}
function Remember-Shells([string]$LogPath) {
    foreach ($id in @(Get-OwnedShellPids $LogPath)) { if (-not $script:shellPids.Contains($id)) { $script:shellPids.Add($id) } }
}
function Test-Reaped([int[]]$Ids) {
    return Wait-Until 5000 { @($Ids | Where-Object { $null -ne (Get-Process -Id $_ -ErrorAction SilentlyContinue) }).Count -eq 0 }
}
function Stop-OwnedApp([string]$Label) {
    $exit = Stop-Gpui
    $stdoutBytes = (Get-Item -LiteralPath $script:activeStdout).Length
    $script:activeApp = $script:appProcess
    $script:appProcess = $null
    Require-Check "${Label}_wm_close_exit_zero" ($exit -eq 0) "exit=$exit"
    Require-Check "${Label}_stdout_empty" ($stdoutBytes -eq 0) "bytes=$stdoutBytes"
    return [ordered]@{ exit_code = $exit; stdout_bytes = $stdoutBytes; stderr_sha256 = Get-SharedDigest $script:activeStderr }
}
function Send-CommandAndAcknowledge([IntPtr]$Handle, [string]$Command, [string]$AckPath, [string]$Token, [string]$Label) {
    $acked = $false
    # Feed the complete line through the real terminal clipboard shortcut.
    # This exercises the owned window and actual PTY without per-character
    # synthetic keystroke loss while a foreground IME is active.
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        Assert-OurForeground $Handle
        Set-Clipboard -Value $Command
        Start-Sleep -Milliseconds 120
        [RustShellStarshipKeys]::Chord([byte[]]@(0x11), 0x56)
        Start-Sleep -Milliseconds 220
        [RustShellStarshipKeys]::Chord([byte[]]@(), 0x0D)
        $waitMs = if ($attempt -eq 1) { 5000 } else { 9000 }
        $acked = Wait-Until $waitMs { (Test-Path -LiteralPath $AckPath) -and ([IO.File]::ReadAllText($AckPath).Contains($Token)) }
        if ($acked) { break }
        if (Test-Path -LiteralPath $AckPath) { Remove-Item -LiteralPath $AckPath -Force }
        if ($attempt -eq 1) {
            [RustShellStarshipKeys]::Chord([byte[]]@(0x11), 0x43)
            Start-Sleep -Milliseconds 450
        }
    }
    if (-not $acked) { Save-WindowShot -Handle $Handle -OutDir $outDir -FileName "${Label}-typing-failure.png" }
    Require-Check "${Label}_real_keyboard_input_acknowledged" $acked "expected [$Token] in $AckPath"
}
function Close-Settings([IntPtr]$Handle, [string]$LogPath, [int]$ExpectedClosures, [string]$Label) {
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        Assert-OurForeground $Handle
        [RustShellGpuiNative]::Tap(0x1B, $false)
        if (Wait-Until 1200 { (Get-TraceCount $LogPath 'settings close') -ge $ExpectedClosures }) { Start-Sleep -Milliseconds 180; return $true }
    }
    return $false
}
function Test-ManagedStarshipPrompt([string]$Preset, [string]$RuntimeDirectory = $runtimeDir) {
    $savedConfig = $env:STARSHIP_CONFIG
    $savedShell = $env:STARSHIP_SHELL
    try {
        $env:STARSHIP_CONFIG = Join-Path $RuntimeDirectory "rustshell-$Preset.toml"
        $env:STARSHIP_SHELL = 'powershell'
        foreach ($attempt in 1..3) {
            # Run the real renderer, not a mocked ANSI string. A cold Git call
            # must finish inside the managed budget without leaking a warning.
            $raw = (& $script:starshipSource prompt --status 0 --terminal-width 100 2>&1 | Out-String)
            $exitCode = $LASTEXITCODE
            $plain = $raw -replace "`e\[[0-9;?]*[ -/]*[@-~]", ''
            if ($exitCode -ne 0 -or $raw -match '(?i)\[WARN\]|timed out|\[ERROR\]') { return $false }
            if ($Preset -eq 'spacex') {
                # SpaceX renders slanted Powerline parallelograms in neutral
                # tokens plus the RustShell logo orange on Git status only.
                # Check both geometry and the exact fg/bg RGB emitted by the
                # real renderer, including black ink on the orange status bar.
                foreach ($section in @('Administrator', 'RustShell', 'main', '!?', '❯')) {
                    if ($plain -notmatch [regex]::Escape($section)) { return $false }
                }
                if ($plain -notmatch 'v\d+\.\d+\.\d+' -or $plain -notmatch ' \d{2}:\d{2}') { return $false }
                $capsules = [regex]::Matches($raw, '\[48;2;0;0;0;38;2;(\d+;\d+;\d+)m').Count
                if ($capsules -ne 6 -or ([regex]::Matches($raw, '')).Count -ne 6) { return $false }
                $allowedRgb = @('0;0;0', '58;58;63', '240;240;250', '254;119;21', '255;255;255')
                $observedRgb = @([regex]::Matches($raw, '(?:48|38);2;(\d+;\d+;\d+)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
                if ($observedRgb.Count -ne $allowedRgb.Count) { return $false }
                foreach ($rgb in $allowedRgb) { if ($rgb -notin $observedRgb) { return $false } }
                foreach ($span in @(
                    '48;2;0;0;0;38;2;255;255;255m',
                    '1;48;2;255;255;255;38;2;0;0;0m  Administrator ',
                    '48;2;0;0;0;38;2;58;58;63m',
                    '1;48;2;58;58;63;38;2;240;240;250m  ',
                    '48;2;0;0;0;38;2;240;240;250m',
                    '1;48;2;240;240;250;38;2;0;0;0m  main ',
                    '48;2;0;0;0;38;2;254;119;21m',
                    '1;48;2;254;119;21;38;2;0;0;0m !? ',
                    '48;2;0;0;0;38;2;254;119;21m',
                    '1;48;2;58;58;63;38;2;240;240;250m  ',
                    '1;48;2;255;255;255;38;2;0;0;0m  ',
                    '1;38;2;255;255;255m❯'
                )) {
                    if (-not $raw.Contains($span)) { return $false }
                }
                foreach ($oldGlyph in @('', '', '')) {
                    if ($raw.Contains($oldGlyph)) { return $false }
                }
            } elseif ($plain -notmatch 'RUSTSHELL') { return $false }
        }
        return $true
    } finally {
        if ($null -eq $savedConfig) { Remove-Item Env:STARSHIP_CONFIG -ErrorAction SilentlyContinue } else { $env:STARSHIP_CONFIG = $savedConfig }
        if ($null -eq $savedShell) { Remove-Item Env:STARSHIP_SHELL -ErrorAction SilentlyContinue } else { $env:STARSHIP_SHELL = $savedShell }
    }
}
function Write-FixtureConfig([string]$Path, [string]$Preset, [string]$WorkingDirectory) {
    $config = [ordered]@{
        version = 1; default_profile = 'starship-ui'; auto_discover_profiles = $false
        appearance = [ordered]@{ font_family = 'Maple Mono NF CN'; font_size = 16; line_height = 1.35; padding = 12 }
        terminal = [ordered]@{ scrollback = 10000; cursor_style = 'block'; cursor_blink = $false; copy_on_select = $false; right_click_paste = $true }
        starship = [ordered]@{ preset = $Preset }
        profiles = @([ordered]@{ id = 'starship-ui'; name = 'Starship UI'; program = $pwshPath; args = @('-NoLogo', '-NoProfile', '-NoExit'); cwd = $WorkingDirectory; env = [ordered]@{ RUSTSHELL_STARSHIP_FIXTURE = 'kept' } })
    }
    [IO.File]::WriteAllText($Path, ($config | ConvertTo-Json -Depth 12), $utf8)
}
function Save-Result {
    $result.finished_at = (Get-Date).ToString('o')
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 14), $utf8)
}

# NO_COLOR is present in the operator's desktop environment. Removing it only
# from this test host lets the real embedded Starship config paint its colors.
Remove-Item Env:NO_COLOR -ErrorAction SilentlyContinue
$profilePath = $PROFILE.CurrentUserCurrentHost
$profileHashBefore = if ($profilePath -and (Test-Path -LiteralPath $profilePath)) { (Get-FileHash -LiteralPath $profilePath -Algorithm SHA256).Hash } else { '<absent>' }
$result.name = 'rustshell-gpui-starship-alpha8'
$result.input_method = 'Real owned-window keyboard and mouse input, with Ctrl+V for PTY command text; Starship v1.27, real pwsh, isolated config and managed runtime'
$result.status = 'running'
$result.passed = $false
$starshipApplication = Get-Command -Name starship -CommandType Application | Select-Object -First 1
if ($null -eq $starshipApplication) { throw 'Starship is not available on this test host.' }
$script:starshipSource = [string]$starshipApplication.Source
$script:starshipSourceHash = (Get-FileHash -LiteralPath $script:starshipSource -Algorithm SHA256).Hash.ToLowerInvariant()
$result.host_starship_version = @(& $script:starshipSource --version)[0]
$result.host_starship_sha256 = $script:starshipSourceHash
$runtimeDir = Join-Path $outDir 'starship'
if (Test-Path -LiteralPath $runtimeDir) { Remove-Item -LiteralPath $runtimeDir -Recurse -Force }
foreach ($name in @('acknight','ackmono','ackoff','ackagain','ackrecover','ackspacex')) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}
$script:activeStdout = ''
$script:activeStderr = ''
$script:activeApp = $null
$script:hasSavedClipboard = $false
try {
    $script:savedClipboard = Get-Clipboard -Raw -ErrorAction Stop
    $script:hasSavedClipboard = $true
} catch {
    $script:savedClipboard = $null
}

function Invoke-StarshipRound([int]$Number) {
    $round = [ordered]@{ number = $Number; started_at = (Get-Date).ToString('o'); checks = [ordered]@{} }
    # Receipts must be produced by this round's real PTY, never inherited from
    # the preceding round in the same output directory.
    foreach ($name in @('acknight','ackmono','ackoff','ackagain')) {
        $staleReceipt = Join-Path $outDir $name
        if (Test-Path -LiteralPath $staleReceipt) { Remove-Item -LiteralPath $staleReceipt -Force }
    }
    Write-FixtureConfig $configPath 'night' $outDir
    $stdout1 = Join-Path $outDir "r$Number-instance1.stdout.txt"
    $stderr1 = Join-Path $outDir "r$Number-instance1.stderr.txt"
    foreach ($owned in @($stdout1, $stderr1)) { if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force } }
    $script:activeStdout = $stdout1; $script:activeStderr = $stderr1
    Require-Check "r${Number}_launch_night" (Start-Gpui $exe $outDir $configPath $stdout1 $stderr1) 'owned main window'
    $p = $script:appProcess; $h = $p.MainWindowHandle
    Require-Check "r${Number}_probe_ready_night" (Wait-TraceCount $stderr1 'starship probe_ready .*applied=true preset=night' 1 8000) 'real Starship initialization'
    Require-Check "r${Number}_first_pane_preset_night" (Wait-TraceCount $stderr1 'starship_prompt pane=1 preset=night profile=starship-ui' 1 5000) 'first PTY launch plan'
    Require-Check "r${Number}_first_layout" (Wait-Until 5000 { (Get-Log $stderr1) -match 'layout cols=\d+ rows=\d+' }) 'terminal layout'
    Start-Sleep -Milliseconds 2300
    $client = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
    $pids1 = @(Get-OwnedShellPids $stderr1); Remember-Shells $stderr1
    Require-Check "r${Number}_one_initial_pty" ($pids1.Count -eq 1) "pids=$($pids1 -join ',')"
    Save-StarShot $h $outDir "r$Number-01-night-native-prompt.png" "r$Number-01-night-native-prompt.png"
    Send-CommandAndAcknowledge $h 'Set-Content acknight nightok' (Join-Path $outDir 'acknight') 'nightok' "r${Number}_night"
    Start-Sleep -Milliseconds 320
    Save-StarShot $h $outDir "r$Number-02-night-command-output.png" "r$Number-02-night-command-output.png"

    # Mouse opens the real Starship selector. The keyboard selects and commits
    # Mono through the same dialog path; the existing pane is intentionally stable.
    Assert-OurForeground $h
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Require-Check "r${Number}_settings_open_mouse_chord" (Wait-TraceCount $stderr1 'settings open rows=11' 1 5000) 'Ctrl+, opens the 11-row sheet'
    Require-Check "r${Number}_settings_probe_ready_before_click" (Wait-TraceCount $stderr1 'starship probe_ready .*applied=true preset=night' 2 5000) 'settings probe finished before pointer input'
    Start-Sleep -Milliseconds 400
    Save-StarShot $h $outDir "r$Number-03-settings-night-ready.png" "r$Number-03-settings-night-ready.png"
    Invoke-OwnedClick $h $client.Left $client.Top 869 491
    Require-Check "r${Number}_real_mouse_opens_starship_menu" (Wait-TraceCount $stderr1 'settings menu_toggle row=10 label=Starship 提示符 open=true' 1 2500) 'mouse hit test'
    Start-Sleep -Milliseconds 180
    Assert-OurForeground $h
    [RustShellStarshipKeys]::Chord([byte[]]@(), 0x28)
    Start-Sleep -Milliseconds 300
    Save-StarShot $h $outDir "r$Number-04-menu-mono-highlight.png" "r$Number-04-menu-mono-highlight.png"
    Assert-OurForeground $h
    $commitTrace = Send-EnterForSettingsChoice $stderr1 'settings choose row=10 label=Starship 提示符 value=Mono · 冷白 saved=true' 1 4
    Require-Check "r${Number}_select_mono_commits" $commitTrace 'keyboard commit'
    Require-Check "r${Number}_mono_runtime_prepared" (Wait-TraceCount $stderr1 'starship preset_applied preset=mono pending_ready=true' 1 2500) 'runtime apply after choice'
    $saved = ([IO.File]::ReadAllText($configPath) | ConvertFrom-Json)
    Require-Check "r${Number}_mono_persisted" ($saved.starship.preset -ceq 'mono') 'settings.json preset=mono'
    Require-Check "r${Number}_profile_definition_preserved" (($saved.profiles[0].args -join ' ') -ceq '-NoLogo -NoProfile -NoExit' -and $saved.profiles[0].env.RUSTSHELL_STARSHIP_FIXTURE -ceq 'kept') 'persisted profile keeps original args/env'
    Start-Sleep -Milliseconds 360
    Save-StarShot $h $outDir "r$Number-05-settings-mono-saved.png" "r$Number-05-settings-mono-saved.png"
    Require-Check "r${Number}_escape_closes_after_mono" (Close-Settings $h $stderr1 1 "r${Number}_after_mono") 'Escape dismissed settings'
    Start-Sleep -Milliseconds 180

    # Horizontal split: both the first and second real PTYs remain alive, but
    # the newly created active pane alone gets the newly selected Mono preset.
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x0D)
    Require-Check "r${Number}_second_pane_inherits_mono_only" (Wait-TraceCount $stderr1 'starship_prompt pane=2 preset=mono profile=starship-ui' 1 5000) 'second pane launch plan'
    Require-Check "r${Number}_second_real_pty_spawned" (Wait-Until 5000 { @(Get-OwnedShellPids $stderr1).Count -eq 2 }) 'independent child process'
    Start-Sleep -Milliseconds 1700
    $pids1 = @(Get-OwnedShellPids $stderr1); Remember-Shells $stderr1
    Save-StarShot $h $outDir "r$Number-06-two-panes-night-mono.png" "r$Number-06-two-panes-night-mono.png"
    Send-CommandAndAcknowledge $h 'Set-Content ackmono monook' (Join-Path $outDir 'ackmono') 'monook' "r${Number}_mono_pane"
    Start-Sleep -Milliseconds 300
    Save-StarShot $h $outDir "r$Number-07-mono-command-output.png" "r$Number-07-mono-command-output.png"

    # Reopen: Mono is current. Mouse opens again; Home highlights Off; Enter commits.
    Assert-OurForeground $h
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Require-Check "r${Number}_settings_reopen" (Wait-TraceCount $stderr1 'settings open rows=11' 2 4500) 'second open'
    Require-Check "r${Number}_reopen_probe_ready_before_click" (Wait-TraceCount $stderr1 'starship probe_ready .*applied=true preset=mono' 1 5000) 'second settings probe finished before pointer input'
    Start-Sleep -Milliseconds 320
    Invoke-OwnedClick $h $client.Left $client.Top 869 491
    Require-Check "r${Number}_mouse_reopens_starship_menu" (Wait-TraceCount $stderr1 'settings menu_toggle row=10 label=Starship 提示符 open=true' 2 2500) 'second menu'
    Start-Sleep -Milliseconds 180
    Assert-OurForeground $h
    [RustShellStarshipKeys]::Chord([byte[]]@(), 0x24)
    Start-Sleep -Milliseconds 300
    Save-StarShot $h $outDir "r$Number-08-menu-off-highlight.png" "r$Number-08-menu-off-highlight.png"
    Assert-OurForeground $h
    $commitTrace = Send-EnterForSettingsChoice $stderr1 'settings choose row=10 label=Starship 提示符 value=原生 · 原配置 saved=true' 1 4
    Require-Check "r${Number}_select_off_commits" $commitTrace 'keyboard commit Off'
    Require-Check "r${Number}_off_runtime_prepared" (Wait-TraceCount $stderr1 'starship preset_applied preset=off pending_ready=false' 1 2500) 'Off clears active launch plan'
    $saved = ([IO.File]::ReadAllText($configPath) | ConvertFrom-Json)
    Require-Check "r${Number}_off_persisted" ($saved.starship.preset -ceq 'off') 'settings.json preset=off'
    Start-Sleep -Milliseconds 360
    Save-StarShot $h $outDir "r$Number-09-settings-off-saved.png" "r$Number-09-settings-off-saved.png"
    Require-Check "r${Number}_escape_closes_after_off" (Close-Settings $h $stderr1 2 "r${Number}_after_off") 'Escape dismissed settings'
    Start-Sleep -Milliseconds 180

    # A third native pane gets the native prompt. The earlier two keep their
    # already rendered Night and Mono surfaces.
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x0D)
    Require-Check "r${Number}_third_pane_off_uses_unmodified_launch" (Wait-TraceCount $stderr1 'pane_spawned pane=3 profile=starship-ui' 1 5000) 'third PTY starts'
    Require-Check "r${Number}_third_real_pty_spawned" (Wait-Until 5000 { @(Get-OwnedShellPids $stderr1).Count -eq 3 }) 'independent third child process'
    Start-Sleep -Milliseconds 1700
    $pids1 = @(Get-OwnedShellPids $stderr1); Remember-Shells $stderr1
    Require-Check "r${Number}_night_mono_logged_and_off_uninjected" ((Get-Log $stderr1) -match 'starship_prompt pane=1 preset=night' -and (Get-Log $stderr1) -match 'starship_prompt pane=2 preset=mono' -and (Get-TraceCount $stderr1 'starship_prompt pane=3') -eq 0) 'Night/Mono launch injections only; Off is intentionally uninjected'
    Save-StarShot $h $outDir "r$Number-10-three-panes-night-mono-off.png" "r$Number-10-three-panes-night-mono-off.png"
    Send-CommandAndAcknowledge $h 'Set-Content ackoff offok' (Join-Path $outDir 'ackoff') 'offok' "r${Number}_off_pane"
    Start-Sleep -Milliseconds 300
    Save-StarShot $h $outDir "r$Number-11-off-command-output.png" "r$Number-11-off-command-output.png"
    $round.instance1_pids = $pids1
    $round.instance1 = Stop-OwnedApp "r${Number}_instance1"
    Require-Check "r${Number}_all_three_shells_reaped" (Test-Reaped $pids1) 'three real pwsh processes exited with app'
    $trace1 = Get-Log $stderr1
    Require-Check "r${Number}_instance1_no_unexpected_errors" ($trace1 -notmatch '(?i)panicked|probe_failed|preset_apply_failed|save_failed|probe_start_failed') 'unexpected errors in real app log'

    # Same isolated config, fresh process: Off survives a restart and does not
    # auto-inject Starship into its first pane. Then turn Night back on and
    # prove it reaches only a newly created pane.
    $stdout2 = Join-Path $outDir "r$Number-instance2.stdout.txt"
    $stderr2 = Join-Path $outDir "r$Number-instance2.stderr.txt"
    foreach ($owned in @($stdout2, $stderr2)) { if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force } }
    $script:activeStdout = $stdout2; $script:activeStderr = $stderr2
    Require-Check "r${Number}_restart_same_config" (Start-Gpui $exe $outDir $configPath $stdout2 $stderr2) 'fresh main window'
    $p2 = $script:appProcess; $h2 = $p2.MainWindowHandle
    Require-Check "r${Number}_restart_off_no_runtime_application" (Wait-TraceCount $stderr2 'starship probe_ready .*applied=false preset=off' 1 8000) 'Off is loaded from disk'
    Require-Check "r${Number}_restart_first_pane_off" (Wait-TraceCount $stderr2 'started profile=starship-ui .* pid=\d+' 1 5000) 'restarted pane starts'
    Require-Check "r${Number}_restart_first_pane_uninjected" ((Get-TraceCount $stderr2 'starship_prompt pane=1') -eq 0) 'Off does not inject Starship into the restarted shell'
    Require-Check "r${Number}_restart_layout" (Wait-Until 5000 { (Get-Log $stderr2) -match 'layout cols=\d+ rows=\d+' }) 'layout'
    Start-Sleep -Milliseconds 2100
    $pids2 = @(Get-OwnedShellPids $stderr2); Remember-Shells $stderr2
    Require-Check "r${Number}_restart_pty" ($pids2.Count -eq 1) "pids=$($pids2 -join ',')"
    Save-StarShot $h2 $outDir "r$Number-12-restarted-off-plain.png" "r$Number-12-restarted-off-plain.png"
    $client2 = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h2))
    Assert-OurForeground $h2
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Require-Check "r${Number}_restart_settings_open" (Wait-TraceCount $stderr2 'settings open rows=11' 1 5000) 'open after restart'
    Require-Check "r${Number}_restart_probe_ready_before_click" (Wait-TraceCount $stderr2 'starship probe_ready .*applied=false preset=off' 2 5000) 'restart settings probe finished before pointer input'
    Start-Sleep -Milliseconds 380
    Save-StarShot $h2 $outDir "r$Number-13-settings-restarted-off-current.png" "r$Number-13-settings-restarted-off-current.png"
    Invoke-OwnedClick $h2 $client2.Left $client2.Top 869 491
    Require-Check "r${Number}_restart_mouse_dropdown" (Wait-TraceCount $stderr2 'settings menu_toggle row=10 label=Starship 提示符 open=true' 1 2500) 'dropdown after restart'
    Start-Sleep -Milliseconds 170
    Assert-OurForeground $h2
    [RustShellStarshipKeys]::Chord([byte[]]@(), 0x28)
    Start-Sleep -Milliseconds 300
    Save-StarShot $h2 $outDir "r$Number-14-menu-night-highlight.png" "r$Number-14-menu-night-highlight.png"
    Assert-OurForeground $h2
    $commitTrace = Send-EnterForSettingsChoice $stderr2 'settings choose row=10 label=Starship 提示符 value=Night · 品牌橙 saved=true' 1 4
    Require-Check "r${Number}_night_reselected_and_saved" $commitTrace 'Night commit'
    Require-Check "r${Number}_night_runtime_reprepared" (Wait-TraceCount $stderr2 'starship preset_applied preset=night pending_ready=true' 1 2500) 'runtime ready again'
    $saved = ([IO.File]::ReadAllText($configPath) | ConvertFrom-Json)
    Require-Check "r${Number}_night_persisted_again" ($saved.starship.preset -ceq 'night') 'settings.json preset=night'
    Start-Sleep -Milliseconds 350
    Save-StarShot $h2 $outDir "r$Number-15-settings-night-saved-again.png" "r$Number-15-settings-night-saved-again.png"
    Require-Check "r${Number}_escape_closes_restart_settings" (Close-Settings $h2 $stderr2 1 "r${Number}_restart") 'Escape dismissed restart settings'
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x0D)
    Require-Check "r${Number}_only_new_restart_pane_night" (Wait-TraceCount $stderr2 'starship_prompt pane=2 preset=night profile=starship-ui' 1 5000) 'new pane preset after reselect'
    Require-Check "r${Number}_restart_second_pty" (Wait-Until 5000 { @(Get-OwnedShellPids $stderr2).Count -eq 2 }) 'second distinct child after restart'
    Start-Sleep -Milliseconds 1750
    $pids2 = @(Get-OwnedShellPids $stderr2); Remember-Shells $stderr2
    Save-StarShot $h2 $outDir "r$Number-16-restarted-new-night-pane.png" "r$Number-16-restarted-new-night-pane.png"
    Send-CommandAndAcknowledge $h2 'Set-Content ackagain nightagain' (Join-Path $outDir 'ackagain') 'nightagain' "r${Number}_restart_night_pane"
    Start-Sleep -Milliseconds 300
    Save-StarShot $h2 $outDir "r$Number-17-night-again-output.png" "r$Number-17-night-again-output.png"
    $round.instance2_pids = $pids2
    $round.instance2 = Stop-OwnedApp "r${Number}_instance2"
    Require-Check "r${Number}_restart_shells_reaped" (Test-Reaped $pids2) 'restart children exited with app'
    Require-Check "r${Number}_instance2_no_unexpected_errors" ((Get-Log $stderr2) -notmatch '(?i)panicked|probe_failed|preset_apply_failed|save_failed|probe_start_failed') 'unexpected errors in restart log'

    # Availability recovery uses a test-owned, initially empty directory at
    # the head of the launched child's own PATH. The original desktop PATH and
    # installed Starship are untouched. Supplying a byte-identical local copy
    # of the real binary later makes the existing process' mouse retry succeed.
    $missingDir = Join-Path $outDir "missing-r$Number"
    if (Test-Path -LiteralPath $missingDir) { Remove-Item -LiteralPath $missingDir -Recurse -Force }
    New-Item -ItemType Directory -Path $missingDir | Out-Null
    $missingConfig = Join-Path $missingDir 'settings.json'
    Write-FixtureConfig $missingConfig 'night' $missingDir
    $missingStdout = Join-Path $missingDir 'stdout.txt'
    $missingStderr = Join-Path $missingDir 'stderr.txt'
    $script:activeStdout = $missingStdout; $script:activeStderr = $missingStderr
    $probeBin = Join-Path $outDir 'probe-bin'
    if (Test-Path -LiteralPath $probeBin) { Remove-Item -LiteralPath $probeBin -Recurse -Force }
    New-Item -ItemType Directory -Path $probeBin | Out-Null
    $savedParentPath = $env:PATH
    $filteredPath = @($savedParentPath -split ';' | Where-Object { $_ -and -not (Test-Path -LiteralPath (Join-Path $_ 'starship.exe') -PathType Leaf) })
    Require-Check "r${Number}_test_path_omits_installed_starship" ($filteredPath -contains 'C:\Windows\System32' -and -not ($filteredPath | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'starship.exe') -PathType Leaf })) 'filtered only inherited Starship lookup entries'
    $startedMissing = $false
    try {
        $env:PATH = $probeBin + ';' + ($filteredPath -join ';')
        $startedMissing = Start-Gpui $exe $missingDir $missingConfig $missingStdout $missingStderr
    } finally { $env:PATH = $savedParentPath }
    Require-Check "r${Number}_missing_launch" $startedMissing 'owned main window with restricted child PATH'
    $p3 = $script:appProcess; $h3 = $p3.MainWindowHandle
    Require-Check "r${Number}_missing_probe_unavailable" (Wait-TraceCount $missingStderr 'starship probe_unavailable' 1 7000) 'real probe reports unavailable'
    Require-Check "r${Number}_missing_layout" (Wait-Until 5000 { (Get-Log $missingStderr) -match 'layout cols=\d+ rows=\d+' }) 'native PowerShell still launches'
    Require-Check "r${Number}_missing_first_pane_native_fallback" (Wait-TraceCount $missingStderr 'started profile=starship-ui .* pid=\d+' 1 5000) 'native PowerShell starts despite logical Night selection'
    Require-Check "r${Number}_missing_first_pane_uninjected" ((Get-TraceCount $missingStderr 'starship_prompt pane=1') -eq 0) 'Night is not injected while Starship is unavailable'
    Start-Sleep -Milliseconds 2100
    $pids3 = @(Get-OwnedShellPids $missingStderr); Remember-Shells $missingStderr
    Require-Check "r${Number}_missing_fallback_pty" ($pids3.Count -eq 1) "pids=$($pids3 -join ',')"
    Save-StarShot $h3 $missingDir '01-native-fallback.png' "missing-r$Number/01-native-fallback.png"
    $client3 = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h3))
    Assert-OurForeground $h3
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Require-Check "r${Number}_missing_settings_open" (Wait-TraceCount $missingStderr 'settings open rows=11' 1 5000) 'open unavailable selector'
    Require-Check "r${Number}_settings_refresh_also_unavailable" (Wait-TraceCount $missingStderr 'starship probe_unavailable' 2 5000) 'background recheck fails cleanly'
    Start-Sleep -Milliseconds 360
    Save-StarShot $h3 $missingDir '02-settings-unavailable.png' "missing-r$Number/02-settings-unavailable.png"
    $script:environment_path_restored = ($env:PATH -ceq $savedParentPath)
    Require-Check "r${Number}_host_path_restored" $script:environment_path_restored 'the harness parent path is unchanged'
    $fixtureStarship = Join-Path $probeBin 'starship.exe'
    Require-Check "r${Number}_no_starship_before_recovery" (-not (Test-Path -LiteralPath $fixtureStarship)) 'child PATH still has no discoverable Starship'
    Copy-Item -LiteralPath $script:starshipSource -Destination $fixtureStarship
    Require-Check "r${Number}_recovery_binary_is_real_starship" ((Get-FileHash -LiteralPath $fixtureStarship -Algorithm SHA256).Hash.ToLowerInvariant() -ceq $script:starshipSourceHash) 'byte-identical real Starship binary'
    # The retry button occupies the same right-aligned control well.
    Invoke-OwnedClick $h3 $client3.Left $client3.Top 869 491
    Require-Check "r${Number}_retry_starts_real_probe" (Wait-TraceCount $missingStderr 'starship probe_started' 1 3000) 'mouse retry'
    Require-Check "r${Number}_retry_finds_starship" (Wait-TraceCount $missingStderr 'starship probe_ready .*applied=true preset=night' 1 8500) 'recheck now succeeds'
    Start-Sleep -Milliseconds 480
    Save-StarShot $h3 $missingDir '03-redetected-ready.png' "missing-r$Number/03-redetected-ready.png"
    Require-Check "r${Number}_escape_closes_availability_settings" (Close-Settings $h3 $missingStderr 1 "r${Number}_availability") 'Escape dismissed recovery settings'
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x0D)
    Require-Check "r${Number}_recovered_runtime_new_pane" (Wait-TraceCount $missingStderr 'starship_prompt pane=2 preset=night profile=starship-ui' 1 5000) 'new pane gets provisioned Night'
    Require-Check "r${Number}_recovered_second_pty" (Wait-Until 5000 { @(Get-OwnedShellPids $missingStderr).Count -eq 2 }) 'second child in recovery instance'
    Start-Sleep -Milliseconds 1700
    $pids3 = @(Get-OwnedShellPids $missingStderr); Remember-Shells $missingStderr
    Save-StarShot $h3 $missingDir '04-recovered-new-night-pane.png' "missing-r$Number/04-recovered-new-night-pane.png"
    Send-CommandAndAcknowledge $h3 'Set-Content ackrecover recoverok' (Join-Path $missingDir 'ackrecover') 'recoverok' "r${Number}_recovered_night"
    Start-Sleep -Milliseconds 300
    Save-StarShot $h3 $missingDir '05-recovered-night-output.png' "missing-r$Number/05-recovered-night-output.png"
    $round.missing_path_pids = $pids3
    $round.availability = Stop-OwnedApp "r${Number}_availability"
    Require-Check "r${Number}_availability_shells_reaped" (Test-Reaped $pids3) 'availability children exited with app'
    Require-Check "r${Number}_availability_no_unexpected_errors" ((Get-Log $missingStderr) -notmatch '(?i)panicked|probe_failed|preset_apply_failed|save_failed|probe_start_failed') 'no unexpected failures in availability recovery'
    Remove-Item -LiteralPath $probeBin -Recurse -Force

    # SpaceX is selected through the same real dropdown as every other theme.
    # Start on Night, move to the fourth entry with real arrow keys, commit,
    # then prove both isolation of the existing pane and the new SpaceX pane.
    $spacexDir = Join-Path $outDir "spacex-r$Number"
    if (Test-Path -LiteralPath $spacexDir) { Remove-Item -LiteralPath $spacexDir -Recurse -Force }
    New-Item -ItemType Directory -Path $spacexDir | Out-Null
    $spacexConfig = Join-Path $spacexDir 'settings.json'
    # Start in the repository root so this real Starship process renders all
    # six SpaceX capsules: account, directory, Git branch/status, Rust version
    # and clock. The isolated config and managed runtime still live in $spacexDir.
    $spacexWorkingDirectory = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
    Write-FixtureConfig $spacexConfig 'night' $spacexWorkingDirectory
    $spacexStdout = Join-Path $spacexDir 'stdout.txt'
    $spacexStderr = Join-Path $spacexDir 'stderr.txt'
    $script:activeStdout = $spacexStdout; $script:activeStderr = $spacexStderr
    # Give this app a private receipt path in its inherited environment. The
    # shell spawned later inherits it too; no file is written to the repo.
    $env:RUSTSHELLACK = Join-Path $spacexDir 'ackspacex'
    Require-Check "r${Number}_spacex_launch" (Start-Gpui $exe $spacexDir $spacexConfig $spacexStdout $spacexStderr) 'owned window for selecting SpaceX'
    $p4 = $script:appProcess; $h4 = $p4.MainWindowHandle
    Require-Check "r${Number}_spacex_probe_ready_before" (Wait-TraceCount $spacexStderr 'starship probe_ready .*applied=true preset=night' 1 8000) 'starts with Night before choosing SpaceX'
    Require-Check "r${Number}_spacex_first_pane_before" (Wait-TraceCount $spacexStderr 'starship_prompt pane=1 preset=night profile=starship-ui' 1 5000) 'existing pane starts on Night'
    Require-Check "r${Number}_spacex_layout" (Wait-Until 5000 { (Get-Log $spacexStderr) -match 'layout cols=\d+ rows=\d+' }) 'terminal layout before choosing SpaceX'
    Start-Sleep -Milliseconds 2100
    $client4 = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h4))
    $pids4 = @(Get-OwnedShellPids $spacexStderr); Remember-Shells $spacexStderr
    Require-Check "r${Number}_spacex_initial_pty" ($pids4.Count -eq 1) "pids=$($pids4 -join ',')"
    Save-StarShot $h4 $spacexDir '01-before-choice-night.png' "spacex-r$Number/01-before-choice-night.png"
    Assert-OurForeground $h4
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Require-Check "r${Number}_spacex_settings_open" (Wait-TraceCount $spacexStderr 'settings open rows=11' 1 5000) 'Ctrl+, opens settings in SpaceX scenario'
    Require-Check "r${Number}_spacex_settings_probe_before_click" (Wait-TraceCount $spacexStderr 'starship probe_ready .*applied=true preset=night' 2 5000) 'settings background probe finished before click'
    Start-Sleep -Milliseconds 380
    Invoke-OwnedClick $h4 $client4.Left $client4.Top 869 491
    Require-Check "r${Number}_spacex_mouse_opens_menu" (Wait-TraceCount $spacexStderr 'settings menu_toggle row=10 label=Starship 提示符 open=true' 1 2500) 'mouse hit test on Starship selector'
    Start-Sleep -Milliseconds 180
    Assert-OurForeground $h4
    [RustShellStarshipKeys]::Chord([byte[]]@(), 0x28)
    Start-Sleep -Milliseconds 220
    Assert-OurForeground $h4
    [RustShellStarshipKeys]::Chord([byte[]]@(), 0x28)
    Start-Sleep -Milliseconds 300
    Save-StarShot $h4 $spacexDir '02-menu-spacex-highlight.png' "spacex-r$Number/02-menu-spacex-highlight.png"
    Assert-OurForeground $h4
    $commitTrace = Send-EnterForSettingsChoice $spacexStderr 'settings choose row=10 label=Starship 提示符 value=SpaceX · 黑白斜切 saved=true' 1 4
    Require-Check "r${Number}_select_spacex_commits" $commitTrace 'keyboard commit of fourth preset'
    Require-Check "r${Number}_spacex_runtime_prepared" (Wait-TraceCount $spacexStderr 'starship preset_applied preset=spacex pending_ready=true' 1 2500) 'SpaceX runtime provisioned after choice'
    $saved = ([IO.File]::ReadAllText($spacexConfig) | ConvertFrom-Json)
    Require-Check "r${Number}_spacex_persisted" ($saved.starship.preset -ceq 'spacex') 'settings.json preset=spacex'
    Start-Sleep -Milliseconds 320
    Save-StarShot $h4 $spacexDir '03-settings-spacex-saved.png' "spacex-r$Number/03-settings-spacex-saved.png"
    Require-Check "r${Number}_escape_closes_spacex_settings" (Close-Settings $h4 $spacexStderr 1 "r${Number}_spacex") 'Escape dismissed SpaceX settings'
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x0D)
    Require-Check "r${Number}_new_pane_spacex" (Wait-TraceCount $spacexStderr 'starship_prompt pane=2 preset=spacex profile=starship-ui' 1 5000) 'new pane inherits the selected SpaceX preset'
    Require-Check "r${Number}_old_pane_keeps_night" ((Get-TraceCount $spacexStderr 'starship_prompt pane=1 preset=night') -eq 1 -and (Get-TraceCount $spacexStderr 'starship_prompt pane=1 preset=spacex') -eq 0) 'existing pane remains on Night'
    Require-Check "r${Number}_spacex_second_pty" (Wait-Until 5000 { @(Get-OwnedShellPids $spacexStderr).Count -eq 2 }) 'second distinct child after choosing SpaceX'
    Start-Sleep -Milliseconds 2200
    $pids4 = @(Get-OwnedShellPids $spacexStderr); Remember-Shells $spacexStderr
    Save-StarShot $h4 $spacexDir '04-night-and-spacex-panes.png' "spacex-r$Number/04-night-and-spacex-panes.png"
    # Capture an untyped, full-width SpaceX prompt first. This separates the
    # preset's neutral capsule palette from PowerShell's own command-line
    # syntax highlighting in captures taken after typing.
    Assert-OurForeground $h4
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x5A)
    Require-Check "r${Number}_spacex_zoom_for_clean_prompt" (Wait-TraceCount $spacexStderr 'pane_zoom zoomed=true pane=2 total=2' 1 3000) 'zoom the untouched SpaceX prompt for palette inspection'
    Start-Sleep -Milliseconds 460
    Save-StarShot $h4 $spacexDir '05-spacex-zoomed-prompt.png' "spacex-r$Number/05-spacex-zoomed-prompt.png"
    Assert-OurForeground $h4
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x5A)
    Require-Check "r${Number}_spacex_restored_for_command" (Wait-TraceCount $spacexStderr 'pane_zoom zoomed=false pane=2 total=2' 1 3000) 'restore the split before typing'
    Start-Sleep -Milliseconds 280
    # This scenario deliberately starts at the repository root so Starship
    # can detect Git and Rust. Pass the receipt path by environment instead of
    # requiring an unquoted absolute path in the synthetic keyboard input.
    try {
        Send-CommandAndAcknowledge $h4 'Set-Content $env:RUSTSHELLACK spacexok' (Join-Path $spacexDir 'ackspacex') 'spacexok' "r${Number}_spacex_pane"
    } finally {
        Remove-Item Env:RUSTSHELLACK -ErrorAction SilentlyContinue
    }
    Start-Sleep -Milliseconds 300
    Save-StarShot $h4 $spacexDir '06-spacex-command-output.png' "spacex-r$Number/06-spacex-command-output.png"
    Assert-OurForeground $h4
    [RustShellStarshipKeys]::Chord([byte[]]@(0x11, 0x12), 0x5A)
    Require-Check "r${Number}_spacex_zoom_for_inspection" (Wait-TraceCount $spacexStderr 'pane_zoom zoomed=true pane=2 total=2' 2 3000) 'zoom the new SpaceX pane again for the post-command capture'
    Start-Sleep -Milliseconds 420
    Save-StarShot $h4 $spacexDir '07-spacex-zoomed-output.png' "spacex-r$Number/07-spacex-zoomed-output.png"
    $round.spacex_pids = $pids4
    $round.spacex = Stop-OwnedApp "r${Number}_spacex"
    Require-Check "r${Number}_spacex_shells_reaped" (Test-Reaped $pids4) 'SpaceX scenario children exited with app'
    Require-Check "r${Number}_spacex_no_unexpected_errors" ((Get-Log $spacexStderr) -notmatch '(?i)panicked|probe_failed|preset_apply_failed|save_failed|probe_start_failed') 'no unexpected failures in SpaceX scenario'

    $spacexRuntimeDir = Join-Path $spacexDir 'starship'
    Require-Check "r${Number}_real_starship_prompts_clean" ((Test-ManagedStarshipPrompt 'night') -and (Test-ManagedStarshipPrompt 'mono') -and (Test-ManagedStarshipPrompt 'spacex' $spacexRuntimeDir)) 'Night, Mono and SpaceX: three real renders each, expected ink with exit 0 and no warning output'
    $round.managed_runtime = [ordered]@{}
    foreach ($file in @('bootstrap.ps1','starship-init.ps1','rustshell-night.toml','rustshell-mono.toml')) {
        $runtimePath = Join-Path $runtimeDir $file
        Require-Check "r${Number}_managed_${file}" ((Test-Path -LiteralPath $runtimePath) -and ((Get-Item -LiteralPath $runtimePath).Length -gt 0)) 'provisioned runtime artifact'
        $round.managed_runtime[$file] = (Get-FileHash -LiteralPath $runtimePath -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    $round.spacex_managed_runtime = [ordered]@{}
    foreach ($file in @('bootstrap.ps1','starship-init.ps1','rustshell-night.toml','rustshell-spacex.toml')) {
        $runtimePath = Join-Path $spacexRuntimeDir $file
        Require-Check "r${Number}_spacex_managed_${file}" ((Test-Path -LiteralPath $runtimePath) -and ((Get-Item -LiteralPath $runtimePath).Length -gt 0)) 'provisioned SpaceX scenario runtime artifact'
        $round.spacex_managed_runtime[$file] = (Get-FileHash -LiteralPath $runtimePath -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    $round.finished_at = (Get-Date).ToString('o')
    $script:result.rounds["$Number"] = $round
}

try {
    Invoke-StarshipRound 1
    Invoke-StarshipRound 2
    $profileHashAfter = if ($profilePath -and (Test-Path -LiteralPath $profilePath)) { (Get-FileHash -LiteralPath $profilePath -Algorithm SHA256).Hash } else { '<absent>' }
    Require-Check 'user_powershell_profile_unchanged' ($profileHashBefore -ceq $profileHashAfter) 'Starship integration only wrote the isolated managed directory'
    Require-Check 'no_no_color_in_app_environment' ($null -eq $env:NO_COLOR) 'test host removed inherited NO_COLOR before launching real app'
    $result.status = 'completed'
    $result.passed = $true
    $result.checks_passed = @($result.checks.Values | Where-Object { $_ }).Count
    Write-Output "Starship smoke passed: $($result.checks_passed) aggregate checks across two independent rounds."
} catch {
    $result.status = 'failed'
    $result.passed = $false
    $result.error = $_.Exception.Message
    if ($script:activeStderr -and (Test-Path -LiteralPath $script:activeStderr)) {
        $result.failure_tail = @((Get-Log $script:activeStderr) -split "`n" | Select-Object -Last 12)
    }
    Write-Output "Starship smoke failed: $($_.Exception.Message)"
} finally {
    if ($script:appProcess) {
        $script:appProcess.Refresh()
        if (-not $script:appProcess.HasExited) { Stop-Process -Id $script:appProcess.Id -Force }
    }
    foreach ($id in $script:shellPids) {
        if ($null -ne (Get-Process -Id $id -ErrorAction SilentlyContinue)) { Stop-Process -Id $id -Force }
    }
    $ownedProbeBin = Join-Path $outDir 'probe-bin'
    if ((Test-Path -LiteralPath $ownedProbeBin) -and $ownedProbeBin.StartsWith($outDir, [StringComparison]::OrdinalIgnoreCase)) { Remove-Item -LiteralPath $ownedProbeBin -Recurse -Force }
    try {
        if ($script:hasSavedClipboard) { Set-Clipboard -Value ([string]$script:savedClipboard) -ErrorAction Stop }
        else { Set-Clipboard -Value '' -ErrorAction SilentlyContinue }
    } catch { }
    Save-Result
}
if (-not $result.passed) { exit 1 }
