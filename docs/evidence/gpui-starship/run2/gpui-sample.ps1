$esc = [char]27
[Console]::WriteLine("RustShell GPUI / native terminal sample")
[Console]::WriteLine("abcdefghijklmnopqrstuvwxyz 0123456789")
[Console]::WriteLine()
foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m        " + $esc + "[0m  ") }
[Console]::WriteLine()
[Console]::WriteLine()
$ack = Join-Path $PSScriptRoot "gpui-input-ack.txt"
$line = [Console]::ReadLine()
if ($line -eq "gpuipass") { [IO.File]::WriteAllText($ack, $line) }
Start-Sleep -Seconds 600
