@echo off
rem TopoCraft launcher. Double-click to pick, or: run.bat desktop | web | build
setlocal
title TopoCraft
cd /d "%~dp0"

set "mode=%~1"
if not "%mode%"=="" shift
if "%mode%"=="" (
  echo.
  echo   TopoCraft
  echo.
  echo   1  Desktop app
  echo   2  Web app in your browser
  echo   3  Build release packages ^(Windows, web, Android^)
  echo.
  choice /c 123 /n /m "  Pick 1, 2 or 3: "
  if errorlevel 3 (set "mode=build") else if errorlevel 2 (set "mode=web") else (set "mode=desktop")
)

if /i "%mode%"=="desktop" goto desktop
if /i "%mode%"=="web" goto web
if /i "%mode%"=="build" goto build
echo Unknown choice "%mode%". Use: run.bat desktop ^| web ^| build
exit /b 1

:desktop
rem with Rust installed, build (first time takes a few minutes) and run the latest code
where cargo >nul 2>&1 && (
  pushd app
  cargo run --release -- %1 %2 %3 %4
  popd
  exit /b
)
if exist "app\target\release\topocraft.exe" (
  start "" "app\target\release\topocraft.exe" %1 %2 %3 %4
  exit /b
)
echo Rust is not installed, so TopoCraft can't be built here.
echo Get Rust from https://rustup.rs or download the Windows build from the Releases page.
pause
exit /b 1

:web
where python >nul 2>&1 || (
  echo Python is needed to serve the web app locally: https://www.python.org/downloads/
  pause
  exit /b 1
)
echo Serving docs\ at http://localhost:8000/  ^(close this window to stop^)
start "" "http://localhost:8000/"
python -m http.server 8000 --bind 127.0.0.1 --directory docs
exit /b

:build
where bash >nul 2>&1 || (
  echo Building needs Git Bash: https://git-scm.com/download/win
  pause
  exit /b 1
)
bash release.sh
pause
exit /b
