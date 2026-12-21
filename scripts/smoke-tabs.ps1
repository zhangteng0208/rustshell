[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$ResultDirectory = 'target\tabs-smoke'
)

# Release GUI contract for the first multi-tab increment. Drives real keyboard
# and mouse input into two independent interactive PowerShell processes, then
# checks report lines written by each shell's own $PID. No shell is stubbed.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) {
    $ResultDirectory = Join-Path $repoRoot $ResultDirectory
}
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Force -Path $ResultDirectory | Out-Null
if (-not [IO.Path]::IsPathRooted($Executable)) {
    $Executable = Join-Path $repoRoot $Executable
}
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$pwshPath = (Get-Command pwsh -ErrorAction Stop).Source
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'tabs-config.json'
$reportPath = Join-Path $ResultDirectory 'shell-report.txt'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'tabs-result.json'

foreach ($path in @($configPath, $reportPath, $stderrPath, $stdoutPath, $resultPath)) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}
foreach ($name in @('two-tabs-initial.png', 'two-tabs-active.png', 'close-confirm.png',
        'single-after-close.png', 'after-parked-close.png')) {
    $path = Join-Path $ResultDirectory $name
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}

$config = [ordered]@{
    version = 1
    default_profile = 'tabs'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'tabs'
            name = 'Tabs Smoke'
            program = $pwshPath
            args = @('-NoLogo', '-NoProfile')
            cwd = $repoRoot
            env = [ordered]@{ RUSTSHELL_TABS_REPORT = $reportPath }
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellTabsNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class RustShellTabsNative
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
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetClassName(IntPtr hWnd, StringBuilder name, int max);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", SetLastError = true)]
    static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);

    const uint KEYEVENTF_KEYUP = 0x0002;
    const uint KEYEVENTF_UNICODE = 0x0004;

    static INPUT Key(ushort vk, ushort scan, uint flags)
    {
        INPUT item = new INPUT();
        item.type = 1;
        item.u.ki.wVk = vk;
        item.u.ki.wScan = scan;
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
        Send(new INPUT[] { Key(vk, 0, 0) });
        Thread.Sleep(40);
        Send(new INPUT[] { Key(vk, 0, KEYEVENTF_KEYUP) });
        Thread.Sleep(45);
    }

    static void Modified(ushort[] modifiers, ushort key)
    {
        foreach (ushort modifier in modifiers)
        {
            Send(new INPUT[] { Key(modifier, 0, 0) });
            Thread.Sleep(45);
        }
        Tap(key);
        for (int i = modifiers.Length - 1; i >= 0; i--)
        {
            Send(new INPUT[] { Key(modifiers[i], 0, KEYEVENTF_KEYUP) });
            Thread.Sleep(45);
        }
    }

    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 6; attempt++)
        {
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(150);
                if (GetForegroundWindow() == hWnd) return true;
            }
            ShowWindow(hWnd, 9);
            Thread.Sleep(140);
            keybd_event(0x12, 0, 0, UIntPtr.Zero);
            Thread.Sleep(70);
            SetForegroundWindow(hWnd);
            keybd_event(0x12, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
            Thread.Sleep(240);
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(140);
                if (GetForegroundWindow() == hWnd) return true;
            }
            RECT rect;
            POINT oldCursor;
            if (GetWindowRect(hWnd, out rect) && GetCursorPos(out oldCursor))
            {
                SetCursorPos(rect.L + 120, rect.T + 16);
                mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(45);
                mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(180);
                SetCursorPos(oldCursor.X, oldCursor.Y);
            }
            Thread.Sleep(180);
        }
        return GetForegroundWindow() == hWnd;
    }

    public static void Text(string text)
    {
        foreach (char character in text)
        {
            Send(new INPUT[] {
                Key(0, (ushort)character, KEYEVENTF_UNICODE),
                Key(0, (ushort)character, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)
            });
            Thread.Sleep(7);
        }
    }

    public static void Enter() { Tap(0x0D); }
    public static void NewTab() { Modified(new ushort[] { 0x11, 0xA0 }, 0x54); }
    public static void NextTab() { Modified(new ushort[] { 0x11 }, 0x09); }
    public static void PreviousTab() { Modified(new ushort[] { 0x11, 0xA0 }, 0x09); }
    public static void CloseTab() { Modified(new ushort[] { 0x11, 0xA0 }, 0x57); }
    public static void AltTab(int oneBased)
    {
        Modified(new ushort[] { 0x12 }, (ushort)(0x30 + oneBased));
    }

    public static bool ClickClient(IntPtr hWnd, int x, int y, bool middle)
    {
        POINT point = new POINT();
        point.X = x;
        point.Y = y;
        if (!ClientToScreen(hWnd, ref point)) return false;
        POINT oldCursor;
        GetCursorPos(out oldCursor);
        Thread.Sleep(120);
        SetCursorPos(point.X, point.Y);
        Thread.Sleep(70);
        uint down = middle ? 0x0020u : 0x0002u;
        uint up = middle ? 0x0040u : 0x0004u;
        mouse_event(down, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(55);
        mouse_event(up, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(150);
        SetCursorPos(oldCursor.X, oldCursor.Y);
        return true;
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
        Start-Sleep -Milliseconds 30
    }
    throw "Timed out after $TimeoutMs ms waiting for $Description."
}
function Get-ReportPid([string]$Prefix) {
    foreach ($line in (Get-ReportLines)) {
        if ($line -match ('^' + [regex]::Escape($Prefix) + ' pid=(\d+)$')) {
            return [int]$Matches[1]
        }
    }
    return 0
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $wr = [RustShellTabsNative+RECT]::new()
    [void][RustShellTabsNative]::GetWindowRect($Handle, [ref]$wr)
    $w = $wr.R - $wr.L
    $h = $wr.B - $wr.T
    $bitmap = [Drawing.Bitmap]::new($w, $h)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellTabsNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $path = Join-Path $ResultDirectory $Name
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    $wr | Add-Member -NotePropertyName Width -NotePropertyValue $w -PassThru |
        Add-Member -NotePropertyName Height -NotePropertyValue $h -PassThru
}

$process = $null
$hwnd = [IntPtr]::Zero
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'real SendInput keyboard/mouse -> release RustShell -> interactive pwsh per tab'
    checks = [ordered]@{}
    pids = [ordered]@{}
    report_lines = @()
    report_lines_after_close_tab2 = @()
    stderr = ''
    desktop_exit_code = $null
}
$say = {
    param([string]$Message)
    Write-Output ("[{0:HH:mm:ss.fff}] {1}" -f (Get-Date), $Message)
}

try {
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
    }
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell did not show its window.'
    }
    $hwnd = $process.MainWindowHandle
    $titleDeadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
    } while ($process.MainWindowTitle -notlike '*pwsh.exe*' -and [DateTime]::UtcNow -lt $titleDeadline)
    if ($process.MainWindowTitle -notlike '*pwsh.exe*') {
        throw "The first PowerShell prompt did not publish its title: $($process.MainWindowTitle)"
    }
    Start-Sleep -Milliseconds 1400
    & $say 'first pwsh is ready'

    function Send-Command([string]$Text) {
        if (-not [RustShellTabsNative]::Focus($hwnd)) { throw 'Could not focus the RustShell title bar.' }
        [RustShellTabsNative]::Text($Text)
        Start-Sleep -Milliseconds 100
        [RustShellTabsNative]::Enter()
        Start-Sleep -Milliseconds 140
    }
    function Wait-ReportLine([string]$Needle, [int]$TimeoutMs = 8000) {
        Wait-Until { @(Get-ReportLines) -contains $Needle } $TimeoutMs "shell report line '$Needle'"
    }
    function Register-Pid([string]$Name, [string]$Prefix, [int]$TimeoutMs = 8000) {
        Wait-Until { (Get-ReportPid $Prefix) -gt 0 } $TimeoutMs "pid report '$Prefix'"
        $value = Get-ReportPid $Prefix
        $result.pids[$Name] = $value
        return $value
    }
    function Assert-SamePid([string]$Name, [int]$Expected, [string]$Prefix) {
        $actual = Register-Pid $Name $Prefix
        if ($actual -ne $Expected) { throw "$Name reported pid $actual instead of expected $Expected ($Prefix)" }
    }
    function Wait-Dialog([int]$TimeoutMs = 3000) {
        $dialog = [IntPtr]::Zero
        Wait-Until {
            $script:dialog = [RustShellTabsNative]::FindDialog($process.Id)
            $script:dialog -ne [IntPtr]::Zero
        } $TimeoutMs 'native close confirmation dialog'
        return $script:dialog
    }

    # Tab 1 starts a timed job, then Tab 2 is created while that shell is busy.
    $cmd1 = 'Set-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB1=alpha pid=$PID"; Start-Sleep -Milliseconds 1600; Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB1=background-done pid=$PID"'
    Send-Command $cmd1
    $tab1Pid = Register-Pid 'tab1' 'TAB1=alpha'
    & $say "tab 1 pid=$tab1Pid started its timed background job"
    Wait-Until { [RustShellTabsNative]::Focus($hwnd) } 3000 'foreground before Ctrl+Shift+T' | Out-Null
    [RustShellTabsNative]::NewTab()
    & $say 'sent Ctrl+Shift+T'
    $backgroundFinishedBeforeTab2Input = $false
    try {
        Wait-ReportLine "TAB1=background-done pid=$tab1Pid" 9000
        $backgroundFinishedBeforeTab2Input = ((Get-ReportPid 'TAB2=beta') -eq 0)
    } catch {}
    $result.checks['tab1_started'] = $true
    $result.checks['tab1_background_finished_while_tab2_visible'] = $backgroundFinishedBeforeTab2Input
    [void](Save-WindowShot $hwnd 'two-tabs-initial.png')
    & $say 'tab 1 finished its background job before any input to tab 2'

    $cmd2 = 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB2=beta pid=$PID"; $Host.UI.RawUI.WindowTitle="TAB2_SMOKE_MARK"; Start-Sleep -Milliseconds 1500; Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB2=marker-finished pid=$PID"'
    Send-Command $cmd2
    $tab2Pid = Register-Pid 'tab2' 'TAB2=beta'
    if ($tab2Pid -eq $tab1Pid) { throw 'Ctrl+Shift+T did not create an independent shell process.' }
    $result.checks['new_tab_has_distinct_pid'] = $true
    & $say "tab 2 pid=$tab2Pid is independent"
    Wait-Until {
        $process.Refresh()
        $process.MainWindowTitle -like '*TAB2_SMOKE_MARK*'
    } 5000 'tab 2 title marker' | Out-Null
    $result.checks['tab2_title_marker_visible'] = $true
    [void](Save-WindowShot $hwnd 'two-tabs-active.png')
    Wait-ReportLine "TAB2=marker-finished pid=$tab2Pid" 7000

    # Check each navigation route by the PID of the shell that executes it.
    $result.checks['ctrl_tab_selects_tab1'] = $false
    [RustShellTabsNative]::Focus($hwnd) | Out-Null
    [RustShellTabsNative]::NextTab(); Start-Sleep -Milliseconds 220
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB1=after-ctrl-tab pid=$PID"'
    Assert-SamePid 'tab1_after_ctrl_tab' $tab1Pid 'TAB1=after-ctrl-tab'
    $result.checks['ctrl_tab_selects_tab1'] = $true

    [RustShellTabsNative]::NextTab(); Start-Sleep -Milliseconds 220
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB2=after-ctrl-tab pid=$PID"'
    Assert-SamePid 'tab2_after_ctrl_tab' $tab2Pid 'TAB2=after-ctrl-tab'
    $result.checks['ctrl_tab_selects_tab2'] = $true

    [RustShellTabsNative]::PreviousTab(); Start-Sleep -Milliseconds 220
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB1=after-ctrl-shift-tab pid=$PID"'
    Assert-SamePid 'tab1_after_ctrl_shift_tab' $tab1Pid 'TAB1=after-ctrl-shift-tab'
    $result.checks['ctrl_shift_tab_selects_tab1'] = $true

    [RustShellTabsNative]::AltTab(2); Start-Sleep -Milliseconds 220
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB2=after-alt-2 pid=$PID"'
    Assert-SamePid 'tab2_after_alt_2' $tab2Pid 'TAB2=after-alt-2'
    $result.checks['alt_2_selects_tab2'] = $true

    [RustShellTabsNative]::AltTab(1); Start-Sleep -Milliseconds 220
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB1=after-alt-1 pid=$PID"'
    Assert-SamePid 'tab1_after_alt_1' $tab1Pid 'TAB1=after-alt-1'
    $result.checks['alt_1_selects_tab1'] = $true

    # Real pointer clicks on the native 196px strip cells.
    [RustShellTabsNative]::Focus($hwnd) | Out-Null
    if (-not [RustShellTabsNative]::ClickClient($hwnd, 294, 16, $false)) { throw 'Could not click tab 2.' }
    Start-Sleep -Milliseconds 180
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB2=after-click-tab2 pid=$PID"'
    Assert-SamePid 'tab2_after_click' $tab2Pid 'TAB2=after-click-tab2'
    $result.checks['mouse_click_selects_tab2'] = $true

    if (-not [RustShellTabsNative]::ClickClient($hwnd, 98, 16, $false)) { throw 'Could not click tab 1.' }
    Start-Sleep -Milliseconds 180
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB1=after-click-tab1 pid=$PID"'
    Assert-SamePid 'tab1_after_click' $tab1Pid 'TAB1=after-click-tab1'
    $result.checks['mouse_click_selects_tab1'] = $true
    [RustShellTabsNative]::ClickClient($hwnd, 294, 16, $false) | Out-Null
    Start-Sleep -Milliseconds 180
    & $say 'navigation verified; tab 2 is active for close-confirmation checks'

    # Ctrl+Shift+W while running asks first. No leaves both tabs and shell alive.
    [RustShellTabsNative]::Focus($hwnd) | Out-Null
    [RustShellTabsNative]::CloseTab()
    $dialog = Wait-Dialog
    [void](Save-WindowShot $dialog 'close-confirm.png')
    $result.checks['close_running_tab_asks_first'] = $true
    [void][RustShellTabsNative]::DialogCommand($dialog, 7)
    Wait-Until { [RustShellTabsNative]::FindDialog($process.Id) -eq [IntPtr]::Zero } 3000 'dialog dismissal'
    Start-Sleep -Milliseconds 180
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB2=after-cancel-close pid=$PID"'
    Assert-SamePid 'tab2_after_cancel' $tab2Pid 'TAB2=after-cancel-close'
    $result.checks['cancel_keeps_tab2_alive'] = $true

    [RustShellTabsNative]::Focus($hwnd) | Out-Null
    [RustShellTabsNative]::CloseTab()
    $dialog = Wait-Dialog
    [void][RustShellTabsNative]::DialogCommand($dialog, 6)
    Wait-Until { [RustShellTabsNative]::FindDialog($process.Id) -eq [IntPtr]::Zero } 3000 'confirmation dismissal'
    Wait-Until {
        $null -eq (Get-Process -Id $tab2Pid -ErrorAction SilentlyContinue)
    } 5000 'closed tab 2 process exit'
    $result.checks['confirm_close_terminates_tab2'] = $true
    Start-Sleep -Milliseconds 250
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB1=after-close-tab2 pid=$PID"'
    Assert-SamePid 'tab1_after_close_tab2' $tab1Pid 'TAB1=after-close-tab2'
    $result.checks['neighbor_tab1_becomes_active'] = $true
    $result.report_lines_after_close_tab2 = @(Get-ReportLines)
    [void](Save-WindowShot $hwnd 'single-after-close.png')

    # Reopen a second tab, then middle-click the parked (busy) tab 1.
    [RustShellTabsNative]::Focus($hwnd) | Out-Null
    [RustShellTabsNative]::NewTab()
    Start-Sleep -Milliseconds 850
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB3=new-tab pid=$PID"'
    $tab3Pid = Register-Pid 'tab3' 'TAB3=new-tab'
    if ($tab3Pid -eq $tab1Pid -or $tab3Pid -eq $tab2Pid) { throw 'Reopened tab did not get an independent PID.' }
    $result.checks['reopened_tab_is_independent'] = $true
    & $say "tab 3 pid=$tab3Pid created; tab 1 remains parked"
    [RustShellTabsNative]::Focus($hwnd) | Out-Null
    if (-not [RustShellTabsNative]::ClickClient($hwnd, 98, 16, $true)) { throw 'Could not middle-click parked tab 1.' }
    $dialog = Wait-Dialog
    [void][RustShellTabsNative]::DialogCommand($dialog, 6)
    Wait-Until {
        $null -eq (Get-Process -Id $tab1Pid -ErrorAction SilentlyContinue)
    } 5000 'closed parked tab 1 process exit'
    $result.checks['middle_click_terminates_parked_tab1'] = $true
    Start-Sleep -Milliseconds 220
    Send-Command 'Add-Content -LiteralPath $env:RUSTSHELL_TABS_REPORT -Value "TAB3=after-parked-close pid=$PID"'
    Assert-SamePid 'tab3_after_parked_close' $tab3Pid 'TAB3=after-parked-close'
    $result.checks['tab3_remains_active_after_parked_close'] = $true
    [void](Save-WindowShot $hwnd 'after-parked-close.png')

    # Last tab: shell exit shows the notice, Enter closes the application.
    Send-Command 'exit'
    Wait-Until {
        $process.Refresh()
        $process.MainWindowTitle -like '*终端已退出*'
    } 5000 'exit notice title'
    $result.checks['last_tab_exit_notice_visible'] = $true
    if (-not [RustShellTabsNative]::Focus($hwnd)) { throw 'Could not focus the exited terminal notice.' }
    [RustShellTabsNative]::Enter()
    if (-not $process.WaitForExit(6000)) { throw 'Enter on the final exited tab did not close RustShell.' }
    $result.desktop_exit_code = $process.ExitCode
    $result.checks['final_enter_exits_cleanly'] = ($process.ExitCode -eq 0)
    $result.report_lines = @(Get-ReportLines)
    $result.stderr = Read-SharedText $stderrPath
    if ($result.stderr -ne '') { throw "Desktop wrote stderr: $($result.stderr)" }
    $result.status = 'ok'
    & $say 'all tab lifecycle checks passed'
} catch {
    $result.status = 'error'
    $result.error = $_.Exception.Message
    $result.report_lines = @(Get-ReportLines)
    if ($null -ne $process -and -not $process.HasExited -and $hwnd -ne [IntPtr]::Zero) {
        try {
            $debugDialog = [RustShellTabsNative]::FindDialog($process.Id)
            if ($debugDialog -ne [IntPtr]::Zero) { [void](Save-WindowShot $debugDialog 'error-dialog.png') }
            else { [void](Save-WindowShot $hwnd 'error-window.png') }
        } catch {}
    }
} finally {
    if ($null -ne $process) {
        try {
            $process.Refresh()
            if (-not $process.HasExited) {
                $dialog = [RustShellTabsNative]::FindDialog($process.Id)
                if ($dialog -ne [IntPtr]::Zero) { [void][RustShellTabsNative]::DialogCommand($dialog, 6); Start-Sleep -Milliseconds 180 }
                [void][RustShellTabsNative]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
                if (-not $process.WaitForExit(900)) {
                    $dialog = [RustShellTabsNative]::FindDialog($process.Id)
                    if ($dialog -ne [IntPtr]::Zero) { [void][RustShellTabsNative]::DialogCommand($dialog, 6) }
                }
                if (-not $process.WaitForExit(5000)) {
                    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
                }
            }
            $process.Refresh()
            if ($process.HasExited -and $null -eq $result.desktop_exit_code) {
                $result.desktop_exit_code = $process.ExitCode
            }
        } catch {}
    }
    $result.stderr = Read-SharedText $stderrPath
}
$json = $result | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($result['status'] -ne 'ok') { exit 1 }
