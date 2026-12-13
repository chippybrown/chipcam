@echo off
rem ChipCAM launcher. Drag any .sc file onto this (or the Desktop shortcut) to open it; no argument opens ChipCAM in watch mode.
rem Runs in watch mode, so SolidCraft's "ChipCAM" button keeps working while it is open.
setlocal
set "APP=%LOCALAPPDATA%\ChipCAM"
if exist "%ProgramFiles%\SolidCraft\solidcraft-cli.exe" set "SOLIDCRAFT_CLI=%ProgramFiles%\SolidCraft\solidcraft-cli.exe"
rem Restart so a new file always loads (ChipCAM only holds one design at a time).
taskkill /IM chipcam.exe /F >nul 2>&1
timeout /t 1 /nobreak >nul
if "%~1"=="" (
  start "ChipCAM" /min "%APP%\chipcam.exe" --watch
) else (
  start "ChipCAM" /min "%APP%\chipcam.exe" "%~1" --watch
)
