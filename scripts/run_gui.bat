@echo off
cd /d "%~dp0.."
cargo build --release -p protoforge-cli
if errorlevel 1 exit /b 1
start "" "target\release\protoforge-cli.exe" gui
