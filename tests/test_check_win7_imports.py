"""Exercise policy through the checker's CLI with representative objdump output."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

CHECKER = Path(__file__).resolve().parents[1] / 'scripts/check-win7-imports.py'


class ImportPolicy(unittest.TestCase):
    def check_import(self, dll, symbol='malloc', *flags):
        with tempfile.TemporaryDirectory() as directory:
            objdump = Path(directory) / 'objdump'
            objdump.write_text('#!/bin/sh\ncat <<\'EOF\'\n'
                               f' DLL Name: {dll}\n  123456  0 {symbol}\nEOF\n')
            objdump.chmod(0o755)
            return subprocess.run(['python3', str(CHECKER), *flags, 'test.exe'],
                                  env={**os.environ, 'PATH': directory + ':' + os.environ['PATH']},
                                  capture_output=True, text=True).returncode

    def test_ucrt_rejected_even_with_msvcrt_exception(self):
        for dll in ('api-ms-win-crt-heap-l1-1-0.dll', 'UCRTBASE.dll'):
            self.assertEqual(self.check_import(dll), 1)
            self.assertEqual(self.check_import(dll, 'malloc', '--allow-msvcrt'), 1)

    def test_msvcrt_requires_explicit_exception(self):
        self.assertEqual(self.check_import('msvcrt.dll'), 1)
        self.assertEqual(self.check_import('msvcrt.dll', 'malloc', '--allow-msvcrt'), 0)

    def test_win7_and_existing_denylist(self):
        self.assertEqual(self.check_import('KERNEL32.dll', 'ExitProcess'), 0)
        self.assertEqual(self.check_import('kernel32.dll', 'WaitOnAddress'), 1)
        self.assertEqual(self.check_import('api-ms-win-core-test.dll'), 1)


if __name__ == '__main__':
    unittest.main()
