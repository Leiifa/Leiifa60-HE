@echo off
title madctl OBS Telemetry Overlay
cd /d "%~dp0"
set "MADCTL="
if exist "%~dp0madctl.exe" (
    set "MADCTL=%~dp0madctl.exe"
) else if exist "%~dp0target\release\madctl.exe" (
    set "MADCTL=%~dp0target\release\madctl.exe"
) else if exist "%~dp0target\debug\madctl.exe" (
    set "MADCTL=%~dp0target\debug\madctl.exe"
) else (
    echo Error: madctl.exe not found in "%~dp0", target\release, or target\debug.
    echo Build it first with: cargo build --release --bin madctl
    echo.
    pause
    exit /b 1
)
"%MADCTL%" overlay %*
if errorlevel 1 (
    echo.
    pause
)
