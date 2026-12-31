@echo off
rem The hardware kit (issue #543): see README.txt. Sends nothing.
setlocal
cd /d "%~dp0"
if not exist python\python.exe (
  echo Extract the whole zip to a folder first, then start take.cmd from that folder.
  if not defined KIT_QUICK pause
  exit /b 1
)
python\python.exe -I kit.py take
set CODE=%ERRORLEVEL%
if not defined KIT_QUICK pause
exit /b %CODE%
