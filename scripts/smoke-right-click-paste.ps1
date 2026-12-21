[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$Probe = 'target\release\rustshell-pty-probe.exe',

    [string]$ResultDirectory = 'target\right-click-paste-smoke'
)

# Opt-in right-button paste is exercised through the released window: a real
# right-button gesture is ignored at the default setting, then persisted from
# the settings sheet and delivered to a raw ConPTY probe through the Windows
# clipboard and bracketed-paste path. A fresh process checks persisted state.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
function Resolve-UnderRepo([string]$Path) {
    if (-not [IO.Path]::IsPathRooted($Path)) { $Path = Join-Path $repoRoot $Path }
    return (Resolve-Path -LiteralPath $Path).Path
}
$exe = Resolve-UnderRepo $Executable
$probeExe = Resolve-UnderRepo $Probe
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) { $ResultDirectory = Join-Path $repoRoot $ResultDirectory }
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $outDir 'settings.json'
$initialConfigPath = Join-Path $outDir 'config-initial.json'
$reportPath = Join-Path $outDir 'probe-report.txt'
$readyPath = "$reportPath.ready"
$firstReportCopy = Join-Path $outDir 'probe-report-first.txt'
$stderrFirst = Join-Path $outDir 'desktop-stderr-first.txt'
$stdoutFirst = Join-Path $outDir 'desktop-stdout-first.txt'
$stderrSecond = Join-Path $outDir 'desktop-stderr-second.txt'
$stdoutSecond = Join-Path $outDir 'desktop-stdout-second.txt'
$resultPath = Join-Path $outDir 'right-click-paste-result.json'
$ownedOutputs = @($configPath, $initialConfigPath, $reportPath, $readyPath, $firstReportCopy,
    $stderrFirst, $stdoutFirst, $stderrSecond, $stdoutSecond, $resultPath)
$shotNames = @(
    '01-default-ready.png', '02-default-right-click-ignored.png',
    '03-settings-ten-rows-right-paste-off.png', '04-settings-right-paste-row-selected.png',
    '05-settings-right-paste-on-saved.png', '06-enabled-before-first-right-click.png',
    '07-first-right-click-pasted.png', '08-restarted-enabled-ready.png',
    '09-restarted-right-click-pasted.png'
)
foreach ($name in $shotNames) { $ownedOutputs += (Join-Path $outDir $name) }
foreach ($path in $ownedOutputs) { if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force } }

$clipboardText = "右键粘贴 RustShell-右击 0123456789`r`nsecond ✓ line END"
$normalized = $clipboardText.Replace("`r`n", "`r").Replace("`n", "`r")
$payload = $utf8.GetBytes($normalized)
$config = [ordered]@{
    version = 1
    default_profile = 'probe'
    auto_discover_profiles = $false
    profiles = @([ordered]@{
        id = 'probe'; name = 'Right-click paste probe'; program = $probeExe
        args = @('bracketed', [string]$payload.Length, $reportPath)
        cwd = $repoRoot; env = @{}
    })
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)
Copy-Item -LiteralPath $configPath -Destination $initialConfigPath

if (-not ('RustShellRightPasteNative' -as [type])) {
    Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Threading;
public static class RustShellRightPasteNative
{
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)] struct INPUTUNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public INPUTUNION u; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll", SetLastError = true)] static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool GetClassName(IntPtr hWnd, StringBuilder name, int capacity);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);
    delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    const uint KEYUP = 0x0002, EXTENDED = 0x0001;
    static INPUT Key(ushort vk, uint flags) { INPUT input = new INPUT(); input.type = 1; input.u.ki.wVk = vk; input.u.ki.dwFlags = flags; return input; }
    static void SendOne(INPUT item)
    {
        uint sent = SendInput(1, new INPUT[] { item }, Marshal.SizeOf(typeof(INPUT)));
        if (sent != 1) throw new Exception("SendInput sent " + sent + "/1 error=" + Marshal.GetLastWin32Error());
        Thread.Sleep(65);
    }
    public static void Tap(ushort vk, bool extended) { uint flags = extended ? EXTENDED : 0; SendOne(Key(vk, flags)); SendOne(Key(vk, flags | KEYUP)); }
    public static void Chord(ushort modifier, ushort key) { SendOne(Key(modifier, 0)); SendOne(Key(key, 0)); SendOne(Key(key, KEYUP)); SendOne(Key(modifier, KEYUP)); }
    public static IntPtr FindDialog(int processId)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam) {
            uint owner; GetWindowThreadProcessId(hWnd, out owner);
            if ((int)owner != processId || !IsWindowVisible(hWnd)) return true;
            StringBuilder name = new StringBuilder(64); GetClassName(hWnd, name, name.Capacity);
            if (name.ToString() == "#32770") { found = hWnd; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static bool DialogCommand(IntPtr dialog, int command) { return PostMessage(dialog, 0x0111, (IntPtr)command, IntPtr.Zero); }
    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 10; ++attempt)
        {
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(170); if (GetForegroundWindow() == hWnd) return true; }
            ShowWindow(hWnd, 9); Thread.Sleep(140);
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
            SetForegroundWindow(hWnd); Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(160); if (GetForegroundWindow() == hWnd) return true; }
            RECT rect; POINT oldCursor;
            if (GetWindowRect(hWnd, out rect) && GetCursorPos(out oldCursor))
            {
                SetCursorPos(rect.L + 180, rect.T + 16); Thread.Sleep(55);
                mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(45); mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(190); SetCursorPos(oldCursor.X, oldCursor.Y);
            }
            Thread.Sleep(160);
        }
        return GetForegroundWindow() == hWnd;
    }
    public static void RightClick(int x, int y)
    {
        if (!SetCursorPos(x, y)) throw new Exception("SetCursorPos failed for right click.");
        Thread.Sleep(130);
        mouse_event(0x0008, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(75);
        mouse_event(0x0010, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(240);
    }
    public static string Fnv1a64(byte[] data)
    {
        ulong hash = 0xcbf29ce484222325UL;
        foreach (byte b in data) { hash ^= b; hash *= 0x100000001b3UL; }
        return hash.ToString("x16");
    }
}
'@
}
Add-Type -AssemblyName System.Drawing

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $path = Join-Path $outDir $Name
    $wr = [RustShellRightPasteNative+RECT]::new()
    if (-not [RustShellRightPasteNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellRightPasteNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png); $bitmap.Dispose()
    return $path
}
function Wait-Until([scriptblock]$Condition, [string]$Description, [int]$TimeoutMs = 10000) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        try { if (& $Condition) { return } } catch { }
        Start-Sleep -Milliseconds 35
    } while ($clock.ElapsedMilliseconds -lt $TimeoutMs)
    throw "Timed out waiting for $Description."
}
function Require-Focus {
    if (-not [RustShellRightPasteNative]::Focus($script:activeHwnd)) { throw 'Could not focus RustShell for real input.' }
}
function Start-RustShell([string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do { Start-Sleep -Milliseconds 70; $p.Refresh() }
    while (-not $p.HasExited -and ($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.MainWindowTitle -notlike '*RustShell*') -and [DateTime]::UtcNow -lt $deadline)
    if ($p.HasExited -or $p.MainWindowHandle -eq [IntPtr]::Zero) { throw 'RustShell release window did not become ready.' }
    $script:activeHwnd = $p.MainWindowHandle
    return $p
}
function Stop-RustShell($Process) {
    if ($null -eq $Process) { return }
    $Process.Refresh(); if ($Process.HasExited) { return }
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        $Process.Refresh(); if ($Process.HasExited) { return }
        [void][RustShellRightPasteNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 190
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not $Process.HasExited -and $clock.ElapsedMilliseconds -lt 2500) {
            $dialog = [RustShellRightPasteNative]::FindDialog($Process.Id)
            if ($dialog -ne [IntPtr]::Zero) { [void][RustShellRightPasteNative]::DialogCommand($dialog, 6) }
            [void]$Process.WaitForExit(180)
        }
        if ($Process.HasExited) { return }
    }
    throw 'RustShell did not exit normally after WM_CLOSE.'
}
function Get-SendLines([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -match '^\[rustshell:input\] send ' })
}
function Get-UnexpectedTrace([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -ne '' -and $_ -notmatch '^\[rustshell:(event|input)\] ' })
}
function Get-ConfigState { return (Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json) }
function Test-SavedTerminalFlag([string]$Name) {
    $state = Get-ConfigState
    $terminal = $state.PSObject.Properties['terminal']
    if ($null -eq $terminal -or $null -eq $terminal.Value) { return $false }
    $flag = $terminal.Value.PSObject.Properties[$Name]
    if ($null -eq $flag -or $null -eq $flag.Value) { return $false }
    return [bool]$flag.Value
}

$oldTraceInput = $env:RUSTSHELL_TRACE_INPUT
$oldTraceEvents = $env:RUSTSHELL_TRACE_EVENTS
$oldClipboard = $null
$hasOldClipboard = $false
try { $oldClipboard = Get-Clipboard -Raw -ErrorAction Stop; $hasOldClipboard = $true } catch { $hasOldClipboard = $false }
$expectedHash = [RustShellRightPasteNative]::Fnv1a64($payload)
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o'); method = 'release app, SendInput Ctrl+,/End/Enter/Esc and real right-button mouse input, Windows clipboard to bracketed ConPTY probe, then persisted restart'
    executable = $exe; probe = $probeExe; executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash; probe_sha256 = (Get-FileHash -LiteralPath $probeExe -Algorithm SHA256).Hash
    expected_normalized_bytes = $payload.Length; expected_fnv1a = $expectedHash; payload_contains_non_ascii = $true
    initial_right_click_paste = $false; dpi = 0; checks = [ordered]@{}; screenshots = @(); pids = [ordered]@{}
    desktop_exit_code_first = $null; desktop_exit_code_second = $null; forced_close = $false; unexpected_stderr_first = @(); unexpected_stderr_second = @()
}
$firstProcess = $null; $secondProcess = $null
function Check([string]$Name, [bool]$Value) {
    [void]($result.checks[$Name] = $Value)
    if (-not $Value) { throw "Check failed: $Name" }
}
try {
    $env:RUSTSHELL_TRACE_INPUT = '1'
    $env:RUSTSHELL_TRACE_EVENTS = '1'
    Set-Clipboard -Value $clipboardText | Out-Null
    $firstProcess = Start-RustShell $stdoutFirst $stderrFirst
    $result.pids.first_desktop = $firstProcess.Id
    $result.dpi = [RustShellRightPasteNative]::GetDpiForWindow($firstProcess.MainWindowHandle)
    Wait-Until { Test-Path -LiteralPath $readyPath } 'first controlled probe ready marker' 12000
    Start-Sleep -Milliseconds 420
    $result.screenshots += Save-WindowShot $firstProcess.MainWindowHandle $shotNames[0]
    Check 'initial_config_defaults_right_click_paste_off' (-not (Test-SavedTerminalFlag 'right_click_paste'))
    Check 'first_release_window_dpi_reported' ($result.dpi -gt 0)
    $origin = [RustShellRightPasteNative+POINT]::new()
    [void][RustShellRightPasteNative]::ClientToScreen($firstProcess.MainWindowHandle, [ref]$origin)
    $clickX = $origin.X + 310; $clickY = $origin.Y + 245
    Require-Focus
    [RustShellRightPasteNative]::RightClick($clickX, $clickY)
    Start-Sleep -Milliseconds 650
    $result.screenshots += Save-WindowShot $firstProcess.MainWindowHandle $shotNames[1]
    Check 'default_right_click_is_ignored_without_report' (-not (Test-Path -LiteralPath $reportPath))
    Check 'default_right_click_does_not_send_to_child' (@(Get-SendLines $stderrFirst).Count -eq 0)
    Check 'default_right_click_leaves_clipboard_unchanged' ((Get-Clipboard -Raw) -ceq $clipboardText)
    Check 'first_child_alive_after_ignored_right_click' (-not $firstProcess.HasExited)

    Require-Focus
    [RustShellRightPasteNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 430
    $result.screenshots += Save-WindowShot $firstProcess.MainWindowHandle $shotNames[2]
    Check 'real_ctrl_comma_opened_ten_row_settings' ((Read-SharedText $stderrFirst) -match '\[rustshell:event\] settings open rows=10 selected=0')
    Require-Focus
    [RustShellRightPasteNative]::Tap(0x23, $true)
    Start-Sleep -Milliseconds 220
    $result.screenshots += Save-WindowShot $firstProcess.MainWindowHandle $shotNames[3]
    Require-Focus
    [RustShellRightPasteNative]::Tap(0x0D, $false)
    Wait-Until { Test-SavedTerminalFlag 'right_click_paste' } 'right-click paste saved true' 8000
    Start-Sleep -Milliseconds 240
    $result.screenshots += Save-WindowShot $firstProcess.MainWindowHandle $shotNames[4]
    Check 'enter_saved_right_click_paste_and_preserved_copy_on_select_off' ((Test-SavedTerminalFlag 'right_click_paste') -and -not (Test-SavedTerminalFlag 'copy_on_select'))
    Check 'enabling_setting_sent_no_bytes' (@(Get-SendLines $stderrFirst).Count -eq 0)
    Require-Focus
    [RustShellRightPasteNative]::Tap(0x1B, $false)
    Start-Sleep -Milliseconds 330
    $result.screenshots += Save-WindowShot $firstProcess.MainWindowHandle $shotNames[5]
    Require-Focus
    [RustShellRightPasteNative]::RightClick($clickX, $clickY)
    Wait-Until { (Read-SharedText $reportPath) -match '^PROBE_OK_BRACKETED ' } 'first enabled right-click paste report' 8000
    Start-Sleep -Milliseconds 360
    $result.screenshots += Save-WindowShot $firstProcess.MainWindowHandle $shotNames[6]
    $firstReport = Read-SharedText $reportPath
    $firstMatch = [regex]::Match($firstReport, '^PROBE_OK_BRACKETED (\d+) ([0-9a-f]{16}) elapsed_ms=([0-9.]+)$')
    Check 'first_enabled_right_click_passes_exact_normalized_payload_through_bracket_probe' ($firstMatch.Success -and [int]$firstMatch.Groups[1].Value -eq $payload.Length -and $firstMatch.Groups[2].Value -ceq $expectedHash)
    [IO.File]::WriteAllText($firstReportCopy, $firstReport + "`n", $utf8)
    $firstSends = @(Get-SendLines $stderrFirst)
    Check 'first_enabled_right_click_sent_exactly_one_paste' ($firstSends.Count -eq 1 -and $firstSends[0].Contains('[200~') -and $firstSends[0].Contains('[201~'))
    Stop-RustShell $firstProcess
    $firstProcess.Refresh()
    $result.desktop_exit_code_first = $firstProcess.ExitCode
    Check 'first_desktop_exits_zero_without_kill' ($firstProcess.HasExited -and $firstProcess.ExitCode -eq 0)
    $result.unexpected_stderr_first = @(Get-UnexpectedTrace $stderrFirst)
    Check 'first_stderr_only_rustshell_traces' ($result.unexpected_stderr_first.Count -eq 0)
    Check 'first_stdout_empty' ((Read-SharedText $stdoutFirst) -eq '')

    Remove-Item -LiteralPath $reportPath, $readyPath -Force
    Set-Clipboard -Value $clipboardText | Out-Null
    $secondProcess = Start-RustShell $stdoutSecond $stderrSecond
    $result.pids.second_desktop = $secondProcess.Id
    $script:activeHwnd = $secondProcess.MainWindowHandle
    Wait-Until { Test-Path -LiteralPath $readyPath } 'restarted probe ready marker' 12000
    Start-Sleep -Milliseconds 450
    $result.screenshots += Save-WindowShot $secondProcess.MainWindowHandle $shotNames[7]
    $origin2 = [RustShellRightPasteNative+POINT]::new()
    [void][RustShellRightPasteNative]::ClientToScreen($secondProcess.MainWindowHandle, [ref]$origin2)
    $clickX2 = $origin2.X + 310; $clickY2 = $origin2.Y + 245
    Check 'restarted_process_loaded_persisted_enabled_without_input' (Test-SavedTerminalFlag 'right_click_paste')
    Check 'restarted_process_has_no_send_before_right_click' (@(Get-SendLines $stderrSecond).Count -eq 0)
    Require-Focus
    [RustShellRightPasteNative]::RightClick($clickX2, $clickY2)
    Wait-Until { (Read-SharedText $reportPath) -match '^PROBE_OK_BRACKETED ' } 'restarted enabled right-click paste report' 8000
    Start-Sleep -Milliseconds 360
    $result.screenshots += Save-WindowShot $secondProcess.MainWindowHandle $shotNames[8]
    $secondReport = Read-SharedText $reportPath
    $secondMatch = [regex]::Match($secondReport, '^PROBE_OK_BRACKETED (\d+) ([0-9a-f]{16}) elapsed_ms=([0-9.]+)$')
    Check 'restarted_right_click_passes_exact_same_normalized_payload' ($secondMatch.Success -and [int]$secondMatch.Groups[1].Value -eq $payload.Length -and $secondMatch.Groups[2].Value -ceq $expectedHash)
    $secondSends = @(Get-SendLines $stderrSecond)
    Check 'restarted_right_click_sent_exactly_one_bracketed_paste' ($secondSends.Count -eq 1 -and $secondSends[0].Contains('[200~') -and $secondSends[0].Contains('[201~'))
    $result.probe_report_first = $firstReport; $result.probe_report_second = $secondReport
    Stop-RustShell $secondProcess
    $secondProcess.Refresh()
    $result.desktop_exit_code_second = $secondProcess.ExitCode
    Check 'second_desktop_exits_zero_without_kill' ($secondProcess.HasExited -and $secondProcess.ExitCode -eq 0)
    $result.unexpected_stderr_second = @(Get-UnexpectedTrace $stderrSecond)
    Check 'second_stderr_only_rustshell_traces' ($result.unexpected_stderr_second.Count -eq 0)
    Check 'second_stdout_empty' ((Read-SharedText $stdoutSecond) -eq '')
    Check 'final_config_keeps_right_click_paste_enabled' (Test-SavedTerminalFlag 'right_click_paste')
    Check 'all_nine_release_gui_screenshots_saved' (($result.screenshots | Where-Object { Test-Path -LiteralPath $_ }).Count -eq 9)
    $result.status = 'ok'; $result.error = ''
} catch {
    $result.status = 'error'; $result.error = $_.Exception.Message
} finally {
    foreach ($owned in @($firstProcess, $secondProcess)) {
        if ($null -ne $owned -and -not $owned.HasExited) {
            try { Stop-RustShell $owned } catch { try { $owned.Kill(); $result.forced_close = $true } catch { } }
        }
    }
    if ($null -eq $oldTraceInput) { Remove-Item Env:\RUSTSHELL_TRACE_INPUT -ErrorAction SilentlyContinue } else { $env:RUSTSHELL_TRACE_INPUT = $oldTraceInput }
    if ($null -eq $oldTraceEvents) { Remove-Item Env:\RUSTSHELL_TRACE_EVENTS -ErrorAction SilentlyContinue } else { $env:RUSTSHELL_TRACE_EVENTS = $oldTraceEvents }
    if ($hasOldClipboard) { try { Set-Clipboard -Value $oldClipboard | Out-Null } catch { } } else { try { Set-Clipboard -Value '' | Out-Null } catch { } }
    $result.completed_at = (Get-Date).ToString('o')
    [IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 10), $utf8)
}
if ($result.status -ne 'ok') { Write-Error $result.error; exit 1 }
Write-Output ("right-click-paste smoke status=ok checks={0}/{0} dpi={1} bytes={2} hash={3}" -f $result.checks.Count, $result.dpi, $payload.Length, $expectedHash)
exit 0
