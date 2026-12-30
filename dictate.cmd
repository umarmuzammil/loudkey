@echo off
rem dictate.cmd [options] - live dictation into this console, press Enter to stop.
rem   dictate.cmd
rem   dictate.cmd --context "ComfyUI;llama.cpp"
rem   dictate.cmd --beam 1 --low-cpu        fastest live mode, a little less accurate
if not exist "%~dp0bin\loudkey.exe" (
  echo bin\loudkey.exe is missing - run build.cmd first
  pause
  exit /b 1
)
"%~dp0bin\loudkey.exe" mic --lang en %*
