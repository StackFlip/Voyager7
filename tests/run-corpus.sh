#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
harness=${1:-"$root/build/harness/native/bin/vt_harness"}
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
    if "${runner[@]}" "$harness" "$input" > "$out/$name.txt" &&
       diff -u "$expected" "$out/$name.txt"; then
        echo "PASS $name"
    else
        echo "FAIL $name" >&2
        failed=$((failed + 1))
    fi
    count=$((count + 1))
done
echo "$count cases, $failed failures"
[[ $failed == 0 ]]
