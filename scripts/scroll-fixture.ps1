param(
    [string]$ReadyFile = '',
    [ValidateRange(5, 300)]
    [int]$HoldSeconds = 120
)

# A bounded foreground workload for the real-GUI scrollback smoke. The marker
# file is written only after all numbered rows have been flushed to ConPTY.
for ($line = 1; $line -le 160; $line++) {
    [Console]::Out.WriteLine(('SCROLL_LINE_{0:D3} alpha beta gamma delta epsilon zeta eta theta' -f $line))
}
[Console]::Out.Flush()
Start-Sleep -Milliseconds 800
if ($ReadyFile -ne '') {
    [IO.File]::WriteAllText($ReadyFile, 'ready', [Text.UTF8Encoding]::new($false))
}
Start-Sleep -Seconds $HoldSeconds
