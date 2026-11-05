@echo off
setlocal enabledelayedexpansion
rem Voyager7 Win7 VM check. Unzip the bundle anywhere and run this file.
rem Runs the corpus with the x86 harness (and x64 on 64-bit Windows), compares each
rem dump byte-for-byte with corpus\expected (Linux goldens; x86 prefers corpus\expected-32),
rem writes results.txt.
cd /d "%~dp0"
set "RESULTS=%~dp0results.txt"
ver > "%RESULTS%"
set "ARCHES=x86"
if /i "%PROCESSOR_ARCHITECTURE%"=="AMD64" set "ARCHES=x64 x86"
if /i "%PROCESSOR_ARCHITEW6432%"=="AMD64" set "ARCHES=x64 x86"
set "TOTALFAIL=0"
for %%A in (%ARCHES%) do (
  set "OUT=%~dp0out-%%A"
  if not exist "!OUT!" mkdir "!OUT!"
  set "PASS=0" & set "FAIL=0"
  for %%F in ("%~dp0corpus\*.vt") do (
    "%~dp0%%A\vt_harness.exe" "%%~fF" > "!OUT!\%%~nF.txt" 2> "!OUT!\%%~nF.err"
    set "RC=!errorlevel!"
    set "OK=1"
    if not !RC! equ 0 set "OK=0"
    set "EXP=%~dp0corpus\expected\%%~nF.txt"
    if "%%A"=="x86" if exist "%~dp0corpus\expected-32\%%~nF.txt" set "EXP=%~dp0corpus\expected-32\%%~nF.txt"
    fc /b "!OUT!\%%~nF.txt" "!EXP!" > nul 2>&1
    if not !errorlevel! equ 0 set "OK=0"
    if !OK! equ 1 (
      set /a PASS+=1 & echo PASS %%A %%~nF>> "%RESULTS%"
    ) else (
      set /a FAIL+=1 & set "TOTALFAIL=1" & echo FAIL %%A %%~nF exit=!RC!>> "%RESULTS%"
    )
  )
  echo %%A: !PASS! passed, !FAIL! failed
  echo %%A: !PASS! passed, !FAIL! failed>> "%RESULTS%"
)
echo Details in results.txt
exit /b %TOTALFAIL%
