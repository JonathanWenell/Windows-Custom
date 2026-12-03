@echo off
cd /d "%~dp0"
if exist "Start-Notch.ps1" (
  start "" powershell.exe -NoProfile -WindowStyle Hidden -File "%~dp0Start-Notch.ps1"
) else (
  echo Build the Rust app first with Build-Rust.ps1, or open the packaged Notch.exe.
  pause
)
