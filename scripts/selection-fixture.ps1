param([ValidateRange(1, 3600)][int]$HoldSeconds = 900)

# Stable text for the native selection/copy smoke. The process stays alive so
# the terminal remains in its interactive state while the test drags and copies.
$ErrorActionPreference = 'Stop'
Write-Host 'SELECTION ALPHA 0123456789 first row' -ForegroundColor Cyan
Write-Host 'SELECTION BRAVO 中文 mixed second row' -ForegroundColor Green
Write-Host 'SELECTION CHARLIE 9876543210 third row' -ForegroundColor Yellow
Write-Host 'SELECTION DELTA tail row' -ForegroundColor Gray
Start-Sleep -Seconds $HoldSeconds
