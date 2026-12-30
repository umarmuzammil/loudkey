@echo off
rem build.cmd - cargo build --release, then refresh bin\loudkey.exe
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cargo build --release
if errorlevel 1 exit /b 1
if not exist "%~dp0bin" mkdir "%~dp0bin"
copy /y target\release\loudkey.exe "%~dp0bin\loudkey.exe" >nul
echo built: %~dp0bin\loudkey.exe
"%~dp0bin\loudkey.exe" help >nul && echo ok
