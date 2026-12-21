param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-gpui.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\gpui-redesign-trial')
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

function Get-DragLines {
    param([string]$Text)
    return @($Text -split "`r?`n" | Where-Object { $_ -like '`[rustshell:gpui:event`] window control=drag *' })
}

function Write-DragAck {
    param([string]$Path)
    [IO.File]::WriteAllText($Path, 'gpuipass', [Text.UTF8Encoding]::new($false))
}

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class RustShellWindowIcons {
    [DllImport("user32.dll", EntryPoint = "GetClassLongPtrW")]
    public static extern IntPtr GetClassLongPtr(IntPtr hWnd, int index);
}
'@

function Get-OwnedProcess {
    param([int]$ProcessId)
    return Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
}

function Get-TraceCount {
    param([string]$Path, [string]$Pattern)
    $log = Get-Log $Path
    return [int]([regex]::Matches($log, $Pattern)).Count
}

function Assert-OwnedForeground {
    param([IntPtr]$Handle)
    if ([RustShellGpuiNative]::GetForegroundWindow() -eq $Handle) { return }
    if (-not [RustShellGpuiNative]::Focus($Handle)) { throw 'Could not bring the owned RustShell window to the foreground.' }
    Start-Sleep -Milliseconds 180
    if ([RustShellGpuiNative]::GetForegroundWindow() -ne $Handle) { throw 'Another window took the foreground from the owned RustShell window.' }
}

function Invoke-OwnedClick {
    param([IntPtr]$Handle, [int]$Left, [int]$Top, [int]$RelativeX, [int]$RelativeY)
    Assert-OwnedForeground $Handle
    [RustShellGpuiNative]::ClickAt($Left + $RelativeX, $Top + $RelativeY)
    Start-Sleep -Milliseconds 180
    Assert-OwnedForeground $Handle
}

function Invoke-OwnedTap {
    param([IntPtr]$Handle, [int]$VirtualKey, [switch]$Extended)
    Assert-OwnedForeground $Handle
    [RustShellGpuiNative]::Tap([uint16]$VirtualKey, [bool]$Extended)
    Start-Sleep -Milliseconds 160
}

function Save-RoundShot {
    param([IntPtr]$Handle, [string]$OutDir, [int]$Number, [string]$Suffix)
    $name = "r$Number-$Suffix.png"
    Save-WindowShot -Handle $Handle -OutDir $OutDir -FileName $name
    $script:result.screenshots += $name
    $round = $script:result.rounds[[string]$Number]
    $round.screenshots += $name
    return $name
}

function Read-SettingsFile {
    param([string]$Path)
    $raw = Read-SharedText $Path
    if ([string]::IsNullOrWhiteSpace($raw)) { return $null }
    try { return ($raw | ConvertFrom-Json -Depth 16) } catch { return $null }
}

function Get-ExtractedIconInfo {
    param([string]$Path, [string]$OutDir, [int]$Number)
    $icon = [Drawing.Icon]::ExtractAssociatedIcon($Path)
    if (-not $icon) { throw 'ExtractAssociatedIcon returned no icon.' }
    $bitmap = $icon.ToBitmap()
    try {
        $center = $bitmap.GetPixel([int]($bitmap.Width / 2), [int]($bitmap.Height / 2))
        $name = "r$Number-00-extracted-application-icon.png"
        $bitmap.Save((Join-Path $OutDir $name), [Drawing.Imaging.ImageFormat]::Png)
        $script:result.screenshots += $name
        $script:result.rounds[[string]$Number].screenshots += $name
        return [ordered]@{ width = $bitmap.Width; height = $bitmap.Height; center_a = $center.A; center_r = $center.R; center_g = $center.G; center_b = $center.B; png = $name }
    } finally { $bitmap.Dispose(); $icon.Dispose() }
}

function Invoke-RedesignRound {
    param([int]$Number, [string]$Executable, [string]$OutDir)
    $round = [ordered]@{
        number = $Number; started_at = (Get-Date).ToString('o'); instances = @(); screenshots = @(); actions = @()
    }
    $script:result.rounds[[string]$Number] = $round
    $settingsPath = Join-Path $OutDir 'settings.json'
    $ack = Join-Path $OutDir 'gpui-input-ack.txt'
    # Each numbered round starts from the same minimal fixture configuration.
    # The second instance inside the round keeps the first instance's saved values.
    [IO.File]::WriteAllText($settingsPath, $config, $utf8)
    Remove-Item -LiteralPath $ack -Force -ErrorAction SilentlyContinue
    for ($instance = 1; $instance -le 2; $instance++) {
        $stdout = Join-Path $OutDir "gpui-stdout-$instance.txt"
        $stderr = Join-Path $OutDir "gpui-stderr-$instance.txt"
        $record = [ordered]@{ instance = $instance; started_at = (Get-Date).ToString('o') }
        $round.instances += $record
        Remove-Item -LiteralPath $ack -Force -ErrorAction SilentlyContinue
        try {
            $script:appProcess = $null
            if (-not (Start-Gpui -Executable $Executable -OutDir $OutDir -ConfigPath $settingsPath -Stdout $stdout -Stderr $stderr)) { throw "Instance $instance did not open a RustShell window." }
            $p = $script:appProcess
            Start-Sleep -Milliseconds 1400
            $p.Refresh()
            $h = [IntPtr]$p.MainWindowHandle
            if ($h -eq [IntPtr]::Zero) { throw 'The owned RustShell window has no HWND.' }
            $record.window_handle = $h.ToInt64()
            $record.executable = $p.Path
            Assert-OwnedForeground $h
            $log = Get-Log $stderr
            if ($log -notmatch '\[rustshell:gpui\] started profile=gpui-sample') { throw 'The owned PTY fixture did not start.' }
            $pidMatch = [regex]::Match($log, 'started profile=gpui-sample .* pid=(\d+)')
            if (-not $pidMatch.Success) { throw 'The child PID was absent from the startup trace.' }
            $childId = [int]$pidMatch.Groups[1].Value
            $record.child_pid = $childId
            $childAlive = Wait-Until 3000 { $null -ne (Get-OwnedProcess $childId) }
            $child = if ($childAlive) { Get-OwnedProcess $childId } else { $null }
            Require-Check "round$Number`_i${instance}_real_pty_child" ($child -and $child.ProcessName -like 'pwsh*') "child_pid=$childId"
            $client = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
            $record.client_rect = $client
            $record.initial_rect = Get-WindowRect $h
            Require-Check "round$Number`_i${instance}_default_client_size" ($client.Width -eq 1120 -and $client.Height -eq 720) "client=$($client.Width)x$($client.Height)"
            Save-RoundShot $h $OutDir $Number "i$instance-terminal-redesigned-chrome" | Out-Null
            if ($instance -eq 1) {
                $iconInfo = Get-ExtractedIconInfo -Path $Executable -OutDir $OutDir -Number $Number
                $round.extracted_icon = $iconInfo
                Require-Check "round$Number`_embedded_icon_resource" ($iconInfo.width -ge 16 -and $iconInfo.height -ge 16 -and $iconInfo.center_a -gt 0) "icon=$($iconInfo.width)x$($iconInfo.height), alpha=$($iconInfo.center_a)"
                $bigIcon = [RustShellGpuiNative]::SendMessage($h, 0x007F, [IntPtr]::new(1), [IntPtr]::Zero)
                $smallIcon = [RustShellGpuiNative]::SendMessage($h, 0x007F, [IntPtr]::new(0), [IntPtr]::Zero)
                $smallIcon2 = [RustShellGpuiNative]::SendMessage($h, 0x007F, [IntPtr]::new(2), [IntPtr]::Zero)
                $classBigIcon = [RustShellWindowIcons]::GetClassLongPtr($h, -14)
                $classSmallIcon = [RustShellWindowIcons]::GetClassLongPtr($h, -34)
                $round.window_icons = [ordered]@{ wm_geticon_big = $bigIcon.ToInt64(); wm_geticon_small = $smallIcon.ToInt64(); wm_geticon_small2 = $smallIcon2.ToInt64(); class_big = $classBigIcon.ToInt64(); class_small = $classSmallIcon.ToInt64() }
                Require-Check "round$Number`_window_class_has_native_icon" ($classBigIcon -ne [IntPtr]::Zero -or $classSmallIcon -ne [IntPtr]::Zero -or $bigIcon -ne [IntPtr]::Zero -or $smallIcon -ne [IntPtr]::Zero -or $smallIcon2 -ne [IntPtr]::Zero) "WM_GETICON=$($bigIcon.ToInt64())/$($smallIcon.ToInt64())/$($smallIcon2.ToInt64()); class=$($classBigIcon.ToInt64())/$($classSmallIcon.ToInt64())"

                # Global hotkey opens the redesigned settings sheet without clicking the terminal.
                Assert-OwnedForeground $h
                [RustShellGpuiNative]::Chord(0x11, 0xBC)
                $opened = Wait-Until 1800 { (Get-TraceCount $stderr 'settings open rows=10') -eq 1 }
                Require-Check "round$Number`_hotkey_opens_two_column_settings" $opened 'Ctrl+, before any terminal click'
                Start-Sleep -Milliseconds 260
                Save-RoundShot $h $OutDir $Number 'i1-settings-two-columns' | Out-Null

                # Real mouse clicks open the cursor-style popover and choose its third option.
                $client = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
                Invoke-OwnedClick $h $client.Left $client.Top 869 304
                $menuOpen = Wait-Until 1800 { (Get-TraceCount $stderr 'settings menu_toggle row=3 label=光标样式 open=true') -eq 1 }
                Require-Check "round$Number`_mouse_opens_cursor_dropdown" $menuOpen 'row 3 popover'
                Start-Sleep -Milliseconds 220
                Save-RoundShot $h $OutDir $Number 'i1-cursor-dropdown-open' | Out-Null
                Invoke-OwnedClick $h $client.Left $client.Top 850 457
                $cursorSaved = Wait-Until 2200 {
                    $s = Read-SettingsFile $settingsPath
                    return ($null -ne $s -and $s.terminal.cursor_style -eq 'underline' -and (Get-TraceCount $stderr 'settings choose row=3 label=光标样式 value=.*saved=true') -eq 1)
                }
                Require-Check "round$Number`_cursor_style_underline_saved" $cursorSaved 'third popover option clicked with mouse'
                Save-RoundShot $h $OutDir $Number 'i1-cursor-underline-saved' | Out-Null

                # Mouse toggles copy-on-select and persists it immediately.
                Invoke-OwnedClick $h $client.Left $client.Top 948 358
                $copySaved = Wait-Until 2200 {
                    $s = Read-SettingsFile $settingsPath
                    return ($null -ne $s -and $s.terminal.copy_on_select -eq $true -and (Get-TraceCount $stderr 'settings activate row=4 label=选中即复制 value=开 saved=true') -eq 1)
                }
                Require-Check "round$Number`_mouse_enables_copy_on_select" $copySaved 'right column toggle'
                Save-RoundShot $h $OutDir $Number 'i1-copy-on-select-enabled' | Out-Null
            }

            # Load the first-save file for the persistence checks.
            $before = Read-SettingsFile $settingsPath
            if ($null -eq $before) { throw 'The settings snapshot was not available for the reload check.' }
            $record.saved_theme = [string]$before.appearance.theme.name
            $record.saved_font = [string]$before.appearance.font_family
            $record.saved_font_size = [double]$before.appearance.font_size
            $record.saved_scrollback = [int]$before.terminal.scrollback
            $record.saved_cursor_style = [string]$before.terminal.cursor_style
            $record.saved_copy_on_select = [bool]$before.terminal.copy_on_select

            if ($instance -eq 1) {
                # Mouse opens the font list; six entries flip above the sheet and Consolas is clicked.
                Invoke-OwnedClick $h $client.Left $client.Top 432 466
                $fontMenu = Wait-Until 1800 { (Get-TraceCount $stderr 'settings menu_toggle row=7 label=字体族 open=true') -eq 1 }
                Require-Check "round$Number`_mouse_opens_font_dropdown" $fontMenu 'row 7 popover'
                Start-Sleep -Milliseconds 220
                Save-RoundShot $h $OutDir $Number 'i1-font-dropdown-visible-above' | Out-Null
                Invoke-OwnedClick $h $client.Left $client.Top 406 307
                $fontSaved = Wait-Until 2500 {
                    $s = Read-SettingsFile $settingsPath
                    return ($null -ne $s -and ([string]$s.appearance.font_family -eq 'Consolas') -and (Get-TraceCount $stderr 'settings choose row=7 label=字体族 value=Consolas saved=true') -eq 1)
                }
                Require-Check "round$Number`_font_family_changed_and_saved" $fontSaved 'third visible family entry: Consolas'
                $afterFont = Read-SettingsFile $settingsPath
                $record.final_font = [string]$afterFont.appearance.font_family
                Save-RoundShot $h $OutDir $Number 'i1-font-family-changed' | Out-Null

                # Mouse opens the theme list, then clicks the third option in the flipped popover.
                Invoke-OwnedClick $h $client.Left $client.Top 432 520
                $themeMenu = Wait-Until 1800 { (Get-TraceCount $stderr 'settings menu_toggle row=8 label=配色 open=true') -eq 1 }
                Require-Check "round$Number`_mouse_opens_theme_dropdown" $themeMenu 'row 8 popover'
                Start-Sleep -Milliseconds 220
                Save-RoundShot $h $OutDir $Number 'i1-theme-dropdown-three-options' | Out-Null
                Invoke-OwnedClick $h $client.Left $client.Top 400 469
                $themeSaved = Wait-Until 2500 {
                    $s = Read-SettingsFile $settingsPath
                    return ($null -ne $s -and [string]$s.appearance.theme.name -eq 'rustshell-contrast' -and (Get-TraceCount $stderr 'settings choose row=8 label=配色 value=.*saved=true') -eq 1)
                }
                Require-Check "round$Number`_third_theme_selected_by_mouse" $themeSaved 'high-contrast option at y=469'
                Save-RoundShot $h $OutDir $Number 'i1-theme-selected-in-sheet' | Out-Null
                Invoke-OwnedTap $h 0x1B
                $closed = Wait-Until 1800 { (Get-TraceCount $stderr '\[rustshell:gpui:event\] settings close') -eq 1 }
                Require-Check "round$Number`_escape_closes_sheet_live_theme_remains" $closed 'Esc when no menu is open'
                Start-Sleep -Milliseconds 400
                Save-RoundShot $h $OutDir $Number 'i1-terminal-high-contrast-live' | Out-Null

                # Reopen with the hotkey and use real mouse clicks on buttons.
                Assert-OwnedForeground $h
                [RustShellGpuiNative]::Chord(0x11, 0xBC)
                $reopened = Wait-Until 1800 { (Get-TraceCount $stderr 'settings open rows=10') -eq 2 }
                Require-Check "round$Number`_hotkey_reopens_with_controls_visible" $reopened 'second open'
                Start-Sleep -Milliseconds 250
                Save-RoundShot $h $OutDir $Number 'i1-settings-after-live-theme-change' | Out-Null
                Invoke-OwnedClick $h $client.Left $client.Top 903 520
                $scrollSaved = Wait-Until 2200 {
                    $s = Read-SettingsFile $settingsPath
                    return ($null -ne $s -and [int]$s.terminal.scrollback -eq 9000 -and (Get-TraceCount $stderr 'settings adjust row=6 label=回滚缓冲 value=9,000 行 saved=true') -eq 1)
                }
                Require-Check "round$Number`_mouse_scrollback_minus" $scrollSaved 'right column minus button'
                Save-RoundShot $h $OutDir $Number 'i1-scrollback-9000-buffer-visible' | Out-Null
                Invoke-OwnedClick $h $client.Left $client.Top 514 304
                $sizeSaved = Wait-Until 2200 {
                    $s = Read-SettingsFile $settingsPath
                    return ($null -ne $s -and [double]$s.appearance.font_size -eq 16 -and (Get-TraceCount $stderr 'settings adjust row=0 label=字号 value=16 pt saved=true') -eq 1)
                }
                Require-Check "round$Number`_mouse_font_size_plus" $sizeSaved 'left column plus button'
                Save-RoundShot $h $OutDir $Number 'i1-font-size-16-mouse' | Out-Null
                # A lost synthetic keystroke can be retried, but only while the saved value
                # still proves the previous attempt had no effect.
                for ($attempt = 0; $attempt -lt 3; $attempt++) {
                    $beforeKey = Read-SettingsFile $settingsPath
                    if ([double]$beforeKey.appearance.font_size -ne 16) { break }
                    Invoke-OwnedTap $h 0x27 -Extended
                    [void](Wait-Until 900 { [double](Read-SettingsFile $settingsPath).appearance.font_size -eq 17 })
                }
                $sizeKeyboard = Wait-Until 2200 {
                    $s = Read-SettingsFile $settingsPath
                    return ($null -ne $s -and [double]$s.appearance.font_size -eq 17 -and (Get-TraceCount $stderr 'settings adjust row=0 label=字号 value=17 pt saved=true') -eq 1)
                }
                Require-Check "round$Number`_keyboard_right_arrow_font_size" $sizeKeyboard 'selected font size row, Right -> 17 pt'
                Save-RoundShot $h $OutDir $Number 'i1-font-size-17-keyboard' | Out-Null

                # Mouse closes the modal by its labelled CLOSE · ESC pill, then real typing reaches PTY via GPUI.
                Invoke-OwnedClick $h $client.Left $client.Top 934 151
                $closedByMouse = Wait-Until 2200 { (Get-TraceCount $stderr '\[rustshell:gpui:event\] settings close') -eq 2 }
                Require-Check "round$Number`_mouse_close_button_closes_sheet" $closedByMouse 'CLOSE · ESC pill centre'
                Start-Sleep -Milliseconds 250
                Assert-OwnedForeground $h
                foreach ($character in 'gpuipass'.ToCharArray()) {
                    $vk = [uint16][int][char]([string]$character).ToUpperInvariant()
                    [RustShellGpuiNative]::Tap($vk, $false)
                    Start-Sleep -Milliseconds 55
                }
                Invoke-OwnedTap $h 0x0D
                $ackOk = Wait-Until 3500 { (Test-Path -LiteralPath $ack) -and ((Read-SharedText $ack) -eq 'gpuipass') }
                Require-Check "round$Number`_real_typing_reaches_fixture_after_live_updates" $ackOk 'ack=gpuipass'
                Start-Sleep -Milliseconds 300
                Save-RoundShot $h $OutDir $Number 'i1-terminal-echo-after-settings' | Out-Null

                # Confirm the reworked chrome still hands a titlebar drag to Windows.
                $beforeDrag = Get-WindowRect $h
                $client = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
                $dragOk = [RustShellGpuiNative]::DragFrom($client.Left + 420, $client.Top + 32, 64, 48, 12)
                $moved = Wait-Until 4000 {
                    $now = Get-WindowRect $h
                    return ($now.Left -ne $beforeDrag.Left -or $now.Top -ne $beforeDrag.Top)
                }
                $afterDrag = Get-WindowRect $h
                $record.drag = [ordered]@{ dispatched = $dragOk; before = $beforeDrag; after = $afterDrag }
                Require-Check "round$Number`_titlebar_drag_moves_real_window" ($dragOk -and $moved -and $afterDrag.Width -eq $beforeDrag.Width -and $afterDrag.Height -eq $beforeDrag.Height) "before=$($beforeDrag.Left),$($beforeDrag.Top) after=$($afterDrag.Left),$($afterDrag.Top)"
                Save-RoundShot $h $OutDir $Number 'i1-after-titlebar-drag' | Out-Null

                # Click the custom close control rather than asking the process to stop.
                $client = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
                Assert-OwnedForeground $h
                [RustShellGpuiNative]::ClickAt($client.Left + $client.Width - 41, $client.Top + 32)
                $exited = Wait-Until 5500 { $p.HasExited }
                $record.exit_code = if ($p.HasExited) { $p.ExitCode } else { $null }
                $record.close_method = 'clicked custom titlebar close control'
                Require-Check "round$Number`_custom_close_exits_cleanly" ($exited -and $p.ExitCode -eq 0 -and (Get-TraceCount $stderr 'window control=close') -ge 1) "exited=$exited exit=$($record.exit_code)"
            } else {
                # A fresh process reads the saved settings from disk and shows them without changes.
                Require-Check "round$Number`_restart_loaded_saved_values" ($record.saved_theme -eq 'rustshell-contrast' -and $record.saved_font_size -eq 17 -and $record.saved_scrollback -eq 9000 -and $record.saved_cursor_style -eq 'underline' -and $record.saved_copy_on_select) "theme=$($record.saved_theme) font=$($record.saved_font) size=$($record.saved_font_size) scrollback=$($record.saved_scrollback)"
                $hashBeforeRestartOpen = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
                Assert-OwnedForeground $h
                [RustShellGpuiNative]::Chord(0x11, 0xBC)
                $openAgain = Wait-Until 1800 { (Get-TraceCount $stderr 'settings open rows=10') -eq 1 }
                Require-Check "round$Number`_restart_hotkey_opens_settings" $openAgain 'fresh process, saved configuration'
                Start-Sleep -Milliseconds 300
                Save-RoundShot $h $OutDir $Number 'i2-restarted-settings-persisted' | Out-Null
                Invoke-OwnedTap $h 0x1B
                $closedAgain = Wait-Until 1800 { (Get-TraceCount $stderr '\[rustshell:gpui:event\] settings close') -eq 1 }
                Require-Check "round$Number`_restart_escape_restores_terminal" $closedAgain 'Esc'
                $hashAfterRestartOpen = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
                Require-Check "round$Number`_restart_reopen_does_not_rewrite_settings" ($hashBeforeRestartOpen -eq $hashAfterRestartOpen) "before=$hashBeforeRestartOpen after=$hashAfterRestartOpen"
                $record.settings_hash_before_reopen = $hashBeforeRestartOpen
                $record.settings_hash_after_reopen = $hashAfterRestartOpen
                $exit = Stop-Gpui
                $record.exit_code = $exit
                $record.close_method = 'WM_CLOSE cleanup after read-only verification'
                Require-Check "round$Number`_second_instance_exits_cleanly" ($exit -eq 0) "exit=$exit"
            }
            # Child reaping and empty stdout are observed after the owned process exits.
            $gone = Wait-Until 3500 { $null -eq (Get-OwnedProcess $childId) }
            $record.child_gone = $gone
            Require-Check "round$Number`_i${instance}_fixture_reaped" $gone "pid=$childId"
            $stdoutBytes = if (Test-Path -LiteralPath $stdout) { (Get-Item -LiteralPath $stdout).Length } else { -1 }
            $record.stdout_bytes = $stdoutBytes
            Require-Check "round$Number`_i${instance}_stdout_empty" ($stdoutBytes -eq 0) "stdout_bytes=$stdoutBytes"
            $endLog = Get-Log $stderr
            $fatal = [regex]::IsMatch($endLog, 'panicked|save_failed|spawn_failed|write_failed|apply_settings')
            Require-Check "round$Number`_i${instance}_trace_has_no_failure_events" (-not $fatal) 'no panic/save_failed/spawn_failed/write_failed markers'
            # The redirecting Start-Process handle may outlive the child briefly.
            # Hash the diagnostic text through the shared reader instead of opening it exclusively.
            $diagnosticBytes = $utf8.GetBytes($endLog)
            $record.stderr_bytes = $diagnosticBytes.Length
            $record.stderr_sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($diagnosticBytes))
            $record.settings_sha256 = (Get-FileHash -LiteralPath $settingsPath -Algorithm SHA256).Hash
            $record.completed_at = (Get-Date).ToString('o')
        } catch {
            $record.error = $_.Exception.Message
            $record.trace = $_.ScriptStackTrace
            throw
        } finally {
            if ($script:appProcess) {
                $script:appProcess.Refresh()
                if (-not $script:appProcess.HasExited) {
                    try {
                        $forcedExit = Stop-Gpui
                        $record.cleanup_exit = $forcedExit
                        $record.cleanup_method = 'WM_CLOSE after failed or interrupted instance'
                    } catch { $record.cleanup_error = $_.Exception.Message }
                }
            }
        }
    }
    $round.completed_at = (Get-Date).ToString('o')
}

$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'RustShell GPUI release + isolated real pwsh fixture + native SendInput, mouse and PrintWindow; independent rounds; two fresh processes per round'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    screenshots = @()
    checks = [ordered]@{}
    rounds = [ordered]@{}
    status = 'failed'
    passed = $false
}
$script:result = $result
$script:appProcess = $null
$overallOk = $true
try {
    foreach ($number in 1..2) {
        Invoke-RedesignRound -Number $number -Executable $exe -OutDir $outDir
    }
    $all = @($result.checks.Values)
    if ($all.Count -lt 1 -or @($all | Where-Object { -not $_ }).Count -gt 0) { throw 'One or more checks were not true.' }
    $result.status = 'ok'
    $result.passed = $true
} catch {
    $overallOk = $false
    $result.status = 'failed'
    $result.error = $_.Exception.Message
    $result.trace = $_.ScriptStackTrace
} finally {
    # Reap only the process tree created by this harness. Never touch other rustshell-gpui instances.
    $lingering = @()
    if ($script:appProcess) {
        try {
            $script:appProcess.Refresh()
            if (-not $script:appProcess.HasExited) {
                try {
                    $exit = Stop-Gpui
                    $result['cleanup_exit'] = $exit
                } catch { $result['cleanup_error'] = $_.Exception.Message }
            }
        } catch { $result['cleanup_error'] = $_.Exception.Message }
    }
    $result.completed_at = (Get-Date).ToString('o')
    $result.png_files = @(Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File | Sort-Object Name | ForEach-Object Name)
    $hashes = [ordered]@{}
    foreach ($name in $result.png_files) { $hashes[$name] = (Get-FileHash -LiteralPath (Join-Path $outDir $name) -Algorithm SHA256).Hash }
    $result.screenshot_hashes = $hashes
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 20), $utf8)
}
if (-not $overallOk) { exit 1 }
exit 0

