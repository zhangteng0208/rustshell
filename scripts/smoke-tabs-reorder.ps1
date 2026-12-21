[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',
    [string]$ResultDirectory = 'target\tabs-reorder-smoke',
    [ValidateSet('Mouse', 'Keyboard')]
    [string]$InputMode = 'Mouse'
)

# Release GUI contract for mouse or keyboard tab reordering. Three independent
# interactive PowerShell processes publish markers under their own $PID. Real
# pointer drags or Ctrl+Shift+Left/Right move tabs; real clicks then address
# the new positions in both modes.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($Executable)) { $Executable = Join-Path $repoRoot $Executable }
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) { $ResultDirectory = Join-Path $repoRoot $ResultDirectory }
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Force -Path $ResultDirectory | Out-Null
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$pwshPath = (Get-Command pwsh -ErrorAction Stop).Source
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'tabs-reorder-config.json'
$reportPath = Join-Path $ResultDirectory 'shell-report.txt'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'tabs-reorder-result.json'

foreach ($path in @($configPath, $reportPath, $stderrPath, $stdoutPath, $resultPath)) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}
foreach ($name in @('01-three-tabs-alphabetical.png', '02-after-drag-A-to-end.png',
        '03-after-drag-C-to-front.png', '04-reordered-final.png',
        '02-charlie-after-two-left-moves.png', '03-after-keyboard-reorder.png')) {
    $path = Join-Path $ResultDirectory $name
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}

$config = [ordered]@{
    version = 1
    default_profile = 'reorder'
    auto_discover_profiles = $false
    profiles = @([ordered]@{
        id = 'reorder'
        name = 'Reorder Smoke'
        program = $pwshPath
        args = @('-NoLogo', '-NoProfile')
        cwd = $repoRoot
        env = [ordered]@{ RUSTSHELL_REORDER_REPORT = $reportPath }
    })
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellTabsReorderNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellTabsReorderNative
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
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint mapType);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetClassName(IntPtr hWnd, System.Text.StringBuilder name, int max);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError = true)]
    static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);

    const uint EXTENDED = 0x0001;
    const uint KEYUP = 0x0002;

    static INPUT Key(ushort vk, uint flags)
    {
        INPUT item = new INPUT();
        item.type = 1;
        item.u.ki.wVk = vk;
        if ((flags & EXTENDED) != 0)
        {
            item.u.ki.wScan = (ushort)MapVirtualKey(vk, 0);
        }
        item.u.ki.dwFlags = flags;
        return item;
    }

    static void Send(INPUT[] items)
    {
        uint sent = SendInput((uint)items.Length, items, Marshal.SizeOf(typeof(INPUT)));
        if (sent != items.Length)
            throw new Exception("SendInput sent " + sent + "/" + items.Length + " error=" + Marshal.GetLastWin32Error());
    }

    static void Tap(ushort vk)
    {
        Send(new INPUT[] { Key(vk, 0) });
        Thread.Sleep(45);
        Send(new INPUT[] { Key(vk, KEYUP) });
        Thread.Sleep(55);
    }

    static void Modified(ushort[] modifiers, ushort key)
    {
        foreach (ushort modifier in modifiers)
        {
            Send(new INPUT[] { Key(modifier, 0) });
            Thread.Sleep(50);
        }
        Tap(key);
        for (int i = modifiers.Length - 1; i >= 0; i--)
        {
            Send(new INPUT[] { Key(modifiers[i], KEYUP) });
            Thread.Sleep(50);
        }
    }

    static void ModifiedExtended(ushort[] modifiers, ushort key)
    {
        foreach (ushort modifier in modifiers)
        {
            Send(new INPUT[] { Key(modifier, 0) });
            Thread.Sleep(50);
        }
        Send(new INPUT[] { Key(key, EXTENDED) });
        Thread.Sleep(45);
        Send(new INPUT[] { Key(key, EXTENDED | KEYUP) });
        Thread.Sleep(55);
        for (int i = modifiers.Length - 1; i >= 0; i--)
        {
            Send(new INPUT[] { Key(modifiers[i], KEYUP) });
            Thread.Sleep(50);
        }
    }

    public static void Chord(ushort modifier, ushort key) { Modified(new ushort[] { modifier }, key); }
    public static void Enter() { Tap(0x0D); }
    public static void NewTab() { Modified(new ushort[] { 0x11, 0xA0 }, 0x54); }
    public static void MoveTabLeft() { ModifiedExtended(new ushort[] { 0x11, 0xA0 }, 0x25); }
    public static void MoveTabRight() { ModifiedExtended(new ushort[] { 0x11, 0xA0 }, 0x27); }
    public static void NextTab() { Modified(new ushort[] { 0x11 }, 0x09); }

    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 8; attempt++)
        {
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(160);
                if (GetForegroundWindow() == hWnd) return true;
            }
            ShowWindow(hWnd, 9);
            Thread.Sleep(130);
            keybd_event(0x12, 0, 0, UIntPtr.Zero);
            Thread.Sleep(60);
            SetForegroundWindow(hWnd);
            keybd_event(0x12, 0, KEYUP, UIntPtr.Zero);
            Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(140);
                if (GetForegroundWindow() == hWnd) return true;
            }
            RECT rect;
            POINT oldCursor;
            if (GetWindowRect(hWnd, out rect) && GetCursorPos(out oldCursor))
            {
                SetCursorPos(rect.L + 140, rect.T + 16);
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

    public static bool ClickClient(IntPtr hWnd, int x, int y)
    {
        POINT point = new POINT();
        point.X = x;
        point.Y = y;
        if (!ClientToScreen(hWnd, ref point)) return false;
        POINT oldCursor;
        GetCursorPos(out oldCursor);
        SetCursorPos(point.X, point.Y);
        Thread.Sleep(150);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(65);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(180);
        SetCursorPos(oldCursor.X, oldCursor.Y);
        return true;
    }

    public static bool DragClient(IntPtr hWnd, int fromX, int fromY, int toX, int toY, int steps)
    {
        POINT start = new POINT();
        start.X = fromX;
        start.Y = fromY;
        POINT end = new POINT();
        end.X = toX;
        end.Y = toY;
        if (!ClientToScreen(hWnd, ref start) || !ClientToScreen(hWnd, ref end)) return false;
        POINT oldCursor;
        GetCursorPos(out oldCursor);
        SetCursorPos(start.X, start.Y);
        Thread.Sleep(170);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(90);
        for (int i = 1; i <= steps; i++)
        {
            int x = start.X + (int)Math.Round((end.X - start.X) * (double)i / steps);
            int y = start.Y + (int)Math.Round((end.Y - start.Y) * (double)i / steps);
            SetCursorPos(x, y);
            Thread.Sleep(36);
        }
        Thread.Sleep(170);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(320);
        POINT landed;
        bool atTarget = GetCursorPos(out landed) && Math.Abs(landed.X - end.X) <= 2 && Math.Abs(landed.Y - end.Y) <= 2;
        SetCursorPos(oldCursor.X, oldCursor.Y);
        return atTarget;
    }

    public static IntPtr FindDialog(int processId)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam)
        {
            uint owner;
            GetWindowThreadProcessId(hWnd, out owner);
            if ((int)owner != processId || !IsWindowVisible(hWnd)) return true;
            System.Text.StringBuilder name = new System.Text.StringBuilder(64);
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
}
'@
}
Add-Type -AssemblyName System.Drawing

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new(
        $Path, [IO.FileMode]::Open, [IO.FileAccess]::Read,
        ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    )
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try { return $reader.ReadToEnd().Trim() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Get-ReportLines {
    $text = Read-SharedText $reportPath
    if ($text -eq '') { return @() }
    return @($text -split "`r?`n" | Where-Object { $_ -ne '' })
}
function Wait-Until([scriptblock]$Condition, [int]$TimeoutMs, [string]$Description) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $TimeoutMs) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 35
    }
    throw "Timed out after $TimeoutMs ms waiting for $Description."
}
function Wait-ReportLine([string]$Needle, [int]$TimeoutMs = 8000) {
    Wait-Until { @(Get-ReportLines) -contains $Needle } $TimeoutMs "shell report line '$Needle'"
}
function Wait-ReportPrefix([string]$Prefix, [int]$TimeoutMs = 10000) {
    $pattern = '^' + [regex]::Escape($Prefix) + ' pid=\d+$'
    Wait-Until { @(Get-ReportLines | Where-Object { $_ -match $pattern }).Count -gt 0 } $TimeoutMs "shell report prefix '$Prefix'"
}
function Get-ReportPid([string]$Prefix) {
    foreach ($line in (Get-ReportLines)) {
        if ($line -match ('^' + [regex]::Escape($Prefix) + ' pid=(\d+)$')) {
            return [int]$Matches[1]
        }
    }
    throw "No pid report for '$Prefix'."
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $wr = [RustShellTabsReorderNative+RECT]::new()
    if (-not [RustShellTabsReorderNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellTabsReorderNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save((Join-Path $ResultDirectory $Name), [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}
function Get-ReorderTrace {
    $items = [System.Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $stderrPath) -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] tab reorder id=(\d+) from=(\d+) to=(\d+) order=\[([0-9, ]+)\]$') {
            $ids = @($Matches[4] -split ',' | ForEach-Object { [int]$_.Trim() })
            $items.Add([ordered]@{
                id = [int]$Matches[1]; from = [int]$Matches[2]; to = [int]$Matches[3]; order = $ids
            })
        }
    }
    return $items.ToArray()
}
function Get-KeymoveTrace {
    $items = [System.Collections.Generic.List[object]]::new()
    foreach ($line in ((Read-SharedText $stderrPath) -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] tab keymove id=(\d+) from=(\d+) to=(\d+)$') {
            $items.Add([ordered]@{
                id = [int]$Matches[1]; from = [int]$Matches[2]; to = [int]$Matches[3]
            })
        }
    }
    return $items.ToArray()
}
function Get-ModifiedArrowPressCount([string]$Arrow) {
    $needle = "[rustshell:input] key state=Pressed code=Code($Arrow) logical=Named($Arrow) text=None mods=ModifiersState(SHIFT | CONTROL)"
    return @(((Read-SharedText $stderrPath) -split "`r?`n") | Where-Object { $_ -ceq $needle }).Count
}
function Wait-ReorderCount([int]$Count) {
    Wait-Until { @(Get-ReorderTrace).Count -ge $Count } 6000 "tab reorder trace $Count"
    Start-Sleep -Milliseconds 180
}
function Wait-WindowTitle([string]$Pattern, [string]$Description) {
    Wait-Until {
        $process.Refresh()
        (-not $process.HasExited) -and ($process.MainWindowTitle -like $Pattern)
    } 6000 $Description
}

$process = $null
$hwnd = [IntPtr]::Zero
$errorText = ''
$forcedClose = $false
$savedClipboard = Get-Clipboard -Raw -ErrorAction SilentlyContinue
$previousTrace = $env:RUSTSHELL_TRACE_INPUT
$pids = [ordered]@{}
$tabIds = [ordered]@{ ALPHA = 1; BRAVO = 2; CHARLIE = 3 }
$trace = @()
$checks = [ordered]@{}
$say = {
    param([string]$Message)
    Write-Output ("[{0:HH:mm:ss.fff}] {1}" -f (Get-Date), $Message)
}
function Send-Command([string]$Text) {
    if (-not [RustShellTabsReorderNative]::Focus($hwnd)) { throw 'Could not focus RustShell.' }
    Set-Clipboard -Value $Text
    [RustShellTabsReorderNative]::Chord(0x11, 0x56)
    Start-Sleep -Milliseconds 170
    [RustShellTabsReorderNative]::Enter()
    Start-Sleep -Milliseconds 160
}
function Open-New-Tab([string]$PreviousLabel) {
    # Foreground activation can briefly change during a system-injected chord.
    # Confirm that the active title changed away from the previous tab; retry
    # the real chord if a synthetic Shift/letter event was lost.
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        if (-not [RustShellTabsReorderNative]::Focus($hwnd)) { throw 'Could not focus before NewTab.' }
        [RustShellTabsReorderNative]::NewTab()
        Start-Sleep -Milliseconds 550
        $process.Refresh()
        if ($process.HasExited) { throw 'RustShell exited during NewTab.' }
        if ($process.MainWindowTitle -notlike "$PreviousLabel*") {
            Start-Sleep -Milliseconds 500
            return
        }
    }
    throw "A real Ctrl+Shift+T did not activate a new tab after four attempts (previous=$PreviousLabel)."
}

try {
    $env:RUSTSHELL_TRACE_INPUT = '1'
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $env:RUSTSHELL_TRACE_INPUT = $previousTrace
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
    }
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) { throw 'RustShell did not show its window.' }
    $hwnd = $process.MainWindowHandle
    Wait-WindowTitle '*pwsh*' 'first pwsh title'
    Start-Sleep -Milliseconds 1500
    & $say 'first pwsh is ready; registering ALPHA'

    $titleAndReport = {
        param([string]$Name, [string]$Kind)
        "`$Host.UI.RawUI.WindowTitle='$Name'; Add-Content -LiteralPath `$env:RUSTSHELL_REORDER_REPORT -Value `"$Kind=$Name pid=`$PID`""
    }
    Send-Command (& $titleAndReport 'ALPHA' 'TAB')
    Wait-ReportPrefix 'TAB=ALPHA'
    $pids['ALPHA'] = Get-ReportPid 'TAB=ALPHA'
    Wait-WindowTitle 'ALPHA*' 'ALPHA title'
    $checks['alpha_started_in_slot_0'] = $true
    & $say "ALPHA pid=$($pids['ALPHA'])"

    Open-New-Tab 'ALPHA'
    Start-Sleep -Milliseconds 850
    Send-Command (& $titleAndReport 'BRAVO' 'TAB')
    Wait-ReportPrefix 'TAB=BRAVO'
    $pids['BRAVO'] = Get-ReportPid 'TAB=BRAVO'
    Wait-WindowTitle 'BRAVO*' 'BRAVO title'
    & $say "BRAVO pid=$($pids['BRAVO'])"

    Open-New-Tab 'BRAVO'
    Start-Sleep -Milliseconds 850
    Send-Command (& $titleAndReport 'CHARLIE' 'TAB')
    Wait-ReportPrefix 'TAB=CHARLIE'
    $pids['CHARLIE'] = Get-ReportPid 'TAB=CHARLIE'
    Wait-WindowTitle 'CHARLIE*' 'CHARLIE title'
    $distinctPids = @($pids.Values | Sort-Object -Unique).Count -eq 3
    $checks['three_tabs_own_distinct_shells'] = $distinctPids
    if (-not $distinctPids) { throw 'Three tabs did not report three distinct PIDs.' }
    Start-Sleep -Milliseconds 250
    Save-WindowShot $hwnd '01-three-tabs-alphabetical.png'
    if ($InputMode -eq 'Keyboard') {
        & $say 'three labelled tabs ready; sending real Ctrl+Shift+Left twice to move active CHARLIE from slot 2 toward slot 0'
        if (-not [RustShellTabsReorderNative]::Focus($hwnd)) { throw 'Could not focus before keyboard reorder.' }
        [RustShellTabsReorderNative]::MoveTabLeft()
        Wait-ReorderCount 1
        Wait-WindowTitle 'CHARLIE*' 'CHARLIE remains active after first leftward key move'
        $trace = @(Get-ReorderTrace)
        $expectedIds = @($tabIds['ALPHA'], $tabIds['CHARLIE'], $tabIds['BRAVO'])
        $checks['first_left_key_moves_charlie_from_slot_2_to_1'] = (($trace[0].id -eq $tabIds['CHARLIE']) -and ($trace[0].from -eq 2) -and ($trace[0].to -eq 1) -and (($trace[0].order -join ',') -eq ($expectedIds -join ',')))
        if (-not $checks['first_left_key_moves_charlie_from_slot_2_to_1']) { throw "Unexpected first keyboard move: $($trace[0] | ConvertTo-Json -Compress)" }

        [RustShellTabsReorderNative]::MoveTabLeft()
        Wait-ReorderCount 2
        Wait-WindowTitle 'CHARLIE*' 'CHARLIE remains active after second leftward key move'
        $trace = @(Get-ReorderTrace)
        $expectedIds = @($tabIds['CHARLIE'], $tabIds['ALPHA'], $tabIds['BRAVO'])
        $checks['second_left_key_moves_active_tab_to_first_slot'] = (($trace[1].id -eq $tabIds['CHARLIE']) -and ($trace[1].from -eq 1) -and ($trace[1].to -eq 0) -and (($trace[1].order -join ',') -eq ($expectedIds -join ',')))
        if (-not $checks['second_left_key_moves_active_tab_to_first_slot']) { throw "Unexpected second keyboard move: $($trace[1] | ConvertTo-Json -Compress)" }
        # The active tab is now at the first slot. The third real left chord
        # must reach the release app without wrapping or creating a move.
        [RustShellTabsReorderNative]::MoveTabLeft()
        Wait-Until { (Get-ModifiedArrowPressCount 'ArrowLeft') -eq 3 } 4000 'third real Ctrl+Shift+Left delivery at first slot'
        Start-Sleep -Milliseconds 240
        Wait-WindowTitle 'CHARLIE*' 'CHARLIE remains active after a left chord at the first slot'
        $trace = @(Get-ReorderTrace)
        $checks['left_key_at_first_slot_is_delivered_without_wrap_or_move'] = (($trace.Count -eq 2) -and (($trace[1].order -join ',') -eq ($expectedIds -join ',')))
        if (-not $checks['left_key_at_first_slot_is_delivered_without_wrap_or_move']) { throw "Left key at first slot changed the tabs: $($trace | ConvertTo-Json -Compress)" }
        Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_REORDER_REPORT -Value "ACTIVE=CHARLIE pid=$PID"'
        Wait-ReportLine "ACTIVE=CHARLIE pid=$($pids['CHARLIE'])" 8000
        $checks['keyboard_moved_active_tab_keeps_original_shell'] = $true
        Start-Sleep -Milliseconds 230
        Save-WindowShot $hwnd '02-charlie-after-two-left-moves.png'

        & $say 'CHARLIE now owns slot 0 and its original shell; Ctrl+Tab to ALPHA, then Ctrl+Shift+Right once'
        [RustShellTabsReorderNative]::NextTab()
        Wait-WindowTitle 'ALPHA*' 'Ctrl+Tab reaches ALPHA at its reordered middle slot'
        $checks['next_tab_follows_reordered_slot_order'] = $true
        [RustShellTabsReorderNative]::MoveTabRight()
        Wait-ReorderCount 3
        Wait-WindowTitle 'ALPHA*' 'ALPHA remains active after rightward key move'
        $trace = @(Get-ReorderTrace)
        $expectedIds = @($tabIds['CHARLIE'], $tabIds['BRAVO'], $tabIds['ALPHA'])
        $checks['right_key_moves_previously_background_tab_one_slot'] = (($trace[2].id -eq $tabIds['ALPHA']) -and ($trace[2].from -eq 1) -and ($trace[2].to -eq 2) -and (($trace[2].order -join ',') -eq ($expectedIds -join ',')))
        if (-not $checks['right_key_moves_previously_background_tab_one_slot']) { throw "Unexpected third keyboard move: $($trace[2] | ConvertTo-Json -Compress)" }
        Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_REORDER_REPORT -Value "ACTIVE=ALPHA pid=$PID"'
        Wait-ReportLine "ACTIVE=ALPHA pid=$($pids['ALPHA'])" 8000
        $checks['keyboard_moved_background_then_active_tab_keeps_original_shell'] = $true
        $keyMoves = @(Get-KeymoveTrace)
        $checks['keyboard_trace_records_exactly_three_key_origin_moves'] = (($keyMoves.Count -eq 3) -and ($keyMoves[0].id -eq $tabIds['CHARLIE']) -and ($keyMoves[0].from -eq 2) -and ($keyMoves[0].to -eq 1) -and ($keyMoves[1].id -eq $tabIds['CHARLIE']) -and ($keyMoves[1].from -eq 1) -and ($keyMoves[1].to -eq 0) -and ($keyMoves[2].id -eq $tabIds['ALPHA']) -and ($keyMoves[2].from -eq 1) -and ($keyMoves[2].to -eq 2))
        if (-not $checks['keyboard_trace_records_exactly_three_key_origin_moves']) { throw "Unexpected keyboard-origin trace: $($keyMoves | ConvertTo-Json -Compress)" }
        # Symmetric edge check: the active ALPHA tab is now last. A second
        # right chord must be observed but must neither wrap nor move a tab.
        [RustShellTabsReorderNative]::MoveTabRight()
        Wait-Until { (Get-ModifiedArrowPressCount 'ArrowRight') -eq 2 } 4000 'second real Ctrl+Shift+Right delivery at last slot'
        Start-Sleep -Milliseconds 240
        Wait-WindowTitle 'ALPHA*' 'ALPHA remains active after a right chord at the last slot'
        $trace = @(Get-ReorderTrace)
        $checks['right_key_at_last_slot_is_delivered_without_wrap_or_move'] = (($trace.Count -eq 3) -and (($trace[2].order -join ',') -eq ($expectedIds -join ',')))
        if (-not $checks['right_key_at_last_slot_is_delivered_without_wrap_or_move']) { throw "Right key at last slot changed the tabs: $($trace | ConvertTo-Json -Compress)" }
        Start-Sleep -Milliseconds 230
        Save-WindowShot $hwnd '03-after-keyboard-reorder.png'
        & $say 'ALPHA moved to slot 2 via keyboard, stays active and retains its shell; validating slot-to-process mapping with real clicks'
    } else {
        & $say 'three labelled tabs ready; dragging ALPHA from slot 0 to slot 2'

        if (-not [RustShellTabsReorderNative]::DragClient($hwnd, 98, 16, 490, 16, 20)) { throw 'Pointer did not reach slot 2.' }
        Wait-ReorderCount 2
        Wait-WindowTitle 'ALPHA*' 'ALPHA remains active after rightward drag'
        $trace = @(Get-ReorderTrace)
        $orderAfterRight = $trace[-1].order
        $expectedIds = @($tabIds['BRAVO'], $tabIds['CHARLIE'], $tabIds['ALPHA'])
        $checks['rightward_drag_crossed_both_slots'] = (($trace[0].id -eq $tabIds['ALPHA']) -and ($trace[0].from -eq 0) -and ($trace[0].to -eq 1) -and ($trace[1].from -eq 1) -and ($trace[1].to -eq 2))
        $checks['rightward_drag_order_is_bravo_charlie_alpha'] = (($orderAfterRight -join ',') -eq ($expectedIds -join ','))
        if (-not $checks['rightward_drag_order_is_bravo_charlie_alpha']) { throw "Unexpected order after rightward drag: $($orderAfterRight -join ',')" }
        Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_REORDER_REPORT -Value "ACTIVE=ALPHA pid=$PID"'
        Wait-ReportLine "ACTIVE=ALPHA pid=$($pids['ALPHA'])" 8000
        $checks['dragged_active_tab_keeps_same_shell'] = $true
        Start-Sleep -Milliseconds 230
        Save-WindowShot $hwnd '02-after-drag-A-to-end.png'
        & $say 'ALPHA moved to slot 2, stays active and retains its shell; dragging parked CHARLIE from slot 1 to slot 0'

        if (-not [RustShellTabsReorderNative]::DragClient($hwnd, 294, 16, 98, 16, 16)) { throw 'Pointer did not reach slot 0.' }
        Wait-ReorderCount 3
        Wait-WindowTitle 'CHARLIE*' 'CHARLIE active after leftward drag'
        $trace = @(Get-ReorderTrace)
        $orderAfterLeft = $trace[-1].order
        $expectedIds = @($tabIds['CHARLIE'], $tabIds['BRAVO'], $tabIds['ALPHA'])
        $checks['leftward_drag_moves_previously_parked_tab'] = (($trace[2].id -eq $tabIds['CHARLIE']) -and ($trace[2].from -eq 1) -and ($trace[2].to -eq 0))
        $checks['leftward_drag_order_is_charlie_bravo_alpha'] = (($orderAfterLeft -join ',') -eq ($expectedIds -join ','))
        if (-not $checks['leftward_drag_order_is_charlie_bravo_alpha']) { throw "Unexpected order after leftward drag: $($orderAfterLeft -join ',')" }
        Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_REORDER_REPORT -Value "ACTIVE=CHARLIE pid=$PID"'
        Wait-ReportLine "ACTIVE=CHARLIE pid=$($pids['CHARLIE'])" 8000
        $checks['activated_parked_tab_keeps_same_shell_after_drag'] = $true
        Start-Sleep -Milliseconds 230
        Save-WindowShot $hwnd '03-after-drag-C-to-front.png'
        & $say 'CHARLIE now owns slot 0 and its original shell; validating slot-to-process mapping with real clicks'
    }

    if (-not [RustShellTabsReorderNative]::Focus($hwnd)) { throw 'Could not focus before slot clicks.' }
    if (-not [RustShellTabsReorderNative]::ClickClient($hwnd, 294, 16)) { throw 'Could not click middle slot.' }
    Wait-WindowTitle 'BRAVO*' 'BRAVO active by click at new middle slot'
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_REORDER_REPORT -Value "CLICK=BRAVO pid=$PID"'
    Wait-ReportLine "CLICK=BRAVO pid=$($pids['BRAVO'])" 8000
    $checks['middle_slot_now_selects_bravo_shell'] = $true
    if (-not [RustShellTabsReorderNative]::ClickClient($hwnd, 490, 16)) { throw 'Could not click right slot.' }
    Wait-WindowTitle 'ALPHA*' 'ALPHA active by click at right slot'
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_REORDER_REPORT -Value "CLICK=ALPHA pid=$PID"'
    Wait-ReportLine "CLICK=ALPHA pid=$($pids['ALPHA'])" 8000
    $checks['right_slot_now_selects_alpha_shell'] = $true
    $trace = @(Get-ReorderTrace)
    $checks['clicks_do_not_reorder'] = ($trace.Count -eq 3)
    if (-not $checks['clicks_do_not_reorder']) { throw "Expected 3 reorder transitions, got $($trace.Count)." }
    Start-Sleep -Milliseconds 230
    Save-WindowShot $hwnd '04-reordered-final.png'
    & $say 'all three slots route to their original shells; closing the running window with its native confirmation'

    if (-not [RustShellTabsReorderNative]::Focus($hwnd)) { throw 'Could not focus before close.' }
    [void][RustShellTabsReorderNative]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    $dialog = [IntPtr]::Zero
    Wait-Until {
        $dialog = [RustShellTabsReorderNative]::FindDialog($process.Id)
        $dialog -ne [IntPtr]::Zero
    } 3500 'native running-window confirmation'
    $checks['native_close_confirmation_shown'] = $true
    # The owned task dialog can still be initializing when it first becomes
    # visible. Retry the native Yes command while that same process lives.
    Start-Sleep -Milliseconds 180
    $confirmationClock = [Diagnostics.Stopwatch]::StartNew()
    while (-not $process.HasExited -and $confirmationClock.ElapsedMilliseconds -lt 8000) {
        $dialogNow = [RustShellTabsReorderNative]::FindDialog($process.Id)
        if ($dialogNow -ne [IntPtr]::Zero) {
            if (-not [RustShellTabsReorderNative]::DialogCommand($dialogNow, 6)) { throw 'Could not confirm window close.' }
        }
        [void]$process.WaitForExit(250)
    }
    if (-not $process.HasExited) { throw 'Confirmed close did not exit RustShell.' }
    $checks['window_exit_code_zero'] = ($process.ExitCode -eq 0)
    if (-not $checks['window_exit_code_zero']) { throw "Window exit code was $($process.ExitCode)." }
    Wait-Until {
        @($pids.Values | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count -eq 0
    } 5000 'all three shell children to exit'
    $checks['all_three_shell_children_reaped'] = $true
    & $say 'all reorder checks passed'
} catch {
    $errorText = $_.Exception.Message
    if ($null -ne $process -and -not $process.HasExited -and $hwnd -ne [IntPtr]::Zero) {
        try { Save-WindowShot $hwnd 'error-window.png' } catch {}
    }
} finally {
    if ($null -ne $process) {
        try {
            $process.Refresh()
            if (-not $process.HasExited) {
                $forcedClose = $true
                try { $process.Kill(); $process.WaitForExit(3000) | Out-Null } catch {}
            }
        } catch {}
    }
    foreach ($childPid in @($pids.Values)) {
        $child = Get-Process -Id $childPid -ErrorAction SilentlyContinue
        if ($null -ne $child -and ($null -eq $process -or $child.ProcessName -eq 'pwsh')) {
            Stop-Process -Id $childPid -Force -ErrorAction SilentlyContinue
        }
    }
    if ($null -eq $previousTrace) { Remove-Item Env:RUSTSHELL_TRACE_INPUT -ErrorAction SilentlyContinue }
    else { $env:RUSTSHELL_TRACE_INPUT = $previousTrace }
    Set-Clipboard -Value ([string]$savedClipboard) -ErrorAction SilentlyContinue
}

$stderr = Read-SharedText $stderrPath
$stdout = Read-SharedText $stdoutPath
$unexpectedStderr = @($stderr -split "`r?`n" | Where-Object { $_ -ne '' -and -not $_.StartsWith('[rustshell:input] ') })
$exitCode = if ($null -ne $process -and $process.HasExited) { $process.ExitCode } else { $null }
$allChecksTrue = $checks.Count -gt 0 -and @($checks.Values | Where-Object { $_ -isnot [bool] -or -not $_ }).Count -eq 0
$passed = $errorText -eq '' -and $forcedClose -eq $false -and $exitCode -eq 0 -and $unexpectedStderr.Count -eq 0 -and $allChecksTrue
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    status = if ($passed) { 'ok' } else { 'failed' }
    error = $errorText
    input_mode = $InputMode
    method = if ($InputMode -eq 'Keyboard') {
        'real SendInput Ctrl+Shift+Left/Right, Ctrl+Tab, pointer clicks and clipboard shortcuts -> release RustShell -> three independent interactive pwsh processes'
    } else {
        'real SendInput pointer drags/clicks and clipboard shortcuts -> release RustShell -> three independent interactive pwsh processes'
    }
    executable_sha256 = (Get-FileHash -LiteralPath $executablePath -Algorithm SHA256).Hash
    dpi = if ($hwnd -ne [IntPtr]::Zero) { [RustShellTabsReorderNative]::GetDpiForWindow($hwnd) } else { $null }
    checks = $checks
    pids = $pids
    tab_ids_in_creation_order = $tabIds
    reorder_trace = @(Get-ReorderTrace)
    keymove_trace = @(Get-KeymoveTrace)
    shell_reports = @(Get-ReportLines)
    stderr_path = 'desktop-stderr.txt'
    stdout_path = 'desktop-stdout.txt'
    unexpected_stderr = $unexpectedStderr
    stdout = $stdout
    desktop_exit_code = $exitCode
    normal_exit = ($exitCode -eq 0 -and -not $forcedClose)
    forced_close = $forcedClose
}
[IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 12) + [Environment]::NewLine, $utf8)
[pscustomobject]$result | Select-Object timestamp,status,error,checks,pids,desktop_exit_code,normal_exit,forced_close,unexpected_stderr | ConvertTo-Json -Depth 8
if (-not $passed) { exit 1 }
