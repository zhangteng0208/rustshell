[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Write-Host "RustShell GPUI / native terminal sample"
Write-Host "abcXYZ 0123456789"
$esc = [char]27
foreach ($code in 41..46) { [Console]::Write("$esc[${code}m    $esc[0m") }
Write-Host ""
$line = [Console]::ReadLine()
if ($null -ne $line) { [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'gpui-input-ack.txt'), $line, [Text.UTF8Encoding]::new($false)) }
Start-Sleep -Seconds 600