[CmdletBinding()]
param(
    [string]$Executable = 'target\release\rustshell-desktop.exe',

    [string]$Probe = 'target\release\rustshell-pty-probe.exe',

    [string]$ResultDirectory = 'target\resize-smoke'
)

# Real-GUI window-size smoke. A raw console child records
# WINDOW_BUFFER_SIZE_EVENT records delivered through ConPTY while the driver
# shrinks, grows, maximizes, restores and then real-drags the bottom-right
# corner of the actual release RustShell window. Enter ends the child; the
# report must contain every settled size and RESIZE_OK.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [IO.Path]::IsPathRooted($ResultDirectory)) {
    $ResultDirectory = Join-Path $repoRoot $ResultDirectory
}
$ResultDirectory = [IO.Path]::GetFullPath($ResultDirectory)
New-Item -ItemType Directory -Force -Path $ResultDirectory | Out-Null
if (-not [IO.Path]::IsPathRooted($Executable)) { $Executable = Join-Path $repoRoot $Executable }
if (-not [IO.Path]::IsPathRooted($Probe)) { $Probe = Join-Path $repoRoot $Probe }
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$probePath = (Resolve-Path -LiteralPath $Probe).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$configPath = Join-Path $ResultDirectory 'resize-config.json'
$stderrPath = Join-Path $ResultDirectory 'desktop-stderr.txt'
$stdoutPath = Join-Path $ResultDirectory 'desktop-stdout.txt'
$reportPath = Join-Path $ResultDirectory 'probe-resize-report.txt'
$readyPath = "$reportPath.ready"
$resultPath = Join-Path $ResultDirectory 'resize-result.json'
$smallShotPath = Join-Path $ResultDirectory 'resize-small.png'
$largeShotPath = Join-Path $ResultDirectory 'resize-large.png'
$maxShotPath = Join-Path $ResultDirectory 'resize-maximized.png'
$restoredShotPath = Join-Path $ResultDirectory 'resize-restored.png'
$draggedShotPath = Join-Path $ResultDirectory 'resize-dragged.png'
foreach ($path in @($configPath, $stderrPath, $stdoutPath, $reportPath, $readyPath, $resultPath, $smallShotPath, $largeShotPath, $maxShotPath, $restoredShotPath, $draggedShotPath)) {
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force
    }
}
$config = [ordered]@{
    version = 1
    default_profile = 'resize'
    auto_discover_profiles = $false
    profiles = @(
        [ordered]@{
            id = 'resize'
            name = 'Resize Event Probe'
            program = $probePath
            args = @('resize', $reportPath)
            cwd = $repoRoot
            env = @{}
        }
    )
} | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($configPath, $config, $utf8)

if (-not ('RustShellResizeNative' -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;

public static class RustShellResizeNative
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int L, T, R, B; }

    [DllImport("user32.dll")]
    static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr hWnd, int command);

    [DllImport("user32.dll")]
    static extern bool IsZoomed(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern uint GetDpiForWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    static extern void keybd_event(byte virtualKey, byte scanCode, uint flags, UIntPtr extraInfo);

    [DllImport("user32.dll", SetLastError = true)]
    static extern bool SetCursorPos(int x, int y);

    [DllImport("user32.dll")]
    static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);

    [DllImport("user32.dll", SetLastError = true)]
    static extern bool MoveWindow(IntPtr hWnd, int x, int y, int width, int height, bool repaint);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);

    [DllImport("user32.dll")]
    static extern int GetSystemMetrics(int index);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr hWnd, uint message, IntPtr wParam, IntPtr lParam);

    public static int ScreenWidth() { return GetSystemMetrics(0); }
    public static int ScreenHeight() { return GetSystemMetrics(1); }
    public static int WindowDpi(IntPtr hWnd) { return (int)GetDpiForWindow(hWnd); }

    static int[] Snapshot(IntPtr hWnd, string operation)
    {
        RECT r;
        if (!GetWindowRect(hWnd, out r)) throw new Exception("GetWindowRect after " + operation + " failed");
        return new int[] { r.L, r.T, r.R - r.L, r.B - r.T };
    }

    public static int[] Maximize(IntPtr hWnd)
    {
        ShowWindow(hWnd, 3);
        Thread.Sleep(260);
        if (!IsZoomed(hWnd)) throw new Exception("Window did not enter the maximized state");
        return Snapshot(hWnd, "ShowWindow(SW_MAXIMIZE)");
    }

    public static int[] Restore(IntPtr hWnd)
    {
        if (!ShowWindow(hWnd, 9)) throw new Exception("ShowWindow(SW_RESTORE) returned false");
        Thread.Sleep(260);
        if (IsZoomed(hWnd)) throw new Exception("Window remained maximized after ShowWindow(SW_RESTORE)");
        return Snapshot(hWnd, "ShowWindow(SW_RESTORE)");
    }

    public static int[] DragBottomRightCorner(IntPtr hWnd, int deltaX, int deltaY)
    {
        if (!Focus(hWnd)) throw new Exception("Could not focus the window before dragging its corner");
        RECT before;
        if (!GetWindowRect(hWnd, out before)) throw new Exception("GetWindowRect before corner drag failed");
        // Stay inside the resize frame's hit-test band rather than on the
        // outermost DWM shadow pixel.
        int startX = before.R - 7;
        int startY = before.B - 7;
        int endX = startX + deltaX;
        int endY = startY + deltaY;
        if (!SetCursorPos(startX, startY)) throw new Exception("SetCursorPos before corner drag failed");
        Thread.Sleep(140);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(90);
        for (int step = 1; step <= 16; step++)
        {
            if (!SetCursorPos(startX + deltaX * step / 16, startY + deltaY * step / 16)) {
                mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
                throw new Exception("SetCursorPos failed during corner drag at step " + step);
            }
            Thread.Sleep(32);
        }
        Thread.Sleep(120);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(340);
        return Snapshot(hWnd, "bottom-right corner drag");
    }

    public static int[] RestoreAndGetRect(IntPtr hWnd)
    {
        ShowWindow(hWnd, 9);
        Thread.Sleep(180);
        RECT r;
        if (!GetWindowRect(hWnd, out r)) throw new Exception("GetWindowRect failed");
        return new int[] { r.L, r.T, r.R - r.L, r.B - r.T };
    }

    public static int[] Move(IntPtr hWnd, int x, int y, int width, int height)
    {
        if (!MoveWindow(hWnd, x, y, width, height, true)) throw new Exception("MoveWindow failed");
        Thread.Sleep(180);
        RECT r;
        if (!GetWindowRect(hWnd, out r)) throw new Exception("GetWindowRect after MoveWindow failed");
        return new int[] { r.L, r.T, r.R - r.L, r.B - r.T };
    }

    public static bool Focus(IntPtr hWnd)
    {
        if (GetForegroundWindow() == hWnd) return true;
        ShowWindow(hWnd, 9);
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
        SetForegroundWindow(hWnd);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        Thread.Sleep(260);
        return GetForegroundWindow() == hWnd;
    }

    public static void Enter()
    {
        keybd_event(0x0D, 0x1C, 0, UIntPtr.Zero);
        Thread.Sleep(70);
        keybd_event(0x0D, 0x1C, 2, UIntPtr.Zero);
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
    $wr = [RustShellResizeNative+RECT]::new()
    if (-not [RustShellResizeNative]::GetWindowRect($Handle, [ref]$wr)) { throw 'GetWindowRect failed for screenshot.' }
    $bitmap = [Drawing.Bitmap]::new($wr.R - $wr.L, $wr.B - $wr.T)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $dc = $graphics.GetHdc()
    try {
        [void][RustShellResizeNative]::PrintWindow($Handle, $dc, 2)
    } finally {
        $graphics.ReleaseHdc($dc)
        $graphics.Dispose()
    }
    $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

function ConvertFrom-ProbeReport([string]$Text) {
    $lines = @($Text -split "`r?`n" | Where-Object { $_ -ne '' })
    $initial = $null
    $changes = @()
    $ok = $null
    foreach ($line in $lines) {
        if ($line -match '^INIT cols=(\d+) rows=(\d+)$') {
            $initial = [pscustomobject]@{ cols = [int]$Matches[1]; rows = [int]$Matches[2] }
        } elseif ($line -match '^CHANGE seq=(\d+) cols=(\d+) rows=(\d+)$') {
            $changes += [pscustomobject]@{ seq = [int]$Matches[1]; cols = [int]$Matches[2]; rows = [int]$Matches[3] }
        } elseif ($line -match '^RESIZE_OK changes=(\d+) final_cols=(\d+) final_rows=(\d+)$') {
            $ok = [pscustomobject]@{ changes = [int]$Matches[1]; final_cols = [int]$Matches[2]; final_rows = [int]$Matches[3] }
        }
    }
    return @{ lines = $lines; initial = $initial; changes = $changes; ok = $ok }
}

function Wait-ForChange([int]$MinimumChanges) {
    $deadline = [DateTime]::UtcNow.AddSeconds(7)
    $lastCount = -1
    $stableSince = $null
    do {
        Start-Sleep -Milliseconds 90
        $parsed = ConvertFrom-ProbeReport (Read-SharedText $reportPath)
        $process.Refresh()
        if ($null -ne $parsed.ok -or $process.HasExited) { break }
        if ($parsed.changes.Count -ge $MinimumChanges -and $parsed.changes.Count -ne $lastCount) {
            $lastCount = $parsed.changes.Count
            $stableSince = [DateTime]::UtcNow
        }
        if ($null -ne $stableSince -and ([DateTime]::UtcNow - $stableSince).TotalMilliseconds -ge 480) {
            break
        }
    } while ([DateTime]::UtcNow -lt $deadline)
    return $parsed
}

$process = $null
$result = [ordered]@{
    timestamp = (Get-Date).ToString('o')
    method = 'MoveWindow + ShowWindow(SW_MAXIMIZE/SW_RESTORE) + real bottom-right corner drag on release RustShell + ConPTY WINDOW_BUFFER_SIZE_EVENT probe'
    status = 'running'
    dpi = 0
    screen = $null
    initial_window_rect = $null
    small_window_rect = $null
    large_window_rect = $null
    maximized_window_rect = $null
    restored_window_rect = $null
    dragged_window_rect = $null
    probe_initial = $null
    probe_changes = @()
    probe_final = $null
    maximized_probe_size = $null
    restored_probe_size = $null
    dragged_probe_size = $null
    probe_lines = @()
    stderr = ''
}
try {
    $process = Start-Process -FilePath $executablePath -ArgumentList @(
        '--config', ('"' + $configPath + '"')
    ) -PassThru -RedirectStandardError $stderrPath -RedirectStandardOutput $stdoutPath
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while ($process.MainWindowHandle -eq [IntPtr]::Zero -and -not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 60
        $process.Refresh()
    }
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) {
        throw 'RustShell did not show its window for the resize smoke.'
    }
    $readyDeadline = [DateTime]::UtcNow.AddSeconds(12)
    while (-not (Test-Path -LiteralPath $readyPath) -and -not $process.HasExited -and [DateTime]::UtcNow -lt $readyDeadline) {
        Start-Sleep -Milliseconds 80
        $process.Refresh()
    }
    if (-not (Test-Path -LiteralPath $readyPath)) {
        throw "Resize probe did not become ready; title=$($process.MainWindowTitle)"
    }
    $handle = $process.MainWindowHandle
    $screenW = [RustShellResizeNative]::ScreenWidth()
    $screenH = [RustShellResizeNative]::ScreenHeight()
    $result.screen = @{ width = $screenW; height = $screenH }
    $original = [RustShellResizeNative]::RestoreAndGetRect($handle)
    $result.dpi = [RustShellResizeNative]::WindowDpi($handle)
    $result.initial_window_rect = @{ x = $original[0]; y = $original[1]; width = $original[2]; height = $original[3] }
    $smallW = [Math]::Max(600, [Math]::Min($screenW - 40, $original[2] - 200))
    $smallH = [Math]::Max(380, [Math]::Min($screenH - 80, $original[3] - 140))
    $largeW = [Math]::Min($screenW - 40, [Math]::Max($original[2] + 120, $smallW + 140))
    $largeH = [Math]::Min($screenH - 80, [Math]::Max($original[3] + 80, $smallH + 110))
    $smallX = [Math]::Max(0, [Math]::Min($original[0], $screenW - $smallW))
    $smallY = [Math]::Max(0, [Math]::Min($original[1], $screenH - $smallH))
    $largeX = [Math]::Max(0, [Math]::Min($original[0], $screenW - $largeW))
    $largeY = [Math]::Max(0, [Math]::Min($original[1], $screenH - $largeH))

    $moved = [RustShellResizeNative]::Move($handle, $smallX, $smallY, $smallW, $smallH)
    $result.small_window_rect = @{ x = $moved[0]; y = $moved[1]; width = $moved[2]; height = $moved[3] }
    $first = Wait-ForChange 1
    if ($null -ne $first.ok -or $process.HasExited) { throw 'Probe exited while resizing smaller.' }
    if ($first.changes.Count -lt 1) { throw "No ConPTY resize event arrived after shrinking; report=$($first.lines -join ' | ')" }
    Start-Sleep -Milliseconds 320
    Save-WindowShot $handle $smallShotPath

    $smallCount = $first.changes.Count
    $moved = [RustShellResizeNative]::Move($handle, $largeX, $largeY, $largeW, $largeH)
    $result.large_window_rect = @{ x = $moved[0]; y = $moved[1]; width = $moved[2]; height = $moved[3] }
    $second = Wait-ForChange ($smallCount + 1)
    if ($null -ne $second.ok -or $process.HasExited) { throw 'Probe exited while resizing larger.' }
    if ($second.changes.Count -lt $smallCount + 1) { throw "No ConPTY resize event arrived after growing; report=$($second.lines -join ' | ')" }
    Start-Sleep -Milliseconds 360
    Save-WindowShot $handle $largeShotPath
    $largeCount = $second.changes.Count
    $largeProbe = $second.changes[$largeCount - 1]

    $maximized = [RustShellResizeNative]::Maximize($handle)
    $result.maximized_window_rect = @{ x = $maximized[0]; y = $maximized[1]; width = $maximized[2]; height = $maximized[3] }
    $third = Wait-ForChange ($largeCount + 1)
    if ($null -ne $third.ok -or $process.HasExited) { throw 'Probe exited while maximizing.' }
    if ($third.changes.Count -lt $largeCount + 1) { throw "No ConPTY resize event arrived after maximizing; report=$($third.lines -join ' | ')" }
    Start-Sleep -Milliseconds 320
    Save-WindowShot $handle $maxShotPath
    $maxCount = $third.changes.Count
    $maxProbe = $third.changes[$maxCount - 1]
    if ($maxProbe.cols -le $largeProbe.cols -and $maxProbe.rows -le $largeProbe.rows) {
        throw "Maximized grid did not grow beyond the restored large grid: before=$($largeProbe.cols)x$($largeProbe.rows), after=$($maxProbe.cols)x$($maxProbe.rows)."
    }

    $restored = [RustShellResizeNative]::Restore($handle)
    $result.restored_window_rect = @{ x = $restored[0]; y = $restored[1]; width = $restored[2]; height = $restored[3] }
    $fourth = Wait-ForChange ($maxCount + 1)
    if ($null -ne $fourth.ok -or $process.HasExited) { throw 'Probe exited while restoring from maximized.' }
    if ($fourth.changes.Count -lt $maxCount + 1) { throw "No ConPTY resize event arrived after restoring; report=$($fourth.lines -join ' | ')" }
    Start-Sleep -Milliseconds 320
    Save-WindowShot $handle $restoredShotPath
    $restoredProbe = $fourth.changes[$fourth.changes.Count - 1]
    if ($restoredProbe.cols -ne $largeProbe.cols -or $restoredProbe.rows -ne $largeProbe.rows) {
        throw "Restored grid did not return to the pre-maximize size: before=$($largeProbe.cols)x$($largeProbe.rows), after=$($restoredProbe.cols)x$($restoredProbe.rows)."
    }
    $result.maximized_probe_size = $maxProbe
    $result.restored_probe_size = $restoredProbe

    $dragged = [RustShellResizeNative]::DragBottomRightCorner($handle, -150, -84)
    $result.dragged_window_rect = @{ x = $dragged[0]; y = $dragged[1]; width = $dragged[2]; height = $dragged[3] }
    if ($dragged[2] -ge $restored[2] - 20 -or $dragged[3] -ge $restored[3] - 20) {
        throw "Real corner drag did not resize the window inward as expected: restored=$($restored[2])x$($restored[3]), after=$($dragged[2])x$($dragged[3])."
    }
    $restoredCount = $fourth.changes.Count
    $fifth = Wait-ForChange ($restoredCount + 1)
    if ($null -ne $fifth.ok -or $process.HasExited) { throw 'Probe exited during real corner drag.' }
    if ($fifth.changes.Count -lt $restoredCount + 1) { throw "No ConPTY resize event arrived after real corner drag; report=$($fifth.lines -join ' | ')" }
    Start-Sleep -Milliseconds 320
    Save-WindowShot $handle $draggedShotPath
    $draggedProbe = $fifth.changes[$fifth.changes.Count - 1]
    if ($draggedProbe.cols -ge $restoredProbe.cols -or $draggedProbe.rows -ge $restoredProbe.rows) {
        throw "Real corner drag did not shrink the terminal grid on both axes: before=$($restoredProbe.cols)x$($restoredProbe.rows), after=$($draggedProbe.cols)x$($draggedProbe.rows)."
    }
    $result.dragged_probe_size = $draggedProbe

    if (-not [RustShellResizeNative]::Focus($handle)) { throw 'Could not focus the resize probe window.' }
    Start-Sleep -Milliseconds 200
    [RustShellResizeNative]::Enter()
    $finishDeadline = [DateTime]::UtcNow.AddSeconds(5)
    do {
        Start-Sleep -Milliseconds 90
        $final = ConvertFrom-ProbeReport (Read-SharedText $reportPath)
        $process.Refresh()
    } while ($null -eq $final.ok -and -not $process.HasExited -and [DateTime]::UtcNow -lt $finishDeadline)
    if ($null -eq $final.ok) { throw "Probe did not receive the terminating Enter; report=$($final.lines -join ' | ')" }
    $result.probe_initial = $final.initial
    $result.probe_changes = $final.changes
    $result.probe_final = $final.ok
    $result.probe_lines = $final.lines
    if ($null -eq $final.initial) { throw 'Probe report has no INIT line.' }
    if ($final.ok.changes -ne $final.changes.Count -or $final.ok.changes -lt 2) {
        throw "Unexpected resize event count: marker=$($final.ok.changes), lines=$($final.changes.Count)."
    }
    $allSizes = @($final.initial) + @($final.changes)
    $cols = @($allSizes | ForEach-Object { $_.cols })
    $rows = @($allSizes | ForEach-Object { $_.rows })
    $uniqueCols = @($cols | Sort-Object -Unique)
    $uniqueRows = @($rows | Sort-Object -Unique)
    if ($uniqueCols.Count -lt 2 -or $uniqueRows.Count -lt 2) {
        throw "Grid dimensions did not change on both axes: cols=$($cols -join ','), rows=$($rows -join ',')."
    }
    if (($cols | Measure-Object -Maximum).Maximum -le ($cols | Measure-Object -Minimum).Minimum -or
        ($rows | Measure-Object -Maximum).Maximum -le ($rows | Measure-Object -Minimum).Minimum) {
        throw 'Resize events did not contain both a shrink and a grow direction.'
    }
    $last = $final.changes[$final.changes.Count - 1]
    if ($last.cols -ne $final.ok.final_cols -or $last.rows -ne $final.ok.final_rows) {
        throw 'Probe OK marker does not match the final recorded size.'
    }
    $result.checks = [ordered]@{
        initial_size_recorded = $true
        shrink_and_grow_events = $true
        columns_changed = $true
        rows_changed = $true
        unique_grid_sizes = @($allSizes | ForEach-Object { "$($_.cols)x$($_.rows)" } | Sort-Object -Unique).Count
        maximize_events = $true
        maximized_grid_grew = $true
        restore_events = $true
        restored_grid_matches_pre_maximize = $true
        real_corner_drag_events = $true
        real_corner_drag_shrank_grid = $true
        final_enter_delivered = $true
    }
    $result.stderr = Read-SharedText $stderrPath
    if ($result.stderr -ne '') { throw "Desktop wrote stderr during resize smoke: $($result.stderr)" }
    $result.status = 'ok'
} catch {
    $result.status = 'error'
    $result.error = $_.Exception.Message
    $result.stderr = Read-SharedText $stderrPath
    $partial = Read-SharedText $reportPath
    if ($partial) { $result.probe_lines = @($partial -split "`r?`n") }
} finally {
    if ($null -ne $process -and -not $process.HasExited) {
        [void][RustShellResizeNative]::PostMessage($process.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        if (-not $process.WaitForExit(3000)) {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        }
    }
}
$json = $result | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText($resultPath, $json + [Environment]::NewLine, $utf8)
Write-Output $json
if ($result['status'] -ne 'ok') { exit 1 }
