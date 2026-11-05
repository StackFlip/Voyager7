"""Reuse the repository PE parser without running its command-line entrypoint."""
import json
import pathlib
import sys
root = pathlib.Path(__file__).resolve().parents[2]
source = (root / 'scripts/check-win7-imports.py').read_text()
namespace = {}
exec(source[:source.index('\nbad = 0')], namespace)
records = set()
for path in sys.argv[2:]:
    for dll, symbols in namespace['imports'](path).items():
        records.update((dll, symbol) for symbol in symbols)
with open(sys.argv[1], 'w') as out:
    out.write('pub const entries = [_]struct {dll: [:0]const u8, name: [:0]const u8}{\n')
    for dll, name in sorted(records):
        out.write('.{.dll=' + json.dumps(dll) + ',.name=' + json.dumps(name) + '},\n')
    out.write('};\n')
