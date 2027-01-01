@echo off
rem Compiles program.c with the compiler of Visual Studio, as C and as C++, against the library that
rem is loaded and the one that is linked in, and runs each. FOLDER has what cargo built with
rem `--cfg cotl_fault`, or it is the one of an archive of a release:
rem
rem   cmd /c c\tests\msvc.cmd FOLDER
rem   cmd /c c\tests\msvc.cmd FOLDER archive
rem
rem It ends the `cmd` that runs it, with 1 where something failed.
setlocal
set "built=%~f1"
set "find=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%i in (`"%find%" -latest -products * -property installationPath`) do set "studio=%%i"
call "%studio%\VC\Auxiliary\Build\vcvars64.bat" >nul || exit 1
cd /d "%~dp0" || exit 1
rem What the standard library of Rust asks of the system, as `--print native-static-libs` tells it.
set "system=kernel32.lib ntdll.lib userenv.lib ws2_32.lib dbghelp.lib synchronization.lib"
set "strict=/nologo /MD /W4 /WX /DCOTL_TRIES_A_FAULT /I ..\include"
set "imports=%built%\cotl.dll.lib"
set "linked=%built%\cotl.lib"
if "%~2"=="archive" (
  set "strict=/nologo /MD /W4 /WX /I "%built%\include""
  set "imports=%built%\lib\cotl.dll.lib"
  set "linked=%built%\lib\cotl_static.lib"
  set "PATH=%built%\bin;%PATH%"
)
for %%w in ("/std:c11 /TC" "/std:c17 /TC" "/std:c++14 /EHsc /TP" "/std:c++20 /EHsc /TP") do (
  cl %strict% %%~w program.c "/Fo%built%\shared.obj" "/Fe%built%\shared.exe" /link "%imports%" || exit 1
  "%built%\shared.exe" || exit 1
  cl %strict% /DCOTL_STATIC %%~w program.c "/Fo%built%\static.obj" "/Fe%built%\static.exe" /link "%linked%" %system% || exit 1
  "%built%\static.exe" || exit 1
)
echo ok: four ways to compile, each with both libraries
