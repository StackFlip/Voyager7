@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem ASCII-only commands; keep CRLF for native Win7 cmd under CP 65001.
rem shift moves the script path out of parameter 0: keep its folder first.
set "DEMO_DIR=%~dp0"
set "DEMO_NAME="
set "DEMO_NOPAUSE="
set "DEMO_STATUS=0"
:args
if "%~1"=="" goto ready
if /i "%~1"=="--no-pause" goto flag
if defined DEMO_NAME goto usage
set "DEMO_NAME=%~1"
shift
goto args
:flag
set "DEMO_NOPAUSE=1"
shift
goto args
:ready
if not defined DEMO_NAME goto list
for /f "tokens=2 delims=:" %%C in ('chcp') do set "DEMO_CODEPAGE=%%C"
chcp 65001 >nul
set "DEMO_ESC="
set "DEMO_FOUND="
for /f "usebackq tokens=1-4 delims=|" %%A in ("%DEMO_DIR%demos.txt") do call :select "%%A" "%%B" "%%C"
if not defined DEMO_FOUND goto unknown
goto cleanup
:select
if /i "%DEMO_NAME%"=="%~1" goto play
if /i not "%DEMO_NAME%"=="all" exit /b
if "%~2"=="interactive" exit /b
:play
if defined DEMO_FOUND if not defined DEMO_NOPAUSE pause
set "DEMO_FOUND=1"
type "%DEMO_DIR%%~3"
if errorlevel 1 set "DEMO_STATUS=1"
exit /b
:unknown
echo Unknown demo: %DEMO_NAME% 1>&2
set "DEMO_STATUS=2"
:cleanup
<nul set /p "=%DEMO_ESC%[0m"
if defined DEMO_CODEPAGE chcp %DEMO_CODEPAGE% >nul
endlocal & exit /b %DEMO_STATUS%
:list
for /f "usebackq tokens=1-4 delims=|" %%A in ("%DEMO_DIR%demos.txt") do echo %%A - %%D
endlocal & exit /b 0
:usage
echo Usage: demo.bat [name^|all] [--no-pause] 1>&2
endlocal & exit /b 2
