@echo off
rem Compiles program.c with the compiler of Visual Studio, as C and as C++, against the library that
rem is loaded and the one that is linked in, and runs each. FOLDER has what cargo built:
rem
rem   cmd /c c\tests\msvc.cmd FOLDER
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
for %%w in ("/std:c11 /TC" "/std:c17 /TC" "/std:c++14 /EHsc /TP" "/std:c++20 /EHsc /TP") do (
  cl %strict% %%~w program.c "/Fo%built%\shared.obj" "/Fe%built%\shared.exe" /link "%built%\cotl.dll.lib" || exit 1
  "%built%\shared.exe" || exit 1
  cl %strict% /DCOTL_STATIC %%~w program.c "/Fo%built%\static.obj" "/Fe%built%\static.exe" /link "%built%\cotl.lib" %system% || exit 1
  "%built%\static.exe" || exit 1
)
echo ok: four ways to compile, each with both libraries
