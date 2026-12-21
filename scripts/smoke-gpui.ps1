param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-gpui.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\gpui-trial')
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
function Wait-Until([scriptblock]$Condition, [double]$Seconds, [string]$What) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        try { if (& $Condition) { return } } catch { }
        Start-Sleep -Milliseconds 60
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $What."
}
function Save-WindowShot([IntPtr]$Handle, [string]$Name) {
    $path = Join-Path $outDir $Name
    $wr = [RustShellGpuiNative+RECT]::new()
    if (-not [RustShellGpuiNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellGpuiNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    return $path
}
function Focus-Shell {
    if (-not [RustShellGpuiNative]::Focus($script:activeHwnd)) { throw 'Could not focus the GPUI shell under test.' }
}
function Tap-Shell([int]$VirtualKey, [bool]$Extended = $false, [int]$WaitMs = 360) {
    Focus-Shell
    [RustShellGpuiNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds $WaitMs
}
function Send-OpenSettings {
    Focus-Shell
    [RustShellGpuiNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 480
}
function Get-SettingsState { return (Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json) }
function Get-ImageColors([string]$Path, [string[]]$Colors) {
    $bitmap = [Drawing.Bitmap]::new($Path)
    try {
        $counts = [ordered]@{}
        $targets = @{}
        foreach ($hex in $Colors) {
            $counts[$hex] = 0
            $rr = [Convert]::ToInt32($hex.Substring(1, 2), 16)
            $gg = [Convert]::ToInt32($hex.Substring(3, 2), 16)
            $bb = [Convert]::ToInt32($hex.Substring(5, 2), 16)
            $targets["$rr,$gg,$bb"] = $hex
        }
        for ($y = 0; $y -lt $bitmap.Height; $y++) {
            for ($x = 0; $x -lt $bitmap.Width; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                $key = "$($pixel.R),$($pixel.G),$($pixel.B)"
                if ($targets.ContainsKey($key)) { $counts[$targets[$key]]++ }
            }
        }
        return [pscustomobject]@{ width = $bitmap.Width; height = $bitmap.Height; colors = $counts }
    } finally { $bitmap.Dispose() }
}
function Get-GpuiTraces([string]$Path) {
    return @((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -ne '' })
}
function Wait-Log([string]$Path, [string]$Pattern, [int]$Minimum = 1, [double]$Seconds = 8) {
    Wait-Until { (@((Read-SharedText $Path) -split "`r?`n" | Where-Object { $_ -match $Pattern }).Count -ge $Minimum) } $Seconds "log pattern $Pattern ($Minimum occurrences)"
}
function Type-Ascii([string]$Text) {
    foreach ($ch in $Text.ToUpperInvariant().ToCharArray()) {
        if ($ch -lt 'A' -or $ch -gt 'Z') { throw "No virtual-key mapping for $ch." }
        Tap-Shell ([int]$ch) $false 90
    }
    Tap-Shell 0x0D $false 300
}
function Start-Gpui([string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    Wait-Until {
        $p.Refresh()
        return (-not $p.HasExited -and $p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -like '*RustShell GPUI*')
    } 15 'GPUI window and title'
    Start-Sleep -Milliseconds 1300
    $p.Refresh()
    return $p
}
function Stop-Gpui($Process) {
    $Process.Refresh()
    if ($Process.HasExited) { return $Process.ExitCode }
    $closed = $false
    for ($attempt = 0; $attempt -lt 4 -and -not $closed; $attempt++) {
        $Process.Refresh()
        if ($Process.HasExited) { break }
        if (-not [RustShellGpuiNative]::PostMessage($Process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) {
            throw 'Could not post WM_CLOSE to GPUI.'
        }
        $closed = $Process.WaitForExit(3000)
    }
    if (-not $closed) { throw 'GPUI did not exit normally after WM_CLOSE.' }
    return $Process.ExitCode
}

$script:activeHwnd = [IntPtr]::Zero
$result = [ordered]@{
    timestamp = [DateTimeOffset]::Now.ToString('o')
    method = 'RustShell GPUI release + isolated real pwsh fixture + native SendInput keyboard and mouse + PrintWindow'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    screenshots = [ordered]@{}
    checks = [ordered]@{}
    logs = [ordered]@{}
}
function Require-Check([string]$Name, [bool]$Value) {
    $result.checks[$Name] = $Value
    if (-not $Value) { throw "Check failed: $Name" }
}
$p1 = $null
$p2 = $null
try {
    $out1 = Join-Path $outDir 'gpui-stdout-1.txt'
    $err1 = Join-Path $outDir 'gpui-stderr-1.txt'
    $p1 = Start-Gpui $out1 $err1
    $script:activeHwnd = $p1.MainWindowHandle
    $result.first_pid = $p1.Id
    $result.first_title = $p1.MainWindowTitle
    Wait-Log $err1 '^\[rustshell:gpui\] layout ' 1 8
    Wait-Log $err1 '^\[rustshell:gpui\] started ' 1 8
    $logs1 = Get-GpuiTraces $err1
    $result.logs.first_start = $logs1
    Require-Check 'native_window_is_visible_and_titled' ($p1.MainWindowTitle -like '*RustShell GPUI*')
    Require-Check 'gpui_started_a_real_pty_child' (@($logs1 | Where-Object { $_ -match '^\[rustshell:gpui\] started profile=gpui-sample program=.* pid=\d+ size=80x24$' }).Count -eq 1)
    $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p1.Id)" | Where-Object { $_.Name -like 'pwsh*' })
    Require-Check 'single_pwsh_fixture_child_is_running' ($children.Count -eq 1)
    $result.first_child_pid = if ($children.Count -eq 1) { [int]$children[0].ProcessId } else { $null }

    $result.screenshots.baseline = Save-WindowShot $script:activeHwnd '01-terminal-baseline.png'
    $result.pixels_baseline = Get-ImageColors $result.screenshots.baseline @('#000000','#f0f0fa','#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2')
    Require-Check 'baseline_paints_terminal_surface_text_and_six_ansi_colors' (
        $result.pixels_baseline.colors['#000000'] -gt 500000 -and
        $result.pixels_baseline.colors['#f0f0fa'] -gt 500 -and
        @('#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2' | Where-Object { $result.pixels_baseline.colors[$_] -gt 1000 }).Count -eq 6)
    Type-Ascii 'gpuipass'
    $ackPath = Join-Path $outDir 'gpui-input-ack.txt'
    Wait-Until { (Test-Path -LiteralPath $ackPath) -and ((Read-SharedText $ackPath) -eq 'gpuipass') } 8 'fixture acknowledgement of keyboard input'
    $result.input_ack = Read-SharedText $ackPath
    Require-Check 'typed_keys_reach_the_real_conpty_child' ($result.input_ack -eq 'gpuipass')
    $result.screenshots.typed_input = Save-WindowShot $script:activeHwnd '01b-terminal-after-typed-input.png'

    Send-OpenSettings
    Wait-Log $err1 '^\[rustshell:gpui:event\] settings open rows=10$' 1 5
    $result.screenshots.modal_open = Save-WindowShot $script:activeHwnd '02-settings-modal-open.png'
    $result.pixels_modal = Get-ImageColors $result.screenshots.modal_open @('#101720','#141d28','#1b2c3e','#050913','#000000')
    Require-Check 'settings_is_a_real_occluding_card_not_a_terminal_repaint_only' (
        $result.pixels_modal.colors['#101720'] -gt 50000 -and
        $result.pixels_modal.colors['#141d28'] -gt 100000 -and
        $result.pixels_modal.colors['#1b2c3e'] -gt 10000 -and
        $result.pixels_modal.colors['#000000'] -lt ($result.pixels_baseline.colors['#000000'] / 10))

    Tap-Shell 0x28 $true
    Tap-Shell 0x27 $true 520
    Wait-Log $err1 '^\[rustshell:gpui:event\] settings adjust row=1 label=行高 value=1\.39 × saved=true$' 1 5
    $state = Get-SettingsState
    $result.line_height_after_right = $state.appearance.line_height
    Require-Check 'right_arrow_edits_line_height_and_persists' ([Math]::Abs([double]$state.appearance.line_height - 1.39) -lt 0.0001)
    $result.screenshots.line_height = Save-WindowShot $script:activeHwnd '03-settings-line-height-adjusted.png'

    Tap-Shell 0x28 $true
    Tap-Shell 0x28 $true
    Tap-Shell 0x0D $false 520
    Wait-Log $err1 '^\[rustshell:gpui:event\] settings activate row=3 label=光标样式 value=细线 saved=true$' 1 5
    $state = Get-SettingsState
    $result.cursor_style_after_enter = $state.terminal.cursor_style
    $result.screenshots.cursor_style = Save-WindowShot $script:activeHwnd '04-settings-cursor-style-activated.png'

    Tap-Shell 0x1B
    Wait-Log $err1 '^\[rustshell:gpui:event\] settings close$' 1 5
    $result.screenshots.after_close = Save-WindowShot $script:activeHwnd '05-terminal-live-settings-applied.png'
    $result.pixels_after_close = Get-ImageColors $result.screenshots.after_close @('#000000','#f0f0fa','#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2')
    Require-Check 'closing_modal_restores_undimmed_colored_terminal' (
        $result.pixels_after_close.colors['#000000'] -gt 500000 -and
        @('#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2' | Where-Object { $result.pixels_after_close.colors[$_] -gt 1000 }).Count -eq 6)

    Send-OpenSettings
    Wait-Log $err1 '^\[rustshell:gpui:event\] settings open rows=10$' 2 5
    Tap-Shell 0x24 $true
    Tap-Shell 0x27 $true 520
    Wait-Log $err1 '^\[rustshell:gpui:event\] settings adjust row=0 label=字号 value=16 pt saved=true$' 1 5
    $state = Get-SettingsState
    $result.font_size_after_right = $state.appearance.font_size
    Require-Check 'home_then_right_edits_font_size_and_persists' ([Math]::Abs([double]$state.appearance.font_size - 16.0) -lt 0.0001)
    $result.screenshots.font_size = Save-WindowShot $script:activeHwnd '06-settings-font-size-adjusted.png'

    $result.first_exit_code = Stop-Gpui $p1
    Wait-Until { -not (Get-Process -Id $p1.Id -ErrorAction SilentlyContinue) } 4 'first GPUI process gone'
    Start-Sleep -Milliseconds 400
    $childGone1 = $null -eq (Get-Process -Id $result.first_child_pid -ErrorAction SilentlyContinue)
    Require-Check 'first_process_and_pwsh_child_exited_cleanly' ($result.first_exit_code -eq 0 -and $childGone1)

    $out2 = Join-Path $outDir 'gpui-stdout-2.txt'
    $err2 = Join-Path $outDir 'gpui-stderr-2.txt'
    $p2 = Start-Gpui $out2 $err2
    $script:activeHwnd = $p2.MainWindowHandle
    $result.second_pid = $p2.Id
    Wait-Log $err2 '^\[rustshell:gpui\] started ' 1 8
    $children2 = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p2.Id)" | Where-Object { $_.Name -like 'pwsh*' })
    Require-Check 'restart_has_single_pwsh_fixture_child' ($children2.Count -eq 1)
    $result.second_child_pid = if ($children2.Count -eq 1) { [int]$children2[0].ProcessId } else { $null }
    $result.screenshots.restarted = Save-WindowShot $script:activeHwnd '07-restarted-terminal.png'
    $result.pixels_restarted = Get-ImageColors $result.screenshots.restarted @('#000000','#f0f0fa','#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2')
    Require-Check 'restart_repaints_undimmed_colored_terminal_after_font_change' (
        $result.pixels_restarted.colors['#000000'] -gt 500000 -and
        @('#e06c75','#98c379','#e5c07b','#61afef','#c678dd','#56b6c2' | Where-Object { $result.pixels_restarted.colors[$_] -gt 1000 }).Count -eq 6)
    Send-OpenSettings
    Wait-Log $err2 '^\[rustshell:gpui:event\] settings open rows=10$' 1 5
    $result.screenshots.restarted_modal = Save-WindowShot $script:activeHwnd '08-restarted-settings-modal.png'
    Tap-Shell 0x1B
    Wait-Log $err2 '^\[rustshell:gpui:event\] settings close$' 1 5
    $result.second_exit_code = Stop-Gpui $p2
    Wait-Until { -not (Get-Process -Id $p2.Id -ErrorAction SilentlyContinue) } 4 'second GPUI process gone'
    Start-Sleep -Milliseconds 400
    $childGone2 = $null -eq (Get-Process -Id $result.second_child_pid -ErrorAction SilentlyContinue)
    Require-Check 'second_process_and_pwsh_child_exited_cleanly' ($result.second_exit_code -eq 0 -and $childGone2)
    $result.logs.first = Get-GpuiTraces $err1
    $result.logs.second = Get-GpuiTraces $err2
    $result.stdout_bytes = @((Get-Item $out1).Length, (Get-Item $out2).Length)
    $result.status = 'ok'
    $result.passed = $true
} catch {
    $result.status = 'failed'
    $result.passed = $false
    $result.error = $_.Exception.Message
    $result.error_position = $_.InvocationInfo.PositionMessage
    foreach ($entry in @(@($p1, '1'), @($p2, '2'))) {
        $p = $entry[0]
        if ($null -ne $p) {
            try { if (-not $p.HasExited) { [void](Stop-Gpui $p) } } catch { $result["cleanup_error_$($entry[1])"] = $_.Exception.Message }
        }
    }
} finally {
    $result.completed_at = [DateTimeOffset]::Now.ToString('o')
    $result.screenshot_hashes = [ordered]@{}
    foreach ($shot in $result.screenshots.Values) {
        if (Test-Path -LiteralPath $shot) {
            $bytes = [IO.File]::ReadAllBytes($shot)
            $sha = [Security.Cryptography.SHA256]::HashData($bytes)
            $result.screenshot_hashes[[IO.Path]::GetFileName($shot)] = [ordered]@{ bytes = $bytes.Length; sha256 = [Convert]::ToHexString($sha) }
        }
    }
    $json = $result | ConvertTo-Json -Depth 14
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($json + "`n"), $utf8)
    $errorText = if ($result.passed) { '' } else { $result['error'] }
    Write-Output ("gpui smoke status={0} passed={1} checks={2} error={3}" -f $result.status, $result.passed, $result.checks.Count, $errorText)
}
if (-not $result.passed) { exit 1 }
