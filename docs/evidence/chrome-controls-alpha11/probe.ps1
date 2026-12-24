param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [Parameter(Mandatory=$true)][string]$OutDir,
    [switch]$Hover,
    [switch]$Interact
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class A11Native
{
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT point);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 12; ++attempt)
        {
            if (GetForegroundWindow() == hWnd) { Thread.Sleep(200); return true; }
            ShowWindow(hWnd, 9);
            Thread.Sleep(120);
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x13);
            SetForegroundWindow(hWnd);
            Thread.Sleep(200);
        }
        return GetForegroundWindow() == hWnd;
    }
    public static POINT ClientOrigin(IntPtr hWnd)
    {
        POINT point = new POINT();
        if (!ClientToScreen(hWnd, ref point)) throw new Exception("ClientToScreen failed.");
        return point;
    }
    public static RECT ClientRect(IntPtr hWnd)
    {
        RECT rect;
        if (!GetClientRect(hWnd, out rect)) throw new Exception("GetClientRect failed.");
        return rect;
    }
    public static void Move(IntPtr hWnd, int localX, int localY)
    {
        POINT origin = ClientOrigin(hWnd);
        SetCursorPos(origin.X + localX - 8, origin.Y + localY - 3);
        SetCursorPos(origin.X + localX, origin.Y + localY);
    }
    public static RECT Bounds(IntPtr hWnd)
    {
        RECT rect;
        if (!GetWindowRect(hWnd, out rect)) throw new Exception("GetWindowRect failed.");
        return rect;
    }
}
'@
if (Test-Path -LiteralPath $OutDir) { Remove-Item -LiteralPath $OutDir -Recurse -Force }
New-Item -ItemType Directory -Path $OutDir | Out-Null
$exe = (Resolve-Path -LiteralPath $Executable).Path
$config = Join-Path $OutDir 'config.toml'
$stdout = Join-Path $OutDir 'stdout.log'
$stderr = Join-Path $OutDir 'stderr.log'
$proc = Start-Process -FilePath $exe -ArgumentList @('--config', ('"' + $config + '"')) -WorkingDirectory (Split-Path -Parent $OutDir) -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
$ok = $false
for ($i = 0; $i -lt 100; $i++) {
    Start-Sleep -Milliseconds 300
    $proc.Refresh()
    if ($proc.HasExited) { break }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero) { $ok = $true; break }
}
if (-not $ok) { throw 'window did not open' }
Start-Sleep -Milliseconds 4500
$hwnd = $proc.MainWindowHandle
if (-not [A11Native]::Focus($hwnd)) { throw 'could not focus owned window' }
$rect = [A11Native]::Bounds($hwnd)
$w = $rect.R - $rect.L
$h = $rect.B - $rect.T
$origin = [A11Native]::ClientOrigin($hwnd)
$client = [A11Native]::ClientRect($hwnd)
"pid=$($proc.Id) bounds=$($rect.L),$($rect.T) size=${w}x${h} client=$($client.R)x$($client.B) origin=$($origin.X),$($origin.Y)"
function Shot([string]$Name) {
    $r = [A11Native]::Bounds($hwnd)
    $o = [A11Native]::ClientOrigin($hwnd)
    $bw = $r.R - $r.L
    $bh = $r.B - $r.T
    $bmp = [Drawing.Bitmap]::new($bw, $bh)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc()
    try { [void][A11Native]::PrintWindow($hwnd, $dc, 2) } finally { $g.ReleaseHdc($dc); $g.Dispose() }
    $p = Join-Path $OutDir $Name
    $bmp.Save($p, [Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    "shot $Name ${bw}x${bh} clientOffset=$($o.X - $r.L),$($o.Y - $r.T)"
}
# Logical layout (CSS px) at 100% scale: title bar 64 high, right inset 24, buttons 34 wide with 8 gap.
$titleCenters = [ordered]@{ settings = 911; update = 953; minimize = 995; maximize = 1037; close = 1079 }
$trigger = @(1079, 99)
Shot '00-idle.png'
if ($Hover) {
    [void][A11Native]::Move($hwnd, 500, 400); Start-Sleep -Milliseconds 350; Shot '01-rest.png'
    $i = 2
    foreach ($name in $titleCenters.Keys) {
        [void][A11Native]::Move($hwnd, $titleCenters[$name], 32); Start-Sleep -Milliseconds 450
        Shot ("{0:d2}-hover-{1}.png" -f $i, $name); $i++
    }
    [void][A11Native]::Move($hwnd, $trigger[0], $trigger[1]); Start-Sleep -Milliseconds 450
    Shot '07-hover-command-library.png'
    # Pressed state on maximize: hold the left button, capture, then release to toggle and restore.
    [void][A11Native]::Move($hwnd, $titleCenters['maximize'], 32); Start-Sleep -Milliseconds 250
    [A11Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 220
    Shot '08-active-maximize.png'
    [A11Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700
    $r2 = [A11Native]::Bounds($hwnd); "after maximize: $($r2.R - $r2.L)x$($r2.B - $r2.T)"
    Shot '09-maximized.png'
    [A11Native]::Move($hwnd, 500, 400); Start-Sleep -Milliseconds 250
    # restore through the same button: in a maximized window its logical position is the right-side row
    $c2 = [A11Native]::ClientRect($hwnd)
    $w2 = $c2.R
    # GPUI renders at the same logical inset from the right edge.
    [void][A11Native]::Move($hwnd, $w2 - 83, 32); Start-Sleep -Milliseconds 350
    Shot '10-hover-maximize-restore.png'
    [A11Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [A11Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 800
    $r3 = [A11Native]::Bounds($hwnd); "after restore: $($r3.R - $r3.L)x$($r3.B - $r3.T)"
    [void][A11Native]::Move($hwnd, 500, 400); Start-Sleep -Milliseconds 300
    Shot '11-restored.png'
}
if ($Interact) {
    # Command library: hover, press (captures active state), release -> open drawer.
    [void][A11Native]::Move($hwnd, $trigger[0], $trigger[1]); Start-Sleep -Milliseconds 350
    [A11Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 180
    Shot '20-active-command-library.png'
    [A11Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 600
    [void][A11Native]::Move($hwnd, $trigger[0], $trigger[1]); Start-Sleep -Milliseconds 350
    Shot '21-open-drawer-hover-close.png'
    [A11Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [A11Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 600
    [void][A11Native]::Move($hwnd, 500, 400); Start-Sleep -Milliseconds 350
    Shot '22-closed-again.png'
    # Minimize button: hold to inspect :active, release to minimize, restore,
    # then measure both the just-restored hover and the moved-away resting state.
    [A11Native]::Move($hwnd, $titleCenters['minimize'], 32); Start-Sleep -Milliseconds 250
    [A11Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 220
    Shot '23-active-minimize.png'
    [A11Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700
    "after minimize: IsIconic=$([A11Native]::IsIconic($hwnd))"
    Start-Sleep -Milliseconds 500
    [void][A11Native]::Focus($hwnd)
    "after restore: bounds=$(([A11Native]::Bounds($hwnd)) | Out-String)"
    Shot '24-after-minimize-restore.png'
    [void][A11Native]::Move($hwnd, 500, 400); Start-Sleep -Milliseconds 300
    Shot '25-rested-after-minimize.png'
}
# Cleanly close our own process through its close button when asked, otherwise CloseMainWindow.
if ($Interact) {
    [A11Native]::Move($hwnd, $titleCenters['close'], 32); Start-Sleep -Milliseconds 350
    Shot '26-hover-close.png'
    [A11Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [A11Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
    "after close click: exited=$($proc.HasExited)"
} else {
    [void]$proc.CloseMainWindow()
}
if (-not $proc.HasExited) { [void]$proc.WaitForExit(6000) }
if (-not $proc.HasExited) { $proc.Kill() }
"exit=$($proc.ExitCode)"
Get-Content -LiteralPath $stderr -Tail 12 -ErrorAction SilentlyContinue
