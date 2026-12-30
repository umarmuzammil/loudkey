@echo off
rem talk.cmd - push-to-talk dictation. Runs until you close it or press Ctrl+C.
rem Hold Right Ctrl, speak, release: the text is typed into the window that has focus.
rem   talk.cmd --clip       text goes to the clipboard only; you Ctrl+V it where you want
rem   talk.cmd --paste      it sends Ctrl+V for you (and puts your clipboard back)
rem   talk.cmd --enter      press Enter after the text (sends the chat message)
rem   talk.cmd --key f10    another hotkey: rctrl (default), ralt, rwin, caps, f1..f12, scroll
rem   talk.cmd --dry        print in this console instead of typing anywhere (safe test)
rem   talk.cmd --beep       cue sound at start and finish (off by default)
if not exist "%~dp0bin\loudkey.exe" (
  echo bin\loudkey.exe is missing - run build.cmd first
  pause
  exit /b 1
)
"%~dp0bin\loudkey.exe" talk --lang en %*
if errorlevel 1 pause
