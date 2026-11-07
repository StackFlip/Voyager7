#!/usr/bin/env bash
set -u
export PATH="/c/v7/package/installed:/c/v7/package/git/usr/bin:$PATH"
mode="$1"
cd /c/v7/package
fail() { echo "FAIL $mode $*" >> "$mode.log"; exit 1; }
{
  echo "CONTEXT $mode"
  type -a voyager7
  v7-resolve
} > "$mode.log" 2>&1
voyager7 +version > "$mode-version.txt" || fail version
voyager7 +help > "$mode-help.txt" || fail help
grep -q Voyager7 "$mode-version.txt" || fail version-content
grep -q Usage "$mode-help.txt" || fail help-content
voyager7 +list-themes > "$mode-unsupported.txt" 2>&1
[ "$?" -eq 1 ] || fail exit-code
voyager7 +version | head -n 1 > "$mode-pipe.txt"
grep -q Voyager7 "$mode-pipe.txt" || fail pipe
timeout 10 voyager7 +boo > "$mode-boo.txt" || fail boo
[ -s "$mode-boo.txt" ] || fail boo-content
timeout 10 voyager7 +boo | head -n 1 > "$mode-boo-head.txt"
[ "$?" -eq 0 ] || fail boo-head
# This invocation uses the shell's actual terminal handles, without redirection.
voyager7 +version || fail terminal-output
voyager7 +help || fail terminal-help
echo "PASS $mode version/help/status/redirection/head/finite-boo" >> "$mode.log"
