:; _v7_demo=$(<"$0"); _v7_demo=${_v7_demo#*$'\n'}; exec "$BASH" -c "${_v7_demo//$'\r'/}" "$0" "$@" #
: <<'__VOYAGER7_BATCH__'
@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem One file for cmd.exe and Bash. Save as UTF-8 without BOM, with CRLF endings.
rem Bash's first-line wrapper normalizes CRLF before parsing the remaining script.
rem RENDERING_ESC contains a literal ASCII escape byte (0x1B).
rem Usage: rendering-demo.bat [--no-pause]
for /f "tokens=2 delims=:" %%C in ('chcp') do set "RENDERING_CODEPAGE=%%C"
chcp 65001 >nul
set "RENDERING_ESC="
<nul set /p "=%RENDERING_ESC%[2J%RENDERING_ESC%[H"
echo(Box drawing: every solid border should connect.
echo(┌──────────────────────────────┐
echo(│ Light                        │
echo(├──────────────┬───────────────┤
echo(│              │               │
echo(└──────────────┴───────────────┘
echo(┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
echo(┃ Heavy                        ┃
echo(┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
echo(╔══════════════════════════════╗
echo(║ Double                       ║
echo(╚══════════════════════════════╝
echo(
echo(Emoji ^(each group should align with the closing ^| below^):
echo(^|😀😁😂🤣😊😉😍🫣🤯🥳^|
echo(^|👍👎🙌🤝✌️🤟🤲🙏👋🤌^|
echo(^|🐶🐱🐭🐹🐰🦊🐻🐼🐨🦁^|
echo(^|🌸🌻🌲🌴🌵🌊🌞🌧️🌈❄️^|
echo(^|🍎🍌🍕🍔🍣🍩🍪☕🍷🍺^|
echo(^|🚗🚲✈️🚀⌚💡📱💻🔑🧭^|
echo(^|12345678901234567890^|
echo(❤️💔⭐⚡🔥❗✅🔒🎯🎵
echo(
echo(Presentation selectors:
echo(Bare lightning ^(configured font^): ⚡
echo(Explicit text:  ⚡︎ ❤︎ ✈︎
echo(Explicit emoji: ⚡️ ❤️ ✈️
echo(Mixed: ❤︎❤️❤︎❤️
echo(
echo(%RENDERING_ESC%[1mBold emoji: 😀👍🐱❤️✈️%RENDERING_ESC%[0m
echo(%RENDERING_ESC%[42m%RENDERING_ESC%[30m Powerline arrows %RENDERING_ESC%[49m%RENDERING_ESC%[32m%RENDERING_ESC%[0m
echo(%RENDERING_ESC%[32m%RENDERING_ESC%[42m%RENDERING_ESC%[30m Same font glyphs %RENDERING_ESC%[0m
echo(%RENDERING_ESC%[31m┌──── red border ────┐%RENDERING_ESC%[0m
echo(%RENDERING_ESC%[31m│                    │%RENDERING_ESC%[0m
echo(%RENDERING_ESC%[31m└────────────────────┘%RENDERING_ESC%[0m
if /i not "%~1"=="--no-pause" (
  echo(
  set /p "RENDERING_REPLY=Press Enter to finish. "
)
<nul set /p "=%RENDERING_ESC%[0m"
if defined RENDERING_CODEPAGE chcp %RENDERING_CODEPAGE% >nul
endlocal
exit /b 0
__VOYAGER7_BATCH__

# Bash normalizes CRLF and skips the batch section. The displayed cases match cosmic-term.
# Usage: bash tests/rendering-demo.bat [--no-pause]
printf '\033[2J\033[H'
printf '%s\n' \
    'Box drawing: every solid border should connect.' \
    '┌──────────────────────────────┐' \
    '│ Light                        │' \
    '├──────────────┬───────────────┤' \
    '│              │               │' \
    '└──────────────┴───────────────┘' \
    '┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓' \
    '┃ Heavy                        ┃' \
    '┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛' \
    '╔══════════════════════════════╗' \
    '║ Double                       ║' \
    '╚══════════════════════════════╝' \
    '' \
    'Emoji (each group should align with the closing | below):' \
    '|😀😁😂🤣😊😉😍🫣🤯🥳|' \
    '|👍👎🙌🤝✌️🤟🤲🙏👋🤌|' \
    '|🐶🐱🐭🐹🐰🦊🐻🐼🐨🦁|' \
    '|🌸🌻🌲🌴🌵🌊🌞🌧️🌈❄️|' \
    '|🍎🍌🍕🍔🍣🍩🍪☕🍷🍺|' \
    '|🚗🚲✈️🚀⌚💡📱💻🔑🧭|' \
    '|12345678901234567890|' \
    '❤️💔⭐⚡🔥❗✅🔒🎯🎵' \
    '' \
    'Presentation selectors:' \
    'Bare lightning (configured font): ⚡' \
    'Explicit text:  ⚡︎ ❤︎ ✈︎' \
    'Explicit emoji: ⚡️ ❤️ ✈️' \
    'Mixed: ❤︎❤️❤︎❤️' \
    ''
printf '\033[1m%s\033[0m\n' 'Bold emoji: 😀👍🐱❤️✈️'
printf '\033[42m\033[30m Powerline arrows \033[49m\033[32m\033[0m\n'
printf '\033[32m\033[42m\033[30m Same font glyphs \033[0m\n'
printf '\033[31m%s\033[0m\n' '┌──── red border ────┐' '│                    │' '└────────────────────┘'
if [ "${1-}" != "--no-pause" ]; then
    printf '\nPress Enter to finish. '
    IFS= read -r _ || true
fi
printf '\033[0m'
