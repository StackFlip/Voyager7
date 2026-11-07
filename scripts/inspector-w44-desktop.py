#!/usr/bin/env python3
"""W44 Inspector desktop acceptance and screenshots; run under build/vm.lock."""
import os
import runpy

os.environ['VOYAGER7_INSPECTOR_OUTPUT'] = 'build/inspector-w44'
os.environ['VOYAGER7_INSPECTOR_ONLY'] = '1'
runpy.run_path('scripts/step6-fixes-desktop.py', run_name='__main__')
