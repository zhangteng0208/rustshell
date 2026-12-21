param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$Probe = (Join-Path $PSScriptRoot '..\target\release\rustshell-pty-probe.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\tab-overflow-smoke')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$probeExe = (Resolve-Path -LiteralPath $Probe).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
$reportDir = Join-Path $outDir 'reports'
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
if (Test-Path -LiteralPath $reportDir) { Remove-Item -LiteralPath $reportDir -Recurse -Force }
New-Item -ItemType Directory -Path $reportDir -Force | Out-Null
foreach ($name in @('settings.json', 'desktop-stdout.txt', 'desktop-stderr.txt', 'result.json')) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}
Get-ChildItem -LiteralPath $outDir -Filter '*.png' -File | Remove-Item -Force
$configPath = Join-Path $outDir 'settings.json'
$stdoutPath = Join-Path $outDir 'desktop-stdout.txt'
$stderrPath = Join-Path $outDir 'desktop-stderr.txt'
$config = [ordered]@{
    version = 1
    default_profile = 'tab-label'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'tab-label'; name = 'Tab label probe'; program = $probeExe
            args = @('tab-label', $reportDir)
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

public static class RustShellTabOverflowNative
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
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);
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
        Thread.Sleep(62);
    }
    public static void Modified(ushort[] modifiers, ushort key, bool extended)
    {
        foreach (ushort modifier in modifiers) SendOne(Key(modifier, 0));
        uint flags = extended ? EXTENDED : 0;
        SendOne(Key(key, flags));
        SendOne(Key(key, flags | KEYUP));
        for (int i = modifiers.Length - 1; i >= 0; --i) SendOne(Key(modifiers[i], KEYUP));
    }
    public static int ClientWidth(IntPtr hWnd)
    {
        RECT rect;
        if (!GetClientRect(hWnd, out rect)) throw new Exception("GetClientRect failed");
        return rect.R - rect.L;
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
    public static void ClickClient(IntPtr hWnd, int x, int y, bool middleButton)
    {
        if (!Focus(hWnd)) throw new Exception("Could not focus RustShell for click");
        POINT target = new POINT(); target.X = x; target.Y = y; POINT old;
        if (!ClientToScreen(hWnd, ref target) || !GetCursorPos(out old)) throw new Exception("Could not map client point");
        SetCursorPos(target.X, target.Y);
        Thread.Sleep(130);
        uint down = middleButton ? 0x0020u : 0x0002u;
        uint up = middleButton ? 0x0040u : 0x0004u;
        mouse_event(down, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(75);
        mouse_event(up, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(330);
        SetCursorPos(old.X, old.Y);
        Thread.Sleep(100);
    }
    public static void DragClient(IntPtr hWnd, int x1, int y1, int x2, int y2, int steps)
    {
        if (!Focus(hWnd)) throw new Exception("Could not focus RustShell for drag");
        POINT start = new POINT(); start.X = x1; start.Y = y1; POINT old;
        if (!ClientToScreen(hWnd, ref start) || !GetCursorPos(out old)) throw new Exception("Could not map drag points");
        SetCursorPos(start.X, start.Y);
        Thread.Sleep(160);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(120);
        for (int step = 1; step <= steps; ++step)
        {
            POINT point = new POINT();
            point.X = x1 + (int)Math.Round((x2 - x1) * (double)step / steps);
            point.Y = y1 + (int)Math.Round((y2 - y1) * (double)step / steps);
            ClientToScreen(hWnd, ref point);
            SetCursorPos(point.X, point.Y);
            Thread.Sleep(55);
        }
        Thread.Sleep(180);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(400);
        SetCursorPos(old.X, old.Y);
        Thread.Sleep(110);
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
    $wr = [RustShellTabOverflowNative+RECT]::new()
    if (-not [RustShellTabOverflowNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellTabOverflowNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}
function Get-TabWindows([string]$Path) {
    $rows = [Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $Path) -split "`r?`n")) {
        if ($line -match '^\[rustshell:event\] tab window start=(\d+) end=(\d+) count=(\d+) capacity=(\d+)$') {
            $rows.Add([pscustomobject]@{
                start = [int]$Matches[1]; end = [int]$Matches[2]; count = [int]$Matches[3]; capacity = [int]$Matches[4]
            })
        }
    }
    return $rows.ToArray()
}
function Wait-TabWindow([int]$Start, [int]$End, [int]$Count, [int]$Capacity, [int]$MinimumRows = 1) {
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        $rows = @(Get-TabWindows $stderrPath)
        if ($rows.Count -ge $MinimumRows) {
            $last = $rows[$rows.Count - 1]
            if ($last.start -eq $Start -and $last.end -eq $End -and $last.count -eq $Count -and $last.capacity -eq $Capacity) { return $last }
        }
        Start-Sleep -Milliseconds 45
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for tab window start=$Start end=$End count=$Count capacity=$Capacity."
}
function Get-ActiveTitle([string]$Title = '') {
    $script:app.Refresh()
    if ($Title -eq '' -and $script:app.MainWindowTitle) { $Title = $script:app.MainWindowTitle }
    if ($Title -match '^TAB-(\d+) — RustShell$') { return [int]$Matches[1] }
    return 0
}
function Wait-ActivePid([int]$Expected = 0, [int]$DifferentFrom = 0) {
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        $pidValue = Get-ActiveTitle
        if ($Expected -ne 0 -and $pidValue -eq $Expected) { return $pidValue }
        if ($Expected -eq 0 -and $pidValue -ne 0 -and ($DifferentFrom -eq 0 -or $pidValue -ne $DifferentFrom)) { return $pidValue }
        Start-Sleep -Milliseconds 45
    } while ([DateTime]::UtcNow -lt $deadline)
    $script:app.Refresh()
    throw "Active title did not reach expected probe PID $Expected; title=$($script:app.MainWindowTitle)."
}
function Wait-Ready([int]$ProbePid) {
    $ready = Join-Path $reportDir "TAB-$ProbePid.txt.ready"
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while (-not (Test-Path -LiteralPath $ready) -or (Read-SharedText $ready) -ne "ready`n") {
        if ([DateTime]::UtcNow -ge $deadline) { throw "Probe $ProbePid did not become ready." }
        Start-Sleep -Milliseconds 55
    }
    if (-not (Get-Process -Id $ProbePid -ErrorAction SilentlyContinue)) { throw "Ready probe $ProbePid is not a live process." }
}
function Invoke-Modified([ushort[]]$Modifiers, [ushort]$Key, [bool]$Extended = $false, [int]$Settle = 240) {
    if (-not [RustShellTabOverflowNative]::Focus($script:activeHwnd)) { throw 'Could not focus RustShell.' }
    [RustShellTabOverflowNative]::Modified($Modifiers, $Key, $Extended)
    Start-Sleep -Milliseconds $Settle
}
function Save-Shot([string]$Name) {
    $path = Save-WindowShot $script:activeHwnd $Name
    $result.screenshots[$Name] = $path
    return $path
}
function Get-ArrowColors([string]$Path) {
    $bitmap = [Drawing.Bitmap]::new($Path)
    try {
        $left = 0; $right = 0
        for ($y = 0; $y -lt $bitmap.Height; $y++) {
            for ($x = 0; $x -lt $bitmap.Width; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                if ($pixel.R -eq 0x24 -and $pixel.G -eq 0x24 -and $pixel.B -eq 0x2c) {
                    if ($x -lt 64) { $left++ } elseif ($x -ge $bitmap.Width - 64) { $right++ }
                }
            }
        }
        return [pscustomobject]@{ width = $bitmap.Width; height = $bitmap.Height; left_arrow_background_pixels = $left; right_arrow_background_pixels = $right }
    } finally { $bitmap.Dispose() }
}
function Get-UnexpectedTrace([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -ne '' -and $_ -notmatch '^\[rustshell:(event|input)\] ' })
}
function Stop-RustShell($Process) {
    $Process.Refresh()
    if ($Process.HasExited) { return }
    $closed = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $closed; $attempt++) {
        $Process.Refresh()
        if ($Process.HasExited) { $closed = $true; break }
        if (-not [RustShellTabOverflowNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
            throw 'Could not post WM_CLOSE to RustShell.'
        }
        Start-Sleep -Milliseconds 190
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not $Process.HasExited -and $clock.ElapsedMilliseconds -lt 2500) {
            $dialog = [RustShellTabOverflowNative]::FindDialog($Process.Id)
            if ($dialog -ne [IntPtr]::Zero) { [void][RustShellTabOverflowNative]::DialogCommand($dialog, 6) }
            [void]$Process.WaitForExit(180)
        }
        if ($Process.HasExited) { $closed = $true }
    }
    if (-not $closed) { throw 'RustShell did not exit normally after WM_CLOSE.' }
}
function Require-Check([string]$Name, [bool]$Value) {
    $result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name" }
}

$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$oldInput = $env:RUSTSHELL_TRACE_INPUT
$env:RUSTSHELL_TRACE_EVENTS = '1'
$env:RUSTSHELL_TRACE_INPUT = '1'
$app = $null
$script:app = $null
$script:activeHwnd = [IntPtr]::Zero
$failure = ''
$forced = $false
$exitCode = $null
$probePids = [Collections.Generic.List[int]]::new()
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI -> default tab-label probe -> real Ctrl+Shift+T tabs -> edge-arrow clicks, Ctrl+Tab, Alt+1, tab click and drag -> raw Ctrl+F12 sentinel -> native WM_CLOSE'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    probe = $probeExe
    probe_sha256 = (Get-FileHash -LiteralPath $probeExe -Algorithm SHA256).Hash
    config = $configPath
    ordered_probe_pids = @()
    client_width = 0
    capacity = 0
    tab_window_events = @()
    screenshots = [ordered]@{}
    arrow_pixels = [ordered]@{}
    active_titles = [ordered]@{}
    sentinel_report = $null
    checks = [ordered]@{}
    desktop_exit_code = $null
    forced_close = $false
    unexpected_stderr = @()
    completed_at = $null
}

try {
    $app = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    $script:app = $app
    $deadline = [DateTime]::UtcNow.AddSeconds(14)
    do {
        Start-Sleep -Milliseconds 75
        $app.Refresh()
    } while (-not $app.HasExited -and ($app.MainWindowHandle -eq [IntPtr]::Zero -or $app.MainWindowTitle -notlike '*RustShell*') -and [DateTime]::UtcNow -lt $deadline)
    if ($app.HasExited -or $app.MainWindowHandle -eq [IntPtr]::Zero) { throw 'RustShell release window did not become ready.' }
    $script:activeHwnd = $app.MainWindowHandle
    $result.client_width = [RustShellTabOverflowNative]::ClientWidth($script:activeHwnd)

    $firstPid = Wait-ActivePid
    $probePids.Add($firstPid)
    Wait-Ready $firstPid
    Require-Check 'initial_probe_advertises_pid_title' ($firstPid -gt 0)
    $initialRows = @(Get-TabWindows $stderrPath)
    $capacity = 0
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        $initialRows = @(Get-TabWindows $stderrPath)
        if ($initialRows.Count -gt 0) { $capacity = $initialRows[$initialRows.Count - 1].capacity }
        if ($capacity -eq 0) { Start-Sleep -Milliseconds 50 }
    } while ($capacity -eq 0 -and [DateTime]::UtcNow -lt $deadline)
    $running = @($initialRows | Where-Object { $_.count -eq 1 })
    Require-Check 'initial_window_has_one_tab' ($running.Count -ge 1 -and $running[$running.Count - 1].start -eq 0 -and $running[$running.Count - 1].end -eq 1)
    Require-Check 'narrow_window_retains_at_least_two_slots' ($capacity -ge 2 -and $capacity -le 8)
    $total = $capacity + 2
    $result.capacity = $capacity
    $result.target_tab_count = $total
    $result.ordered_probe_pids = @($probePids.ToArray())

    $previous = $firstPid
    for ($i = 2; $i -le $total; $i++) {
        Invoke-Modified ([uint16[]]@(0x11, 0x10)) 0x54 $false 300
        $newPid = Wait-ActivePid -DifferentFrom $previous
        Wait-Ready $newPid
        $probePids.Add($newPid)
        $expectedStart = [Math]::Max(0, $i - $capacity)
        [void](Wait-TabWindow -Start $expectedStart -End $i -Count $i -Capacity $capacity)
        $result.active_titles["after_new_tab_$i"] = $newPid
        $previous = $newPid
    }
    $result.ordered_probe_pids = @($probePids.ToArray())
    Require-Check 'every_duplicated_tab_has_a_distinct_ready_probe' (@($probePids.ToArray() | Select-Object -Unique).Count -eq $total)
    $initialWindow = Wait-TabWindow -Start ($total - $capacity) -End $total -Count $total -Capacity $capacity
    Require-Check 'appending_hidden_overflow_pans_to_keep_newest_tab_visible' ($total -gt $capacity + 1 -and $initialWindow.start -gt 0 -and $initialWindow.end -eq $total)

    $shot = Save-Shot '01-overflow-at-newest.png'
    $pixels = Get-ArrowColors $shot
    $result.arrow_pixels['01-overflow-at-newest.png'] = $pixels
    Require-Check 'newest_overflow_view_shows_only_previous_arrow_pixels' ($pixels.left_arrow_background_pixels -gt 400 -and $pixels.right_arrow_background_pixels -lt 40)

    # A real click in the left edge overlay must activate the hidden preceding
    # child, not the visible slot-zero tab underneath the arrow.
    [RustShellTabOverflowNative]::ClickClient($script:activeHwnd, 14, 16, $false)
    $previousExpected = $probePids[1]
    $clickedPrevious = Wait-ActivePid -Expected $previousExpected
    $result.active_titles['after_previous_arrow'] = $clickedPrevious
    $window = Wait-TabWindow -Start 1 -End ($capacity + 1) -Count $total -Capacity $capacity
    Require-Check 'previous_arrow_activates_hidden_preceding_probe' ($clickedPrevious -eq $previousExpected)
    Require-Check 'previous_arrow_pans_right_to_expose_activated_tab' ($window.start -eq 1 -and $window.end -eq $capacity + 1)
    $shot = Save-Shot '02-after-previous-arrow-both.png'
    $pixels = Get-ArrowColors $shot
    $result.arrow_pixels['02-after-previous-arrow-both.png'] = $pixels
    Require-Check 'middle_page_exposes_both_arrow_buttons' ($pixels.left_arrow_background_pixels -gt 400 -and $pixels.right_arrow_background_pixels -gt 400)

    # The newly activated child must be the real owner of keyboard input. This
    # original release probe records and exits on the seven-byte Ctrl+F12 code.
    Invoke-Modified ([uint16[]]@(0x11)) 0x7B $true 350
    $reportPath = Join-Path $reportDir "TAB-$previousExpected.txt"
    $deadline = [DateTime]::UtcNow.AddSeconds(8)
    $rawReport = ''
    do {
        $rawReport = (Read-SharedText $reportPath).TrimEnd("`r", "`n")
        if ($rawReport -match '^TAB_OK ') { break }
        Start-Sleep -Milliseconds 55
    } while ([DateTime]::UtcNow -lt $deadline)
    $result.sentinel_report = $rawReport
    Require-Check 'real_ctrl_f12_reaches_only_newly_activated_hidden_child' ($rawReport -match "^TAB_OK label=TAB-$previousExpected bytes=7 elapsed_ms=\d+\.\d{3} hex=1b5b32343b357e$")
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ((Get-Process -Id $previousExpected -ErrorAction SilentlyContinue) -and $clock.ElapsedMilliseconds -lt 4500) { Start-Sleep -Milliseconds 60 }
    Require-Check 'sentinel_probe_exits_normally_after_report' (-not (Get-Process -Id $previousExpected -ErrorAction SilentlyContinue))
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    do {
        $app.Refresh()
        if ($app.MainWindowTitle -like '*终端已退出*') { break }
        Start-Sleep -Milliseconds 55
    } while ([DateTime]::UtcNow -lt $deadline)
    $result.active_titles['after_previous_probe_exited'] = $app.MainWindowTitle
    Require-Check 'exited_probe_updates_window_title' ($app.MainWindowTitle -like '*终端已退出*')
    $shot = Save-Shot '03-activated-hidden-child-received-sentinel.png'

    # The right arrow overlaps the last visible slot, whose model index is not
    # its screen slot. It must choose the hidden following tab instead.
    $rightX = $result.client_width - 14
    [RustShellTabOverflowNative]::ClickClient($script:activeHwnd, $rightX, 16, $false)
    $lastExpected = $probePids[$total - 1]
    $clickedNext = Wait-ActivePid -Expected $lastExpected
    $result.active_titles['after_next_arrow'] = $clickedNext
    [void](Wait-TabWindow -Start ($total - $capacity) -End $total -Count $total -Capacity $capacity)
    Require-Check 'next_arrow_activates_hidden_following_probe' ($clickedNext -eq $lastExpected)
    $shot = Save-Shot '04-after-next-arrow.png'
    $pixels = Get-ArrowColors $shot
    $result.arrow_pixels['04-after-next-arrow.png'] = $pixels
    Require-Check 'next_arrow_leaves_newest_view_with_only_previous_arrow_pixels' ($pixels.left_arrow_background_pixels -gt 400 -and $pixels.right_arrow_background_pixels -lt 40)

    # Ctrl+Tab wraps from the last tab to the first, moving the view to zero.
    Invoke-Modified ([uint16[]]@(0x11)) 0x09 $false 330
    $firstExpected = $probePids[0]
    $wrapped = Wait-ActivePid -Expected $firstExpected
    $window = Wait-TabWindow -Start 0 -End $capacity -Count $total -Capacity $capacity
    $result.active_titles['after_ctrl_tab_wrap'] = $wrapped
    Require-Check 'ctrl_tab_wraps_to_first_and_pans_to_zero' ($wrapped -eq $firstExpected -and $window.start -eq 0)
    $shot = Save-Shot '05-ctrl-tab-wrapped-to-first.png'
    $pixels = Get-ArrowColors $shot
    $result.arrow_pixels['05-ctrl-tab-wrapped-to-first.png'] = $pixels
    Require-Check 'first_page_shows_only_next_arrow_pixels' ($pixels.right_arrow_background_pixels -gt 400 -and $pixels.left_arrow_background_pixels -lt 40)

    # Click the middle of visible slot two. At nonzero view offsets the model
    # index must add the window start instead of using the raw screen slot.
    [RustShellTabOverflowNative]::ClickClient($script:activeHwnd, (2 * 196 + 98), 16, $false)
    $thirdExpected = $probePids[2]
    $clicked = Wait-ActivePid -Expected $thirdExpected
    $result.active_titles['after_visible_slot_two_click'] = $clicked
    Require-Check 'tab_click_maps_window_slot_to_actual_probe' ($clicked -eq $thirdExpected)
    $shot = Save-Shot '06-click-visible-slot-two.png'

    # Repeated keyboard navigation stays in the current window while possible,
    # then pans by one when the next tab is outside it.
    for ($step = 0; $step -lt 3; $step++) {
        Invoke-Modified ([uint16[]]@(0x11)) 0x09 $false 300
    }
    $sixthExpected = $probePids[5]
    $tabbed = Wait-ActivePid -Expected $sixthExpected
    $window = Wait-TabWindow -Start 1 -End ($capacity + 1) -Count $total -Capacity $capacity
    $result.active_titles['after_three_ctrl_tabs'] = $tabbed
    Require-Check 'keyboard_navigation_pans_at_right_window_boundary' ($tabbed -eq $sixthExpected -and $window.start -eq 1 -and $window.end -eq $capacity + 1)
    $shot = Save-Shot '07-ctrl-tab-pans-to-next-tab.png'
    $pixels = Get-ArrowColors $shot
    $result.arrow_pixels['07-ctrl-tab-pans-to-next-tab.png'] = $pixels
    Require-Check 'middle_overflow_view_shows_both_arrow_pixels' ($pixels.left_arrow_background_pixels -gt 400 -and $pixels.right_arrow_background_pixels -gt 400)

    # Alt+1 returns directly to the first tab, which is outside this viewport.
    Invoke-Modified ([uint16[]]@(0x12)) 0x31 $false 340
    $direct = Wait-ActivePid -Expected $firstExpected
    $window = Wait-TabWindow -Start 0 -End $capacity -Count $total -Capacity $capacity
    $result.active_titles['after_alt_one'] = $direct
    Require-Check 'alt_one_activates_hidden_first_tab_and_pans_left' ($direct -eq $firstExpected -and $window.start -eq 0 -and $window.end -eq $capacity)
    $shot = Save-Shot '08-alt-one-hidden-first.png'
    $pixels = Get-ArrowColors $shot
    $result.arrow_pixels['08-alt-one-hidden-first.png'] = $pixels
    Require-Check 'alt_one_returns_to_first_page_with_only_next_arrow_pixels' ($pixels.right_arrow_background_pixels -gt 400 -and $pixels.left_arrow_background_pixels -lt 40)

    # Go to p6 again, then middle-click the already-exited p2 in visible slot one.
    for ($step = 0; $step -lt 5; $step++) {
        Invoke-Modified ([uint16[]]@(0x11)) 0x09 $false 260
    }
    $again = Wait-ActivePid -Expected $sixthExpected
    [void](Wait-TabWindow -Start 1 -End ($capacity + 1) -Count $total -Capacity $capacity)
    Require-Check 'return_to_p6_restores_middle_window' ($again -eq $sixthExpected)
    # At start=1 the exited p2 is slot zero; avoid the arrow overlay at x<28.
    [RustShellTabOverflowNative]::ClickClient($script:activeHwnd, 98, 16, $true)
    $afterCloseCount = $total - 1
    $window = Wait-TabWindow -Start 1 -End ($capacity + 1) -Count $afterCloseCount -Capacity $capacity
    Require-Check 'middle_click_on_nonactive_exited_tab_removes_it_without_confirmation' ($window.count -eq $afterCloseCount)
    Require-Check 'closing_a_tab_keeps_active_probe_and_clamps_window' ((Get-ActiveTitle) -eq $sixthExpected -and $window.end -eq $afterCloseCount -and $window.start -eq 1)
    $shot = Save-Shot '09-after-middle-click-close.png'
    $pixels = Get-ArrowColors $shot
    $result.arrow_pixels['09-after-middle-click-close.png'] = $pixels
    Require-Check 'shrinking_overflow_removes_next_arrow_pixels' ($pixels.left_arrow_background_pixels -gt 400 -and $pixels.right_arrow_background_pixels -lt 40)
    Require-Check 'exited_probe_still_has_no_extra_report' ((Read-SharedText $reportPath).TrimEnd("`r", "`n") -match '^TAB_OK ')

    # With six actual tabs in the five-slot window, drag visible slot four to
    # slot two. The first mouse-down activates p7 and starts a real drag. After
    # hovering over slots three and two, p7 should sit at actual index three.
    $draggedExpected = $probePids[$total - 1]
    $dragY = 16
    $dragFrom = 4 * 196 + 98
    $dragTo = 2 * 196 + 98
    [RustShellTabOverflowNative]::DragClient($script:activeHwnd, $dragFrom, $dragY, $dragTo, $dragY, 20)
    Start-Sleep -Milliseconds 350
    $dragActive = Get-ActiveTitle
    $result.active_titles['after_dragging_slot_four_to_two'] = $dragActive
    Require-Check 'dragging_visible_tab_activates_real_probe_p7' ($dragActive -eq $draggedExpected)
    $inputTrace = Read-SharedText $stderrPath
    $moveRows = @([regex]::Matches($inputTrace, '(?m)^\[rustshell:input\] tab reorder id=\d+ from=(\d+) to=(\d+) order=\[[^\]]*\]\r?$'))
    $result.drag_reorder_trace = @($moveRows | ForEach-Object { $_.Value.TrimEnd("`r", "`n") })
    Require-Check 'real_drag_emits_actual_model_reorder_trace' ($moveRows.Count -ge 2 -and $moveRows[$moveRows.Count - 1].Groups[1].Value -eq '4' -and $moveRows[$moveRows.Count - 1].Groups[2].Value -eq '3')
    # After the reorder the visible slots are [p3, p4, p7, p5, p6]. Clicking
    # slot four must now activate p6, not the p7 that occupied it before drag.
    [RustShellTabOverflowNative]::ClickClient($script:activeHwnd, (4 * 196 + 98), 16, $false)
    $clickedAfterDrag = Wait-ActivePid -Expected $sixthExpected
    $result.active_titles['after_clicking_slot_four_following_drag'] = $clickedAfterDrag
    Require-Check 'click_after_drag_maps_reordered_model_index' ($clickedAfterDrag -eq $sixthExpected)
    $shot = Save-Shot '10-after-drag-and-slot-four-click.png'

    $result.tab_window_events = @(Get-TabWindows $stderrPath)
    Stop-RustShell $app
    $exitCode = $app.ExitCode
    $result.desktop_exit_code = $exitCode
    Start-Sleep -Milliseconds 450
    $alive = @($probePids.ToArray() | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
    Require-Check 'native_close_exits_release_zero' ($exitCode -eq 0)
    Require-Check 'every_child_probe_was_reaped' ($alive.Count -eq 0)
} catch {
    $failure = $_.Exception.Message
} finally {
    $env:RUSTSHELL_TRACE_EVENTS = $oldEvents
    $env:RUSTSHELL_TRACE_INPUT = $oldInput
    if ($null -ne $app) {
        $app.Refresh()
        if (-not $app.HasExited) {
            $forced = $true
            try { Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue } catch { }
        }
    }
    foreach ($probePid in $probePids) {
        $ownedProbe = Get-Process -Id $probePid -ErrorAction SilentlyContinue
        if ($ownedProbe -and $ownedProbe.ProcessName -like 'rustshell-pty-probe*') {
            try { Stop-Process -Id $probePid -Force -ErrorAction SilentlyContinue } catch { }
        }
    }
}

$result.forced_close = $forced
$result.desktop_exit_code = $exitCode
if ($failure -eq '') {
    $unexpected = @(Get-UnexpectedTrace $stderrPath)
    $result.unexpected_stderr = $unexpected
    $result.checks['stderr_contains_only_runtime_trace'] = ($unexpected.Count -eq 0)
    if ($unexpected.Count -ne 0) { $failure = 'Unexpected diagnostics were written to stderr.' }
} else {
    $result.unexpected_stderr = @(Get-UnexpectedTrace $stderrPath)
}
$result.error = $failure
$result.status = if ($failure -eq '') { 'ok' } else { 'error' }
$result.completed_at = (Get-Date).ToString('o')
[IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 12), $utf8)
Write-Output ($result | ConvertTo-Json -Depth 12)
if ($failure -ne '') { throw $failure }
