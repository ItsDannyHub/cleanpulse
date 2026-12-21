$ErrorActionPreference = "SilentlyContinue"
$AppExe = Join-Path $env:LOCALAPPDATA "CleanPulse\app\cleanpulse.exe"

Write-Host "Removing CleanPulse scheduled task..." -ForegroundColor Cyan
Unregister-ScheduledTask -TaskName "CleanPulse" -Confirm:$false

if (Test-Path $AppExe) {
    Write-Host "Checking System Proxy recovery snapshot..." -ForegroundColor Cyan
    & $AppExe restore-proxy
}

Write-Host "CleanPulse startup task removed." -ForegroundColor Green
