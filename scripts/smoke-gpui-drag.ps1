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

function Get-DragLines {
    param([string]$Text)
    return @($Text -split "`r?`n" | Where-Object { $_ -like '`[rustshell:gpui:event`] window control=drag *' })
}

function Write-DragAck {
    param([string]$Path)
    [IO.File]::WriteAllText($Path, 'gpuipass', [Text.UTF8Encoding]::new($false))
}

function Invoke-DragRound {
    param([int]$Number, [string]$Executable, [string]$OutDir)
    $round = [ordered]@{ number = $Number; started_at = (Get-Date).ToString('o') }
    $script:currentDragRound = $Number
    $stdout = Join-Path $OutDir "gpui-stdout-$Number.txt"
    $stderr = Join-Path $OutDir "gpui-stderr-$Number.txt"
    $config = Join-Path $OutDir 'gpui-drag-config.json'
    $settingsPath = Join-Path $OutDir 'settings.json'
    $ack = Join-Path $OutDir 'gpui-input-ack.txt'
    Remove-Item -LiteralPath $ack -Force -ErrorAction SilentlyContinue
    $result = $script:result
    $started = $false
    try {
        $started = Start-Gpui -Executable $Executable -OutDir $OutDir -ConfigPath $config -Stdout $stdout -Stderr $stderr
        if (-not $started) { throw 'GPUI window did not start' }
        Start-Sleep -Milliseconds 1350
        $h = [IntPtr](Get-Process -Id $script:appPid).MainWindowHandle
        if ($h -eq [IntPtr]::Zero) { throw 'No main window handle' }
        $round.window_handle = $h.ToInt64()
        [void][RustShellGpuiNative]::Focus($h)
        Start-Sleep -Milliseconds 260
        $baselineRect = Get-WindowRect $h
        $client = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
        $work = [System.Windows.Forms.Screen]::FromHandle($h).WorkingArea
        $edgeMargin = 18
        $desiredDx = 88
        $desiredDy = 64
        $rightRoom = $work.Right - $baselineRect.Right - $edgeMargin
        $leftRoom = $baselineRect.Left - $work.Left - $edgeMargin
        $bottomRoom = $work.Bottom - $baselineRect.Bottom - $edgeMargin
        $topRoom = $baselineRect.Top - $work.Top - $edgeMargin
        if ($rightRoom -ge 44) { $dx = [Math]::Min($desiredDx, $rightRoom) }
        elseif ($leftRoom -ge 44) { $dx = -[Math]::Min($desiredDx, $leftRoom) }
        else { throw "Insufficient horizontal room: left=$leftRoom right=$rightRoom" }
        if ($bottomRoom -ge 36) { $dy = [Math]::Min($desiredDy, $bottomRoom) }
        elseif ($topRoom -ge 36) { $dy = -[Math]::Min($desiredDy, $topRoom) }
        else { throw "Insufficient vertical room: top=$topRoom bottom=$bottomRoom" }
        $dx = [int]$dx
        $dy = [int]$dy
        $round.baseline_rect = $baselineRect
        $round.work_area = [ordered]@{ Left = $work.Left; Top = $work.Top; Right = $work.Right; Bottom = $work.Bottom }
        $round.requested_delta = [ordered]@{ dx = $dx; dy = $dy; steps = 12 }
        $round.start_screen_point = [ordered]@{ x = $client.Left + 420; y = $client.Top + 32 }
        $round.screenshots = [ordered]@{}
        $round.screenshots['baseline'] = "r$Number-before-titlebar-drag.png"
        Save-WindowShot -Handle $h -OutDir $OutDir -FileName "r$Number-before-titlebar-drag.png"

        $nativeOk = [RustShellGpuiNative]::DragFrom([int]$round.start_screen_point.x, [int]$round.start_screen_point.y, $dx, $dy, 12)
        if (-not $nativeOk) { throw 'Native drag dispatch returned false' }
        $movedDeadline = (Get-Date).AddSeconds(4)
        do {
            Start-Sleep -Milliseconds 90
            $movedRect = Get-WindowRect $h
            $movedLog = Get-Log $stderr
            $nativeQueued = [bool]($movedLog -match '\[rustshell:gpui:event\] window control=drag native_queued=true')
            $moved = ($movedRect.Left -ne $baselineRect.Left) -or ($movedRect.Top -ne $baselineRect.Top)
        } while ((-not ($moved -and $nativeQueued)) -and ((Get-Date) -lt $movedDeadline))
        $round.after_drag_rect = $movedRect
        $round.actual_delta = [ordered]@{ dx = $movedRect.Left - $baselineRect.Left; dy = $movedRect.Top - $baselineRect.Top }
        $round.native_queued_after_drag = $nativeQueued
        $round.screenshots['after_drag'] = "r$Number-after-titlebar-drag.png"
        Save-WindowShot -Handle $h -OutDir $OutDir -FileName "r$Number-after-titlebar-drag.png"
        Require-Check "round$Number`_native_drag_requested" $nativeQueued 'native WM_SYSCOMMAND drag handoff trace'
        Require-Check "round$Number`_window_position_changed_by_requested_delta" ($movedRect.Left -ne $baselineRect.Left -and $movedRect.Top -ne $baselineRect.Top) "baseline=$($baselineRect.Left),$($baselineRect.Top) after=$($movedRect.Left),$($movedRect.Top)"
        Require-Check "round$Number`_drag_preserves_window_size" ($movedRect.Width -eq $baselineRect.Width -and $movedRect.Height -eq $baselineRect.Height) "baseline=$($baselineRect.Width)x$($baselineRect.Height) after=$($movedRect.Width)x$($movedRect.Height)"
        Require-Check "round$Number`_drag_offset_close_to_requested" ([Math]::Abs(($movedRect.Left - $baselineRect.Left) - $dx) -le 2 -and [Math]::Abs(($movedRect.Top - $baselineRect.Top) - $dy) -le 2) "requested=$dx,$dy actual=$($movedRect.Left - $baselineRect.Left),$($movedRect.Top - $baselineRect.Top)"

        # Interactions after a real native move loop: global shortcut, settings button, terminal input.
        $movedClient = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
        [void][RustShellGpuiNative]::Focus($h)
        Start-Sleep -Milliseconds 230
        [RustShellGpuiNative]::Chord(0xA2, 0xBC)
        $openedByKey = Wait-Until 3000 { (Get-Log $stderr) -match '\[rustshell:gpui:event\] settings open rows=10' }
        Require-Check "round$Number`_settings_shortcut_works_after_drag" $openedByKey 'Ctrl+, opens settings after native drag'
        Start-Sleep -Milliseconds 260
        $round.screenshots['settings_after_drag'] = "r$Number-settings-keyboard-after-drag.png"
        Save-WindowShot -Handle $h -OutDir $OutDir -FileName "r$Number-settings-keyboard-after-drag.png"
        [RustShellGpuiNative]::Tap(0x1B, $true)
        [void](Wait-Until 3000 { (Get-Log $stderr) -match '\[rustshell:gpui:event\] settings close' })
        Start-Sleep -Milliseconds 260
        $settingsPointX = [int]$movedClient.Left + [int]($movedClient.Width) - 256
        $settingsPointY = [int]$movedClient.Top + 32
        $round.settings_click_point = [ordered]@{ x = $settingsPointX; y = $settingsPointY; client_width = [int]$movedClient.Width }
        [RustShellGpuiNative]::ClickAt($settingsPointX, $settingsPointY)
        $openedByMouse = Wait-Until 3000 { @((Get-Log $stderr) -split "`r?`n" | Where-Object { $_ -like '`[rustshell:gpui:event`] settings open rows=10*' }).Count -ge 2 }
        Require-Check "round$Number`_settings_button_works_after_drag" $openedByMouse "mouse click at settings point=$settingsPointX,$settingsPointY opened dialog again"
        Start-Sleep -Milliseconds 220
        $round.screenshots['settings_after_mouse'] = "r$Number-settings-mouse-after-drag.png"
        Save-WindowShot -Handle $h -OutDir $OutDir -FileName "r$Number-settings-mouse-after-drag.png"
        [void][RustShellGpuiNative]::Focus($h)
        Start-Sleep -Milliseconds 180
        [RustShellGpuiNative]::Tap(0x1B, $true)
        [void](Wait-Until 3000 { @((Get-Log $stderr) -split "`r?`n" | Where-Object { $_ -like '`[rustshell:gpui:event`] settings close*' }).Count -ge 2 })
        Start-Sleep -Milliseconds 240
        foreach ($ch in 'gpuipass'.ToCharArray()) {
            [RustShellGpuiNative]::Tap([int][char]([string]$ch).ToUpperInvariant(), $false)
            Start-Sleep -Milliseconds 28
        }
        [RustShellGpuiNative]::Tap(0x0D, $false)
        $acked = Wait-Until 4000 { (Test-Path -LiteralPath $ack) -and ((Get-Content -LiteralPath $ack -Raw -ErrorAction SilentlyContinue) -eq 'gpuipass') }
        Require-Check "round$Number`_terminal_input_works_after_drag_and_dialog" $acked 'real pwsh sample acknowledged typed gpuipass'

        # Drag back with a second independent native move loop.
        [void][RustShellGpuiNative]::Focus($h)
        Start-Sleep -Milliseconds 220
        $returnClient = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
        $backOk = [RustShellGpuiNative]::DragFrom([int]$returnClient.Left + 420, [int]$returnClient.Top + 32, -$dx, -$dy, 12)
        if (-not $backOk) { throw 'Second native drag dispatch returned false' }
        $backDeadline = (Get-Date).AddSeconds(4)
        do {
            Start-Sleep -Milliseconds 90
            $returnedRect = Get-WindowRect $h
            $secondNativeQueued = [bool]((Get-Log $stderr) -match '\[rustshell:gpui:event\] window control=drag native_queued=true')
            $dragCount = @(Get-DragLines (Get-Log $stderr)).Count
            $backMoved = [Math]::Abs($returnedRect.Left - $baselineRect.Left) -le 2 -and [Math]::Abs($returnedRect.Top - $baselineRect.Top) -le 2
        } while ((-not ($dragCount -ge 2 -and $backMoved)) -and ((Get-Date) -lt $backDeadline))
        $round.after_return_rect = $returnedRect
        $round.drag_trace_count_before_close = $dragCount
        $round.screenshots['returned'] = "r$Number-after-return-titlebar-drag.png"
        Save-WindowShot -Handle $h -OutDir $OutDir -FileName "r$Number-after-return-titlebar-drag.png"
        Require-Check "round$Number`_second_titlebar_drag_returns_window" ($dragCount -ge 2 -and $backMoved) "drag traces=$dragCount rect=$($returnedRect.Left),$($returnedRect.Top) baseline=$($baselineRect.Left),$($baselineRect.Top)"

        # Optional native-like titlebar gestures: double-click maximizes; dragging
        # a maximized titlebar is delegated to DefWindowProc's restore-and-move.
        $gestureClient = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
        [RustShellGpuiNative]::DoubleClickAt([int]$gestureClient.Left + 420, [int]$gestureClient.Top + 32)
        $maximized = Wait-Until 3000 { [RustShellGpuiNative]::IsZoomed($h) }
        $maxTrace = [bool]((Get-Log $stderr) -match '\[rustshell:gpui:event\] window control=toggle-maximize action=maximize ')
        $round.double_click_maximized = $maximized
        $round.double_click_trace = $maxTrace
        $round.maximized_rect = if ($maximized) { Get-WindowRect $h } else { $null }
        Require-Check "round$Number`_titlebar_double_click_maximizes" ($maximized -and $maxTrace) "IsZoomed=$maximized trace=$maxTrace"
        if ($maximized) {
            $round.screenshots['maximized'] = "r$Number-maximized-by-titlebar-double-click.png"
            Save-WindowShot -Handle $h -OutDir $OutDir -FileName "r$Number-maximized-by-titlebar-double-click.png"
            Start-Sleep -Milliseconds 220
            $maxClient = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
            $maxDragOk = [RustShellGpuiNative]::DragFrom([int]$maxClient.Left + 420, [int]$maxClient.Top + 32, 58, 96, 12)
            if (-not $maxDragOk) { throw 'Maximized titlebar drag dispatch returned false' }
            $maxDragDeadline = (Get-Date).AddSeconds(4)
            do {
                Start-Sleep -Milliseconds 100
                $afterMaxDrag = Get-WindowRect $h
                $maxRestored = -not [RustShellGpuiNative]::IsZoomed($h)
                $maxDragCount = @(Get-DragLines (Get-Log $stderr)).Count
            } while ((-not ($maxRestored -and $maxDragCount -ge 3)) -and ((Get-Date) -lt $maxDragDeadline))
            $round.maximized_drag_restored = $maxRestored
            $round.rect_after_maximized_drag = $afterMaxDrag
            $round.maximized_drag_trace_count = $maxDragCount
            $round.screenshots['after_maximized_drag'] = "r$Number-after-restored-drag-from-maximized.png"
            Save-WindowShot -Handle $h -OutDir $OutDir -FileName "r$Number-after-restored-drag-from-maximized.png"
            $heightRestored = [Math]::Abs($afterMaxDrag.Width - $baselineRect.Width) -le 2 -and [Math]::Abs($afterMaxDrag.Height - $baselineRect.Height) -le 2
            $movedAfterRestore = $afterMaxDrag.Left -ne $maxClient.Left -or $afterMaxDrag.Top -ne $maxClient.Top
            Require-Check "round$Number`_maximized_titlebar_drag_restores_and_moves" ($maxRestored -and $maxDragCount -ge 3 -and $heightRestored -and $movedAfterRestore) "restored=$maxRestored dragTraces=$maxDragCount rect=$($afterMaxDrag.Left),$($afterMaxDrag.Top) size=$($afterMaxDrag.Width)x$($afterMaxDrag.Height)"
        }

        $round.trace_drag_lines = @(Get-DragLines (Get-Log $stderr))
        $round.trace_settings_lines = @((Get-Log $stderr) -split "`r?`n" | Where-Object { $_ -match '^\[rustshell:gpui:event\] settings (open rows=10|close)$' })
        Require-Check "round$Number`_two_keyboard_or_mouse_open_and_close_pairs" (@($round.trace_settings_lines | Where-Object { $_ -like '*settings open rows=10' }).Count -eq 2 -and @($round.trace_settings_lines | Where-Object { $_ -like '*settings close' }).Count -eq 2) ($round.trace_settings_lines -join ' | ')
        $round.completed_at = (Get-Date).ToString('o')
        [void](Stop-Gpui)
        $round.exit_code = $script:appExitCode
        $round.stdout_bytes = if (Test-Path -LiteralPath $stdout) { (Get-Item -LiteralPath $stdout).Length } else { -1 }
        $round.stderr_bytes = if (Test-Path -LiteralPath $stderr) { (Get-Item -LiteralPath $stderr).Length } else { -1 }
        Require-Check "round$Number`_normal_close_exit_zero" ($round.exit_code -eq 0) "exit_code=$($round.exit_code)"
        Require-Check "round$Number`_stdout_empty" ($round.stdout_bytes -eq 0) "stdout_bytes=$($round.stdout_bytes)"
        $result.rounds["$Number"] = $round
    }
    catch {
        $round.failed_at = (Get-Date).ToString('o')
        $round.error = $_.Exception.Message
        $round.error_position = $_.InvocationInfo.PositionMessage
        $result.rounds["$Number"] = $round
        throw
    }
    finally {
        if ($script:appProcess -and -not $script:appProcess.HasExited) {
            try { Stop-Gpui } catch { }
        }
        Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'pwsh.exe' -and $_.CommandLine -like "*$OutDir*gpui-sample.ps1*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    }
}

$exe = $Executable
$outDir = $ResultDirectory
if (-not [IO.Path]::IsPathRooted($outDir)) { $outDir = Join-Path (Get-Location) $outDir }
$outDir = [IO.Path]::GetFullPath($outDir)
$exe = [IO.Path]::GetFullPath($Executable)
if (-not (Test-Path -LiteralPath $exe)) { throw "Executable not found: $exe" }
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
Get-ChildItem -LiteralPath $outDir -Filter '*.png' -ErrorAction SilentlyContinue | Remove-Item -Force
foreach ($name in 'settings.json','gpui-drag-config.json','gpui-sample.ps1','gpui-input-ack.txt','gpui-stdout-1.txt','gpui-stderr-1.txt','gpui-stdout-2.txt','gpui-stderr-2.txt','result.json') { Remove-Item -LiteralPath (Join-Path $outDir $name) -Force -ErrorAction SilentlyContinue }

$script:appProcess = $null
$script:appExitCode = $null
$result = [ordered]@{ timestamp = (Get-Date).ToString('o'); method = 'GPUI custom titlebar native WM_SYSCOMMAND drag; two normal close/restart rounds'; executable = $exe; executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash; isolated_config = (Join-Path $outDir 'gpui-drag-config.json'); screenshots = [ordered]@{}; checks = [ordered]@{}; rounds = [ordered]@{}; status = 'failed'; passed = $false }
$script:result = $result

$sampleSource = @'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Write-Host "RustShell GPUI / native terminal sample"
Write-Host "abcXYZ 0123456789"
$esc = [char]27
foreach ($code in 41..46) { [Console]::Write("$esc[${code}m    $esc[0m") }
Write-Host ""
$line = [Console]::ReadLine()
if ($null -ne $line) { [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'gpui-input-ack.txt'), $line, [Text.UTF8Encoding]::new($false)) }
Start-Sleep -Seconds 600
'@

try {
    [IO.File]::WriteAllText((Join-Path $outDir 'gpui-sample.ps1'), $sampleSource, [Text.UTF8Encoding]::new($false))
    $pwshPath = (Get-Process -Id $PID).Path
    $configObj = [ordered]@{ version = 1; default_profile = 'gpui-sample'; auto_discover_profiles = $false; profiles = @([ordered]@{ id = 'gpui-sample'; name = 'GPUI Fixture'; program = $pwshPath; args = @('-NoLogo','-NoProfile','-File',(Join-Path $outDir 'gpui-sample.ps1')); cwd = $outDir; env = @{} }) }
    [IO.File]::WriteAllText((Join-Path $outDir 'gpui-drag-config.json'), ($configObj | ConvertTo-Json -Depth 12), [Text.UTF8Encoding]::new($false))
    Invoke-DragRound -Number 1 -Executable $exe -OutDir $outDir
    Start-Sleep -Milliseconds 350
    Invoke-DragRound -Number 2 -Executable $exe -OutDir $outDir
    $result.status = 'ok'
    $result.passed = $true
}
catch {
    $result.error = $_.Exception.Message
    $result.error_position = $_.InvocationInfo.PositionMessage
}
finally {
    if ($script:appProcess -and -not $script:appProcess.HasExited) { try { Stop-Gpui } catch { } }
    Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'pwsh.exe' -and $_.CommandLine -like "*$outDir*gpui-sample.ps1*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    $result.completed_at = (Get-Date).ToString('o')
    $result.png_files = @(Get-ChildItem -LiteralPath $outDir -Filter '*.png' | Sort-Object Name | ForEach-Object { $_.Name })
    $result.screenshots['expected_files'] = @($result.rounds.Values | ForEach-Object { $_.screenshots.Values })
    $result.screenshot_hashes = [ordered]@{}
    foreach ($file in (Get-ChildItem -LiteralPath $outDir -Filter '*.png' | Sort-Object Name)) {
        $result.screenshot_hashes[$file.Name] = [ordered]@{ bytes = $file.Length; sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
    }
    $encoded = $result | ConvertTo-Json -Depth 16
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), $encoded, [Text.UTF8Encoding]::new($false))
    $checks = @($result.checks.Keys | Where-Object { -not $result.checks[$_] })
    Write-Output ("status={0} passed={1} checks={2} failures={3}" -f $result.status,$result.passed,@($result.checks.Keys).Count,($checks -join ','))
}
if (-not $result.passed) { exit 1 }
exit 0
