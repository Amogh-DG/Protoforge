@echo off
cd /d "%~dp0.."
if not exist "target\release\protoforge-cli.exe" (
    cargo build --release
)
echo Starting Receiver on 127.0.0.1:9001...
start "ProtoForge Receiver" cmd /k "target\release\protoforge-cli.exe receive --bind 127.0.0.1:9001 --out received --mode sr"
timeout /t 1 /nobreak >nul
echo Starting Netem Relay (Wi-Fi preset) on 127.0.0.1:9000 -> 127.0.0.1:9001...
start "ProtoForge Relay" cmd /k "target\release\protoforge-cli.exe relay --listen 127.0.0.1:9000 --target 127.0.0.1:9001 --preset wifi"
timeout /t 1 /nobreak >nul
echo Sending samples\sample_binary.bin via Selective Repeat + Reno CC...
target\release\protoforge-cli.exe send --to 127.0.0.1:9000 --file samples\sample_binary.bin --mode sr --window 12 --cc
pause
