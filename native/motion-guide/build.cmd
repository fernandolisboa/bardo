@echo off
rem Builds the C++ motion-guide engine (issue #623) with MSVC into the
rem folder %1: d3d11\ (the Direct3D 11 Guide.dll, film.exe, preview.hlsl)
rem and cpu\ (the processor's Guide.dll, film.exe), each with the Microsoft
rem C++ runtime beside it. Run by `cargo xtask build-motion-guide`; the
rem flags are the engine's own (engine\compile.cmd), the processor build's
rem as the reference repository's README gives them.
setlocal
set "OUT=%~f1"
set "HERE=%~dp0"
if "%~1"=="" (echo usage: build.cmd ^<out^> & exit /b 2)
where cl >nul 2>nul
if errorlevel 1 (
  for /f "usebackq tokens=*" %%A in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do call "%%A\VC\Auxiliary\Build\vcvars64.bat" >nul
)
where cl >nul 2>nul
if errorlevel 1 (echo MSVC was not found: install the Visual Studio C++ build tools & exit /b 1)
if not defined VCToolsRedistDir (echo MSVC's redistributable folder is not set & exit /b 1)
set "CRT="
for /d %%D in ("%VCToolsRedistDir%x64\Microsoft.VC*.CRT") do set "CRT=%%~fD"
if not defined CRT (echo the Microsoft C++ runtime was not found under %VCToolsRedistDir% & exit /b 1)

mkdir "%OUT%\d3d11" "%OUT%\cpu" 2>nul
pushd "%OUT%\d3d11"
call "%HERE%engine\compile.cmd" engine || goto :fail
call "%HERE%engine\compile.cmd" film "%HERE%film_json.cpp" film || goto :fail
copy /y "%HERE%engine\preview.hlsl" . >nul || goto :fail
popd
pushd "%OUT%\cpu"
cl /nologo /std:c++17 /O2 /fp:fast /EHsc /MD /W3 /LD /DBUILD_GUIDE "%HERE%engine\cpu.cpp" /Fo:cpu.obj /Fe:Guide.dll /link /IMPLIB:Guide.lib || goto :fail
call "%HERE%engine\compile.cmd" film "%HERE%film_json.cpp" film || goto :fail
popd
for %%E in (d3d11 cpu) do (
  for %%F in (msvcp140.dll vcruntime140.dll vcruntime140_1.dll) do (
    copy /y "%CRT%\%%F" "%OUT%\%%E\" >nul || exit /b 1
  )
)
exit /b 0

:fail
popd
exit /b 1
