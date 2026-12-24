param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\rustshell-gpui.exe'),
    [string]$ResultDirectory = (Join-Path $PSScriptRoot '..\target\command-library-smoke')
)

# Real desktop regression for the command library and its titlebar trigger. Every launched
# process is owned by this run and receives an isolated --config directory.
# The harness uses native input and screenshots; it does not inject terminal
# bytes or edit the command file on behalf of the application.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$exe = (Resolve-Path -LiteralPath $Executable).Path
$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$outDir = [IO.Path]::GetFullPath($ResultDirectory)
if (Test-Path -LiteralPath $outDir) {
    throw "ResultDirectory already exists; choose a new directory for each run: $outDir"
}
New-Item -ItemType Directory -Path $outDir | Out-Null
$configPath = Join-Path $outDir 'config.toml'
$libraryPath = Join-Path $outDir 'commands.json'
$ackPath = Join-Path $outDir 'probe-ack.txt'
$reportPath = Join-Path $outDir 'result.json'
$startedAt = [DateTime]::UtcNow.ToString('o')
$script:proc = $null
$script:stderrPath = ''
$script:stdoutPath = ''
$script:checks = [Collections.Generic.List[object]]::new()
$script:screenshots = [Collections.Generic.List[object]]::new()
$failure = $null

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class RustShellLibraryNative
{
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)] struct INPUTUNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public INPUTUNION u; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hWnd, IntPtr insertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extraInfo);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    const uint KEYUP = 2;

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
        if (SendInput(1, new INPUT[] { item }, Marshal.SizeOf(typeof(INPUT))) != 1)
            throw new Exception("SendInput failed, error=" + Marshal.GetLastWin32Error());
        Thread.Sleep(75);
    }

    public static void TapEnter()
    {
        SendOne(Key(0x0D, 0));
        SendOne(Key(0x0D, KEYUP));
    }

    public static void Paste()
    {
        SendOne(Key(0x11, 0));
        try
        {
            SendOne(Key(0x56, 0));
            SendOne(Key(0x56, KEYUP));
        }
        finally
        {
            SendOne(Key(0x11, KEYUP));
        }
    }

    public static RECT Bounds(IntPtr hWnd)
    {
        RECT rect;
        if (!GetWindowRect(hWnd, out rect)) throw new Exception("GetWindowRect failed.");
        return rect;
    }

    public static bool Focus(IntPtr hWnd)
    {
        for (int attempt = 0; attempt < 10; ++attempt)
        {
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(180);
                if (GetForegroundWindow() == hWnd) return true;
            }
            ShowWindow(hWnd, 9);
            Thread.Sleep(140);
            SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x13);
            SetForegroundWindow(hWnd);
            Thread.Sleep(180);
            if (GetForegroundWindow() == hWnd)
            {
                Thread.Sleep(180);
                if (GetForegroundWindow() == hWnd) return true;
            }
            RECT rect;
            if (GetWindowRect(hWnd, out rect))
            {
                SetCursorPos(rect.L + 180, rect.T + 16);
                Thread.Sleep(55);
                mouse_event(2, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(45);
                mouse_event(4, 0, 0, 0, UIntPtr.Zero);
                Thread.Sleep(180);
            }
        }
        return GetForegroundWindow() == hWnd;
    }

    public static void ClickLocal(IntPtr hWnd, int localX, int localY)
    {
        RECT rect = Bounds(hWnd);
        int x = rect.L + localX, y = rect.T + localY;
        if (!SetCursorPos(x - 16, y - 4) || !SetCursorPos(x - 8, y - 2) || !SetCursorPos(x, y))
            throw new Exception("SetCursorPos failed for a relative click.");
        Thread.Sleep(180);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(85);
        mouse_event(4, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(230);
    }

    public static void MoveLocal(IntPtr hWnd, int localX, int localY)
    {
        RECT rect = Bounds(hWnd);
        if (!SetCursorPos(rect.L + localX, rect.T + localY))
            throw new Exception("SetCursorPos failed for a relative move.");
    }

    public static bool Capture(IntPtr hWnd, int width, int height, IntPtr hdc)
    {
        return PrintWindow(hWnd, hdc, 2);
    }
}
'@

function Read-SharedText([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
    try {
        $reader = [IO.StreamReader]::new($stream, $utf8, $true)
        try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}

function Wait-Check([int]$TimeoutMs, [scriptblock]$Condition) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    do {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 100
    } while ($watch.ElapsedMilliseconds -lt $TimeoutMs)
    return [bool](& $Condition)
}

function Require([string]$Name, [bool]$Value, [string]$Detail = '') {
    $script:checks.Add([ordered]@{ name = $Name; passed = $Value; detail = $Detail })
    if (-not $Value) { throw "Check failed: $Name $Detail" }
}

function Get-OwnedApp {
    if ($null -eq $script:proc) { throw 'No application has been launched.' }
    $script:proc.Refresh()
    if ($script:proc.HasExited) { throw "Owned process exited unexpectedly with code $($script:proc.ExitCode)." }
    return $script:proc
}

function Get-Trace {
    return (Read-SharedText $script:stderrPath)
}

function Wait-Trace([string]$Pattern, [int]$Minimum = 1, [int]$TimeoutMs = 9000) {
    $ok = Wait-Check $TimeoutMs { ([regex]::Matches((Get-Trace), $Pattern)).Count -ge $Minimum }
    if (-not $ok) {
        $tail = (Get-Trace)
        if ($tail.Length -gt 1800) { $tail = $tail.Substring($tail.Length - 1800) }
        throw "Trace did not reach $Minimum occurrence(s) of /$Pattern/. Tail: $tail"
    }
}

function Start-OwnedApp([string]$Label, [int]$ExpectedCount) {
    $script:stdoutPath = Join-Path $outDir "$Label-stdout.log"
    $script:stderrPath = Join-Path $outDir "$Label-stderr.log"
    $arguments = @('--config', ('"' + $configPath + '"'))
    $script:proc = Start-Process -FilePath $exe -ArgumentList $arguments -WorkingDirectory $repoRoot -PassThru -RedirectStandardOutput $script:stdoutPath -RedirectStandardError $script:stderrPath
    $opened = Wait-Check 30000 {
        $script:proc.Refresh()
        (-not $script:proc.HasExited) -and ($script:proc.MainWindowHandle -ne [IntPtr]::Zero)
    }
    if (-not $opened) { throw "Application did not expose a window for $Label." }
    Wait-Trace ("command_library loaded path=.* count=$ExpectedCount") 1 15000
    # Let ConPTY spawn the shell and paint its first prompt before exercising
    # the terminal. Library-only checks above are independent of this wait.
    Start-Sleep -Milliseconds 5000
    $app = Get-OwnedApp
    Require "$Label/window-created" ($app.MainWindowHandle -ne [IntPtr]::Zero) "pid=$($app.Id)"
    if (-not [RustShellLibraryNative]::Focus($app.MainWindowHandle)) { throw "Could not focus the owned window for $Label." }
    # Park the real pointer away from the titlebar and trigger so the idle
    # screenshot does not accidentally capture hover feedback from a prior run.
    [RustShellLibraryNative]::MoveLocal($app.MainWindowHandle, 300, 300)
    Start-Sleep -Milliseconds 300
}

function Stop-OwnedApp([string]$Label) {
    if ($null -eq $script:proc) { return }
    $app = Get-OwnedApp
    if (-not $app.CloseMainWindow()) { throw "CloseMainWindow failed for $Label." }
    if (-not $app.WaitForExit(10000)) { throw "Owned process did not exit for $Label." }
    Require "$Label/clean-exit" ($app.ExitCode -eq 0) "exit=$($app.ExitCode)"
}

function Save-Shot([string]$FileName) {
    $app = Get-OwnedApp
    if (-not [RustShellLibraryNative]::Focus($app.MainWindowHandle)) { throw "Could not focus window for $FileName." }
    Start-Sleep -Milliseconds 220
    $rect = [RustShellLibraryNative]::Bounds($app.MainWindowHandle)
    $width = $rect.R - $rect.L
    $height = $rect.B - $rect.T
    if ($width -lt 1000 -or $height -lt 650) { throw "Unexpected window size ${width}x${height} for $FileName." }
    $path = Join-Path $outDir $FileName
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        $bitmap = [Drawing.Bitmap]::new($width, $height)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        $dc = $graphics.GetHdc()
        try {
            [void][RustShellLibraryNative]::Capture($app.MainWindowHandle, $width, $height, $dc)
        } finally {
            $graphics.ReleaseHdc($dc)
            $graphics.Dispose()
        }
        $bitmap.Save($path, [Drawing.Imaging.ImageFormat]::Png)
        $bitmap.Dispose()
        if ((Get-Item -LiteralPath $path).Length -gt 10000) { break }
        Start-Sleep -Milliseconds 500
    }
    $bytes = (Get-Item -LiteralPath $path).Length
    Require "shot/$FileName" ($bytes -gt 10000) "bytes=$bytes ${width}x${height}"
    $script:screenshots.Add([ordered]@{ file = $FileName; bytes = $bytes; width = $width; height = $height; sha256 = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() })
    Write-Output "shot $FileName ${width}x${height} bytes=$bytes"
}

function Click-Local([int]$X, [int]$Y) {
    $app = Get-OwnedApp
    if (-not [RustShellLibraryNative]::Focus($app.MainWindowHandle)) { throw "Could not focus window for local click $X,$Y." }
    [RustShellLibraryNative]::ClickLocal($app.MainWindowHandle, $X, $Y)
    Start-Sleep -Milliseconds 220
}

function Paste-Draft([string]$Text) {
    $app = Get-OwnedApp
    if (-not [RustShellLibraryNative]::Focus($app.MainWindowHandle)) { throw 'Could not focus window for paste.' }
    Set-Clipboard -Value $Text
    Start-Sleep -Milliseconds 260
    [RustShellLibraryNative]::Paste()
    Start-Sleep -Milliseconds 280
}

function Press-Enter {
    $app = Get-OwnedApp
    if (-not [RustShellLibraryNative]::Focus($app.MainWindowHandle)) { throw 'Could not focus window for Enter.' }
    [RustShellLibraryNative]::TapEnter()
    Start-Sleep -Milliseconds 280
}

function Read-Library {
    Require 'library/file-exists' (Test-Path -LiteralPath $libraryPath) $libraryPath
    $document = Get-Content -Raw -Encoding UTF8 -LiteralPath $libraryPath | ConvertFrom-Json
    Require 'library/schema-version' ($document.version -eq 1) "version=$($document.version)"
    return $document
}

function Get-InspectBitmap([string]$Path) {
    return [Drawing.Bitmap]::new($Path)
}

# Locate the normal delete pill by its theme-colored horizontal borders. This
# derives the click point from the captured UI instead of assuming that a
# wrapped command always gives every card the same height.
function Find-FirstDeleteCenter([string]$ImagePath) {
    $bitmap = Get-InspectBitmap $ImagePath
    try {
        $edges = @()
        for ($y = 170; $y -lt 470; $y++) {
            $count = 0
            for ($x = 1020; $x -le 1100; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                if ($pixel.R -eq 58 -and $pixel.G -eq 58 -and $pixel.B -eq 63) { $count++ }
            }
            if ($count -ge 12) { $edges += $y }
        }
        if ($edges.Count -lt 2) { throw "Could not locate delete pill borders in $ImagePath." }
        $top = $edges[0]
        $bottom = $null
        foreach ($edge in $edges) { if ($edge -gt $top + 20) { $bottom = $edge; break } }
        if ($null -eq $bottom) { throw "Could not locate both delete pill edges in $ImagePath." }
        return @{ X = 1067; Y = [int][Math]::Round(($top + $bottom) / 2.0); top = $top; bottom = $bottom; rows = ($edges -join ',') }
    } finally { $bitmap.Dispose() }
}

function Count-RegionColor([string]$ImagePath, [int]$Left, [int]$Top, [int]$Right, [int]$Bottom, [int]$R, [int]$G, [int]$B) {
    $bitmap = Get-InspectBitmap $ImagePath
    try {
        $count = 0
        for ($y = $Top; $y -le $Bottom; $y++) {
            for ($x = $Left; $x -le $Right; $x++) {
                $pixel = $bitmap.GetPixel($x, $y)
                if ($pixel.R -eq $R -and $pixel.G -eq $G -and $pixel.B -eq $B) { $count++ }
            }
        }
        return $count
    } finally { $bitmap.Dispose() }
}

function Get-Pixel([string]$ImagePath, [int]$X, [int]$Y) {
    $bitmap = Get-InspectBitmap $ImagePath
    try {
        $pixel = $bitmap.GetPixel($X, $Y)
        return @{ R = $pixel.R; G = $pixel.G; B = $pixel.B }
    } finally { $bitmap.Dispose() }
}

try {
    $firstCommand = 'Get-Location'
    $ackCommand = "'enter-only' | Set-Content -LiteralPath '" + $ackPath.Replace("'", "''") + "' -NoNewline"

    # 1. Clean start: no command file exists until the first committed add.
    Start-OwnedApp 'first' 0
    Require 'first/missing-library-not-created' (-not (Test-Path -LiteralPath $libraryPath)) $libraryPath
    Require 'first/config-created-in-isolation' (Test-Path -LiteralPath $configPath) $configPath
    Save-Shot '01-idle.png'
    $idleShot = Join-Path $outDir '01-idle.png'
    # Logical trigger center is (1079, 99); the captured client content starts
    # at (8, 1) inside the image. The circular 34px control uses the same
    # night fill, hairline outline and white glyph as the window controls.
    $idleFill = Get-Pixel $idleShot 1097 110
    $idleOutline = Get-Pixel $idleShot 1087 83
    Require 'idle/trigger-night-fill' ($idleFill.R -eq 0 -and $idleFill.G -eq 0 -and $idleFill.B -eq 0) "rgb=$($idleFill.R),$($idleFill.G),$($idleFill.B)"
    Require 'idle/trigger-hairline-outline' ($idleOutline.R -eq 58 -and $idleOutline.G -eq 58 -and $idleOutline.B -eq 63) "rgb=$($idleOutline.R),$($idleOutline.G),$($idleOutline.B)"
    $idleOrange = Count-RegionColor $idleShot 1020 68 1118 128 254 119 21
    Require 'idle/no-legacy-orange-pill' ($idleOrange -eq 0) "orange_pixels=$idleOrange"

    # 2. Open the drawer and add two commands through real clipboard + Enter.
    $triggerX = 1087
    $triggerY = 100
    Click-Local $triggerX $triggerY
    Wait-Trace 'command_panel toggled open=true count=0 editing=true'
    Save-Shot '02-open-empty.png'
    $openShot = Join-Path $outDir '02-open-empty.png'
    $openFill = Get-Pixel $openShot 1097 110
    $openOutline = Get-Pixel $openShot 1087 83
    # Immediately after the real click the open trigger keeps the pressed
    # feedback, shared with the other chrome controls (active fill + outline).
    Require 'open/trigger-active-fill' ($openFill.R -eq 42 -and $openFill.G -eq 42 -and $openFill.B -eq 48) "rgb=$($openFill.R),$($openFill.G),$($openFill.B)"
    Require 'open/trigger-active-outline' ($openOutline.R -eq 253 -and $openOutline.G -eq 253 -and $openOutline.B -eq 253) "rgb=$($openOutline.R),$($openOutline.G),$($openOutline.B)"
    $openBright = 0
    $openBitmap = Get-InspectBitmap $openShot
    try {
        for ($y = 88; $y -le 112; $y++) {
            for ($x = 1076; $x -le 1110; $x++) {
                $pixel = $openBitmap.GetPixel($x, $y)
                if ($pixel.R -gt 180 -and $pixel.G -gt 180 -and $pixel.B -gt 180) { $openBright++ }
            }
        }
    } finally { $openBitmap.Dispose() }
    Require 'open/white-close-glyph' ($openBright -gt 100) "bright_pixels=$openBright"
    Click-Local $triggerX $triggerY
    Wait-Trace 'command_panel toggled open=false' 1 5000
    Click-Local $triggerX $triggerY
    Wait-Trace 'command_panel toggled open=true count=0 editing=true' 2 5000
    Click-Local 950 612
    Paste-Draft $firstCommand
    Wait-Trace ("command_draft pasted chars=$($firstCommand.Length) accepted=true")
    Press-Enter
    Wait-Trace 'command_library added id=1 chars=12 count=1 source=keyboard'
    $firstDocument = Read-Library
    Require 'first-add/next-id' ($firstDocument.next_id -eq 2) "next_id=$($firstDocument.next_id)"
    Require 'first-add/one-command' (@($firstDocument.commands).Count -eq 1)
    Require 'first-add/exact-command' ($firstDocument.commands[0].id -eq 1 -and $firstDocument.commands[0].command -ceq $firstCommand) "saved=$($firstDocument.commands[0].command)"
    Require 'add-never-executes' (-not (Test-Path -LiteralPath $ackPath)) 'probe-ack.txt is absent before any saved command is used'

    Paste-Draft $ackCommand
    Wait-Trace ("command_draft pasted chars=$($ackCommand.Length) accepted=true")
    Press-Enter
    Wait-Trace ("command_library added id=2 chars=$($ackCommand.Length) count=2 source=keyboard")
    $twoDocument = Read-Library
    Require 'second-add/next-id' ($twoDocument.next_id -eq 3) "next_id=$($twoDocument.next_id)"
    Require 'second-add/two-commands-in-creation-order' (@($twoDocument.commands).Count -eq 2 -and $twoDocument.commands[0].command -ceq $firstCommand -and $twoDocument.commands[1].command -ceq $ackCommand) 'id=1 then id=2'
    Save-Shot '03-added.png'

    # 3. One click fills the active PTY; no ack exists until physical Enter.
    $beforeInsert = ([regex]::Matches((Get-Trace), 'command_inserted')).Count
    Click-Local 880 202
    Wait-Trace 'command_inserted id=2 chars=.* bytes=.* bracketed=false pane=1 written=true'
    Start-Sleep -Milliseconds 800
    Require 'insert/does-not-create-ack' (-not (Test-Path -LiteralPath $ackPath)) 'waited 800 ms without Enter'
    $afterInsert = ([regex]::Matches((Get-Trace), 'command_inserted')).Count
    Require 'insert/exactly-one-write' ($afterInsert -eq ($beforeInsert + 1)) "before=$beforeInsert after=$afterInsert"
    Save-Shot '04-filled-not-executed.png'

    Press-Enter
    $executed = Wait-Check 8000 { Test-Path -LiteralPath $ackPath }
    Require 'enter/executes-filled-command' $executed $ackPath
    $ackText = [IO.File]::ReadAllText($ackPath, $utf8)
    Require 'enter/exact-output-and-no-newline' ($ackText -ceq 'enter-only') "bytes=$((Get-Item -LiteralPath $ackPath).Length) text=<$ackText>"
    $afterEnter = ([regex]::Matches((Get-Trace), 'command_inserted')).Count
    Require 'enter/does-not-repeat-insert' ($afterEnter -eq $afterInsert) "before=$afterInsert after=$afterEnter"
    Start-Sleep -Milliseconds 500
    Save-Shot '05-executed.png'
    Stop-OwnedApp 'first'

    # 4. Relaunch from the same isolated directory. Saved commands survive.
    Start-OwnedApp 'reload' 2
    $afterReload = Get-Content -Raw -Encoding UTF8 -LiteralPath $libraryPath | ConvertFrom-Json
    Require 'reload/file-unchanged' ($afterReload.next_id -eq 3 -and @($afterReload.commands).Count -eq 2 -and $afterReload.commands[1].command -ceq $ackCommand) 'two exact entries'
    Click-Local $triggerX $triggerY
    Wait-Trace 'command_panel toggled open=true count=2 editing=true'
    Save-Shot '06-reloaded.png'
    $deletePoint = Find-FirstDeleteCenter (Join-Path $outDir '06-reloaded.png')
    Write-Output "delete pill: x=$($deletePoint.X) y=$($deletePoint.Y) edges(top=$($deletePoint.top), bottom=$($deletePoint.bottom), rows=$($deletePoint.rows))"

    # 5. First click only arms deletion. A changed button color, same file hash,
    # and the event log must agree before the confirmation is clicked.
    $beforeDelete = (Get-FileHash -LiteralPath $libraryPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Click-Local $deletePoint.X $deletePoint.Y
    Wait-Trace 'command_library delete_armed id=2'
    Start-Sleep -Milliseconds 250
    $afterArm = (Get-FileHash -LiteralPath $libraryPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Require 'delete/first-click-preserves-file' ($beforeDelete -ceq $afterArm) "sha256=$afterArm"
    Require 'delete/first-click-does-not-insert' (([regex]::Matches((Get-Trace), 'command_inserted')).Count -eq 0) 'only browsing/deletion events in reloaded process'
    Save-Shot '07-delete-armed.png'
    $armedShot = Join-Path $outDir '07-delete-armed.png'
    $armedOrange = (Count-RegionColor $armedShot ($deletePoint.X - 30) ($deletePoint.top + 2) ($deletePoint.X + 26) ($deletePoint.bottom - 2) 254 119 21) + (Count-RegionColor $armedShot ($deletePoint.X - 30) ($deletePoint.top + 2) ($deletePoint.X + 26) ($deletePoint.bottom - 2) 255 147 71)
    Require 'delete/armed-button-is-orange' ($armedOrange -gt 150) "orange_or_hover_pixels_in_button=$armedOrange"

    Click-Local $deletePoint.X $deletePoint.Y
    Wait-Trace 'command_library deleted id=2 count=1'
    $remaining = Read-Library
    Require 'delete/removes-only-selected-id' (@($remaining.commands).Count -eq 1 -and $remaining.commands[0].id -eq 1 -and $remaining.commands[0].command -ceq $firstCommand) 'id=1 Get-Location remains'
    Require 'delete/monotonic-next-id' ($remaining.next_id -eq 3) "next_id=$($remaining.next_id)"
    Require 'delete/does-not-insert-or-execute' (([regex]::Matches((Get-Trace), 'command_inserted')).Count -eq 0 -and (Get-Item -LiteralPath $ackPath).Length -gt 0) 'no new insert event; prior ack is still present'
    $afterDelete = (Get-FileHash -LiteralPath $libraryPath -Algorithm SHA256).Hash.ToLowerInvariant()
    Require 'delete/second-click-replaces-file' ($afterDelete -cne $beforeDelete) "before=$beforeDelete after=$afterDelete"
    Save-Shot '08-deleted.png'
    Stop-OwnedApp 'reload'

    # 6. The deletion itself is durable as well.
    Start-OwnedApp 'after-delete' 1
    Click-Local $triggerX $triggerY
    Wait-Trace 'command_panel toggled open=true count=1 editing=true'
    $finalFile = Read-Library
    Require 'after-delete/reloads-survivor-only' (@($finalFile.commands).Count -eq 1 -and $finalFile.commands[0].id -eq 1 -and $finalFile.commands[0].command -ceq $firstCommand) 'id=1 only'
    Require 'after-delete/file-stable' ((Get-FileHash -LiteralPath $libraryPath -Algorithm SHA256).Hash.ToLowerInvariant() -ceq $afterDelete) "sha256=$afterDelete"
    Save-Shot '09-survivor-after-reload.png'
    Stop-OwnedApp 'after-delete'
} catch {
    $failure = $_.Exception.Message
} finally {
    if ($null -ne $script:proc) {
        try {
            $script:proc.Refresh()
            if (-not $script:proc.HasExited) {
                [void]$script:proc.CloseMainWindow()
                if (-not $script:proc.WaitForExit(5000)) { Stop-Process -Id $script:proc.Id -Force -ErrorAction SilentlyContinue }
            }
        } catch { }
    }
}

$report = [ordered]@{
    schema = 1
    task = 'command-library'
    status = $(if ($null -eq $failure) { 'passed' } else { 'failed' })
    started_at_utc = $startedAt
    finished_at_utc = [DateTime]::UtcNow.ToString('o')
    executable = [ordered]@{ path = $exe; bytes = (Get-Item -LiteralPath $exe).Length; sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant() }
    ps_version = $PSVersionTable.PSVersion.ToString()
    checks_passed = @($script:checks | Where-Object { $_.passed }).Count
    checks_total = $script:checks.Count
    checks = $script:checks
    screenshots = $script:screenshots
    failure = $failure
}
[IO.File]::WriteAllText($reportPath, (($report | ConvertTo-Json -Depth 10) + "`n"), $utf8)
if ($null -ne $failure) {
    [Console]::Error.WriteLine("Command library smoke FAILED: $failure")
    exit 1
}
Write-Output "Command library smoke passed: $($script:checks.Count) checks."
