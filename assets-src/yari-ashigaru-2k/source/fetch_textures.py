"""Download the Poly Haven CC0 2K textures the Yari Ashigaru 2K model is built from.

    python3 fetch_textures.py DIR      # then: GC_TEXDIR=DIR bvenv/bin/python build_ashigaru.py -- OUT

Poly Haven (polyhaven.com) assets are CC0 1.0; no credit is required, listed in CREDITS.md anyway.
"""
import json, os, subprocess, sys, urllib.request
OUT = sys.argv[1] if len(sys.argv) > 1 else 'tex'
SETS = ['brown_leather', 'denim_fabric', 'hessian_230', 'lacquered_cherry_wood', 'rough_linen', 'rusty_metal_02', 'thatch_roof_angled']
KINDS = ['Diffuse', 'nor_gl', 'Rough', 'AO']
os.makedirs(OUT, exist_ok=True)
for n in SETS:
    files = json.load(urllib.request.urlopen(f'https://api.polyhaven.com/files/{n}'))
    for k in KINDS:
        if k in files and '2k' in files[k] and 'jpg' in files[k]['2k']:
            subprocess.run(['curl', '-sL', '-o', os.path.join(OUT, f'{n}_{k}.jpg'), files[k]['2k']['jpg']['url']], check=True)
print('done', OUT)
