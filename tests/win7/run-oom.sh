#!/usr/bin/env bash
# Usage: nix develop -c tests/win7/run-oom.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
tests/win7/build.sh --oom-only
python3 tests/win7/run-vm.py --oom
