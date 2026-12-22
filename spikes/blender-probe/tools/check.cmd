@echo off
rem The check on a computer with an NVIDIA card (docs/spikes/blender-scenes.md,
rem "Check on a graphics card"): double-click it. About ten minutes.
rem Another Blender: check.cmd "D:\Blender\blender.exe"
setlocal
cd /d "%~dp0"
set "BLENDER=%~1"
if not defined BLENDER for /d %%d in ("%ProgramFiles%\Blender Foundation\Blender *") do if exist "%%d\blender.exe" set "BLENDER=%%d\blender.exe"
if not defined BLENDER (
  echo Blender was not found. Install it from https://www.blender.org/download/lts/ and start this again.
  pause
  exit /b 1
)
rem The workflow tries this file with the processor and a small picture.
if not defined CHECK_DEVICE set CHECK_DEVICE=OPTIX
if not defined CHECK_SIZE set CHECK_SIZE=1920x1080
if not defined CHECK_FRAMES set CHECK_FRAMES=1,38,75,112,150
if not defined CHECK_REPORT set "CHECK_REPORT=%USERPROFILE%\Desktop\blender-check.txt"
set "HOW=device=%CHECK_DEVICE% size=%CHECK_SIZE% only=%CHECK_FRAMES%"
set "OUT=%TEMP%\bardo-blender-check-%RANDOM%"

echo Using %BLENDER%
echo Copy any text now if you have copied nothing since the computer started.
echo Then leave the computer alone, and copy nothing, until it says Finished.
rem The report has no path, name or window title of the user's.
for %%f in ("%BLENDER%") do > results.txt echo %%~nxf %%~zf bytes
nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv,noheader >> results.txt 2>&1
ver >> results.txt

echo 1 of 8: a hostile script in the sandbox
>> results.txt echo == attack
blender-probe.exe attack --blender "%BLENDER%" --work "%OUT%\attack" >> results.txt 2>&1
echo 2 of 8: a map
>> results.txt echo == canyon, sandbox
blender-probe.exe draw --blender "%BLENDER%" --scene scenes\first\canyon.py --assets assets --work "%OUT%\canyon" %HOW% >> results.txt 2>&1
echo 3 of 8: an imported model
>> results.txt echo == camera, sandbox
blender-probe.exe draw --blender "%BLENDER%" --scene scenes\second\camera.py --assets assets --work "%OUT%\camera" %HOW% >> results.txt 2>&1
echo 4 of 8: a corridor
>> results.txt echo == corridor, sandbox
blender-probe.exe draw --blender "%BLENDER%" --scene scenes\first\corridor.py --assets assets --work "%OUT%\corridor" %HOW% >> results.txt 2>&1
echo 5 of 8: a city, the slowest scene
>> results.txt echo == city, sandbox
blender-probe.exe draw --blender "%BLENDER%" --scene scenes\third\city.py --assets assets --work "%OUT%\city" %HOW% >> results.txt 2>&1
echo 6 of 8: the map again, from the user's desktop
>> results.txt echo == canyon, sandbox, on the user's desktop
blender-probe.exe draw --blender "%BLENDER%" --scene scenes\first\canyon.py --assets assets --work "%OUT%\canyon-seen" --seen %HOW% >> results.txt 2>&1
echo 7 of 8: the map again, without the sandbox
>> results.txt echo == canyon, open
blender-probe.exe draw --blender "%BLENDER%" --scene scenes\first\canyon.py --assets assets --work "%OUT%\canyon-open" --open %HOW% >> results.txt 2>&1
echo 8 of 8: the map with EEVEE
>> results.txt echo == canyon, EEVEE, sandbox
blender-probe.exe draw --blender "%BLENDER%" --scene scenes\first\canyon.py --assets assets --work "%OUT%\canyon-eevee" engine=EEVEE size=%CHECK_SIZE% only=%CHECK_FRAMES% >> results.txt 2>&1

copy /y results.txt "%CHECK_REPORT%" > nul
echo.
echo Finished. The report is %CHECK_REPORT%
if not defined CHECK_QUIET pause
