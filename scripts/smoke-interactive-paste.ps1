[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$ResultDirectory = 'target\interactive-paste',

    [ValidateRange(1000, 15000)]
    [int]$ShellWarmupMs = 1800,

    [ValidateSet('pwsh', 'powershell', 'cmd', 'bash')]
    [string]$ShellKind = 'pwsh'
)

# Interactive-shell paste smoke: put two commands (ASCII + Chinese) on the
# real Windows clipboard, paste with physical Ctrl+V into a real interactive
# pwsh, Windows PowerShell, CMD or Git Bash running inside release RustShell,
# press Enter, and verify the commands executed in order by checking a report
# file written by the shell itself. The last command sets the console title as
# a second marker.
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
$shellPath = switch ($ShellKind) {
    'pwsh' { (Get-Command pwsh -ErrorAction Stop).Source }
    'powershell' { (Resolve-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe') -ErrorAction Stop).Path }
    'cmd' { (Resolve-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\cmd.exe') -ErrorAction Stop).Path }
    'bash' { (Resolve-Path -LiteralPath 'D:\Git\bin\bash.exe' -ErrorAction Stop).Path }
}
$shellArgs = switch ($ShellKind) {
    'pwsh' { @('-NoLogo', '-NoProfile') }
    'powershell' { @('-NoLogo', '-NoProfile') }
    'cmd' { @('/D', '/Q') }
    'bash' { @('--login', '-i') }
}
$shellName = switch ($ShellKind) {
    'pwsh' { 'Interactive PowerShell 7' }
    'powershell' { 'Interactive Windows PowerShell' }
    'cmd' { 'Interactive Command Prompt' }
    'bash' { 'Interactive Git Bash' }
}
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'interactive-paste-config.json'
$reportPath = Join-Path $ResultDirectory 'shell-report.txt'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'interactive-paste-result.json'
$shotPath = Join-Path $ResultDirectory 'after-paste.png'
foreach ($path in @($configPath, $reportPath, $stderrPath, $stdoutPath, $resultPath, $shotPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force
    }
}
$marker = switch ($ShellKind) {
    'pwsh' { 'PASTE_OK_INTERACTIVE' }
    'powershell' { 'PASTE_OK_WINDOWS_POWERSHELL' }
    'cmd' { 'PASTE_OK_CMD' }
    'bash' { 'PASTE_OK_GIT_BASH' }
}
$expectedLines = @('PASTE_OK_LINE_1', '你好 PASTE_CJK_2')
$pasteText = switch ($ShellKind) {
    'pwsh' {
        @(
        "Add-Content -LiteralPath `$env:RUSTSHELL_PASTE_REPORT -Value 'PASTE_OK_LINE_1' -Encoding utf8",
        "Add-Content -LiteralPath `$env:RUSTSHELL_PASTE_REPORT -Value '你好 PASTE_CJK_2' -Encoding utf8",
        "`$Host.UI.RawUI.WindowTitle = '$marker'; Start-Sleep -Seconds 5"
        ) -join "`n"
    }
    'powershell' {
        @(
        "Add-Content -LiteralPath `$env:RUSTSHELL_PASTE_REPORT -Value 'PASTE_OK_LINE_1' -Encoding utf8",
        "Add-Content -LiteralPath `$env:RUSTSHELL_PASTE_REPORT -Value '你好 PASTE_CJK_2' -Encoding utf8",
        "`$Host.UI.RawUI.WindowTitle = '$marker'; Start-Sleep -Seconds 5"
        ) -join "`n"
    }
    'cmd' {
        @(
        'chcp 65001>nul',
        '>>"%RUSTSHELL_PASTE_REPORT%" echo PASTE_OK_LINE_1',
        '>>"%RUSTSHELL_PASTE_REPORT%" echo 你好 PASTE_CJK_2',
        "title $marker"
        ) -join "`n"
    }
    'bash' {
        @(
        "printf '%s\n' 'PASTE_OK_LINE_1' >> `"`$RUSTSHELL_PASTE_REPORT`"",
        "printf '%s\n' '你好 PASTE_CJK_2' >> `"`$RUSTSHELL_PASTE_REPORT`"",
        "PROMPT_COMMAND=`"printf '\033]0;$marker\007'`""
        ) -join "`n"
    }
}
$reportEnvironmentPath = if ($ShellKind -eq 'bash') { $reportPath.Replace('\', '/') } else { $reportPath }
$config = [ordered]@{
    version = 1
    default_profile = 'interactive'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'interactive'
            name = $shellName
            program = $shellPath
            args = $shellArgs
            cwd = $repoRoot
            env = [ordered]@{ RUSTSHELL_PASTE_REPORT = $reportEnvironmentPath }
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellInteractivePasteNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellInteractivePasteNative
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

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int L, T, R, B; }

    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint count, INPUT[] inputs, int size);

    [DllImport("user32.dll")]
    static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr hWnd, int command);

    [DllImport("user32.dll")]
    static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    static extern void keybd_event(byte virtualKey, byte scanCode, uint flags, UIntPtr extraInfo);

    [DllImport("user32.dll")]
    static extern bool AttachThreadInput(uint attach, uint attachTo, bool attachInput);

    [DllImport("user32.dll")]
    static extern bool BringWindowToTop(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern IntPtr SetFocus(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint processId);

    [DllImport("kernel32.dll")]
    static extern uint GetCurrentThreadId();

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);

    [StructLayout(LayoutKind.Sequential)]
    struct POINT { public int X, Y; }

    [DllImport("user32.dll")]
    static extern bool GetCursorPos(out POINT point);

    [DllImport("user32.dll")]
    static extern bool SetCursorPos(int x, int y);

    [DllImport("user32.dll")]
    static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);

    const uint KEYEVENTF_KEYUP = 0x0002;

    static INPUT Key(ushort virtualKey, uint flags)
    {
        INPUT input = new INPUT();
        input.type = 1;
        input.u.ki.wVk = virtualKey;
        input.u.ki.dwFlags = flags;
        return input;
    }

    static void SendOne(INPUT item)
    {
        uint sent = SendInput(1, new INPUT[] { item }, Marshal.SizeOf(typeof(INPUT)));
        if (sent != 1)
        {
            throw new Exception("SendInput sent " + sent + "/1 error=" +
                Marshal.GetLastWin32Error());
        }
        Thread.Sleep(55);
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
            Thread.Sleep(150);
            // Raise above a topmost desktop capture overlay before sending real input.
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002);
            Thread.Sleep(200);
            if (GetForegroundWindow() == hWnd) return true;
            SetForegroundWindow(hWnd);
            Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd) return true;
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

    public static void Paste()
    {
        SendOne(Key(0x11, 0));
        SendOne(Key(0x56, 0));
        SendOne(Key(0x56, KEYEVENTF_KEYUP));
        SendOne(Key(0x11, KEYEVENTF_KEYUP));
    }

    public static void Enter()
    {
        SendOne(Key(0x0D, 0));
        SendOne(Key(0x0D, KEYEVENTF_KEYUP));
    }
}
'@
}
Add-Type -AssemblyName System.Drawing

$oldClipboard = $null
$hasOldClipboard = $false
try {
    $oldClipboard = Get-Clipboard -Raw -ErrorAction Stop
    $hasOldClipboard = $true
} catch {
    $hasOldClipboard = $false
}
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
    $wr = [RustShellInteractivePasteNative+RECT]::new()
    [void][RustShellInteractivePasteNative]::GetWindowRect($Handle, [ref]$wr)
    $w = $wr.R - $wr.L
    $h = $wr.B - $wr.T
    $bitmap = [Drawing.Bitmap]::new($w, $h)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try {
        [void][RustShellInteractivePasteNative]::PrintWindow($Handle, $dc, 2)
    } finally {
        $graphics.ReleaseHdc($dc)
        $graphics.Dispose()
    }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

$process = $null
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = "real clipboard -> Ctrl+V in release RustShell -> Enter in interactive $ShellKind"
    shell = $shellPath
    clipboard_text = $pasteText
    expected_report_lines = $expectedLines
    actual_report_lines = $null
    shell_report_matches = $false
    report_exists_before_enter = $null
    title_before_enter = $null
    title_marker_before_enter = $false
    window_title_after_enter = $null
    title_marker_seen = $false
    desktop_exit_code = $null
    graceful_shell_exit_seen = $false
    forced_close = $false
    stderr = ''
}
try {
    Set-Clipboard -Value $pasteText
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
    }
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell did not show its window for the interactive paste smoke.'
    }
    if ($ShellKind -eq 'bash') {
        $titleDeadline = [DateTime]::UtcNow.AddSeconds(8)
        do {
            Start-Sleep -Milliseconds 100
            $process.Refresh()
            $title = $process.MainWindowTitle
        } while ($title -notmatch '^(UCRT64|MINGW64|MSYS|CLANG64):' -and [DateTime]::UtcNow -lt $titleDeadline)
        if ($title -notmatch '^(UCRT64|MINGW64|MSYS|CLANG64):') {
            throw "Git Bash did not publish its prompt title; title was: $title"
        }
    } else {
        $readyTitle = switch ($ShellKind) {
            'pwsh' { '*pwsh.exe*' }
            'powershell' { '*powershell*' }
            'cmd' { '*cmd.exe*' }
        }
        $titleDeadline = [DateTime]::UtcNow.AddSeconds(8)
        do {
            Start-Sleep -Milliseconds 100
            $process.Refresh()
            $title = $process.MainWindowTitle
        } while ($title -notlike $readyTitle -and -not $process.HasExited -and [DateTime]::UtcNow -lt $titleDeadline)
        if ($title -notlike $readyTitle) {
            throw "$shellName did not publish its initial title; title was: $title"
        }
    }
    Start-Sleep -Milliseconds $ShellWarmupMs
    if (-not [RustShellInteractivePasteNative]::Focus($process.MainWindowHandle)) {
        throw "Could not focus the interactive $ShellKind window."
    }
    [RustShellInteractivePasteNative]::Paste()
    Start-Sleep -Milliseconds 900
    $result.report_exists_before_enter = (Test-Path -LiteralPath $reportPath)
    $process.Refresh()
    $result.title_before_enter = $process.MainWindowTitle
    $result.title_marker_before_enter = ($result.title_before_enter -like "*$marker*")
    if ($ShellKind -eq 'bash' -and $result.report_exists_before_enter) {
        throw 'Interactive bash executed the bracketed multi-line paste before Enter.'
    }
    if (-not [RustShellInteractivePasteNative]::Focus($process.MainWindowHandle)) {
        throw "Could not refocus the interactive $ShellKind window before Enter."
    }
    [RustShellInteractivePasteNative]::Enter()
    $markerDeadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
        $title = $process.MainWindowTitle
    } while ($title -notlike "*$marker*" -and -not $process.HasExited -and [DateTime]::UtcNow -lt $markerDeadline)
    $result.window_title_after_enter = $title
    $result.title_marker_seen = ($title -like "*$marker*")
    if (Test-Path -LiteralPath $reportPath) {
        $actual = @(Get-Content -LiteralPath $reportPath -Encoding utf8)
        $result.actual_report_lines = $actual
        $result.shell_report_matches = (($actual -join "`n") -ceq ($expectedLines -join "`n"))
    }
    if (-not $process.HasExited -and $process.MainWindowHandle -ne [IntPtr]::Zero) {
        Save-WindowShot $process.MainWindowHandle $shotPath
    }
    $result.stderr = Read-SharedText $stderrPath
    if (-not $result.title_marker_seen) {
        throw "Interactive $ShellKind did not keep the pasted title prompt; title was: $title"
    }
    if (-not $result.shell_report_matches) {
        throw "Report written by interactive $ShellKind did not match both pasted commands."
    }
    if ($result.stderr -ne '') {
        throw "Desktop wrote stderr during a successful interactive paste: $($result.stderr)"
    }
    # Ask the still-live shell to exit using the same real clipboard/key input.
    # Only after the PTY closes and RustShell shows its exit notice do we send
    # WM_CLOSE, so a clean exit code also proves the window was not terminated
    # while the shell was still running.
    Set-Clipboard -Value 'exit'
    if (-not [RustShellInteractivePasteNative]::Focus($process.MainWindowHandle)) {
        throw "Could not focus the interactive $ShellKind window for its exit command."
    }
    [RustShellInteractivePasteNative]::Paste()
    Start-Sleep -Milliseconds 200
    [RustShellInteractivePasteNative]::Enter()
    $exitDeadline = [DateTime]::UtcNow.AddSeconds(6)
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
        $title = $process.MainWindowTitle
        if ($process.HasExited -or $title -like '*终端已退出*') { break }
    } while ([DateTime]::UtcNow -lt $exitDeadline)
    $result.graceful_shell_exit_seen = ($process.HasExited -or $title -like '*终端已退出*')
    if (-not $result.graceful_shell_exit_seen) {
        throw "Interactive $ShellKind did not exit from the pasted exit command; title was: $title"
    }
    if (-not $process.HasExited) {
        [void][RustShellInteractivePasteNative]::PostMessage($process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        if (-not $process.WaitForExit(3000)) {
            throw 'RustShell did not close after its interactive shell exited.'
        }
    }
    $result.status = 'ok'
} catch {
    if (-not $result.Contains('status')) {
        $result.status = 'error'
    }
    $result.error = $_.Exception.Message
    if ($null -ne $process -and -not $process.HasExited -and $process.MainWindowHandle -ne [IntPtr]::Zero -and -not (Test-Path -LiteralPath $shotPath)) {
        try { Save-WindowShot $process.MainWindowHandle $shotPath } catch {}
    }
    $result.stderr = Read-SharedText $stderrPath
} finally {
    if ($null -ne $process) {
        $process.Refresh()
        if (-not $process.HasExited) {
            [void][RustShellInteractivePasteNative]::PostMessage($process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
            if (-not $process.WaitForExit(4000)) {
                $result.forced_close = $true
                Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            }
        }
        try {
            $process.Refresh()
            if ($process.HasExited) { $result.desktop_exit_code = $process.ExitCode }
        } catch {}
    }
    if ($hasOldClipboard) {
        try { Set-Clipboard -Value $oldClipboard } catch {}
    }
}
$json = $result | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($result['status'] -ne 'ok') {
    exit 1
}
