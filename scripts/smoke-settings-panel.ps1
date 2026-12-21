param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-desktop.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\settings-panel-smoke')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
foreach ($name in @(
        'settings.json', 'desktop-stdout-1.txt', 'desktop-stderr-1.txt',
        'desktop-stdout-2.txt', 'desktop-stderr-2.txt', 'shell-alive.txt',
        'result.json', '01-terminal-before.png', '02-settings-open.png',
        '03-font-size-16.png', '04-cursor-beam.png', '05-settings-adjusted.png',
        '06-after-close.png', '07-shell-alive.png', '08-restarted-persisted.png',
        '09-reopened-values.png'
    )) {
    $owned = Join-Path $outDir $name
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Force }
}
$configPath = Join-Path $outDir 'settings.json'

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellSettingsPanelNative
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
    const uint UNICODE = 0x0004;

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
    public static void Text(string text)
    {
        foreach (char ch in text)
        {
            Send(new INPUT[] {
                Key(0, UNICODE),
                Key(0, UNICODE | KEYUP)
            });
            Thread.Sleep(28);
        }
        Thread.Sleep(110);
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
        try { return $reader.ReadToEnd().Trim() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Save-WindowShot([IntPtr]$Handle, [string]$Path) {
    $wr = [RustShellSettingsPanelNative+RECT]::new()
    if (-not [RustShellSettingsPanelNative]::GetWindowRect($Handle, [ref]$wr)) {
        throw 'GetWindowRect failed while capturing the settings sheet.'
    }
    $w = $wr.R - $wr.L
    $h = $wr.B - $wr.T
    $bitmap = [Drawing.Bitmap]::new($w, $h)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try { [void][RustShellSettingsPanelNative]::PrintWindow($Handle, $dc, 2) }
    finally { $graphics.ReleaseHdc($dc); $graphics.Dispose() }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}
function Tap-Key([int]$VirtualKey, [bool]$Extended = $false) {
    [RustShellSettingsPanelNative]::Tap([uint16]$VirtualKey, $Extended)
    Start-Sleep -Milliseconds 190
}
function Wait-Config([scriptblock]$Condition, [string]$Description) {
    $deadline = [DateTime]::UtcNow.AddSeconds(6)
    do {
        if (Test-Path -LiteralPath $configPath) {
            try {
                $document = Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json
                if (& $Condition $document) { return $document }
            } catch { }
        }
        Start-Sleep -Milliseconds 45
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for persisted settings: $Description"
}
function Start-RustShell([int]$Run, [string]$Stdout, [string]$Stderr) {
    $p = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $configPath + '"')) `
        -PassThru -RedirectStandardOutput $Stdout -RedirectStandardError $Stderr
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        Start-Sleep -Milliseconds 70
        $p.Refresh()
    } while (-not $p.HasExited -and ($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.MainWindowTitle -notlike '*RustShell*') -and [DateTime]::UtcNow -lt $deadline)
    if ($p.HasExited -or $p.MainWindowHandle -eq [IntPtr]::Zero) {
        throw "RustShell release window $Run did not become ready."
    }
    $configDeadline = [DateTime]::UtcNow.AddSeconds(6)
    while (-not (Test-Path -LiteralPath $configPath) -and [DateTime]::UtcNow -lt $configDeadline) {
        Start-Sleep -Milliseconds 70
    }
    if (-not (Test-Path -LiteralPath $configPath)) { throw 'Isolated first-run settings were not created.' }
    Start-Sleep -Milliseconds 2200
    $p.Refresh()
    return $p
}
function Stop-RustShellGracefully($Process) {
    $Process.Refresh()
    if ($Process.HasExited) { return }
    if (-not [RustShellSettingsPanelNative]::Focus($Process.MainWindowHandle)) {
        throw 'Could not focus RustShell for graceful exit.'
    }
    Set-Clipboard -Value 'exit'
    [RustShellSettingsPanelNative]::Chord(0x11, 0x56)
    Start-Sleep -Milliseconds 180
    Tap-Key 0x0D
    $deadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        Start-Sleep -Milliseconds 90
        $Process.Refresh()
    } while (-not $Process.HasExited -and $Process.MainWindowTitle -notlike '*终端已退出*' -and [DateTime]::UtcNow -lt $deadline)
    if (-not $Process.HasExited) {
        # The exit notice keeps its final frame visible and accepts Enter.
        Tap-Key 0x0D
        if (-not $Process.WaitForExit(5000)) {
            throw 'RustShell did not exit after the foreground shell ended.'
        }
    }
}

$oldClipboard = $null
$hasOldClipboard = $false
try {
    $oldClipboard = Get-Clipboard -Raw -ErrorAction Stop
    $hasOldClipboard = $true
} catch { $hasOldClipboard = $false }
$firstProcess = $null
$secondProcess = $null
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'release GUI -> native SendInput keyboard -> persisted JSON -> restart -> real shell command'
    shortcut = 'Ctrl+,'
    executable = $exe
    executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    isolated_config = $configPath
    initial_settings = $null
    persisted_settings = $null
    reopened_settings = $null
    screenshots = [ordered]@{}
    shell_alive = $false
    shell_marker = $null
    first_exit_code = $null
    second_exit_code = $null
    first_stderr = ''
    second_stderr = ''
}
try {
    $stdout1 = Join-Path $outDir 'desktop-stdout-1.txt'
    $stderr1 = Join-Path $outDir 'desktop-stderr-1.txt'
    $firstProcess = Start-RustShell 1 $stdout1 $stderr1
    if (-not [RustShellSettingsPanelNative]::Focus($firstProcess.MainWindowHandle)) {
        throw 'Could not focus the first RustShell window.'
    }
    $result.initial_settings = Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json
    $initialFont = [double]$result.initial_settings.appearance.font_size
    $initialLineHeight = [double]$result.initial_settings.appearance.line_height
    if ($initialFont -ne 15.0 -or [Math]::Abs($initialLineHeight - 1.34) -gt 0.0001) {
        throw "Isolated first-run appearance was unexpected: $initialFont pt, line height $initialLineHeight."
    }

    $s01 = Join-Path $outDir '01-terminal-before.png'
    Save-WindowShot $firstProcess.MainWindowHandle $s01
    $result.screenshots.before = $s01

    # Ctrl+, opens the native in-window sheet without touching the shell.
    [RustShellSettingsPanelNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 520
    $s02 = Join-Path $outDir '02-settings-open.png'
    Save-WindowShot $firstProcess.MainWindowHandle $s02
    $result.screenshots.open = $s02

    # The sheet is modal: Unicode text, Enter and arrow keys are handled by
    # the panel, never delivered to the terminal process behind it.
    [RustShellSettingsPanelNative]::Text('MODAL_TEXT_MUST_NOT_REACH_SHELL')
    Start-Sleep -Milliseconds 160

    # Row 0, font size: 15 -> 16 pt.
    Tap-Key 0x27 $true
    $afterFont = Wait-Config { param($c) [double]$c.appearance.font_size -eq 16.0 } 'font_size=16'
    $result.persisted_settings = $afterFont
    Start-Sleep -Milliseconds 500
    $s03 = Join-Path $outDir '03-font-size-16.png'
    Save-WindowShot $firstProcess.MainWindowHandle $s03
    $result.screenshots.font_changed = $s03

    # Row 1, line height: 1.34 -> 1.39.
    Tap-Key 0x28 $true
    Tap-Key 0x27 $true
    $afterLineHeight = Wait-Config {
        param($c) [double]$c.appearance.font_size -eq 16.0 -and
            [Math]::Abs([double]$c.appearance.line_height - 1.39) -lt 0.0001
    } 'font_size=16, line_height=1.39'
    $result.persisted_settings = $afterLineHeight
    Start-Sleep -Milliseconds 400

    # Row 3, cursor style: block -> beam.
    Tap-Key 0x28 $true
    Tap-Key 0x28 $true
    Tap-Key 0x27 $true
    $afterCursor = Wait-Config {
        param($c) $c.terminal.cursor_style -eq 'beam' -and
            [Math]::Abs([double]$c.appearance.line_height - 1.39) -lt 0.0001
    } 'cursor_style=beam'
    $result.persisted_settings = $afterCursor
    Start-Sleep -Milliseconds 380
    $s04 = Join-Path $outDir '04-cursor-beam.png'
    Save-WindowShot $firstProcess.MainWindowHandle $s04
    $result.screenshots.cursor_changed = $s04

    # Row 4, copy on select: off -> on. Enter activates the discrete row.
    Tap-Key 0x28 $true
    Tap-Key 0x0D
    $afterToggle = Wait-Config {
        param($c) $c.terminal.cursor_style -eq 'beam' -and $c.terminal.copy_on_select -eq $true
    } 'copy_on_select=true'
    $result.persisted_settings = $afterToggle
    Start-Sleep -Milliseconds 420
    $s05 = Join-Path $outDir '05-settings-adjusted.png'
    Save-WindowShot $firstProcess.MainWindowHandle $s05
    $result.screenshots.adjusted = $s05

    # Escape closes only the sheet. The same process must still accept a real
    # command, and PowerShell itself writes the success marker.
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 500
    $s06 = Join-Path $outDir '06-after-close.png'
    Save-WindowShot $firstProcess.MainWindowHandle $s06
    $result.screenshots.closed = $s06
    if (-not [RustShellSettingsPanelNative]::Focus($firstProcess.MainWindowHandle)) {
        throw 'Could not refocus RustShell after closing the settings sheet.'
    }
    $markerPath = (Join-Path $outDir 'shell-alive.txt').Replace('\', '/')
    # Native Unicode typing is input-method dependent on this desktop. Use a
    # real clipboard paste through the same Ctrl+V path a person uses.
    Set-Clipboard -Value "Set-Content -LiteralPath $markerPath -Value SETTINGS_SHELL_OK"
    [RustShellSettingsPanelNative]::Chord(0x11, 0x56)
    Start-Sleep -Milliseconds 170
    Tap-Key 0x0D
    $markerDeadline = [DateTime]::UtcNow.AddSeconds(10)
    while (-not (Test-Path -LiteralPath $markerPath) -and [DateTime]::UtcNow -lt $markerDeadline) {
        Start-Sleep -Milliseconds 90
    }
    if (-not (Test-Path -LiteralPath $markerPath)) {
        throw 'The foreground PowerShell process did not execute the command sent after closing settings.'
    }
    $result.shell_marker = (Get-Content -LiteralPath $markerPath -Raw -Encoding utf8).Trim()
    $result.shell_alive = ($result.shell_marker -ceq 'SETTINGS_SHELL_OK')
    Start-Sleep -Milliseconds 450
    $s07 = Join-Path $outDir '07-shell-alive.png'
    Save-WindowShot $firstProcess.MainWindowHandle $s07
    $result.screenshots.shell_alive = $s07
    if (-not $result.shell_alive) { throw 'Foreground shell marker had unexpected content.' }

    Stop-RustShellGracefully $firstProcess
    $firstProcess.Refresh()
    if (-not $firstProcess.HasExited) { throw 'First RustShell instance did not exit.' }
    $result.first_exit_code = $firstProcess.ExitCode
    $result.first_stderr = Read-SharedText $stderr1
    $onDisk = Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json
    $result.persisted_settings = $onDisk

    # Relaunch with no changes: both native rendering and the reopened sheet
    # must use the document saved by the first process.
    $stdout2 = Join-Path $outDir 'desktop-stdout-2.txt'
    $stderr2 = Join-Path $outDir 'desktop-stderr-2.txt'
    $secondProcess = Start-RustShell 2 $stdout2 $stderr2
    $reopened = Get-Content -LiteralPath $configPath -Raw -Encoding utf8 | ConvertFrom-Json
    $result.reopened_settings = $reopened
    if ([double]$reopened.appearance.font_size -ne 16.0 -or
        [Math]::Abs([double]$reopened.appearance.line_height - 1.39) -gt 0.0001 -or
        $reopened.terminal.cursor_style -ne 'beam' -or
        $reopened.terminal.copy_on_select -ne $true) {
        throw 'Saved settings did not survive a fresh process launch.'
    }
    if (-not [RustShellSettingsPanelNative]::Focus($secondProcess.MainWindowHandle)) {
        throw 'Could not focus the restarted RustShell window.'
    }
    $s08 = Join-Path $outDir '08-restarted-persisted.png'
    Save-WindowShot $secondProcess.MainWindowHandle $s08
    $result.screenshots.restarted = $s08
    [RustShellSettingsPanelNative]::Chord(0x11, 0xBC)
    Start-Sleep -Milliseconds 560
    $s09 = Join-Path $outDir '09-reopened-values.png'
    Save-WindowShot $secondProcess.MainWindowHandle $s09
    $result.screenshots.reopened = $s09
    Tap-Key 0x1B
    Start-Sleep -Milliseconds 200
    Stop-RustShellGracefully $secondProcess
    $secondProcess.Refresh()
    if (-not $secondProcess.HasExited) { throw 'Second RustShell instance did not exit.' }
    $result.second_exit_code = $secondProcess.ExitCode
    $result.second_stderr = Read-SharedText $stderr2
    if ($result.first_stderr -ne '' -or $result.second_stderr -ne '') {
        throw 'RustShell wrote stderr during the successful settings journey.'
    }
    if ($result.first_exit_code -ne 0 -or $result.second_exit_code -ne 0) {
        throw 'RustShell did not exit with code zero.'
    }
    $result.status = 'ok'
} catch {
    $result.status = 'error'
    $result.error = $_.Exception.Message
    if ($null -ne $firstProcess) {
        $firstProcess.Refresh()
        if (-not $firstProcess.HasExited -and $firstProcess.MainWindowHandle -ne [IntPtr]::Zero) {
            $failureShot = Join-Path $outDir 'failure.png'
            try { Save-WindowShot $firstProcess.MainWindowHandle $failureShot } catch { }
        }
    }
} finally {
    foreach ($p in @($secondProcess, $firstProcess)) {
        if ($null -ne $p) {
            $p.Refresh()
            if (-not $p.HasExited) {
                [void][RustShellSettingsPanelNative]::PostMessage($p.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
                if (-not $p.WaitForExit(1800)) {
                    try { $p.Kill() } catch { }
                    [void]$p.WaitForExit(1500)
                }
            }
        }
    }
    if ($hasOldClipboard) { try { Set-Clipboard -Value $oldClipboard } catch { } }
    else { try { Set-Clipboard -Value ' ' } catch { } }
}
$json = $result | ConvertTo-Json -Depth 10
[IO.File]::WriteAllText((Join-Path $outDir 'result.json'), $json + "`n", $utf8)
$summary = [pscustomobject]$result | Select-Object status, error, executable_sha256, shell_alive, shell_marker, first_exit_code, second_exit_code, first_stderr, second_stderr
$summary | Format-List | Out-String | Write-Output
if ($result.status -ne 'ok') { exit 1 }
