import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from render_tex import render_glb
from PIL import Image, ImageDraw
v = sys.argv[1]; d = sys.argv[2]; out = sys.argv[3]; lod = sys.argv[4] if len(sys.argv) > 4 else '0'; views = sys.argv[5].split(',') if len(sys.argv) > 5 else ['front', 'top']
rows = []
for pose in ['stand', 'brace', 'march1', 'march2']:
    render_glb(f'{d}/yari_{v}_{pose}_lod{lod}.glb', views, f'/tmp/claude-0/work/_s_{pose}.png', res=360, samples=24); rows.append(Image.open(f'/tmp/claude-0/work/_s_{pose}.png'))
M = Image.new('RGB', (rows[0].width * 2, rows[0].height * 2))
# crop each row set into 2 columns grid: poses in 2x2 using first view only if one view
for i, r in enumerate(rows): M.paste(r.crop((0, 0, rows[0].width, rows[0].height)) if False else r.resize((rows[0].width, rows[0].height)), ((i % 2) * rows[0].width, (i // 2) * rows[0].height)) if len(views) == 1 else None
if len(views) > 1:
    M = Image.new('RGB', (rows[0].width, rows[0].height * 4))
    for i, r in enumerate(rows): M.paste(r, (0, i * r.height))
dr = ImageDraw.Draw(M); dr.text((6, 6), f'Blender render (not the game): variant {v} LOD{lod}', fill=(255, 255, 255))
M.save(out); print(out, M.size)
