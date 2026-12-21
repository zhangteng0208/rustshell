param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\cursor-blink-smoke')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$ownedNames = @(
    'settings.json', 'desktop-stdout-1.txt', 'desktop-stderr-1.txt',
    'desktop-stdout-2.txt', 'desktop-stderr-2.txt', 'result.json',
    '01-panel-blink-off.png', '02-panel-blink-enabled.png',
    '03-blink-hidden.png', '04-blink-visible.png',
    '05-blink-activity-visible.png', '06-panel-blink-on.png',
    '07-panel-blink-off.png'
)
foreach ($name in $ownedNames) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}
$configPath = Join-Path $outDir 'settings.json'

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellCursorBlinkNative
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
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);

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
        Thread.Sleep(65);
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
        SendOne(Key(key, 0));
        SendOne(Key(key, KEYUP));
        SendOne(Key(modifier, KEYUP));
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
            Thread.Sleep(100);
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
}
'@
Add-Type -AssemblyName System.Drawing

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new(
        $Path, [IO.FileMode]::Open, [IO.FileAccess]::Read,
        ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    )
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Save-WindowShot([IntPtr]$Handle, [string]$Path) {
    $wr = [RustShellCursorBlinkNative+RECT]::new()
    if (-not [RustShellCursorBlinkNative]::GetWindowRect($Handle, [ref]$wr)) {
        throw 'GetWindowRect failed while capturing the cursor.'
    }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellCursorBlinkNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}
function Tap-Key([int]$VirtualKey, [bool]$Extended = $false) {
    [RustShellCursorBlinkNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds 190
}
function Get-BlinkTrace([string]$Path) {
    $rows = [Collections.Generic.List[object]]::new()
    $frames = 0
    $lastFrameAt = $null
    $text = Read-SharedText $Path
    foreach ($line in ($text -split "`r?`n")) {
        if ($line -match '^\[rustshell:lat\] frame=(\d+) at_us=(\d+) render_us=(\d+)') {
            $frames = [int]$Matches[1]
            $lastFrameAt = [long]$Matches[2]
            $rows.Add([pscustomobject]@{
                kind = 'frame'; frame = $frames; at_us = $lastFrameAt; render_us = [int]$Matches[3]
            })
        } elseif ($line -match '^\[rustshell:event\] cursor_blink presented=(hidden|visible)$') {
            $label = if ($Matches[1] -eq 'hidden') { 'visible=false' } else { 'visible=true' }
            if ($null -eq $lastFrameAt) { throw 'Presented cursor diagnostic arrived without a preceding frame timestamp.' }
            # This event is emitted after presentation and belongs to the
            # current submitted frame, not to whichever frame happens next.
            $rows.Add([pscustomobject]@{
                kind = 'presented'; label = $label; frame = $frames; at_us = $lastFrameAt
            })
        } elseif ($line -match '^\[rustshell:event\] cursor_blink (visible=(?:true|false)|activity visible=true)$') {
            $label = $Matches[1]
            $kind = if ($label.StartsWith('activity')) { 'activity' } else { 'timer' }
            $rows.Add([pscustomobject]@{ kind = $kind; label = $label; frame = $null; at_us = $null })
        }
    }
    return [pscustomobject]@{ frames = $frames; rows = $rows }
}
function Get-BlinkEvents($Trace, [int]$Limit = [int]::MaxValue) {
    $events = @()
    $last = [Math]::Min($Limit, $Trace.rows.Count)
    for ($i = 0; $i -lt $last; $i++) {
        $row = $Trace.rows[$i]
        if ($row.kind -eq 'presented') { $events += $row; continue }
        if ($row.kind -ne 'activity') { continue }
        for ($j = $i + 1; $j -lt $Trace.rows.Count; $j++) {
            if ($Trace.rows[$j].kind -eq 'frame') {
                $events += [pscustomobject]@{
                    kind = $row.kind; label = $row.label; frame = $Trace.rows[$j].frame; at_us = $Trace.rows[$j].at_us
                }
                break
            }
        }
    }
    return $events
}
function Wait-BlinkingState([string]$Path, [string]$Label, [int]$TimeoutMs = 4500) {
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    do {
        $events = @(Get-BlinkEvents (Get-BlinkTrace $Path) | Where-Object kind -eq 'presented')
        if ($events.Count -gt 0 -and $events[-1].label -ceq $Label) { return $events[-1] }
        Start-Sleep -Milliseconds 25
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed-out waiting for the currently presented cursor state $Label"
}
function Wait-BlinkEvent([string]$Path, [string]$Kind, [string]$Label, [int]$MinCount, [int]$TimeoutMs = 5000) {
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    do {
        $events = @(
            Get-BlinkEvents (Get-BlinkTrace $Path) |
                Where-Object { $_.kind -eq $Kind -and $_.label -ceq $Label }
        )
        if ($events.Count -ge $MinCount) { return $events[$MinCount - 1] }
        Start-Sleep -Milliseconds 25
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed-out waiting for diagnostic event $Label (count $MinCount)"
}
function Wait-ConfigBlink([bool]$Expected) {
    $deadline = [DateTime]::UtcNow.AddSeconds(6)
    do {
        if (Test-Path -LiteralPath $configPath) {
            try {
                $candidate = Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json
                if ([bool]$candidate.terminal.cursor_blink -eq $Expected) { return $candidate }
            } catch { }
        }
        Start-Sleep -Milliseconds 45
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed-out waiting for cursor_blink=$Expected on disk."
}
function Start-RustShell([string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) `
        -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        Start-Sleep -Milliseconds 70
        $p.Refresh()
    } while (-not $p.HasExited -and ($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.MainWindowTitle -notlike '*RustShell*') -and [DateTime]::UtcNow -lt $deadline)
    if ($p.HasExited -or $p.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell release window did not become ready.'
    }
    Start-Sleep -Milliseconds 2200
    $p.Refresh()
    return $p
}
function Stop-RustShellGracefully($Process) {
    $Process.Refresh()
    if ($Process.HasExited) { return }
    if (-not [RustShellCursorBlinkNative]::Focus($Process.MainWindowHandle)) {
        throw 'Could not focus RustShell for graceful exit.'
    }
    Set-Clipboard -Value 'exit'
    [RustShellCursorBlinkNative]::Chord(0x11, 0x56)
    Start-Sleep -Milliseconds 180
    Tap-Key 0x0D
    $deadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        Start-Sleep -Milliseconds 90
        $Process.Refresh()
    } while (-not $Process.HasExited -and $Process.MainWindowTitle -notlike '*终端已退出*' -and [DateTime]::UtcNow -lt $deadline)
    if (-not $Process.HasExited) {
        Tap-Key 0x0D
        if (-not $Process.WaitForExit(5000)) {
            throw 'RustShell did not exit after the foreground shell ended.'
        }
    }
}
function Get-UnexpectedTrace([string]$Path) {
    $trace = Read-SharedText $Path
    return @(
        $trace -split "`r?`n" |
            Where-Object { $_ -ne '' -and $_ -notmatch '^\[rustshell:(event|lat)\] ' }
    )
}

$oldClipboard = $null
$hasOldClipboard = $false
try {
    $oldClipboard = Get-Clipboard -Raw -ErrorAction Stop
    $hasOldClipboard = $true
} catch { $hasOldClipboard = $false }
$oldEvents = $env:RUSTSHELL_TRACE_EVENTS
$oldLatency = $env:RUSTSHELL_TRACE_LATENCY
$env:RUSTSHELL_TRACE_EVENTS = '1'
$env:RUSTSHELL_TRACE_LATENCY = '1'
$firstProcess = $null
$secondProcess = $null
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI -> native input -> opt-in cursor blink -> hidden-state input -> settings modal -> persisted disable'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    screenshots = [ordered]@{}
    checks = [ordered]@{}
    first_exit_code = $null
    second_exit_code = $null
    first_unexpected_stderr = @()
    second_unexpected_stderr = @()
}
try {
    $stdout1 = Join-Path $outDir 'desktop-stdout-1.txt'
    $stderr1 = Join-Path $outDir 'desktop-stderr-1.txt'
    $firstProcess = Start-RustShell $stdout1 $stderr1
    if (-not [RustShellCursorBlinkNative]::Focus($firstProcess.MainWindowHandle)) {
        throw 'Could not focus the first RustShell window.'
    }
    Start-Sleep -Milliseconds 1400
    $defaultSettings = Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json
    $result.default_cursor_blink = [bool]$defaultSettings.terminal.cursor_blink
    $beforeIdle = Get-BlinkTrace $stderr1
    Start-Sleep -Milliseconds 1500
    $afterIdle = Get-BlinkTrace $stderr1
    $result.default_off_observation = [ordered]@{
        frames_before_wait = $beforeIdle.frames
        frames_after_wait = $afterIdle.frames
        cursor_events = @(Get-BlinkEvents $afterIdle).Count
    }
    $result.checks.default_is_off = (-not $result.default_cursor_blink)
    $result.checks.default_off_no_blink = ($result.default_off_observation.cursor_events -eq 0)
    $result.checks.default_off_no_present = ($beforeIdle.frames -eq $afterIdle.frames)

    # Fresh install -> native settings sheet -> enable row 5 -> atomic save.
    [RustShellCursorBlinkNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 450
    Tap-Key 0x23 $true
    Start-Sleep -Milliseconds 180
    $shot01 = Join-Path $outDir '01-panel-blink-off.png'
    Save-WindowShot $firstProcess.MainWindowHandle $shot01
    $result.screenshots.panel_before_enable = $shot01
    Tap-Key 0x0D
    $enabledSettings = Wait-ConfigBlink $true
    $result.enabled_settings = $enabledSettings
    $result.checks.enable_saved_atomically = ([bool]$enabledSettings.terminal.cursor_blink)
    Start-Sleep -Milliseconds 300
    $shot02 = Join-Path $outDir '02-panel-blink-enabled.png'
    Save-WindowShot $firstProcess.MainWindowHandle $shot02
    $result.screenshots.panel_after_enable = $shot02
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 260
    Stop-RustShellGracefully $firstProcess
    $firstProcess.Refresh()
    if (-not $firstProcess.HasExited) { throw 'First RustShell instance did not exit.' }
    $result.first_exit_code = $firstProcess.ExitCode
    $result.first_unexpected_stderr = @(Get-UnexpectedTrace $stderr1)
    $result.checks.first_normal_exit = ($result.first_exit_code -eq 0)
    $result.checks.first_stderr_only_diagnostics = ($result.first_unexpected_stderr.Count -eq 0)

    # A fresh process reads the saved opt-in setting and blinks without input.
    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell $stdout2 $stderr2
    if (-not [RustShellCursorBlinkNative]::Focus($secondProcess.MainWindowHandle)) {
        throw 'Could not focus the restarted RustShell window.'
    }
    $hiddenObserved = Wait-BlinkingState $stderr2 'visible=false'
    $shot03 = Join-Path $outDir '03-blink-hidden.png'
    Save-WindowShot $secondProcess.MainWindowHandle $shot03
    $result.screenshots.hidden = $shot03
    $hiddenShotHash = (Get-FileHash -LiteralPath $shot03 -Algorithm SHA256).Hash
    $visibleObserved = Wait-BlinkingState $stderr2 'visible=true'
    $shot04 = Join-Path $outDir '04-blink-visible.png'
    Save-WindowShot $secondProcess.MainWindowHandle $shot04
    $result.screenshots.visible = $shot04
    $visibleShotHash = (Get-FileHash -LiteralPath $shot04 -Algorithm SHA256).Hash
    # Exclude startup scheduling jitter from the steady-state cadence sample.
    Start-Sleep -Milliseconds 1800
    $steadyStart = Get-BlinkTrace $stderr2
    $steadyStartAt = @($steadyStart.rows | Where-Object kind -eq 'frame')[-1].at_us
    Start-Sleep -Milliseconds 1800
    $steadyEnd = Get-BlinkTrace $stderr2
    $presentedAfterStart = @(
        Get-BlinkEvents $steadyEnd |
            Where-Object { $_.kind -eq 'presented' -and $_.at_us -gt $steadyStartAt }
    )
    # Focus, screenshots and title-bar clicks legitimately request extra
    # repaints without changing the cursor state. Cadence is measured between
    # actual visible<->hidden transitions, not between unrelated repaint frames.
    $stateTransitions = @()
    $previousState = $null
    foreach ($painted in @(Get-BlinkEvents $steadyEnd | Where-Object kind -eq 'presented')) {
        if ($painted.label -cne $previousState) {
            $stateTransitions += $painted
            $previousState = $painted.label
        }
    }
    $activeBlink = @($stateTransitions | Where-Object { $_.at_us -gt $steadyStartAt })
    $alternation = ($activeBlink.Count -ge 3)
    for ($i = 1; $i -lt $activeBlink.Count; $i++) {
        if ($activeBlink[$i].label -ceq $activeBlink[$i - 1].label -or
            $activeBlink[$i].label -notin @('visible=true', 'visible=false')) { $alternation = $false }
    }
    $intervals = @()
    for ($i = 1; $i -lt $activeBlink.Count; $i++) {
        $intervals += [Math]::Round(($activeBlink[$i].at_us - $activeBlink[$i - 1].at_us) / 1000.0, 3)
    }
    $steadyIntervals = @($intervals)
    $bounded = ($steadyIntervals.Count -ge 2)
    foreach ($interval in $steadyIntervals) {
        if ($interval -lt 500 -or $interval -gt 650) { $bounded = $false }
    }
    $result.observed_after_restart = [ordered]@{
        first_hidden = $hiddenObserved
        following_visible = $visibleObserved
        sample_started_at_us = $steadyStartAt
        presented_frames_in_sample = $presentedAfterStart.Count
        active_blink_events = $activeBlink.Count
        alternating_labels = @($activeBlink | ForEach-Object label)
        state_transitions = $activeBlink
        intervals_ms = $intervals
        steady_intervals_ms = $steadyIntervals
    }
    $result.checks.blink_alternates_without_input = $alternation
    $result.checks.blink_intervals_bounded = $bounded

    # Wait until the cursor is actually hidden again, type one physical key,
    # and require a visible presentation before the next hide half a period later.
    $hiddenCountBeforeActivity = @(
        Get-BlinkEvents (Get-BlinkTrace $stderr2) | Where-Object { $_.kind -eq 'presented' -and $_.label -eq 'visible=false' }
    ).Count
    $activityBefore = @(
        Get-BlinkEvents (Get-BlinkTrace $stderr2) | Where-Object { $_.kind -eq 'activity' -and $_.label -eq 'activity visible=true' }
    ).Count
    $hiddenBeforeActivity = Wait-BlinkEvent $stderr2 'presented' 'visible=false' ($hiddenCountBeforeActivity + 1)
    [RustShellCursorBlinkNative]::Tap([uint16]0x10, $false)
    $activityObserved = Wait-BlinkEvent $stderr2 'activity' 'activity visible=true' ($activityBefore + 1)
    $activityPresented = @(
        Get-BlinkEvents (Get-BlinkTrace $stderr2) |
            Where-Object { $_.kind -eq 'presented' -and $_.frame -eq $activityObserved.frame }
    )
    if ($activityPresented.Count -ne 1 -or $activityPresented[0].label -ne 'visible=true') {
        throw "The frame following cursor activity did not present a visible cursor: $($activityObserved | ConvertTo-Json -Compress)"
    }
    $activityPresented = $activityPresented[0]
    $shot05 = Join-Path $outDir '05-blink-activity-visible.png'
    Save-WindowShot $secondProcess.MainWindowHandle $shot05
    $result.screenshots.activity_visible = $shot05
    $activityShotHash = (Get-FileHash -LiteralPath $shot05 -Algorithm SHA256).Hash
    $result.screenshot_sha256 = [ordered]@{
        hidden = $hiddenShotHash
        visible = $visibleShotHash
        activity_visible = $activityShotHash
    }
    $result.checks.hidden_and_visible_screenshots_differ = ($hiddenShotHash -ne $visibleShotHash)
    $result.checks.activity_visible_screenshot_matches_visible = ($activityShotHash -eq $visibleShotHash)
    $hiddenAfterActivity = Wait-BlinkEvent $stderr2 'presented' 'visible=false' ($hiddenCountBeforeActivity + 2)
    $deferralMs = [Math]::Round(($hiddenAfterActivity.at_us - $activityObserved.at_us) / 1000.0, 3)
    $result.activity_observation = [ordered]@{
        hidden_frame_before_key = $hiddenBeforeActivity
        key_input_and_echo = $activityObserved
        first_presented_after_key = $activityPresented
        next_hidden_frame = $hiddenAfterActivity
        next_hide_after_activity_ms = $deferralMs
    }
    $result.checks.hidden_state_input_restores_visibility = ($activityPresented.label -eq 'visible=true' -and $activityObserved.at_us -ge $hiddenBeforeActivity.at_us)
    $result.checks.activity_defers_next_hide = ($deferralMs -ge 500 -and $deferralMs -le 750)

    # Open the modal sheet with blinking enabled. Its selection repaint is the
    # last expected present; for 1.5 seconds of rest neither frames nor blink
    # events may advance.
    [RustShellCursorBlinkNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 350
    Tap-Key 0x23 $true
    Start-Sleep -Milliseconds 240
    $shot06 = Join-Path $outDir '06-panel-blink-on.png'
    Save-WindowShot $secondProcess.MainWindowHandle $shot06
    $result.screenshots.panel_enabled_pause = $shot06
    Start-Sleep -Milliseconds 130
    $panelStart = Get-BlinkTrace $stderr2
    $panelStartEvents = @(Get-BlinkEvents $panelStart | Where-Object kind -eq 'presented').Count
    Start-Sleep -Milliseconds 1500
    $panelEnd = Get-BlinkTrace $stderr2
    $panelEndEvents = @(Get-BlinkEvents $panelEnd | Where-Object kind -eq 'presented').Count
    $result.panel_pause_observation = [ordered]@{
        frames_before_wait = $panelStart.frames; frames_after_wait = $panelEnd.frames
        blink_events_before_wait = $panelStartEvents; blink_events_after_wait = $panelEndEvents
    }
    $result.checks.modal_pauses_blink = ($panelEndEvents -eq $panelStartEvents)
    $result.checks.modal_at_rest_no_present = ($panelEnd.frames -eq $panelStart.frames)

    Tap-Key 0x0D
    $disabledSettings = Wait-ConfigBlink $false
    $result.disabled_settings = $disabledSettings
    Start-Sleep -Milliseconds 300
    $shot07 = Join-Path $outDir '07-panel-blink-off.png'
    Save-WindowShot $secondProcess.MainWindowHandle $shot07
    $result.screenshots.panel_after_disable = $shot07
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 420
    $restStart = Get-BlinkTrace $stderr2
    $restStartEvents = @(Get-BlinkEvents $restStart | Where-Object kind -eq 'presented').Count
    Start-Sleep -Milliseconds 1500
    $restEnd = Get-BlinkTrace $stderr2
    $restEndEvents = @(Get-BlinkEvents $restEnd | Where-Object kind -eq 'presented').Count
    $result.disabled_rest_observation = [ordered]@{
        frames_before_wait = $restStart.frames; frames_after_wait = $restEnd.frames
        blink_events_before_wait = $restStartEvents; blink_events_after_wait = $restEndEvents
    }
    $result.checks.disable_saved_atomically = (-not [bool]$disabledSettings.terminal.cursor_blink)
    $result.checks.disabled_stops_blinking = ($restEndEvents -eq $restStartEvents)
    $result.checks.disabled_at_rest_no_present = ($restEnd.frames -eq $restStart.frames)
    Stop-RustShellGracefully $secondProcess
    $secondProcess.Refresh()
    if (-not $secondProcess.HasExited) { throw 'Second RustShell instance did not exit.' }
    $result.second_exit_code = $secondProcess.ExitCode
    $result.second_unexpected_stderr = @(Get-UnexpectedTrace $stderr2)
    $result.checks.second_normal_exit = ($result.second_exit_code -eq 0)
    $result.checks.second_stderr_only_diagnostics = ($result.second_unexpected_stderr.Count -eq 0)
    if ($result.checks.Values -contains $false) { throw 'One or more cursor-blink checks failed.' }
    $result.status = 'ok'
} catch {
    $result.status = 'error'
    $result.error = $_.Exception.Message
    foreach ($running in @($secondProcess, $firstProcess)) {
        if ($null -ne $running) {
            $running.Refresh()
            if (-not $running.HasExited -and $running.MainWindowHandle -ne [IntPtr]::Zero) {
                try { Save-WindowShot $running.MainWindowHandle (Join-Path $outDir 'failure.png') } catch { }
                break
            }
        }
    }
} finally {
    foreach ($p in @($secondProcess, $firstProcess)) {
        if ($null -ne $p) {
            $p.Refresh()
            if (-not $p.HasExited) {
                [void][RustShellCursorBlinkNative]::PostMessage($p.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
                if (-not $p.WaitForExit(1800)) {
                    try { $p.Kill() } catch { }
                    [void]$p.WaitForExit(1500)
                }
            }
        }
    }
    if ($null -eq $oldEvents) { Remove-Item Env:RUSTSHELL_TRACE_EVENTS -ErrorAction SilentlyContinue }
    else { $env:RUSTSHELL_TRACE_EVENTS = $oldEvents }
    if ($null -eq $oldLatency) { Remove-Item Env:RUSTSHELL_TRACE_LATENCY -ErrorAction SilentlyContinue }
    else { $env:RUSTSHELL_TRACE_LATENCY = $oldLatency }
    if ($hasOldClipboard) { try { Set-Clipboard -Value $oldClipboard } catch { } }
    else { try { Set-Clipboard -Value ' ' } catch { } }
}
$json = $result | ConvertTo-Json -Depth 10
[IO.File]::WriteAllText((Join-Path $outDir 'result.json'), $json + "`n", $utf8)
$summary = [pscustomobject]$result | Select-Object status, error, executable_sha256, first_exit_code, second_exit_code, checks
$summary | Format-List | Out-String -Width 180 | Write-Output
if ($result.status -ne 'ok') { exit 1 }
