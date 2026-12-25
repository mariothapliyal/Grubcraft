"""python portraits_folk.py OUT: head-and-shoulders pictures of the seven hamlet people, drawn by assets-src/portraits/portraits.py itself
(same light, lens, cloth and outline). OUT/<Name>.png are the atlas's cells (96 px, clear); OUT/large/ holds them at 384 px.
OUT/portraits.png and .txt are the game's atlas with the seven added after its last name."""
import os, sys
from PIL import Image
HERE = os.path.dirname(os.path.abspath(__file__)); f = f'{HERE}/../../portraits/portraits.py'
# the hamlet skeleton calls its hips Root
src = open(f).read().replace("J = {b.name: heads", "J = {{'Root': 'Hips'}.get(b.name, b.name): heads"); g = dict(__name__='portraits', __file__=f); exec(compile(src, f, 'exec'), g)
WHO = {'FolkFarmer': 'folk-farmer-talk', 'FolkPorter': 'folk-porter-talk', 'FolkChild': 'folk-child-talk', 'FolkReeve': 'folk-reeve', 'FolkTrader': 'folk-trader', 'FolkSmith': 'folk-smith', 'FolkGranny': 'folk-granny'}
FRAME = {'FolkFarmer': (1.08, 0, 0), 'FolkChild': (1.08, 0, .06), 'FolkReeve': (.90, 0, -.06), 'FolkTrader': (.82, 0, -.08), 'FolkSmith': (.86, 0, -.08), 'FolkGranny': (.84, 0, -.08)}      # room for a wide hat, a staff, a big head
for n, k in WHO.items(): g['UNITS'].add(n); g['MODEL'][n] = n; g['BUST'].add(n); g['CLOSER'][n] = FRAME.get(n, (1.0, 0, 0))
g['faction'] = (lambda old: lambda n: 'wild' if n in WHO else old(n))(g['faction']); g['folder_of'] = (lambda old: lambda n: ('wild', WHO[n]) if n in WHO else old(n))(g['folder_of'])
out = sys.argv[1]; tmp = '/tmp/folk-portraits'; os.makedirs(out + '/large', exist_ok=True)
for n, k in WHO.items():
    raw = f'/tmp/portrait-{os.getpid()}.png'; g['render'](n, [(f"{g['REVAMP']}/wild/{k}/{k}_lod0.glb", 0, 0, 0, 0)], raw, 64); g['finish'](n, Image.open(raw).convert('RGBA'), tmp)
    Image.open(f'{tmp}/wild/cut/{n}.png').save(f'{out}/{n}.png'); Image.open(f'{tmp}/wild/cut-large/{n}.png').save(f'{out}/large/{n}.png')
P = '/mnt/project-files/assets-src/revamp/packs/portraits'; A = Image.open(f'{P}/portraits.png').convert('RGBA'); L = open(f'{P}/portraits.txt').read().split('\n')[:-1]; names = [l.split('\t')[0] for l in L]; new = [n for n in WHO if n not in names]
Z = Image.new('RGBA', (1536, -(-(len(L) + len(new)) // 16) * 96), (0, 0, 0, 0)); Z.paste(A, (0, 0))
for i, n in enumerate(new, len(L)): Z.paste(Image.open(f'{out}/{n}.png'), (i % 16 * 96, i // 16 * 96))
Z.save(f'{out}/portraits.png', optimize=True); open(f'{out}/portraits.txt', 'w').write(''.join(l + '\n' for l in L + new)); print(len(L), 'names before,', len(L) + len(new), 'now;', Z.size)
