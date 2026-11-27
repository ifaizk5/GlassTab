@echo off
rem Builds GlassTab if the source changed, starts it, and closes this window.
rem GlassTab then lives in the system tray (the blue dot); quit it from there.
cd /d "%~dp0"
echo Building GlassTab (the first build takes a few minutes, later ones a few seconds)...
cargo build --release
if errorlevel 1 (
    echo.
    echo Build failed - see the error above.
    pause
    exit /b 1
)
start "" "target\release\glasstab.exe"
