@echo off
rem get_model.cmd [lang or pack ...] - download model packs into models\ (not kept in git).
rem   get_model.cmd              english pack + vad + paragrapher (the default set)
rem   get_model.cmd en hi        add the hindi/marathi/urdu pack as well
py -3 --version >nul 2>&1
if not errorlevel 1 (
  py -3 "%~dp0get_model.py" %*
) else (
  python "%~dp0get_model.py" %*
)
