"""Zig 0.17's stock test-server protocol, used for x86's one 64-bit-only case.

Wire definitions: std/zig/{Client,Server}.zig. This runs the original compiled
functions, with the stock allocator/I/O setup and leak/error reporting. No test
function is replaced. Metadata selects exclusions by exact name, never index.
"""
import struct

# Client tags: exit=0, query_test_metadata=4, run_test=5.
def packet(tag, body=b''):
    return struct.pack('<II', tag, len(body)) + body


def messages(data):
    offset = 0
    while offset < len(data):
        if len(data) - offset < 8:
            raise ValueError('Truncated Zig test protocol header')
        tag, size = struct.unpack_from('<II', data, offset)
        offset += 8
        if offset + size > len(data):
            raise ValueError('Truncated Zig test protocol body')
        yield tag, data[offset:offset + size]
        offset += size


def run_suite(vm, binary, remote, label, results, resume=False):
    """Return a human log and effective exit status; preserve raw wire output."""
    results.mkdir(parents=True, exist_ok=True)

    def exchange(suffix, requests, timeout):
        stem = label + '-' + suffix
        local_in = results / (stem + '.in')
        local_out = results / (stem + '.out')
        local_err = results / (stem + '.stderr')
        local_in.write_bytes(requests)
        guest_in = remote + '\\' + stem + '.in'
        guest_out = remote + '\\' + stem + '.out'
        guest_err = remote + '\\' + stem + '.stderr'
        vm.push(str(local_in), guest_in)
        rc, _, _ = vm.run(f'cd /d {remote} && {binary} --listen=- < {guest_in} > {guest_out} 2> {guest_err}', timeout)
        vm.pull(guest_out, str(local_out))
        vm.pull(guest_err, str(local_err))
        return rc, list(messages(local_out.read_bytes())), local_err.read_text(errors='replace')

    rc, meta, err = exchange('metadata', packet(4) + packet(0), 60)
    if rc != 0:
        raise RuntimeError(f'Test metadata query failed ({rc}): {err}')
    version = next(body.decode() for tag, body in meta if tag == 0)
    if not version.startswith('0.17.'):
        raise RuntimeError('Unexpected Zig test protocol version: ' + version)
    body = next(body for tag, body in meta if tag == 3)
    string_len, count = struct.unpack_from('<II', body)
    names_at = struct.unpack_from('<' + 'I' * count, body, 8)
    strings = body[8 + count * 8:]
    if len(strings) != string_len:
        raise ValueError('Invalid test metadata string table')
    names = [strings[index:strings.index(0, index)].decode() for index in names_at]
    excluded = {
        i: 'maximum Page layout exceeds 32-bit usize; upstream Capacity documents this limit'
        for i, name in enumerate(names)
        if name == 'terminal.page.test.Page.layout can take a maxed capacity'
    }
    (results / (label + '-names.txt')).write_text('\n'.join(names) + '\n')
    requested = [i for i in range(count) if i not in excluded]
    statuses = {}
    crashes = {}
    errors = leaks = 0
    diagnostics = []
    pending = requested
    round_number = 0
    while pending:
        requests = b''.join(packet(5, struct.pack('<I', i)) for i in pending) + packet(0)
        suffix = 'tests' if round_number == 0 else f'tests-{round_number}'
        if resume and round_number == 0:
            if (results / (label + '-tests.in')).read_bytes() != requests:
                raise ValueError('Stored requests do not match this test manifest')
            replies = list(messages((results / (label + '-tests.out')).read_bytes()))
            err = (results / (label + '-tests.stderr')).read_text(errors='replace')
            rc = 3 if 'panic:' in err else 0
        else:
            rc, replies, err = exchange(suffix, requests, 3600)
        diagnostics.append(err)
        received = []
        started = sum(tag == 5 for tag, _ in replies)
        for tag, body in replies:
            if tag != 4:
                continue
            index, flags = struct.unpack('<IQ', body)
            if index not in pending or index in statuses:
                raise ValueError('Unexpected or duplicate test result')
            status = flags & 3
            if status > 2:
                raise ValueError('Invalid test result status')
            statuses[index] = status
            received.append(index)
            errors += (flags >> 3) & ((1 << 30) - 1)
            leaks += flags >> 33
        if received != pending[:len(received)]:
            raise ValueError('Out-of-order test protocol results')
        pending = pending[len(received):]
        if pending:
            if rc == 0 or started != len(received) + 1:
                raise RuntimeError('Suite stopped without an identifiable crashing test: ' + err)
            crashed = pending.pop(0)
            statuses[crashed] = 1
            crashes[crashed] = f'CRASH (guest exit {rc}; see round {round_number} diagnostics)'
            # The original runner executes one requested test at a time. A new
            # process can continue after a panic; count that test as FAILED,
            # never as a skip or a pass. Bound repeated crash recovery.
            round_number += 1
            if round_number > 8:
                break
    err = '\n'.join(diagnostics)
    lines = []
    for i, name in enumerate(names):
        status = ('SKIP (' + excluded[i] + ')') if i in excluded else (
            crashes.get(i, {0: 'OK', 1: 'FAIL', 2: 'SKIP'}.get(statuses.get(i), 'NOT RUN')))
        lines.append(f'{i+1}/{count} {name}...{status}')
    passed = sum(status == 0 for status in statuses.values())
    skipped = sum(status == 2 for status in statuses.values()) + len(excluded)
    failed = sum(status == 1 for status in statuses.values())
    unrun = count - len(excluded) - len(statuses)
    lines.append(f'{passed} passed; {skipped} skipped; {failed} failed; {unrun} not run; {errors} errors logged; {leaks} leaks.')
    if err:
        lines.append('--- guest diagnostics ---\n' + err)
    effective = 0 if rc == 0 and failed + unrun + errors + leaks == 0 else 1
    return '\n'.join(lines) + '\n', effective
