"""Get the CC0 scans the kit paints with (ambientCG, 1K JPG): python fetch_scans.py DIR ; then SCANS=DIR."""
import io, os, sys, urllib.request, zipfile
NAMES = ['Wood060', 'Plaster007', 'Rock035', 'Moss002', 'Metal017', 'Fabric030', 'Ground054']
out = sys.argv[1] if len(sys.argv) > 1 else '/tmp/scans'
for n in NAMES:
    d = f'{out}/{n}'
    if os.path.exists(f'{d}/{n}_1K-JPG_Color.jpg'):
        continue
    os.makedirs(d, exist_ok=True)
    rq = urllib.request.Request(f'https://ambientcg.com/get?file={n}_1K-JPG.zip', headers={'User-Agent': 'Mozilla/5.0'})
    z = zipfile.ZipFile(io.BytesIO(urllib.request.urlopen(rq).read()))
    for f in z.namelist():
        if f.endswith('.jpg'):
            open(f'{d}/{os.path.basename(f)}', 'wb').write(z.read(f))
    print(n)
