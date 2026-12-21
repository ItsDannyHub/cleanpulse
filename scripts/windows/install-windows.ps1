param(
    [int]$DashboardPort = 17777,
    [int]$MixedPort = 10818,
    [switch]$RegisterTask,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$Root = Resolve-Path "$PSScriptRoot\..\.."
$AppDir = Join-Path $env:LOCALAPPDATA "CleanPulse\app"
$FrontendDest = Join-Path $AppDir "frontend"
$TargetTriple = "x86_64-pc-windows-gnullvm"

if (-not $SkipBuild) {
    Write-Host "[1/4] Building Vue 3 frontend via npm.cmd..." -ForegroundColor Cyan
    Push-Location "$Root\frontend"
    npm.cmd install --no-audit --no-fund
    npm.cmd run build
    Pop-Location

    Write-Host "[2/4] Building Rust backend + silent desktop launcher (release)..." -ForegroundColor Cyan
    Push-Location "$Root\backend"
    $WrapExe = "$Root\backend\tools\rustc-wrap.exe"
    if ((Test-Path "$Root\backend\tools\rustc-wrap.rs") -and -not (Test-Path $WrapExe)) {
        rustc -O -C link-self-contained=yes "$Root\backend\tools\rustc-wrap.rs" -o $WrapExe
    }
    $installedTargets = rustup target list --installed
    if ($installedTargets -contains $TargetTriple -and (Test-Path $WrapExe)) {
        $env:RUSTC_WRAPPER = $WrapExe
        cargo build --release --target $TargetTriple
        $BinDir = "$Root\backend\target\$TargetTriple\release"
    } else {
        cargo build --release
        $BinDir = "$Root\backend\target\release"
    }
    Pop-Location
} else {
    $BinDir = "$Root\backend\target\$TargetTriple\release"
}

Write-Host "[3/4] Installing into $AppDir..." -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path $FrontendDest | Out-Null
Copy-Item "$BinDir\cleanpulse.exe" "$AppDir\cleanpulse.exe" -Force
Copy-Item "$BinDir\cleanpulse-desktop.exe" "$AppDir\cleanpulse-desktop.exe" -Force
$WebView2Loader = $null
if (Test-Path "$BinDir\WebView2Loader.dll") {
    $WebView2Loader = "$BinDir\WebView2Loader.dll"
} else {
    $foundLoader = Get-ChildItem "$BinDir\build" -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -eq "x64" } |
        Select-Object -First 1
    if ($foundLoader) { $WebView2Loader = $foundLoader.FullName }
}
if ($WebView2Loader) {
    Copy-Item $WebView2Loader "$AppDir\WebView2Loader.dll" -Force
}
if (Test-Path "$Root\assets\cleanpulse.ico") {
    Copy-Item "$Root\assets\cleanpulse.ico" "$AppDir\cleanpulse.ico" -Force
}
Remove-Item "$FrontendDest\*" -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item "$Root\frontend\dist\*" $FrontendDest -Recurse -Force
Copy-Item "$Root\scripts\windows\restore-proxy.cmd" "$AppDir\restore-proxy.cmd" -Force

Write-Host "[4/4] Creating Desktop and Start Menu shortcuts (Safe Mode, no console window)..." -ForegroundColor Cyan
$WshShell = New-Object -ComObject WScript.Shell
$DesktopLnk = Join-Path ([Environment]::GetFolderPath('Desktop')) "CleanPulse.lnk"
$StartMenuLnk = Join-Path ([Environment]::GetFolderPath('Programs')) "CleanPulse.lnk"

foreach ($lnkPath in @($DesktopLnk, $StartMenuLnk)) {
    $sc = $WshShell.CreateShortcut($lnkPath)
    $sc.TargetPath = "$AppDir\cleanpulse-desktop.exe"
    $sc.Arguments = "--port $DashboardPort --mixed-port $MixedPort"
    $sc.WorkingDirectory = $AppDir
    if (Test-Path "$AppDir\cleanpulse.ico") {
        $sc.IconLocation = "$AppDir\cleanpulse.ico,0"
    }
    $sc.Description = "CleanPulse — Self-Healing Clean-IP Orchestrator (Safe Mode)"
    $sc.Save()
}

if ($RegisterTask) {
    $Action = New-ScheduledTaskAction -Execute "$AppDir\cleanpulse-desktop.exe" -Argument "--port $DashboardPort --mixed-port $MixedPort --no-browser"
    $Trigger = New-ScheduledTaskTrigger -AtLogOn
    $Settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
    Register-ScheduledTask -TaskName "CleanPulse" -Action $Action -Trigger $Trigger -Settings $Settings -Force | Out-Null
    Write-Host "Task 'CleanPulse' registered." -ForegroundColor Green
}

Write-Host ""
Write-Host "Installed! Double-click Desktop shortcut:" -ForegroundColor Green
Write-Host "  $DesktopLnk"
Write-Host "Start Menu shortcut:" -ForegroundColor Green
Write-Host "  $StartMenuLnk"
Write-Host "Emergency proxy restore:" -ForegroundColor Green
Write-Host "  $AppDir\restore-proxy.cmd"
