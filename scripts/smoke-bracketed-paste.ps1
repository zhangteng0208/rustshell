[CmdletBinding()]
param(
    [string]$Fixture = 'target\bracketed-paste-fixture.bin',

    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$Probe = 'target\debug\rustshell-pty-probe.exe',

    [string]$ResultDirectory = 'target\bracketed-smoke',

    [ValidateRange(1000, 120000)]
    [int]$TimeoutMs = 20000,

    [ValidateRange(0, 10000)]
    [int]$SettleMs = 1000
)

# One-shot real-path clipboard smoke: this script puts fixture text on the
# Windows clipboard, focuses the released RustShell window, presses Ctrl+V via
# SendInput, and waits for the ConPTY probe to report the normalized bytes that
# came back through bracketed paste. It never synthesizes terminal input.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
function Resolve-UnderRepo([string]$Path) {
    if (-not [IO.Path]::IsPathRooted($Path)) {
        $Path = Join-Path $repoRoot $Path
    }
    return (Resolve-Path -LiteralPath $Path).Path
}
$fixturePath = Resolve-UnderRepo $Fixture
$executablePath = Resolve-UnderRepo $Executable
$probePath = Resolve-UnderRepo $Probe
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) {
    $ResultDirectory = Join-Path $repoRoot $ResultDirectory
}
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Force -Path $ResultDirectory | Out-Null
$configPath = Join-Path $ResultDirectory 'probe-config.json'
$reportPath = Join-Path $ResultDirectory 'probe-report.txt'
$readyPath = "$reportPath.ready"
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'smoke-result.json'
foreach ($path in @($reportPath, $readyPath, $stderrPath, $stdoutPath, $resultPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force
    }
}

$utf8 = [Text.UTF8Encoding]::new($false)
function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) {
        return ''
    }
    $stream = [IO.FileStream]::new(
        $Path,
        [IO.FileMode]::Open,
        [IO.FileAccess]::Read,
        ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    )
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $false)
        try {
            return $reader.ReadToEnd().Trim()
        } finally {
            $reader.Dispose()
        }
    } finally {
        $stream.Dispose()
    }
}
$clipboardText = [IO.File]::ReadAllText($fixturePath, $utf8)
$normalized = $clipboardText.Replace("`r`n", "`r").Replace("`n", "`r")
$payload = $utf8.GetBytes($normalized)
$expectedHashText = ''

$config = [ordered]@{
    version = 1
    default_profile = 'probe'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'probe'
            name = 'Bracketed Paste Probe'
            program = $probePath
            args = @('bracketed', [string]$payload.Length, $reportPath)
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellNativeInput' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellNativeInput
{
    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT
    {
        public ushort wVk;
        public ushort wScan;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT
    {
        public int dx;
        public int dy;
        public uint mouseData;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Explicit)]
    struct INPUTUNION
    {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct INPUT
    {
        public uint type;
        public INPUTUNION u;
    }

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint count, INPUT[] inputs, int size);

    [DllImport("user32.dll")]
    static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr hWnd, int command);

    [DllImport("user32.dll")]
    static extern void keybd_event(byte virtualKey, byte scanCode, uint flags, UIntPtr extraInfo);

    [DllImport("user32.dll", SetLastError = true)]
    static extern IntPtr SendMessageTimeout(
        IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam,
        uint flags, uint timeout, out IntPtr result);

    const uint KEYEVENTF_KEYUP = 0x0002;

    public static bool Ping(IntPtr hWnd, uint timeoutMs, out double elapsedMs)
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        IntPtr result;
        IntPtr ok = SendMessageTimeout(
            hWnd, 0, IntPtr.Zero, IntPtr.Zero, 2, timeoutMs, out result);
        clock.Stop();
        elapsedMs = clock.Elapsed.TotalMilliseconds;
        return ok != IntPtr.Zero;
    }

    static INPUT Key(ushort virtualKey, uint flags)
    {
        INPUT input = new INPUT();
        input.type = 1;
        input.u.ki.wVk = virtualKey;
        input.u.ki.dwFlags = flags;
        return input;
    }

    static void Send(INPUT[] items)
    {
        uint sent = SendInput((uint)items.Length, items, Marshal.SizeOf(typeof(INPUT)));
        if (sent != items.Length)
        {
            throw new Exception("SendInput sent " + sent + "/" + items.Length +
                " error=" + Marshal.GetLastWin32Error());
        }
    }

    public static bool Focus(IntPtr hWnd)
    {
        if (GetForegroundWindow() == hWnd)
        {
            return true;
        }
        ShowWindow(hWnd, 9);
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
        SetForegroundWindow(hWnd);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        Thread.Sleep(180);
        return GetForegroundWindow() == hWnd;
    }

    public static void Paste()
    {
        Send(new INPUT[]
        {
            Key(0x11, 0),
            Key(0x56, 0),
            Key(0x56, KEYEVENTF_KEYUP),
            Key(0x11, KEYEVENTF_KEYUP)
        });
    }

    public static void Enter()
    {
        Send(new INPUT[]
        {
            Key(0x0D, 0),
            Key(0x0D, KEYEVENTF_KEYUP)
        });
    }

    public static string Fnv1a(byte[] data)
    {
        ulong hash = 14695981039346656037UL;
        unchecked
        {
            foreach (byte value in data)
            {
                hash ^= value;
                hash *= 1099511628211UL;
            }
        }
        return hash.ToString("x16");
    }
}
'@
}
$expectedHashText = [RustShellNativeInput]::Fnv1a($payload)

$oldClipboard = $null
$hasOldClipboard = $false
try {
    $oldClipboard = Get-Clipboard -Raw -ErrorAction Stop
    $hasOldClipboard = $true
} catch {
    $hasOldClipboard = $false
}

$process = $null
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    fixture = $fixturePath
    clipboard_text_bytes = [Text.Encoding]::UTF8.GetByteCount($clipboardText)
    expected_normalized_bytes = $payload.Length
    expected_fnv1a = $expectedHashText
    method = 'SendInput Ctrl+V into focused release app; probe raw ConPTY input'
    liveness_pings = 0
    liveness_failures = 0
    liveness_max_ms = 0.0
}
try {
    Set-Clipboard -Value $clipboardText
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath

    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
    }
    if ($process.HasExited) {
        throw "RustShell exited before showing a window (exit $($process.ExitCode)). See $stderrPath"
    }
    if ($process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell did not create a main window within 10 seconds.'
    }
    if (-not [RustShellNativeInput]::Focus($process.MainWindowHandle)) {
        throw 'Could not make the RustShell window foreground for Ctrl+V.'
    }
    # Wait until the probe has enabled raw input, printed mode 2004h and
    # flushed stdout. Then leave a short margin for RustShell's output pump to
    # parse that mode before Ctrl+V decides whether to wrap the payload.
    $readyDeadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    while (-not (Test-Path -LiteralPath $readyPath)) {
        if ($process.HasExited -or [DateTime]::UtcNow -ge $readyDeadline) {
            throw 'The bracketed-paste probe did not become ready after its window appeared.'
        }
        Start-Sleep -Milliseconds 20
    }
    Start-Sleep -Milliseconds 300
    $process.Refresh()
    $result.app_working_set_before_paste_mib = [math]::Round($process.WorkingSet64 / 1MB, 1)
    # The probe prints PROBE_READY after switching console input to raw mode.
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [RustShellNativeInput]::Paste()
    $reportText = $null
    $nextPing = [Diagnostics.Stopwatch]::StartNew()
    while ([DateTime]::UtcNow -lt $readyDeadline) {
        if ($nextPing.ElapsedMilliseconds -ge 250) {
            $pingMs = 0.0
            $alive = [RustShellNativeInput]::Ping($process.MainWindowHandle, 250, [ref]$pingMs)
            $result.liveness_pings++
            if (-not $alive) {
                $result.liveness_failures++
            }
            if ($pingMs -gt $result.liveness_max_ms) {
                $result.liveness_max_ms = [math]::Round($pingMs, 3)
            }
            $nextPing.Restart()
        }
        if (Test-Path -LiteralPath $reportPath) {
            $reportText = Read-SharedText $reportPath
            if (-not [string]::IsNullOrWhiteSpace($reportText)) {
                break
            }
        }
        if ($process.HasExited) {
            break
        }
        Start-Sleep -Milliseconds 20
    }
    $clock.Stop()
    $result.dispatch_to_report_ms = [math]::Round($clock.Elapsed.TotalMilliseconds, 3)
    $result.app_exited = $process.HasExited
    $result.report = $reportText
    if (-not $process.HasExited) {
        $process.Refresh()
        $result.app_working_set_mib = [math]::Round($process.WorkingSet64 / 1MB, 1)
        $result.app_peak_working_set_mib = [math]::Round($process.PeakWorkingSet64 / 1MB, 1)
        if ($SettleMs -gt 0) {
            Start-Sleep -Milliseconds $SettleMs
            $process.Refresh()
            $result.app_working_set_settled_mib = [math]::Round($process.WorkingSet64 / 1MB, 1)
        }
    }
    $result.stderr = Read-SharedText $stderrPath
    if ($null -eq $reportText) {
        $result.status = 'timeout'
        throw "Probe did not report within $TimeoutMs ms after Ctrl+V. App title: $($process.MainWindowTitle)"
    }
    $pattern = '^PROBE_OK_BRACKETED (\d+) ([0-9a-f]{16}) elapsed_ms=([0-9.]+)$'
    $match = [regex]::Match($reportText, $pattern)
    if (-not $match.Success) {
        $result.status = 'probe-rejected'
        throw "Probe rejected bracketed payload: $reportText"
    }
    $result.received_bytes = [int]$match.Groups[1].Value
    $result.received_fnv1a = $match.Groups[2].Value
    $result.probe_elapsed_ms = [double]$match.Groups[3].Value
    if ($result.received_bytes -ne $payload.Length -or $result.received_fnv1a -ne $expectedHashText) {
        $result.status = 'hash-mismatch'
        throw "Probe hash mismatch: expected $($payload.Length)/$expectedHashText got $($result.received_bytes)/$($result.received_fnv1a)"
    }
    if ($result.stderr -ne '') {
        $result.status = 'unexpected-stderr'
        throw "Desktop wrote to stderr during a successful smoke: $($result.stderr)"
    }
    $result.status = 'ok'
} catch {
    if (-not $result.Contains('status')) {
        $result.status = 'error'
    }
    $result.error = $_.Exception.Message
} finally {
    if ($null -ne $process -and -not $process.HasExited) {
        # The probe exits after reporting. A successful session shows the
        # terminal-exit notice; Enter lets the released app close cleanly.
        Start-Sleep -Milliseconds 300
        $process.Refresh()
        [void][RustShellNativeInput]::Focus($process.MainWindowHandle)
        [RustShellNativeInput]::Enter()
        try {
            [void]$process.WaitForExit(3000)
        } catch {
        }
        if (-not $process.HasExited) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        }
    }
    if ($hasOldClipboard) {
        try {
            Set-Clipboard -Value $oldClipboard
        } catch {
        }
    }
}
$json = $result | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($result['status'] -ne 'ok') {
    exit 1
}
