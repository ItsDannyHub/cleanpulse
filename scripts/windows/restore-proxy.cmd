@echo off
setlocal
set "APP_EXE=%LOCALAPPDATA%\CleanPulse\app\cleanpulse.exe"
if exist "%APP_EXE%" (
    "%APP_EXE%" restore-proxy
) else (
    "%~dp0..\..\backend\target\x86_64-pc-windows-gnullvm\debug\cleanpulse.exe" restore-proxy
)
pause
