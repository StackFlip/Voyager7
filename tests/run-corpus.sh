#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
# Usage: run-corpus.sh [HARNESS [32|64]]. With no args, runs the native 64-bit and the 32-bit
# (x86-linux-musl) harness. 32-bit runs prefer tests/corpus/expected-32/<case>.txt when present:
# scrollback limits are byte budgets, and 32-bit pages hold more rows, so retained history differs.
if [[ $# == 0 ]]; then
    "$0" "$root/build/harness/native/bin/vt_harness" 64
    "$0" "$root/build/harness/x86-linux-musl/bin/vt_harness" 32
    exit
fi
harness=$1
bits=${2:-64}
case "$harness" in /*) ;; *) harness="$PWD/$harness" ;; esac
runner=()
case "$harness" in
    *.exe|*.EXE)
        if ! command -v wine >/dev/null; then echo 'Wine used: no (unavailable); Windows run skipped.' >&2; exit 77; fi
        runner=(wine)
        echo 'Wine used: yes' >&2 ;;
    *) echo 'Wine used: no (native harness)' >&2 ;;
esac
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
count=0
failed=0
for input in "$root"/tests/corpus/*.vt; do
    name=$(basename "$input" .vt)
    expected=$root/tests/corpus/expected/$name.txt
    if [[ $bits == 32 && -e $root/tests/corpus/expected-32/$name.txt ]]; then expected=$root/tests/corpus/expected-32/$name.txt; fi
    if "${runner[@]}" "$harness" "$input" > "$out/$name.txt" &&
       diff -u "$expected" "$out/$name.txt"; then
        echo "PASS $name"
    else
        echo "FAIL $name" >&2
        failed=$((failed + 1))
    fi
    count=$((count + 1))
done
echo "$bits-bit: $count cases, $failed failures"
[[ $failed == 0 ]]
