$esc = [char]27
[Console]::WriteLine("Theme role reset sample - semantic ANSI cells stay on screen.")
[Console]::WriteLine("Default foreground: The quick brown fox / 0123456789.")
[Console]::WriteLine()
foreach ($code in 41..46) { [Console]::Write($esc + "[" + $code + "m                " + $esc + "[0m  ") }
[Console]::WriteLine()
[Console]::WriteLine()
Start-Sleep -Seconds 600
