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
$ErrorActionPreference = 'Stop'
$script:appProcess = $null
$expected = 'alpha beta  gamma delta'
$stderrPath = Join-Path $outDir 'gpui-space-stderr.txt'
$stdoutPath = Join-Path $outDir 'gpui-space-stdout.txt'
$ackPath = Join-Path $outDir 'space-ack.txt'
$readyPath = Join-Path $outDir 'space-ready.txt'
foreach ($owned in @($stderrPath, $stdoutPath, $ackPath, $readyPath)) { if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force } }
$sampleLines = @(
    '[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)',
    '$ack = Join-Path $PSScriptRoot "space-ack.txt"',
    '$ready = Join-Path $PSScriptRoot "space-ready.txt"',
    '[IO.File]::WriteAllText($ready, "READY")',
    '[Console]::WriteLine("RustShell space-key regression")',
    '[Console]::Write("PS E:\RustShell> ")',
    '$line = [Console]::ReadLine()',
    '[IO.File]::WriteAllText($ack, $line, [Text.UTF8Encoding]::new($false))',
    '[Console]::WriteLine("READBACK=[$line]")',
    'Start-Sleep -Seconds 10'
)
[IO.File]::WriteAllText($samplePath, (($sampleLines -join "`r`n") + "`r`n"), $utf8)
$configData = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json -AsHashtable
$configData['appearance'] = [ordered]@{ font_family = 'JetBrains Mono'; font_size = 16.0; line_height = 1.35; padding = 12.0 }
[IO.File]::WriteAllText($configPath, ($configData | ConvertTo-Json -Depth 12), $utf8)
$result = [ordered]@{
    schema = 1
    name = 'rustshell-gpui-space-input'
    started_at = (Get-Date).ToString('o')
    executable = $exe
    executable_bytes = (Get-Item -LiteralPath $exe).Length
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    isolated_config = $configPath
    expected_line = $expected
    input_method = 'SendInput: VK_A..VK_Z and VK_SPACE keydown/keyup; VK_RETURN'
    checks = [ordered]@{}
    status = 'running'
    passed = $false
}
$script:runFailure = $null
try {
    $versionPath = Join-Path $outDir 'version.txt'
    $versionProcess = Start-Process -FilePath $exe -ArgumentList '--version' -Wait -PassThru -RedirectStandardOutput $versionPath
    $version = (Get-Content -LiteralPath $versionPath -Raw).Trim()
    $result.version = $version
    Require-Check 'version_is_alpha5' ($versionProcess.ExitCode -eq 0 -and $version -eq 'RustShell GPUI 0.1.0-alpha.5') $version
    if (-not (Start-Gpui $exe $outDir $configPath $stdoutPath $stderrPath)) { throw 'RustShell did not create its main window.' }
    $p = $script:appProcess
    $h = $p.MainWindowHandle
    $result.instance = [ordered]@{ child_pid = $p.Id; shell_pid = $null; window_handle = $h.ToInt64() }
    if (-not (Wait-Until 8000 { (Test-Path -LiteralPath $readyPath) -and (Get-Log $stderrPath) -match 'layout cols=' })) { throw 'Real shell did not become ready.' }
    if (-not [RustShellGpuiNative]::Focus($h)) { throw 'Owned window did not become foreground.' }
    Start-Sleep -Milliseconds 500
    $log = Get-Log $stderrPath
    if ($log -match 'started profile=gpui-sample .* pid=(\d+)') { $result.instance.shell_pid = [int]$Matches[1] }
    $result.client_rect = Convert-Rect ([RustShellGpuiNative]::GetClientScreenRect($h))
    $result.instance.window_title = $p.MainWindowTitle
    $result.instance.foreground_is_owned_window = ([RustShellGpuiNative]::GetForegroundWindow() -eq $h)
    Require-Check 'real_powershell_started' ($null -ne $result.instance.shell_pid) $log
    Require-Check 'real_layout_measured' ($log -match 'layout cols=') $log
    Require-Check 'input_goes_to_owned_foreground_window' $result.instance.foreground_is_owned_window $log
    $sent = New-Object System.Collections.Generic.List[string]
    foreach ($ch in $expected.ToCharArray()) {
        if ($ch -ceq ' ') { $vk = 0x20 } elseif ($ch -cmatch '[a-z]') { $vk = 0x41 + ([int][char]$ch - [int][char]'a') } else { throw "Unsupported test character: $ch" }
        if ([RustShellGpuiNative]::GetForegroundWindow() -ne $h) { throw 'Owned window lost foreground while typing.' }
        [RustShellGpuiNative]::Tap([uint16]$vk, $false)
        $sent.Add($ch)
    }
    Start-Sleep -Milliseconds 500
    $beforeShot = Join-Path $outDir 'space-before-enter.png'
    Save-WindowShot $h $outDir 'space-before-enter.png'
    Require-Check 'before_enter_screenshot_nonempty' ((Test-Path -LiteralPath $beforeShot) -and ((Get-Item -LiteralPath $beforeShot).Length -gt 1000)) $beforeShot
    Require-Check 'foreground_still_owned' ([RustShellGpuiNative]::GetForegroundWindow() -eq $h) ''
    [RustShellGpuiNative]::Tap(0x0D, $false)
    $acknowledged = Wait-Until 5000 {
        if (-not (Test-Path -LiteralPath $ackPath)) { return $false }
        try { return ([IO.File]::ReadAllText($ackPath, $utf8) -ceq $expected) } catch { return $false }
    }
    $actual = if (Test-Path -LiteralPath $ackPath) { Read-SharedText $ackPath } else { '' }
    Start-Sleep -Milliseconds 500
    $afterShot = Join-Path $outDir 'space-after-enter.png'
    Save-WindowShot $h $outDir 'space-after-enter.png'
    $result.sent_line = -join $sent.ToArray()
    $result.acknowledged_line = $actual
    $result.sent_char_count = $sent.Count
    $result.sent_space_count = @($sent | Where-Object { $_ -ceq ' ' }).Count
    $result.ack_exact_match = $acknowledged
    Require-Check 'all_real_key_events_sent' ($result.sent_line -ceq $expected -and $result.sent_space_count -eq 4) $result.sent_line
    Require-Check 'shell_reads_exact_spaces' $acknowledged $actual
    Require-Check 'echo_and_readback_screenshots_nonempty' ((Get-Item -LiteralPath $afterShot).Length -gt 1000) $afterShot
    $result.screenshots = [ordered]@{ before_enter = [ordered]@{ file = 'space-before-enter.png'; bytes = (Get-Item -LiteralPath $beforeShot).Length; sha256 = (Get-FileHash -LiteralPath $beforeShot -Algorithm SHA256).Hash.ToLowerInvariant() }; after_enter = [ordered]@{ file = 'space-after-enter.png'; bytes = (Get-Item -LiteralPath $afterShot).Length; sha256 = (Get-FileHash -LiteralPath $afterShot -Algorithm SHA256).Hash.ToLowerInvariant() } }
    $result.status = 'ok'
} catch {
    $script:runFailure = $_
    $result.status = 'failed'
    $result.error = $_.Exception.Message
} finally {
    if ($script:appProcess) {
        try {
            $closeCode = Stop-Gpui
            $result.instance.exit_code = $closeCode
            $p2 = $script:appProcess
            $p2.Refresh()
            $result.instance.exited_normally = ($closeCode -eq 0)
            $result.instance.child_gone = [bool]$p2.HasExited
            Start-Sleep -Milliseconds 180
            $result.stdout_bytes = if (Test-Path -LiteralPath $stdoutPath) { (Get-Item -LiteralPath $stdoutPath).Length } else { 0 }
            $stderrText = Get-Log $stderrPath
            $result.stderr_bytes = $utf8.GetByteCount($stderrText)
            $result.stderr_sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($stderrText))).ToLowerInvariant()
            $result.event_log = @($stderrText -split "`r?`n" | Where-Object { $_ })
            $result.checks['normal_application_exit'] = ($closeCode -eq 0 -and $result.instance.child_gone)
            $result.checks['stdout_empty'] = ($result.stdout_bytes -eq 0)
        } catch {
            $result.checks['normal_application_exit'] = $false
            $result.cleanup_error = $_.Exception.Message
            if ($null -eq $script:runFailure) { $script:runFailure = $_ }
        }
    }
    $result.completed_at = (Get-Date).ToString('o')
    $result['checks_true'] = @($result.checks.Values | Where-Object { $_ -eq $true }).Count
    $result['checks_total'] = $result.checks.Count
    $result.passed = ($result.status -eq 'ok' -and $null -eq $script:runFailure -and $result.checks_true -eq $result.checks_total)
    if (-not $result.passed -and $result.status -eq 'ok') { $result.status = 'failed' }
    [IO.File]::WriteAllText((Join-Path $outDir 'result.json'), ($result | ConvertTo-Json -Depth 14), $utf8)
    Write-Output "status=$($result.status) passed=$($result.passed) checks=$($result.checks_true)/$($result.checks_total) sent=[$($result.sent_line)] ack=[$($result.acknowledged_line)] shell_spaces=$($result.sent_space_count)"
}
if ($null -ne $script:runFailure) { throw $script:runFailure }
