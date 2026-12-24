"""Download the MakeHuman (CC0) data this build needs: base mesh, targets, default skeleton + weights.
   usage: python fetch_makehuman.py [DEST]   (default /tmp/mh)"""
import sys, os, zipfile, urllib.request
dest = sys.argv[1] if len(sys.argv) > 1 else '/tmp/mh'
os.makedirs(dest, exist_ok=True)
zp = os.path.join(dest, 'mh.zip')
if not os.path.exists(zp):
    urllib.request.urlretrieve('https://github.com/makehumancommunity/makehuman/archive/refs/heads/master.zip', zp)
with zipfile.ZipFile(zp) as z:
    z.extractall(dest)
print('ok', os.listdir(dest))
