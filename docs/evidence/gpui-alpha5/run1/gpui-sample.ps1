[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ack = Join-Path $PSScriptRoot "space-ack.txt"
$ready = Join-Path $PSScriptRoot "space-ready.txt"
[IO.File]::WriteAllText($ready, "READY")
[Console]::WriteLine("RustShell space-key regression")
[Console]::Write("PS E:\RustShell> ")
$line = [Console]::ReadLine()
[IO.File]::WriteAllText($ack, $line, [Text.UTF8Encoding]::new($false))
[Console]::WriteLine("READBACK=[$line]")
Start-Sleep -Seconds 10
