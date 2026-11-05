#!/usr/bin/env bash
# Usage: nix develop -c tests/win7/run-vm.sh [stress-seconds]
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
if [[ ${WIN7_REUSE_BUILD:-0} != 1 ]]; then
    tests/win7/build.sh
else
    echo "Reusing previously recorded artifacts; hashes and imports will be rechecked"
fi
python3 tests/win7/run-vm.py "${1:-60}"
