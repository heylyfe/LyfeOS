@echo off
setlocal
set "ROOT=%~dp0..\..\.."
set "BUILD=%ROOT%\build\terminal-msvc"

cmake -S "%ROOT%\apps\terminal" -B "%BUILD%" -A x64 -DBUILD_TESTING=ON
if errorlevel 1 exit /b 1
cmake --build "%BUILD%" --config Debug --parallel 2
if errorlevel 1 exit /b 1
ctest --test-dir "%BUILD%" -C Debug --output-on-failure
if errorlevel 1 exit /b 1
