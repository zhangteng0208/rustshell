param([string]$AckDir)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$id = [string]$PID
$enc = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText((Join-Path $AckDir "ready-$id.txt"), $id, $enc)
[Console]::WriteLine("RUSTSHELL PANE $id READY")
0..69 | ForEach-Object { [Console]::WriteLine(("ROW {0:D2}  abcdefghijklmnopqrstuvwxyz 0123456789" -f $_)) }
[Console]::Out.Flush()
[Console]::Write("pane-$id> ")
while ($null -ne ($line = [Console]::ReadLine())) {
    [IO.File]::AppendAllText((Join-Path $AckDir "ack-$id.txt"), ($line + "`n"), $enc)
    [Console]::WriteLine("ECHO[$id] $line")
    [Console]::Write("pane-$id> ")
    [Console]::Out.Flush()
}
