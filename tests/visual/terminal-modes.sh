#!/usr/bin/env bash
# Interactive VT demos. Bash/Git Bash; choose cursor, screen, or sync.
set -eu
mode=${1:-cursor}
cleanup() { printf '\033[?2026l\033[r\033[0m\033[0 q\033[?25h\033[?1049l'; }
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
pause() { printf '\nPress Enter. '; IFS= read -r _ || true; }
case $mode in
cursor)
    printf 'DECSCUSR: cursor should change shape at each pause (blink is optional).\n'
    for shape in 1 2 3 4 5 6; do
        case $shape in 1|2) label=block;; 3|4) label=underline;; *) label=bar;; esac
        printf '\033[%s qShape %s: %s (odd blink, even steady). ' "$shape" "$shape" "$label"
        pause
    done;;
screen)
    printf 'Main screen sentinel: this must return after the alternate screen.\n'
    pause
    printf '\033[?1049h\033[2J\033[HAlternate screen: requires at least 60 columns x 12 rows.\r\n'
    printf '\033[2;1HFIXED TOP: must never scroll\033[10;1HFIXED BOTTOM: must never scroll'
    printf '\033[3;9r\033[3;1H'
    for n in 01 02 03 04 05 06 07 08 09 10 11 12; do
        printf 'Region row %s\r\n' "$n"
        sleep 0.15
    done
    printf '\033[r\033[11;1HOnly rows 3-9 scrolled; top/bottom stayed fixed.'
    pause;;
sync)
    printf 'OPTIONAL synchronized output (?2026): compare intermediate frames.\n'
    pause
    printf '\033[?1049h\033[2J\033[H'
    for phase in off on; do
        for frame in 1 2 3 4 5 6; do
            [ "$phase" != on ] || printf '\033[?2026h'
            printf '\033[Hsync=%s frame=%s: clearing...\033[K' "$phase" "$frame"
            sleep 0.05
            printf '\033[Hsync=%s frame=%s: COMPLETE    \033[K' "$phase" "$frame"
            [ "$phase" != on ] || printf '\033[?2026l'
            sleep 0.15
        done
        printf '\033[3;1HObserve: on should hide clearing; unsupported looks like off.'
        pause
    done;;
*) printf 'Usage: bash terminal-modes.sh [cursor|screen|sync]\n' >&2; exit 2;;
esac
