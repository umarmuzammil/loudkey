@echo off
rem transcribe.cmd AUDIO [options]
rem Anything ffmpeg can read (mp3, m4a, mp4, mkv, wav...) -> 16 kHz mono wav -> text.
rem   transcribe.cmd C:\path\talk.mp4
rem   transcribe.cmd talk.mp3 --txt talk.txt --srt talk.srt --json words.json
rem   transcribe.cmd talk.wav --context "ComfyUI;llama.cpp"
rem Double-clicking it asks for a file in a window that stays open; you can also drag an
rem audio file onto the icon.
setlocal enabledelayedexpansion
set "HERE=%~dp0"
if not exist "%HERE%bin\loudkey.exe" (
  echo bin\loudkey.exe is missing - run build.cmd first
  pause
  exit /b 1
)
set "IN=%~1"
if "%IN%"=="" (
  echo You can drag an audio or video file onto this window, or type its full path.
  set /p "IN=  file: "
  if "!IN!"=="" (
    echo no file given
    pause
    exit /b 2
  )
  set IN=!IN:"=!
  set "ASKED=1"
)
shift
set "EXTRA="
:more
if "%~1"=="" goto done
set "EXTRA=!EXTRA! %~1"
shift
goto more
:done
set "TMPWAV=%TEMP%\loudkey_in.wav"
ffmpeg -hide_banner -loglevel error -y -i "!IN!" -ac 1 -ar 16000 -c:a pcm_s16le "%TMPWAV%"
if errorlevel 1 (
  echo ffmpeg could not read: !IN!
  if defined ASKED pause
  exit /b 1
)
"%HERE%bin\loudkey.exe" file "%TMPWAV%" %EXTRA%
set "RC=%ERRORLEVEL%"
del "%TMPWAV%" 2>nul
if defined ASKED pause
exit /b %RC%
