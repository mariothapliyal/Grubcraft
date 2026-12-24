"""Each army's cloth and lacing in its own colour, baked once into a texture (run under the system Python, which has Pillow)."""
import os, sys, subprocess, hashlib
def dyed(a, n, cache, army, man=True):
    if not army: return a
    out = f"{cache}/{os.path.basename(a)[:-4]}_{hashlib.md5((a + str(os.path.getmtime(os.path.realpath(a)))).encode()).hexdigest()[:8]}_{'indigo' if army > 0 else 'red'}{'' if man else '_flag'}.jpg"
    if not os.path.exists(out): subprocess.run(['python3', '-I', os.path.abspath(__file__), a, n, out, str(army), str(int(man))], check=True)
    return out
if __name__ == '__main__':
    import numpy as np; from PIL import Image, ImageFilter
    a, n, out, army, man = sys.argv[1:]; army, man = int(army), int(man)
    ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
    linear = lambda i: (lambda s: np.where(s < .04045, s / 12.92, ((s + .055) / 1.055) ** 2.4))(np.asarray(i).astype('f4') / 255)
    im = Image.open(a).convert('RGB'); c = linear(im); m = Image.open(n); me = np.asarray(m.convert('RGBA') if m.mode == 'RGBA' else m.convert('RGB').getchannel('B').resize(im.size)); me = (me[..., 3] if me.ndim == 3 else me).astype('f4') / 255   # packed maps keep metal in alpha, plain ones in blue
    f = linear(im.filter(ImageFilter.GaussianBlur(1.6))); r, g, b = f[..., 0], f[..., 1], f[..., 2]; hi = f.max(-1) + 1e-4; H = c.max(-1)[..., None]
    red = ss(.55, .75, (r - np.maximum(g, b)) / hi); blue = ss(.25, .45, (b - r) / hi); v = lambda *x: np.array(x, 'f4'); mix = lambda a, b, t: a + (b - a) * t[..., None]
    if army > 0: c = mix(c, (v(.022, .046, .16) if man else v(.035, .070, .22)) * (.35 + 1.5 * H), np.maximum(red, blue * man))
    elif man: c = mix(c, v(.21, .010, .007) * (.35 + 1.7 * H), np.maximum(red, blue))
    else: c = mix(c, v(.40, .030, .022) * (.25 + 2.6 * H), np.maximum(blue, red))
    if man:   # undyed linen becomes worn, darker cloth
        pale = ss(.08, .16, hi) * (1 - ss(.32, .44, (r - g) / hi)) * ss(.25, .40, (r - b) / hi) * (1 - ss(.15, .4, me)); white = ss(.30, .55, hi) * (1 - ss(.18, .30, (r - b) / hi)) * (1 - ss(.15, .4, me)); c = mix(c, (v(.030, .046, .10) if army > 0 else v(.11, .030, .022)) * (.5 + 1.2 * H), pale * .85); c = c * (1 - .5 * white[..., None])
    c = np.clip(c, 0, 1); s = np.where(c < .0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - .055); os.makedirs(os.path.dirname(out), exist_ok=True); Image.fromarray((s * 255 + .5).astype('u1')).save(out, quality=95, subsampling=0)
