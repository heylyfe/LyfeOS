@echo off
rem Windows asks for permission once: only an administrator may open a Windows image.
set "LYFEOS=%~dp0make-stick.ps1"
powershell -NoProfile -Command "Start-Process powershell -Verb RunAs -ArgumentList ('-NoExit -NoProfile -ExecutionPolicy Bypass -File {0}{1}{0}' -f [char]34, $env:LYFEOS)"
if errorlevel 1 pause
