@echo off
cd /d "%~dp0.."
if not exist "target\release\protoforge-cli.exe" (
    echo Building release binary...
    cargo build --release
)
start "" "target\release\protoforge-cli.exe" gui
