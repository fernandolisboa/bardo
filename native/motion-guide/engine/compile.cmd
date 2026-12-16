@echo off
setlocal
rem The caller has set a project-specific build cache as the working directory.
where cl >nul 2>nul
if errorlevel 1 (
  for /f "usebackq tokens=*" %%A in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do call "%%A\VC\Auxiliary\Build\vcvars64.bat" >nul
)
if /i "%~1"=="engine" (
  cl /nologo /std:c++17 /O2 /fp:fast /EHsc /MD /W3 /LD "%~dp0renderer.cpp" /Fo:renderer.obj /Fe:Guide.dll /link d3d11.lib dxgi.lib d3dcompiler.lib /IMPLIB:Guide.lib
) else (
  cl /nologo /std:c++17 /O2 /fp:fast /EHsc /MD /W3 /I"%~dp0." "%~2" /Fo:"%~3.obj" /Fe:"%~3.exe" /link Guide.lib
)
exit /b %errorlevel%
