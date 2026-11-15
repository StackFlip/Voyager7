#!/usr/bin/env bash
# Bash/Git Bash entry point. The catalog is ASCII; fixtures are raw UTF-8.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
name=''
no_pause=no
for arg in "$@"; do
    case $arg in
        --no-pause) no_pause=yes ;;
        *) if [ -n "$name" ]; then printf 'Usage: demo.sh [name|all] [--no-pause]\n' >&2; exit 2; fi
           name=$arg ;;
    esac
done
if [ -z "$name" ]; then
    while IFS='|' read -r demo kind file description; do
        printf '%-16s %s\n' "$demo" "$description"
    done < "$root/demos.txt"
    exit 0
fi
trap 'printf "\033[0m"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
play() {
    case $1 in
        truecolor) bash "$root/truecolor.sh" ;;
        cursor|screen|sync) bash "$root/terminal-modes.sh" "$1" ;;
        palette) bash "$root/palette.sh" ;;
        *) cat -- "$root/$2" ;;
    esac
}
found=no
while IFS='|' read -r demo kind file description <&3; do
    if [ "$name" = "$demo" ] || { [ "$name" = all ] && [ "$kind" != interactive ]; }; then
        if [ "$found" = yes ] && [ "$no_pause" = no ]; then
            printf '\nPress Enter for %s. ' "$demo"
            IFS= read -r _ || true
        fi
        play "$demo" "$file"
        found=yes
    fi
done 3< "$root/demos.txt"
if [ "$found" = no ]; then printf 'Unknown demo: %s\n' "$name" >&2; exit 2; fi
