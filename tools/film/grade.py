"""Glow and film grade."""
import math, numpy as np
def grade(src, dst, SHOT, seed=1):
    import OpenImageIO as oiio
    i = oiio.ImageInput.open(src); s = i.spec(); n = list(s.channelnames); px = i.read_image('float'); i.close(); ch = lambda k: px[..., [j for j, c in enumerate(n) if c.endswith(k)][0]]
    c = np.stack([ch('Combined.' + k) for k in 'RGB'], -1).astype('f4'); h, w = c.shape[:2]
    X, Y = np.meshgrid((np.arange(w) + .5) / w * 2 - 1, (1 - (np.arange(h) + .5) / h * 2) * h / w)
    # glow round bright things
    b = np.clip(c - 1.2, 0, 14); fy, fx = np.fft.fftfreq(2 * h)[:, None], np.fft.rfftfreq(2 * w)[None]; g = 0
    for r, q in ((3, .10), (14, .06), (60, .045)): K = np.exp(-2 * (math.pi * r * w / 1920) ** 2 * (fx ** 2 + fy ** 2)); g = g + q * np.stack([np.fft.irfft2(np.fft.rfft2(np.pad(b[..., j], ((0, h), (0, w)), 'edge' if 0 else 'constant')) * K, (2 * h, 2 * w))[:h, :w] for j in range(3)], -1)
    c = c + g; mag = np.clip(np.minimum(c[..., 0], c[..., 2]) - c[..., 1], 0, None); grn = np.clip(c[..., 1] - np.maximum(c[..., 0], c[..., 2]), 0, None); c[..., 1] += .62 * mag - .55 * grn   # no lilac, no lawn green
    c = np.clip(c, 0, None) * SHOT.get('ev', .82); lum = c @ np.array([.2126, .7152, .0722])
    x = c * .72; t = (x * (2.51 * x + .03)) / (x * (2.43 * x + .59) + .14); t = np.clip(t, 0, 1); l = t @ np.array([.2126, .7152, .0722]); t = l[..., None] + (t - l[..., None]) * SHOT.get('sat', .92)
    sh, hi = np.clip(1 - l * 2.4, 0, 1)[..., None], np.clip(l * 1.6 - .5, 0, 1)[..., None]; t = t + sh * np.array([-.004, .001, .010]) + hi * np.array([.012, .002, -.018]); t = np.clip(t, 0, 1)
    v = 1 - .30 * np.clip((X ** 2 + (Y * w / h) ** 2 * .6) / 1.6, 0, 1) ** 1.6; t = t * v[..., None]; s_ = np.where(t < .0031308, t * 12.92, 1.055 * np.clip(t, 1e-6, 1) ** (1 / 2.4) - .055); s_ = s_ + np.random.default_rng(seed).normal(0, .009, (h, w, 1)) * (1 - .5 * s_)
    o = (np.clip(s_, 0, 1) * 255 + .5).astype('u1'); q = oiio.ImageOutput.create(dst); q.open(dst, oiio.ImageSpec(w, h, 3, 'uint8')); q.write_image(o); q.close(); print('median light', float(np.median(lum)), flush=True)
