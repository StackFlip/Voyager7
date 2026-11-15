#!/usr/bin/env bash
# OPTIONAL xterm OSC palette operations. Replies consumed in raw mode, shown as hex.
# --set temporarily sets index 1, default fg and bg, then resets to profile defaults.
set -eu
case ${1-} in ''|--set) ;; *) printf 'Usage: bash palette.sh [--set]\n' >&2; exit 2;; esac
if [ ! -t 0 ] || [ ! -t 1 ]; then printf 'Run interactively in a terminal.\n' >&2; exit 2; fi
saved=$(stty -g)
changed=no
cleanup() {
    if [ "$changed" = yes ]; then printf '\033]104;1\033\\\033]110\033\\\033]111\033\\'; fi
    stty "$saved"
    printf '\033[0m\n'
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
printf 'OPTIONAL OSC 4/10/11 queries. Replies in hex; silence means unsupported/blocked.\n'
printf 'Do not type during the capture (up to 2 seconds).\n'
stty -echo -icanon min 0 time 0
printf '\033]4;1;?\033\\\033]10;?\033\\\033]11;?\033\\'
reply=''
IFS= read -r -t 2 -d '' reply || true
printf '%s' "$reply" | od -An -tx1
stty "$saved"
if [ "${1-}" = --set ]; then
    printf 'Setting red index 1, ivory fg, navy bg; Enter resets to PROFILE defaults.\n'
    printf 'Previous runtime overrides are not saved. Use a disposable tab.\n'
    changed=yes
    printf '\033]4;1;rgb:ff/40/40\033\\\033]10;rgb:ff/ff/cc\033\\\033]11;rgb:10/10/30\033\\'
    printf '\033[39;49m default foreground/background \033[31m index 1 \033[0m\n'
    IFS= read -r _ || true
fi
