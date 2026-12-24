"""Download the CC0 ambientCG scans the painter uses into /tmp/scan (SCAN_DIR overrides). https://ambientcg.com, CC0 1.0."""
import io, os, urllib.request, zipfile
OUT = os.environ.get('SCAN_DIR', '/tmp/scan')
for sid in ('Ice001', 'Ice003', 'Marble016', 'Metal032', 'Rock035', 'Concrete034'):
    d = f'{OUT}/{sid}'
    if os.path.isdir(d) and os.listdir(d):
        continue
    os.makedirs(d, exist_ok=True)
    data = urllib.request.urlopen(f'https://ambientcg.com/get?file={sid}_2K-JPG.zip').read()
    zipfile.ZipFile(io.BytesIO(data)).extractall(d)
    print('fetched', sid)
