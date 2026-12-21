[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',
    [string]$Probe = 'target\release\rustshell-pty-probe.exe',
    [string]$ResultDirectory = 'target\tabs-focus-smoke'
)

# Release GUI multi-tab focus smoke. Three independent raw-console probes each
# enable xterm mode 1004. Real SendInput shortcuts change the active tab, while
# a real WinForms fixture changes ownership of the OS foreground window. Each
# child writes its own raw VT report only after the driver ends that probe.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($Executable)) { $Executable = Join-Path $repoRoot $Executable }
if (-not [IO.Path]::IsPathRooted($Probe)) { $Probe = Join-Path $repoRoot $Probe }
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) { $ResultDirectory = Join-Path $repoRoot $ResultDirectory }
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $ResultDirectory -Force | Out-Null
$desktopPath = (Resolve-Path -LiteralPath $Executable).Path
$probePath = (Resolve-Path -LiteralPath $Probe).Path
$fixtureScript = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot 'focus-fixture.ps1')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'tabs-focus-config.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'tabs-focus-result.json'
$reportsDirectory = Join-Path $ResultDirectory 'reports'
$fixtureReady = Join-Path $ResultDirectory 'fixture.ready'
$fixtureStop = Join-Path $ResultDirectory 'fixture.stop'
foreach ($path in @($configPath, $stderrPath, $stdoutPath, $resultPath, $fixtureReady, $fixtureStop)) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}
if (Test-Path -LiteralPath $reportsDirectory) {
    $resolvedReports = (Resolve-Path -LiteralPath $reportsDirectory).Path
    if (-not $resolvedReports.StartsWith($ResultDirectory + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Refusing to clean a reports directory outside the result directory.'
    }
    Remove-Item -LiteralPath $resolvedReports -Recurse -Force
}
New-Item -ItemType Directory -Path $reportsDirectory -Force | Out-Null

$config = [ordered]@{
    version = 1
    default_profile = 'focus-tabs'
    auto_discover_profiles = $false
    profiles = @([ordered]@{
        id = 'focus-tabs'
        name = 'Focus Tabs'
        program = $probePath
        args = @('focus-tabs', $reportsDirectory)
        cwd = $repoRoot
        env = @{}
    })
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellTabsFocusNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellTabsFocusNative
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
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);

    const uint KEYEVENTF_KEYUP = 0x0002;

    static INPUT Key(ushort vk, uint flags)
    {
        INPUT item = new INPUT();
        item.type = 1;
        item.u.ki.wVk = vk;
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
        Send(new INPUT[] { Key(vk, KEYEVENTF_KEYUP) });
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
            Send(new INPUT[] { Key(modifiers[i], KEYEVENTF_KEYUP) });
            Thread.Sleep(50);
        }
    }

    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 8; attempt++)
        {
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(180);
                if (GetForegroundWindow() == hWnd) return true;
            }
            ShowWindow(hWnd, 9);
            Thread.Sleep(130);
            keybd_event(0x12, 0, 0, UIntPtr.Zero);
            Thread.Sleep(60);
            SetForegroundWindow(hWnd);
            keybd_event(0x12, 0, KEYEVENTF_KEYUP, UIntPtr.Zero);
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

    public static void Enter() { Tap(0x0D); }
    public static void NewTab() { Modified(new ushort[] { 0x11, 0xA0 }, 0x54); }
    public static void NextTab() { Modified(new ushort[] { 0x11 }, 0x09); }
    public static void PreviousTab() { Modified(new ushort[] { 0x11, 0xA0 }, 0x09); }
    public static void AltTab(int oneBased) { Modified(new ushort[] { 0x12 }, (ushort)(0x30 + oneBased)); }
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
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $wr = [RustShellTabsFocusNative+RECT]::new()
    if (-not [RustShellTabsFocusNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellTabsFocusNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save((Join-Path $ResultDirectory $Name), [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}
function Wait-Until([scriptblock]$Condition, [int]$TimeoutMs, [string]$Description) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $TimeoutMs) {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 35
    }
    throw "Timed out after $TimeoutMs ms waiting for $Description."
}
function Get-ReadyFiles {
    return @(Get-ChildItem -LiteralPath $reportsDirectory -Filter 'focus-*.txt.ready' -File | Sort-Object Name)
}
function Get-RawReports {
    return @(Get-ChildItem -LiteralPath $reportsDirectory -Filter 'focus-*.txt' -File | Sort-Object Name)
}
function Get-FocusTrace {
    $matched = [System.Collections.Generic.List[string]]::new()
    foreach ($line in ((Read-SharedText $stderrPath) -split "`r?`n")) {
        if ($line -match '^\[rustshell:input\] focus (in|out) bytes=\[27, 91, (73|79)\]$') {
            if (($Matches[1] -eq 'in') -ne ($Matches[2] -eq '73')) { throw 'Focus trace bytes disagree with its direction.' }
            $matched.Add($Matches[1])
        }
    }
    return $matched.ToArray()
}
function Wait-FocusCount([int]$Count, [string]$Description) {
    Wait-Until { @(Get-FocusTrace).Count -ge $Count } 7000 "$Description (focus notifications >= $Count)"
    Start-Sleep -Milliseconds 140
    $actual = @(Get-FocusTrace)
    if ($actual.Count -ne $Count) { throw "Expected $Count focus notifications after $Description, got $($actual.Count): $($actual -join ',')" }
    return $actual
}
function Assert-FocusTail([string[]]$Actual, [string[]]$Expected, [string]$Description) {
    $tail = @($Actual | Select-Object -Last $Expected.Count)
    if (($tail -join ',') -ne ($Expected -join ',')) {
        throw "Unexpected focus reports for $Description. Expected $($Expected -join ','); got $($tail -join ',')."
    }
}
function Get-NewReport([string[]]$BeforeNames) {
    $new = @(Get-RawReports | Where-Object { $_.Name -notin $BeforeNames })
    if ($new.Count -ne 1) { throw "Expected exactly one new probe report; got $($new.Count)." }
    return $new[0]
}

$appProcess = $null
$fixtureProcess = $null
$forcedClose = $false
$fixtureForced = $false
$errorText = ''
$window = [IntPtr]::Zero
$transitions = [System.Collections.Generic.List[object]]::new()
$witnesses = [System.Collections.Generic.List[object]]::new()
$tabReports = [System.Collections.Generic.List[object]]::new()
$focusTrace = @()
$checks = [ordered]@{}
$reportTexts = @{}

try {
    $fixtureProcess = Start-Process -FilePath (Get-Process -Id $PID).Path `
        -ArgumentList @('-NoLogo', '-NoProfile', '-STA', '-WindowStyle', 'Hidden', '-File', ('"' + $fixtureScript + '"'), '-ReadyFile', ('"' + $fixtureReady + '"'), '-StopFile', ('"' + $fixtureStop + '"')) `
        -PassThru
    Wait-Until { (Test-Path -LiteralPath $fixtureReady) -or $fixtureProcess.HasExited } 12000 'visible focus fixture'
    if (-not (Test-Path -LiteralPath $fixtureReady)) { throw 'The focus fixture did not become ready.' }
    $fixtureWindow = [IntPtr]([long](Read-SharedText $fixtureReady))
    if ($fixtureWindow -eq [IntPtr]::Zero) { throw 'The focus fixture returned an empty window handle.' }

    $priorTrace = $env:RUSTSHELL_TRACE_INPUT
    try {
        $env:RUSTSHELL_TRACE_INPUT = '1'
        $appProcess = Start-Process -FilePath $desktopPath `
            -ArgumentList @('--config', ('"' + $configPath + '"')) `
            -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    } finally {
        $env:RUSTSHELL_TRACE_INPUT = $priorTrace
    }
    Wait-Until {
        $appProcess.Refresh()
        ($appProcess.MainWindowHandle -ne [IntPtr]::Zero) -or $appProcess.HasExited
    } 12000 'RustShell main window'
    if ($appProcess.HasExited) { throw "RustShell exited during startup: $(Read-SharedText $stderrPath)" }
    $window = $appProcess.MainWindowHandle
    if (-not [RustShellTabsFocusNative]::Focus($window)) { throw 'Could not focus the RustShell window.' }
    Wait-Until { @(Get-ReadyFiles).Count -eq 1 } 12000 'first probe mode 1004'
    $focusTrace = @(Wait-FocusCount 1 'first probe enabled focus reporting in the foreground')
    if ($focusTrace[0] -ne 'in') { throw 'The first probe did not receive focus-in.' }
    $checks.first_probe_focus_in_after_enabling_1004 = $true
    $transitions.Add([ordered]@{ action = 'first probe enabled 1004 while app focused'; foreground = 'app'; expected = 'in'; tab = 'A' })
    Save-WindowShot $window '01-first-tab-focused.png'

    foreach ($target in @('fixture', 'app')) {
        $handle = if ($target -eq 'app') { $window } else { $fixtureWindow }
        $owned = [RustShellTabsFocusNative]::Focus($handle)
        if (-not $owned) { throw "Could not give the foreground to the $target window." }
        $witnesses.Add([ordered]@{ target = $target; foreground = [RustShellTabsFocusNative]::GetForegroundWindow() -eq $handle })
        Start-Sleep -Milliseconds 230
    }
    $focusTrace = @(Wait-FocusCount 3 'OS focus left and returned to the app')
    Assert-FocusTail $focusTrace @('out', 'in') 'window focus out and back in'
    $checks.window_focus_out_and_in_forwarded = $true
    $transitions.Add([ordered]@{ action = 'external fixture took foreground, then app regained it'; expected = 'out,in'; tab = 'A' })

    [RustShellTabsFocusNative]::NewTab()
    Wait-Until { @(Get-ReadyFiles).Count -eq 2 } 12000 'second independent probe ready'
    $focusTrace = @(Wait-FocusCount 5 'new second tab took terminal focus')
    Assert-FocusTail $focusTrace @('out', 'in') 'parking A and focusing new tab B'
    $checks.new_tab_sends_out_then_in = $true
    $transitions.Add([ordered]@{ action = 'Ctrl+Shift+T'; expected = 'A:out,B:in'; foreground = 'app' })
    Save-WindowShot $window '02-two-tabs-new-tab-focused.png'

    [RustShellTabsFocusNative]::NewTab()
    Wait-Until { @(Get-ReadyFiles).Count -eq 3 } 12000 'third independent probe ready'
    $focusTrace = @(Wait-FocusCount 7 'new third tab took terminal focus')
    Assert-FocusTail $focusTrace @('out', 'in') 'parking B and focusing new tab C'
    $transitions.Add([ordered]@{ action = 'Ctrl+Shift+T'; expected = 'B:out,C:in'; foreground = 'app' })
    Save-WindowShot $window '03-three-tabs-new-tab-focused.png'

    foreach ($step in @(
        [ordered]@{ action = 'NextTab'; label = 'Ctrl+Tab wraps C to A'; tail = @('out', 'in'); run = { [RustShellTabsFocusNative]::NextTab() } },
        [ordered]@{ action = 'AltTab(2)'; label = 'Alt+2 selects B'; tail = @('out', 'in'); run = { [RustShellTabsFocusNative]::AltTab(2) } },
        [ordered]@{ action = 'AltTab(3)'; label = 'Alt+3 selects C'; tail = @('out', 'in'); run = { [RustShellTabsFocusNative]::AltTab(3) } },
        [ordered]@{ action = 'PreviousTab'; label = 'Ctrl+Shift+Tab selects B'; tail = @('out', 'in'); run = { [RustShellTabsFocusNative]::PreviousTab() } },
        [ordered]@{ action = 'AltTab(1)'; label = 'Alt+1 selects A'; tail = @('out', 'in'); run = { [RustShellTabsFocusNative]::AltTab(1) } }
    )) {
        $before = @(Get-FocusTrace).Count
        & $step.run
        $focusTrace = @(Wait-FocusCount ($before + 2) $step.label)
        Assert-FocusTail $focusTrace $step.tail $step.label
        $transitions.Add([ordered]@{ action = $step.action; expected = $step.tail -join ','; foreground = 'app' })
    }
    $checks.shortcut_switches_send_out_and_in = $true
    $checks.raw_focus_notifications_total = $focusTrace.Count
    Save-WindowShot $window '04-first-tab-refocused.png'

    # Active order A,B,C. Finishing each probe writes its own PID report; the
    # second Enter closes that tab and must notify the newly active neighbor.
    foreach ($item in @(
        [ordered]@{ name = 'A'; expected = @('in','out','in','out','in','out','in'); next = 'B' },
        [ordered]@{ name = 'B'; expected = @('in','out','in','out','in','out','in'); next = 'C' },
        [ordered]@{ name = 'C'; expected = @('in','out','in','out','in'); next = $null }
    )) {
        $beforeNames = @(Get-RawReports | ForEach-Object Name)
        $beforeTrace = @(Get-FocusTrace).Count
        [RustShellTabsFocusNative]::Enter()
        Wait-Until {
            $appProcess.Refresh()
            $appProcess.HasExited -or $appProcess.MainWindowTitle -like '终端已退出*'
        } 6000 "probe $($item.name) to write its report and exit"
        Wait-Until { @(Get-RawReports | Where-Object { $_.Name -notin $beforeNames }).Count -eq 1 } 4000 "report file for $($item.name)"
        $file = Get-NewReport $beforeNames
        $text = Read-SharedText $file.FullName
        $reportTexts[$item.name] = $text
        if ($text -notmatch '^FOCUS_OK bytes=(\d+) elapsed_ms=([0-9.]+) hex=([0-9a-f]+)$') {
            throw "Probe $($item.name) did not report FOCUS_OK: $text"
        }
        $bytes = [int]$Matches[1]
        $hex = $Matches[3]
        $expectedHex = (($item.expected | ForEach-Object { if ($_ -eq 'in') { '1b5b49' } else { '1b5b4f' } }) -join '')
        if ($bytes -ne ($item.expected.Count * 3) -or $hex -cne $expectedHex) {
            throw "Probe $($item.name) raw focus bytes differ. Expected $($item.expected -join ',') [$expectedHex], got bytes=$bytes hex=$hex."
        }
        $tabReports.Add([ordered]@{
            tab = $item.name
            report_file = $file.Name
            report = $text
            bytes = $bytes
            hex = $hex
            expected_frames = $item.expected
        })
        if ($null -ne $item.next) {
            $expectedCount = $beforeTrace + 1
            [RustShellTabsFocusNative]::Enter()
            $focusTrace = @(Wait-FocusCount $expectedCount "closing $($item.name) activated $($item.next)")
            if ($focusTrace[-1] -ne 'in') { throw "Closing $($item.name) did not notify $($item.next) with focus-in." }
            $transitions.Add([ordered]@{ action = "finish $($item.name), Enter closes its tab"; expected = "$($item.next):in" })
            Start-Sleep -Milliseconds 260
            Save-WindowShot $window "05-after-closing-$($item.name).png"
        } else {
            # The last tab has no neighbor. Its second Enter must close the
            # single remaining window without fabricating another focus event.
            [RustShellTabsFocusNative]::Enter()
            $transitions.Add([ordered]@{ action = "finish $($item.name), Enter closes the last window"; expected = 'no additional focus report' })
        }
    }
    if (-not $appProcess.WaitForExit(7000)) {
        $forcedClose = $true
        $appProcess.Kill()
        $appProcess.WaitForExit(3000) | Out-Null
        throw 'RustShell did not exit normally after the last probe ended.'
    }
    $focusTrace = @(Get-FocusTrace)
    if ($focusTrace.Count -ne 19) { throw "Expected 19 focus notifications for the complete journey, got $($focusTrace.Count)." }
    $checks.close_activates_neighbor_with_focus = $true
    $checks.all_raw_reports_exact = $true
    $checks.three_independent_probe_pids = @($tabReports.report_file | Sort-Object -Unique).Count -eq 3
} catch {
    $errorText = $_.Exception.Message
} finally {
    if ($null -ne $appProcess -and -not $appProcess.HasExited) {
        $forcedClose = $true
        try { $appProcess.Kill(); $appProcess.WaitForExit(3000) | Out-Null } catch { }
    }
    if ($null -ne $fixtureProcess) {
        try {
            [IO.File]::WriteAllText($fixtureStop, 'stop')
            if (-not $fixtureProcess.WaitForExit(3000)) {
                $fixtureForced = $true
                $fixtureProcess.Kill()
                $fixtureProcess.WaitForExit(2000) | Out-Null
            }
        } catch { $fixtureForced = $true }
    }
}

$stderr = Read-SharedText $stderrPath
$stdout = Read-SharedText $stdoutPath
$exitCode = if ($null -ne $appProcess -and $appProcess.HasExited) { $appProcess.ExitCode } else { $null }
$exitClean = $exitCode -eq 0 -and -not $forcedClose
$unexpectedStderr = @($stderr -split "`r?`n" | Where-Object { $_ -ne '' -and -not $_.StartsWith('[rustshell:input] ') })
$passed = $errorText -eq '' -and $exitClean -and $fixtureForced -eq $false -and $unexpectedStderr.Count -eq 0 -and $tabReports.Count -eq 3 -and $checks.Count -gt 0 -and @($checks.Values | Where-Object { $_ -is [bool] -and -not $_ }).Count -eq 0
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    status = if ($passed) { 'ok' } else { 'failed' }
    error = $errorText
    method = 'real SendInput shortcuts and OS foreground changes -> release RustShell -> three independent raw-console probes with xterm mode 1004'
    executable_sha256 = (Get-FileHash -LiteralPath $desktopPath -Algorithm SHA256).Hash
    probe_sha256 = (Get-FileHash -LiteralPath $probePath -Algorithm SHA256).Hash
    checks = $checks
    focus_trace = $focusTrace
    transitions = $transitions
    foreground_witnesses = $witnesses
    tab_reports = $tabReports
    raw_stderr_path = 'desktop-stderr.txt'
    raw_stdout_path = 'desktop-stdout.txt'
    stdout = $stdout
    unexpected_stderr = $unexpectedStderr
    desktop_exit_code = $exitCode
    normal_exit = $exitClean
    forced_close = $forcedClose
    fixture_forced_close = $fixtureForced
}
[IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 12), $utf8)
[pscustomobject]$result | Select-Object timestamp,status,error,checks,desktop_exit_code,normal_exit,forced_close,unexpected_stderr | ConvertTo-Json -Depth 6
if (-not $passed) { exit 1 }
