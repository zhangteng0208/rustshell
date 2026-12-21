[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',
    [string]$Probe = 'target\release\rustshell-pty-probe.exe',
    [string]$ResultDirectory = 'target\keyboard-smoke'
)

# Release GUI input-protocol smoke. A protected console probe receives raw VT
# bytes after ConPTY; system SendInput generates chords against RustShell's real
# top-level window. The final Ctrl+F12 is both an expected report and sentinel.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($Executable)) {
    $Executable = Join-Path $repoRoot $Executable
}
if (-not [IO.Path]::IsPathRooted($Probe)) {
    $Probe = Join-Path $repoRoot $Probe
}
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) {
    $ResultDirectory = Join-Path $repoRoot $ResultDirectory
}
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $ResultDirectory -Force | Out-Null
$desktopPath = (Resolve-Path -LiteralPath $Executable).Path
$probePath = (Resolve-Path -LiteralPath $Probe).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'keys-config.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$reportPath = Join-Path $ResultDirectory 'probe-keys-report.txt'
$readyPath = "$reportPath.ready"
$resultPath = Join-Path $ResultDirectory 'keys-result.json'
$shotPath = Join-Path $ResultDirectory 'keys-probe.png'
foreach ($path in @($configPath, $stderrPath, $stdoutPath, $reportPath, $readyPath, $resultPath, $shotPath)) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
}

$config = [ordered]@{
    version = 1
    default_profile = 'keys'
    auto_discover_profiles = $false
    profiles = @([ordered]@{
        id = 'keys'
        name = 'Key Protocol Probe'
        program = $probePath
        args = @('keys', $reportPath)
        cwd = $repoRoot
        env = @{}
    })
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellKeysNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellKeysNative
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
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extraInfo);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);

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
        Thread.Sleep(55);
    }
    public static void Chord(int[] modifiers, int key, bool extended)
    {
        int held = 0;
        try
        {
            foreach (int mod in modifiers)
            {
                SendOne(Key((ushort)mod, 0));
                held++;
            }
            uint flags = extended ? EXTENDED : 0;
            SendOne(Key((ushort)key, flags));
            SendOne(Key((ushort)key, flags | KEYUP));
        }
        finally
        {
            for (int i = modifiers.Length - 1; i >= 0 && i < held; i--)
                SendOne(Key((ushort)modifiers[i], KEYUP));
        }
        Thread.Sleep(85);
    }
    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 8; attempt++)
        {
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(150);
                if (GetForegroundWindow() == hWnd) return true;
            }
            ShowWindow(hWnd, 9);
            Thread.Sleep(150);
            // Some capture utilities keep a full-screen topmost selector over the desktop.
            // Raise the test window within the topmost band so the real click reaches it.
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002);
            Thread.Sleep(200);
            if (GetForegroundWindow() == hWnd) return true;
            SetForegroundWindow(hWnd);
            Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd) return true;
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
function Save-WindowShot([IntPtr]$Handle, [string]$Path) {
    $wr = [RustShellKeysNative+RECT]::new()
    if (-not [RustShellKeysNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellKeysNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

$appProcess = $null
$forcedClose = $false
$errorText = ''
$actualHex = ''
$probeElapsedMs = $null
$receivedBytes = $null
$report = ''
$titleAtReport = ''
$caseEvents = $null
try {
    $appProcess = Start-Process -FilePath $desktopPath `
        -ArgumentList @('--config', ('"' + $configPath + '"')) `
        -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    while (-not (Test-Path -LiteralPath $readyPath) -and -not $appProcess.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 60
        $appProcess.Refresh()
    }
    if (-not (Test-Path -LiteralPath $readyPath)) { throw "Probe did not become ready: $(Read-SharedText $stderrPath)" }
    do {
        $appProcess.Refresh()
        if ($appProcess.HasExited) { throw 'RustShell exited before input.' }
        Start-Sleep -Milliseconds 70
    } while ($appProcess.MainWindowHandle -eq [IntPtr]::Zero -and [DateTime]::UtcNow -lt $deadline)
    $window = $appProcess.MainWindowHandle
    if ($window -eq [IntPtr]::Zero -or -not [RustShellKeysNative]::Focus($window)) {
        throw 'Could not bring the release RustShell window to the foreground.'
    }
    Start-Sleep -Milliseconds 180

    $ctrl = @(0x11)
    $ctrlShift = @(0x11, 0x10)
    $shift = @(0x10)
    $alt = @(0x12)
    $caseEvents = @(
        [pscustomobject]@{ name = 'Ctrl+Right'; modifiers = $ctrl; key = 0x27; extended = $true; expected = '1b5b313b3543' }
        [pscustomobject]@{ name = 'Ctrl+Left'; modifiers = $ctrl; key = 0x25; extended = $true; expected = '1b5b313b3544' }
        [pscustomobject]@{ name = 'Ctrl+Up'; modifiers = $ctrl; key = 0x26; extended = $true; expected = '1b5b313b3541' }
        [pscustomobject]@{ name = 'Ctrl+Down'; modifiers = $ctrl; key = 0x28; extended = $true; expected = '1b5b313b3542' }
        [pscustomobject]@{ name = 'Shift+Up'; modifiers = $shift; key = 0x26; extended = $true; expected = '1b5b313b3241' }
        # Ctrl+Shift+Home/End and shifted page keys are reserved for the local
        # viewport since the viewport-navigation increment; they are covered by
        # smoke-viewport-keys.ps1 instead of this raw pass-through inventory.
        [pscustomobject]@{ name = 'Ctrl+Shift+F1'; modifiers = $ctrlShift; key = 0x70; extended = $false; expected = '1b5b313b3650' }
        [pscustomobject]@{ name = 'Ctrl+Home'; modifiers = $ctrl; key = 0x24; extended = $true; expected = '1b5b313b3548' }
        [pscustomobject]@{ name = 'Ctrl+Delete'; modifiers = $ctrl; key = 0x2E; extended = $true; expected = '1b5b333b357e' }
        [pscustomobject]@{ name = 'Shift+Delete'; modifiers = $shift; key = 0x2E; extended = $true; expected = '1b5b333b327e' }
        [pscustomobject]@{ name = 'Ctrl+PageUp'; modifiers = $ctrl; key = 0x21; extended = $true; expected = '1b5b353b357e' }
        [pscustomobject]@{ name = 'Alt+PageDown'; modifiers = $alt; key = 0x22; extended = $true; expected = '1b5b363b337e' }
        [pscustomobject]@{ name = 'Shift+F1'; modifiers = $shift; key = 0x70; extended = $false; expected = '1b5b313b3250' }
        [pscustomobject]@{ name = 'Ctrl+F5'; modifiers = $ctrl; key = 0x74; extended = $false; expected = '1b5b31353b357e' }
        [pscustomobject]@{ name = 'Ctrl+F12 (report sentinel)'; modifiers = $ctrl; key = 0x7B; extended = $false; expected = '1b5b32343b357e' }
    )
    $expectedHex = -join @($caseEvents | ForEach-Object { $_.expected })
    foreach ($caseEvent in $caseEvents) {
        [RustShellKeysNative]::Chord([int[]]$caseEvent.modifiers, [int]$caseEvent.key, [bool]$caseEvent.extended)
    }
    $reportDeadline = [DateTime]::UtcNow.AddSeconds(8)
    while (-not (Test-Path -LiteralPath $reportPath) -and -not $appProcess.HasExited -and [DateTime]::UtcNow -lt $reportDeadline) {
        Start-Sleep -Milliseconds 45
    }
    if (-not (Test-Path -LiteralPath $reportPath)) { throw "Probe did not produce a report: $(Read-SharedText $stderrPath)" }
    $report = Read-SharedText $reportPath
    if ($report -notmatch '^KEYS_OK bytes=(\d+) elapsed_ms=([0-9.]+) hex=([0-9a-f]+)$') { throw "Unexpected probe report: $report" }
    $receivedBytes = [int]$Matches[1]
    $probeElapsedMs = [double]::Parse($Matches[2], [Globalization.CultureInfo]::InvariantCulture)
    $actualHex = $Matches[3]
    $appProcess.Refresh()
    $titleAtReport = $appProcess.MainWindowTitle
    Save-WindowShot $window $shotPath
    [RustShellKeysNative]::Chord([int[]]@(), 0x0D, $false)
    if (-not $appProcess.WaitForExit(7000)) {
        $forcedClose = $true
        $appProcess.Kill()
        $appProcess.WaitForExit(3000) | Out-Null
    }
} catch {
    $errorText = $_.Exception.Message
} finally {
    if ($null -ne $appProcess -and -not $appProcess.HasExited) {
        $forcedClose = $true
        try { $appProcess.Kill(); $appProcess.WaitForExit(3000) | Out-Null } catch { }
    }
}
$exitCode = if ($null -ne $appProcess -and $appProcess.HasExited) { $appProcess.ExitCode } else { $null }
$stderrText = Read-SharedText $stderrPath
$expectedText = if ($null -ne $caseEvents) { -join @($caseEvents | ForEach-Object { $_.expected }) } else { '' }
$matchesExpected = ($expectedText.Length -gt 0 -and $actualHex -ceq $expectedText)
$status = if ($matchesExpected -and $exitCode -eq 0 -and -not $forcedClose -and [string]::IsNullOrEmpty($stderrText) -and [string]::IsNullOrEmpty($errorText)) { 'ok' } else { 'error' }
$result = [ordered]@{
    timestamp = [DateTimeOffset]::Now.ToString('o')
    status = $status
    error = $errorText
    method = 'Real system SendInput chords to release RustShell; raw VT bytes read by a protected ConPTY probe until Ctrl+F12 sentinel. Viewport-reserved chords are covered separately.'
    expected_hex = $expectedText
    actual_hex = $actualHex
    expected_events = if ($null -ne $caseEvents) { @($caseEvents | ForEach-Object { [ordered]@{ name = $_.name; expected_hex = $_.expected } }) } else { @() }
    matches_expected_bytes = $matchesExpected
    bytes_received = $receivedBytes
    probe_elapsed_ms = $probeElapsedMs
    probe_report = if ($report) { $report } else { '' }
    window_title_at_report = if ($titleAtReport) { $titleAtReport } else { '' }
    app_exit_code = $exitCode
    forced_close = $forcedClose
    stderr = $stderrText
    screenshot = if (Test-Path -LiteralPath $shotPath) { $shotPath } else { '' }
}
[IO.File]::WriteAllText($resultPath, ($result | ConvertTo-Json -Depth 8), $utf8)
$result | ConvertTo-Json -Depth 8
if ($status -ne 'ok') { exit 1 }
