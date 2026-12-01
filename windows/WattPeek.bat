@echo off
setlocal
set "ROOT=%~dp0.."
set "EXE=%ROOT%\target\release\wattpeek.exe"

if not exist "%EXE%" (
    where cargo >nul 2>nul
    if errorlevel 1 (
        echo [WattPeek] Rust/Cargo not found. Install from https://rustup.rs/
        pause
        exit /b 1
    )
    echo [WattPeek] Building release binary...
    pushd "%ROOT%"
    cargo build --release -p wattpeek
    set "BUILD_ERR=%ERRORLEVEL%"
    popd
    if not "%BUILD_ERR%"=="0" (
        echo [WattPeek] Build failed.
        pause
        exit /b %BUILD_ERR%
    )
)

start "" "%EXE%" %*
exit /b 0
