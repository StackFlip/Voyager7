#!/usr/bin/env bash
# Bundle the Win7 harness exes + corpus + goldens into build/voyager7-win7-test.zip.
# Run after tests/harness/build.sh.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
python3 "$root/scripts/check-win7-imports.py" --allow-msvcrt \
  "$root/build/harness/x86_64-windows.win7-gnu/bin/vt_harness.exe"
stage=$root/build/voyager7-win7-test
rm -rf "$stage" "$stage.zip"; mkdir -p "$stage/x64" "$stage/corpus/expected"
cp "$root/build/harness/x86_64-windows.win7-gnu/bin/vt_harness.exe" "$stage/x64/"
cp "$root"/tests/corpus/*.vt "$root"/tests/corpus/*.vt.options "$stage/corpus/"
cp "$root"/tests/corpus/expected/*.txt "$stage/corpus/expected/"
cp "$root/tests/run-win7.bat" "$stage/"
(cd "$root/build" && python3 -I -m zipfile -c voyager7-win7-test.zip voyager7-win7-test)
echo "$stage.zip"
