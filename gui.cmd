@echo off
rem LoudKey GUI launcher. Hides the launcher console; the LoudKey window and tray icon are what you see.
setlocal
set HERE=%~dp0
start "" powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%HERE%gui.ps1" %*
