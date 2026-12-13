@echo off
rem ChipCAM installer for Windows. Close SolidCraft before running this.
setlocal
set "HERE=%~dp0"
set "APP=%LOCALAPPDATA%\ChipCAM"
set "PLUGINS=%LOCALAPPDATA%\SolidCraft\plugins\chipcam"
set "STARTUP=%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup"

echo Installing ChipCAM to %APP%
if not exist "%APP%" mkdir "%APP%"

rem Stop a running ChipCAM so its program file can be replaced. SolidCraft is not touched.
tasklist /FI "IMAGENAME eq chipcam.exe" 2>nul | find /I "chipcam.exe" >nul && taskkill /IM chipcam.exe /F >nul 2>&1
if exist "%APP%\chipcam.exe" copy /Y "%APP%\chipcam.exe" "%APP%\chipcam.prev.exe" >nul
copy /Y "%HERE%chipcam.exe" "%APP%\chipcam.exe" >nul || goto :fail
copy /Y "%HERE%Launch-ChipCAM.cmd" "%APP%\Launch-ChipCAM.cmd" >nul
copy /Y "%HERE%ChipCAM-Watcher.vbs" "%APP%\ChipCAM-Watcher.vbs" >nul
copy /Y "%HERE%ChipCAM-Watcher.vbs" "%STARTUP%\ChipCAM-Watcher.vbs" >nul

rem The starter tool library is only a sample; an existing library is never replaced.
copy /Y "%HERE%chipcam-tools-starter.json" "%APP%\chipcam-tools-starter.json" >nul

echo Installing the SolidCraft plugin to %PLUGINS%
if not exist "%PLUGINS%\icons" mkdir "%PLUGINS%\icons"
copy /Y "%HERE%plugin\chipcam\plugin.json" "%PLUGINS%\plugin.json" >nul || goto :fail
copy /Y "%HERE%plugin\chipcam\chipcam.wasm" "%PLUGINS%\chipcam.wasm" >nul || goto :fail
copy /Y "%HERE%plugin\chipcam\icons\chipcam.svg" "%PLUGINS%\icons\chipcam.svg" >nul

start "" wscript.exe "%STARTUP%\ChipCAM-Watcher.vbs"
echo.
echo Done. Start SolidCraft again to load the ChipCAM button, or open http://127.0.0.1:7842 in a browser.
pause
exit /b 0
:fail
echo.
echo Install failed. If SolidCraft is open, close it and run install.cmd again.
pause
exit /b 1
