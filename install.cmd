@echo off
rem TASK CODE installer wrapper for Windows.
rem Runs install.ps1 next to this file, or downloads it when run standalone.
setlocal

if exist "%~dp0install.ps1" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
  exit /b %ERRORLEVEL%
)

echo Downloading TASK CODE installer...
powershell -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; $s = Join-Path $env:TEMP 'taskcode-install.ps1'; Invoke-WebRequest -UseBasicParsing 'https://raw.githubusercontent.com/RealTask/Task-Code/main/install.ps1' -OutFile $s; & $s"
exit /b %ERRORLEVEL%
