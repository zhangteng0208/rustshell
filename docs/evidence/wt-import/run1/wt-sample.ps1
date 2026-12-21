param([string]$Marker = "LOCAL")
$esc = [char]27
[Console]::Out.Write($esc + "]0;WT-" + $Marker + " SAMPLE" + [char]7)
[Console]::Out.Flush()
[Console]::WriteLine("WT import sample marker=" + $Marker + " / 0123456789")
[Console]::WriteLine("Solid ANSI backgrounds below exercise semantic palette colors.")
foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m                " + $esc + "[0m  ") }
[Console]::WriteLine()
Start-Sleep -Seconds 600
