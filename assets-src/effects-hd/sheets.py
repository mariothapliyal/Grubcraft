"""Picture-sheet writing and previews."""
import numpy as np, os, json
from PIL import Image
from scipy.ndimage import gaussian_filter
OUT = os.environ.get('FX_OUT', '/tmp/w/fxout')
def border(n): a = np.clip(np.minimum(np.arange(n), n - 1 - np.arange(n)) / (.07 * n), 0, 1); a = a * a * (3 - 2 * a); return np.outer(a, a)
def grid(fr, cols=8): return np.vstack([np.hstack(fr[i:i + cols]) for i in range(0, len(fr), cols)])
def fill(v, a):                                             # carry colours past the edge so filtering never pulls in black
    s = max(2, v.shape[0] / 24); return np.where(a > .02, v, gaussian_filter(v * a, s) / np.maximum(gaussian_filter(a, s), 1e-5))
def save(name, which, ch, folder=None):
    d = f'{OUT}/{folder or name}'; os.makedirs(d, exist_ok=True); im = (np.clip(np.stack(ch, -1), 0, 1) * 255 + .5).astype(np.uint8); Image.fromarray(im, 'RGBA' if len(ch) == 4 else 'RGB').save(f'{d}/{name}_{which}.png', optimize=True)
def loop(fr, extra):
    n = len(fr) - extra; o = []
    for i in range(n):
        w = i / extra if i < extra else 1.; o.append({k: fr[i][k] * w + fr[n + i][k] * (1 - w) if i < extra else fr[i][k] for k in fr[i]})
    return o
def fire_colour(h): h = np.clip(h, 0, 1.6)[..., None]; return np.concatenate([np.clip(h * 2.6, 0, 1), np.clip(h * 1.5 - .12, 0, 1) ** 1.4, np.clip(h - .55, 0, 1) ** 1.6], -1)
def write(name, fr, kind):
    """kind: fire, smoke (lit six ways + depth) or burst (lit six ways + fire)"""
    b = border(fr[0]['alpha'].shape[0]); D = ('right', 'top', 'back', 'left', 'bottom', 'front', 'depth')
    for f in fr:
        f['alpha'] = f['alpha'] * b; f['fire'] = f['fire'] * b
        for k in D: f[k] = fill(f[k], f['alpha'])
    G = {k: grid([f[k] for f in fr]) for k in fr[0]}
    if kind == 'fire': save(name, 'fire', [G['fire'], G['alpha'], G['depth'], np.maximum(np.clip(G['fire'], 0, 1), G['alpha'])])
    else: save(name, 'light1', [G['right'], G['top'], G['back'], G['alpha']]); save(name, 'light2', [G['left'], G['bottom'], G['front'], G['depth'] if kind == 'smoke' else np.clip(G['fire'], 0, 1)])
def preview(name, fr, tint, kind):
    """what a simple shader makes of eight frames, over ground grey, sun from the upper left"""
    o = []
    for f in [fr[int(i * len(fr) / 8)] for i in range(8)]:
        l = .55 * f['top'] + .45 * f['left'] + .25 * f['front'] + .1; a = f['alpha'][..., None]; bg = np.full((*l.shape, 3), (.30, .31, .27)); c = bg * (1 - a) + np.clip(l[..., None] * np.array(tint), 0, 1) * a
        o.append(1 - (1 - c) * (1 - fire_colour(f['fire'])) if kind != 'smoke' else c)
    os.makedirs(f'{OUT}/_preview', exist_ok=True); im = Image.fromarray((np.clip(np.hstack(o), 0, 1) * 255).astype(np.uint8)); im.resize((1920, 240)).save(f'{OUT}/_preview/{name}.png')
