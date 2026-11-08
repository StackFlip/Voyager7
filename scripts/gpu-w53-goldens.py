#!/usr/bin/env python3
"""Compare pre-W53 and current WARP replay pixels using VirtualBox only."""
import importlib.util
import pathlib
s=importlib.util.spec_from_file_location('transport', pathlib.Path(__file__).with_name('tabs-w52-desktop.py'))
v=importlib.util.module_from_spec(s);s.loader.exec_module(v)
out=pathlib.Path('build/gpu-w53');out.mkdir(parents=True,exist_ok=True)
base=r'C:\v7\w53'
v.push('build/tabs-w52/before-w51.exe',base+r'\baseline.exe')
v.push('dist/voyager7-0.0.0-win64-standalone-min.exe',base+r'\current.exe')
for name in ['08-sgr-16','09-sgr-256','10-sgr-rgb','19-utf8-wide','alpha']:
    folder='crates/v7-gpu-d3d11/tests/fixtures' if name=='alpha' else 'tests/corpus'
    v.push(f'{folder}/{name}.vt',base+f'\\{name}.vt')
    images=[]
    for exe in ['baseline','current']:
        target=base+f'\\{name}-{exe}.bmp'
        print(v.cmd(f'{base}\\{exe}.exe --replay {base}\\{name}.vt --render {target} --warp --font C:\\Windows\\Fonts\\consola.ttf'))
        local=out/f'{name}-{exe}.bmp'
        v.guest('copyfrom',target,str(local.resolve()))
        images.append(local.read_bytes())
    assert images[0]==images[1], f'{name}: pixels changed'
    print(f'PASS {name}: pixel-identical ({len(images[0])} bytes)')
