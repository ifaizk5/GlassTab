@echo off
rem Builds GlassTab in release mode and packages it as dist\GlassTab-Setup-<version>.exe.
rem Needs Inno Setup 6:  winget install --id JRSoftware.InnoSetup --scope user
cd /d "%~dp0"
cargo build --release --manifest-path ..\Cargo.toml || goto :failed

set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" (
    echo Inno Setup 6 was not found. Install it with:
    echo   winget install --id JRSoftware.InnoSetup --scope user
    goto :failed
)
"%ISCC%" /Q glasstab.iss || goto :failed
echo Installer written to %~dp0..\dist
exit /b 0

:failed
pause
exit /b 1
