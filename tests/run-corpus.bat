@echo off
setlocal
rem Usage: run-corpus.bat C:\path\vt_harness.exe [output-directory]
if "%~1"=="" exit /b 2
set "HARNESS=%~f1"
set "OUTPUT=%~f2"
if "%~2"=="" set "OUTPUT=%CD%\corpus-output"
if not exist "%OUTPUT%" mkdir "%OUTPUT%"
if not exist "%OUTPUT%\" exit /b 1
set "FAILED=0"
for %%F in ("%~dp0corpus\*.vt") do (
  "%HARNESS%" "%%~fF" > "%OUTPUT%\%%~nF.txt"
  if errorlevel 1 set "FAILED=1"
)
exit /b %FAILED%
