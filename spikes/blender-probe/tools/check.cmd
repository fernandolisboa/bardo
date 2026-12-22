@echo off
rem The check on a computer with an NVIDIA card: whole clips at 1920 x 1080.
rem check.cmd "C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
if "%~1"=="" (echo Give the path of blender.exe & exit /b 1)
cd /d "%~dp0"
del results.txt 2>nul
for %%s in (first\dna first\corridor first\canyon second\vault) do (
  echo %%s in the wall
  blender-probe.exe draw --blender "%~1" --scene scenes\%%s.py --assets assets --work out\wall-%%~ns device=OPTIX >> results.txt 2>&1
)
echo dna without the wall
blender-probe.exe draw --blender "%~1" --scene scenes\first\dna.py --assets assets --work out\open-dna --open device=OPTIX >> results.txt 2>&1
echo canyon with EEVEE
blender-probe.exe draw --blender "%~1" --scene scenes\first\canyon.py --assets assets --work out\eevee-canyon engine=EEVEE >> results.txt 2>&1
echo Done: results.txt, and the frames under out
