@echo off
setlocal enabledelayedexpansion
rem Voyager7 Win7 VM check. Unzip the bundle anywhere and run this file.
rem Voyager7 is x64-only. Runs the corpus with the x64 harness, compares each dump
rem byte-for-byte with corpus\expected (Linux goldens), writes results.txt.
cd /d "%~dp0"
set "RESULTS=%~dp0results.txt"
ver > "%RESULTS%"
set "ARCHES=x64"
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
