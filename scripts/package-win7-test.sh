#!/usr/bin/env bash
# Bundle the Win7 harness exes + corpus + goldens into build/voyager7-win7-test.zip.
# Run after tests/harness/build.sh.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
stage=$root/build/voyager7-win7-test
rm -rf "$stage" "$stage.zip"; mkdir -p "$stage/x64" "$stage/x86" "$stage/corpus/expected" "$stage/corpus/expected-32"
cp "$root/build/harness/x86_64-windows.win7-gnu/bin/vt_harness.exe" "$stage/x64/"
cp "$root/build/harness/x86-windows.win7-gnu/bin/vt_harness.exe" "$stage/x86/"
cp "$root"/tests/corpus/*.vt "$root"/tests/corpus/*.vt.options "$stage/corpus/"
cp "$root"/tests/corpus/expected/*.txt "$stage/corpus/expected/"
cp "$root"/tests/corpus/expected-32/*.txt "$stage/corpus/expected-32/"
cp "$root/tests/run-win7.bat" "$stage/"
(cd "$root/build" && python3 -I -m zipfile -c voyager7-win7-test.zip voyager7-win7-test)
echo "$stage.zip"
