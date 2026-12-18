@echo off
rem ============================================================
rem  Duplicate Hunter Pro - application launcher
rem  Reports which mode it starts. Never hides a failure.
rem ============================================================
setlocal
cd /d "%~dp0"

rem Rust installed per-user is not on PATH in every shell. Add it
rem only when it actually exists.
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

set "APP_RELEASE=src-tauri\target\release\duplicate-hunter-pro.exe"

rem Debug executables embed the Vite dev URL (http://localhost:1420) and show
rem a blank window when the dev server is not running. Only release builds are
rem launched directly; debug builds always go through `tauri dev`, which starts
rem Vite first.
if exist "%APP_RELEASE%" (
    echo Starting Duplicate Hunter Pro ^(release build^)...
    start "" "%APP_RELEASE%"
    exit /b 0
)

echo Starting development mode ^(Vite + Tauri^)...
where npm >nul 2>nul
if errorlevel 1 (
    echo ERROR: npm was not found in PATH. Install Node.js first: https://nodejs.org
    pause
    exit /b 1
)
where cargo >nul 2>nul
if errorlevel 1 (
    echo ERROR: cargo was not found in PATH. Install Rust first: https://rustup.rs
    pause
    exit /b 1
)

call npm run tauri dev
if errorlevel 1 (
    echo.
    echo ERROR: the development build failed. See the messages above.
    pause
    exit /b 1
)
