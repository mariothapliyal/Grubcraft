"""game_atlas.py NEW OLD_PNG LIST OUT: the game's atlas for the new look, in the order of assets/portraits.txt (LIST).
Takes each name's 96 px cut picture from NEW/<faction>/cut/, else keeps the picture of today's atlas (OLD_PNG).
Writes OUT/portraits.png and OUT/portraits.txt (the names, a line a cell), which the game reads from
assets/revamp/portraits/. It leaves the new pictures out if the names are not those of its own list."""
import glob, os, sys
from PIL import Image
new, old, lst, out = sys.argv[1:]
names = [l.split('\t')[0] for l in open(lst).read().splitlines()]
sheet = Image.open(old).convert('RGBA'); kept = []
for i, n in enumerate(names):
    p = glob.glob(f'{new}/*/cut/{glob.escape(n)}.png')
    if len(p) != 1: kept.append(n); continue
    sheet.paste(Image.open(p[0]).convert('RGBA').resize((96, 96)), (i % 16 * 96, i // 16 * 96))
os.makedirs(out, exist_ok=True); sheet.save(f'{out}/portraits.png', optimize=True)
open(f'{out}/portraits.txt', 'w').write(''.join(n + '\n' for n in names))
print(len(names) - len(kept), 'new; kept:', ', '.join(kept))
