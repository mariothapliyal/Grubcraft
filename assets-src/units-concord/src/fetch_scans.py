"""Download the CC0 ambientCG scans mats.py uses into /tmp/scan (SCAN_DIR overrides)."""
import urllib.request, zipfile, io, os
from concurrent.futures import ThreadPoolExecutor
OUT = os.environ.get('SCAN_DIR', '/tmp/scan')
def g(s):
    d = f'{OUT}/{s}'
    if os.path.isdir(d) and os.listdir(d): return
    os.makedirs(d, exist_ok=True); r = urllib.request.Request(f'https://ambientcg.com/get?file={s}_2K-JPG.zip', headers={'User-Agent': 'Mozilla/5.0'})
    zipfile.ZipFile(io.BytesIO(urllib.request.urlopen(r, timeout=90).read())).extractall(d); print('fetched', s)
with ThreadPoolExecutor(5) as ex: list(ex.map(g, 'Ivory002A Metal007 Metal017 Metal032 Rust004 Fabric045 Fabric030 Leather030 Wood060 Paper001 Rock035'.split()))
