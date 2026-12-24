"""Download the CC0 ambientCG photoscan sets used by tex.py into /tmp/scan (SCAN_DIR overrides).
Sources (all CC0 1.0, https://ambientcg.com): Fabric045 (linen), Fabric062 (cotton weave),
Leather011 (leather), Metal032 (iron)."""
import os, io, zipfile, urllib.request
OUT = os.environ.get('SCAN_DIR', '/tmp/scan')
for sid in ('Fabric045', 'Fabric062', 'Leather011', 'Metal032'):
    d = f'{OUT}/{sid}'
    if os.path.isdir(d) and os.listdir(d):
        continue
    os.makedirs(d, exist_ok=True)
    data = urllib.request.urlopen(f'https://ambientcg.com/get?file={sid}_2K-JPG.zip').read()
    zipfile.ZipFile(io.BytesIO(data)).extractall(d)
    print('fetched', sid)
