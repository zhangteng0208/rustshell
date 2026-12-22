[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$esc = [char]27
$ack = Join-Path $PSScriptRoot "gpui-input-ack.txt"
$ready = Join-Path $PSScriptRoot "alpha6-ready.txt"
[IO.File]::WriteAllText($ready, "READY")
[Console]::WriteLine("RustShell alpha.6 / clean titlebar regression")
[Console]::WriteLine("alpha beta gamma delta 0123456789")
foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m        " + $esc + "[0m  ") }
[Console]::WriteLine(); [Console]::WriteLine()
[Console]::Write("PS E:\RustShell> ")
$line = [Console]::ReadLine()
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "alpha6-received.txt"), $line, [Text.UTF8Encoding]::new($false))
if ($line -eq "gpuipass") { [IO.File]::WriteAllText($ack, $line, [Text.UTF8Encoding]::new($false)) }
Start-Sleep -Seconds 600
