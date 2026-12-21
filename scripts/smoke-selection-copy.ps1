[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$ResultDirectory = 'target\selection-smoke',

    [ValidateRange(10, 120)]
    [int]$HoldSeconds = 90
)

# Real-GUI selection/copy smoke: drag across three known fixture rows with
# physical mouse input, verify copy-on-select is still off, press Ctrl+C once
# to copy the selection, compare the system clipboard, then press Ctrl+C again
# with no selection and verify the control byte reached the child shell (clean
# exit + terminal-exit notice).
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
$fixturePath = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot 'selection-fixture.ps1')).Path
$pwshPath = (Get-Command pwsh -ErrorAction Stop).Source
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'selection-config.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$resultPath = Join-Path $ResultDirectory 'selection-result.json'
$shotPath = Join-Path $ResultDirectory 'selected.png'
foreach ($path in @($configPath, $stderrPath, $stdoutPath, $resultPath, $shotPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force
    }
}
$config = [ordered]@{
    version = 1
    default_profile = 'selection'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'selection'
            name = 'Selection Fixture'
            program = $pwshPath
            args = @(
                '-NoLogo', '-NoProfile', '-ExecutionPolicy', 'Bypass',
                '-File', $fixturePath, '-HoldSeconds', [string]$HoldSeconds
            )
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellSelectionNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellSelectionNative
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

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X, Y; }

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
    static extern bool SetCursorPos(int x, int y);

    [DllImport("user32.dll")]
    static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);

    [DllImport("user32.dll")]
    public static extern bool GetClientRect(IntPtr hWnd, out RECT rect);

    [DllImport("user32.dll")]
    public static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);

    [DllImport("user32.dll")]
    public static extern uint GetDpiForWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);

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

    static void Send(INPUT[] items)
    {
        int size = Marshal.SizeOf(typeof(INPUT));
        foreach (INPUT item in items)
        {
            uint sent = SendInput(1, new INPUT[] { item }, size);
            if (sent != 1)
            {
                throw new Exception("SendInput sent " + sent + "/1 error=" +
                    Marshal.GetLastWin32Error());
            }
            Thread.Sleep(45);
        }
    }

    public static bool Focus(IntPtr hWnd)
    {
        if (GetForegroundWindow() == hWnd) return true;
        ShowWindow(hWnd, 9);
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
        SetForegroundWindow(hWnd);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        Thread.Sleep(200);
        return GetForegroundWindow() == hWnd;
    }

    public static void Drag(int x1, int y1, int x2, int y2)
    {
        if (!SetCursorPos(x1, y1)) throw new Exception("SetCursorPos start failed");
        Thread.Sleep(120);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
        for (int step = 1; step <= 12; step++)
        {
            int x = x1 + (x2 - x1) * step / 12;
            int y = y1 + (y2 - y1) * step / 12;
            if (!SetCursorPos(x, y)) throw new Exception("SetCursorPos drag failed at step " + step);
            Thread.Sleep(30);
        }
        Thread.Sleep(100);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(200);
    }

    public static void CopySelection()
    {
        Send(new INPUT[] {
            Key(0x11, 0), Key(0x43, 0), Key(0x43, KEYEVENTF_KEYUP), Key(0x11, KEYEVENTF_KEYUP)
        });
    }

    public static void CtrlC()
    {
        Send(new INPUT[] {
            Key(0x11, 0), Key(0x43, 0), Key(0x43, KEYEVENTF_KEYUP), Key(0x11, KEYEVENTF_KEYUP)
        });
    }

    static void MultiClick(int x, int y, int count)
    {
        if (!SetCursorPos(x, y)) throw new Exception("SetCursorPos multi-click failed");
        Thread.Sleep(100);
        for (int i = 0; i < count; i++)
        {
            mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
            Thread.Sleep(42);
            mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
            if (i + 1 < count) Thread.Sleep(55);
        }
        Thread.Sleep(160);
    }

    public static void DoubleClick(int x, int y) { MultiClick(x, y, 2); }
    public static void TripleClick(int x, int y) { MultiClick(x, y, 3); }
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
$sentinel = 'rustshell-selection-sentinel-' + [Guid]::NewGuid().ToString('N')
$expectedText = @(
    'SELECTION ALPHA 0123456789 first row',
    'SELECTION BRAVO 中文 mixed second row',
    'SELECTION CHARLIE 9876543210 third row'
) -join "`n"
$expected = $expectedText.Replace("`r`n", "`n").Replace("`r", "`n")

function Normalize-Newlines([string]$Text) {
    return $Text.Replace("`r`n", "`n").Replace("`r", "`n")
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
    $wr = [RustShellSelectionNative+RECT]::new()
    [void][RustShellSelectionNative]::GetWindowRect($Handle, [ref]$wr)
    $w = $wr.R - $wr.L
    $h = $wr.B - $wr.T
    $bitmap = [Drawing.Bitmap]::new($w, $h)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try {
        [void][RustShellSelectionNative]::PrintWindow($Handle, $dc, 2)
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
    method = 'physical mouse drag; Ctrl+C with selection; Ctrl+C with empty selection'
    expected_text = $expectedText
    clipboard_after_drag = $null
    clipboard_after_copy = $null
    clipboard_after_double_click = $null
    clipboard_after_triple_click = $null
    copy_on_select_stayed_off = $false
    selection_copied = $false
    word_double_click_copied = $false
    line_triple_click_copied = $false
    ctrl_c_reached_shell = $false
    terminal_exit_title = $null
    stderr = ''
}
try {
    Set-Clipboard -Value $sentinel
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 50
        $process.Refresh()
    }
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell did not show its window for the selection smoke.'
    }
    $titleDeadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
    } while ($process.MainWindowTitle -notlike '*pwsh.exe*' -and [DateTime]::UtcNow -lt $titleDeadline)
    Start-Sleep -Milliseconds 700
    if (-not [RustShellSelectionNative]::Focus($process.MainWindowHandle)) {
        throw 'Could not focus the selection fixture window.'
    }
    $clientOrigin = [RustShellSelectionNative+POINT]::new()
    [void][RustShellSelectionNative]::ClientToScreen($process.MainWindowHandle, [ref]$clientOrigin)
    $dpi = [RustShellSelectionNative]::GetDpiForWindow($process.MainWindowHandle)
    $scale = [double]$dpi / 96.0
    # Default release appearance: 10 px padding, 15 px Cascadia-family cell
    # metrics at 96 DPI (approximately 13.36 x 20 px); row/col boxes chosen at
    # cell interiors so small subpixel metric changes do not move the hit cell.
    $startX = $clientOrigin.X + [int](12 * $scale)
    $startY = $clientOrigin.Y + [int](20 * $scale)
    $endX = $clientOrigin.X + [int](520 * $scale)
    $endY = $clientOrigin.Y + [int](60 * $scale)
    $result.screen_drag = "$startX,$startY -> $endX,$endY"
    $result.dpi = $dpi
    [RustShellSelectionNative]::Drag($startX, $startY, $endX, $endY)
    Save-WindowShot $process.MainWindowHandle $shotPath
    $afterDrag = Get-Clipboard -Raw
    $result.clipboard_after_drag = $afterDrag
    $result.copy_on_select_stayed_off = ($afterDrag -ceq $sentinel)
    if (-not $result.copy_on_select_stayed_off) {
        throw 'Clipboard changed immediately after drag although copy_on_select defaults to false.'
    }
    [RustShellSelectionNative]::CopySelection()
    $copyDeadline = [DateTime]::UtcNow.AddSeconds(3)
    $afterCopy = $null
    do {
        Start-Sleep -Milliseconds 50
        $afterCopy = Get-Clipboard -Raw
    } while ($afterCopy -ceq $sentinel -and [DateTime]::UtcNow -lt $copyDeadline)
    $result.clipboard_after_copy = $afterCopy
    $result.selection_copied = ((Normalize-Newlines $afterCopy) -ceq $expected)
    if (-not $result.selection_copied) {
        throw 'Clipboard after Ctrl+C did not equal the three dragged fixture rows.'
    }

    # A physical double-click selects the semantic word under the pointer. The
    # fixture's second row contains BRAVO around zero-based columns 10..14.
    $wordSentinel = 'rustshell-word-sentinel-' + [Guid]::NewGuid().ToString('N')
    Set-Clipboard -Value $wordSentinel
    $wordX = $clientOrigin.X + [int](177 * $scale)
    $wordY = $clientOrigin.Y + [int](40 * $scale)
    [RustShellSelectionNative]::DoubleClick($wordX, $wordY)
    [RustShellSelectionNative]::CopySelection()
    $wordDeadline = [DateTime]::UtcNow.AddSeconds(3)
    $wordCopy = $null
    do {
        Start-Sleep -Milliseconds 50
        $wordCopy = Get-Clipboard -Raw
    } while ($wordCopy -ceq $wordSentinel -and [DateTime]::UtcNow -lt $wordDeadline)
    $result.clipboard_after_double_click = $wordCopy
    $result.word_double_click_copied = ($wordCopy.Trim() -ceq 'BRAVO')
    if (-not $result.word_double_click_copied) {
        throw "Double-click did not select BRAVO; clipboard was: $wordCopy"
    }

    # A physical triple-click selects the complete third fixture row. Its line
    # selection may carry a trailing newline, so compare the trimmed text.
    $lineSentinel = 'rustshell-line-sentinel-' + [Guid]::NewGuid().ToString('N')
    Set-Clipboard -Value $lineSentinel
    $lineX = $clientOrigin.X + [int](180 * $scale)
    $lineY = $clientOrigin.Y + [int](60 * $scale)
    [RustShellSelectionNative]::TripleClick($lineX, $lineY)
    [RustShellSelectionNative]::CopySelection()
    $lineDeadline = [DateTime]::UtcNow.AddSeconds(3)
    $lineCopy = $null
    do {
        Start-Sleep -Milliseconds 50
        $lineCopy = Get-Clipboard -Raw
    } while ($lineCopy -ceq $lineSentinel -and [DateTime]::UtcNow -lt $lineDeadline)
    $result.clipboard_after_triple_click = $lineCopy
    $expectedLine = 'SELECTION CHARLIE 9876543210 third row'
    $result.line_triple_click_copied = (($lineCopy.Trim()) -ceq $expectedLine)
    if (-not $result.line_triple_click_copied) {
        throw "Triple-click did not select the CHARLIE row; clipboard was: $lineCopy"
    }

    # The copy cleared the selection. Ctrl+C must now be terminal input (ETX),
    # aborting the fixture's Start-Sleep and letting the child exit.
    [RustShellSelectionNative]::CtrlC()
    $exitDeadline = [DateTime]::UtcNow.AddSeconds(6)
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
    } while ((Test-Path -LiteralPath $process.Handle.ToString()) -and -not $process.HasExited -and $process.MainWindowTitle -notlike '*终端已退出*' -and [DateTime]::UtcNow -lt $exitDeadline)
    $result.terminal_exit_title = $process.MainWindowTitle
    $result.ctrl_c_reached_shell = ($process.MainWindowTitle -like '*终端已退出*')
    $result.stderr = Read-SharedText $stderrPath
    if (-not $result.ctrl_c_reached_shell) {
        throw "Ctrl+C after copying did not abort the child; title was: $($process.MainWindowTitle)"
    }
    if ($result.stderr -ne '') {
        throw "Desktop wrote stderr during a successful selection smoke: $($result.stderr)"
    }
    $result.status = 'ok'
} catch {
    if (-not $result.Contains('status')) {
        $result.status = 'error'
    }
    $result.error = $_.Exception.Message
    $result.stderr = Read-SharedText $stderrPath
} finally {
    if ($null -ne $process -and -not $process.HasExited) {
        [void][RustShellSelectionNative]::PostMessage($process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        if (-not $process.WaitForExit(3000)) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        }
    }
    if ($hasOldClipboard) {
        try { Set-Clipboard -Value $oldClipboard } catch {}
    }
}
$json = $result | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($result['status'] -ne 'ok') {
    exit 1
}
