#!/usr/bin/env python3
"""Shard Choir ground sets for Grubcraft: choir_frost, choir_plates, choir_shards.

Usage: python3 -I faction_choir.py SETS SOURCES PREVIEWDIR [SET ...]
  SETS        output root; each set goes to SETS/<set>/ (five 1024 JPGs and SOURCE.txt)
  SOURCES     folder holding the fetched Poly Haven sets (fetch.py output, polyhaven_<id>/)
  PREVIEWDIR  folder for <set>_preview.jpg shaded previews
Numpy and Pillow only. Every random draw comes from a seeded generator, so a run repeats exactly.
Maps are made at 2048 and shrunk to 1024 with Lanczos. All noise, warps and Voronoi cells wrap.
Height is in absolute units (0 = bottom, 1 = top); normals are OpenGL (green up).
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

N = 2048
OUT = 1024
LUMA = np.array([0.2126, 0.7152, 0.0722], np.float32)
SEED = {"choir_frost": 101, "choir_plates": 202, "choir_shards": 303}
TARGET_LUMA = {"choir_frost": 0.17, "choir_plates": 0.10, "choir_shards": 0.14}
SOURCE_IDS = {
    "choir_frost": ["mud_cracked_dry_03"],
    "choir_plates": ["marble_cliff_02"],
    "choir_shards": [],
}
MAP_NAMES = ("Color", "NormalGL", "Roughness", "AmbientOcclusion", "Displacement")


# ---------- colour and file helpers ----------

def srgb_to_lin(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(np.float32)


def lin_to_srgb(lin):
    lin = np.clip(lin, 0.0, 1.0)
    return np.where(lin <= 0.0031308, lin * 12.92, 1.055 * np.power(lin, 1 / 2.4) - 0.055).astype(np.float32)


def hexcol(h):
    """'#rrggbb' sRGB -> linear RGB triple."""
    return srgb_to_lin(np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)], np.float32) / 255.0)


def luma(rgb):
    return (rgb @ LUMA).astype(np.float32)


def resize_wrap(a, out):
    """Resize a periodic (tileable) H x W or H x W x C float array to out x out with Lanczos.
    The input is wrapped by a margin before filtering and the margin is cropped after, so the
    filter sees the neighbouring tile at every edge and the result still tiles without a seam."""
    h = a.shape[0]
    scale = out / h
    p = 32                                               # margin in input pixels (even, so it scales exactly)
    if a.ndim == 2:
        a = a[..., None]
        squeeze = True
    else:
        squeeze = False
    ap = np.pad(a, ((p, p), (p, p), (0, 0)), mode="wrap")
    t = int(round((h + 2 * p) * scale))
    q = int(round(p * scale))
    chans = []
    for c in range(ap.shape[2]):
        im = Image.fromarray(ap[..., c].astype(np.float32)).resize((t, t), Image.LANCZOS)
        chans.append(np.asarray(im, np.float32)[q:q + out, q:q + out])
    res = np.stack(chans, -1)
    return res[..., 0] if squeeze else res


def read_rgb(path):
    """JPG -> float HxWx3 in 0..1 (values as stored, not linearised), N x N."""
    arr = np.asarray(Image.open(path).convert("RGB"), np.float32) / 255.0
    return arr if arr.shape[0] == N else resize_wrap(arr, N)


def read_gray(path):
    arr = np.asarray(Image.open(path).convert("L"), np.float32) / 255.0
    return arr if arr.shape[0] == N else resize_wrap(arr, N)


def to8(x):
    return np.clip(x * 255.0 + 0.5, 0, 255).astype(np.uint8)


def down(a):
    """N x N (or N x N x C) float -> OUT x OUT, tile-safe Lanczos."""
    return resize_wrap(a.astype(np.float32), OUT)


# ---------- periodic noise and filters ----------

_FREQ = {}


def freq(n=N):
    if n not in _FREQ:
        f = np.fft.fftfreq(n).astype(np.float32)
        fy, fx = np.meshgrid(f, f, indexing="ij")
        _FREQ[n] = np.sqrt(fx * fx + fy * fy)
    return _FREQ[n]


def zscore(a):
    return ((a - a.mean()) / (a.std() + 1e-12)).astype(np.float32)


def pnoise(rng, beta=2.0):
    """Periodic noise, power spectrum ~ f^-beta, zero mean and unit std. Larger beta = smoother."""
    f = np.maximum(freq(), 1.0 / N)
    spec = np.fft.fft2(rng.standard_normal((N, N)).astype(np.float32))
    spec *= f ** (-beta / 2.0)
    spec[0, 0] = 0
    return zscore(np.fft.ifft2(spec).real.astype(np.float32))


def gblur(a, sigma):
    """Periodic Gaussian blur, sigma in pixels."""
    g = np.exp(-2.0 * (np.pi * sigma * freq(a.shape[0])) ** 2).astype(np.float32)
    return np.fft.ifft2(np.fft.fft2(a) * g).real.astype(np.float32)


def sstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return (t * t * (3.0 - 2.0 * t)).astype(np.float32)


def normal_from_height(h, strength):
    """OpenGL normal vectors (x right, y up = toward the top of the image, z out) from height h."""
    dc = 0.5 * (np.roll(h, -1, 1) - np.roll(h, 1, 1))
    dr = 0.5 * (np.roll(h, -1, 0) - np.roll(h, 1, 0))
    nx = -strength * dc
    ny = strength * dr          # row index grows downward, so rising toward the bottom faces the top
    ln = np.sqrt(nx * nx + ny * ny + 1.0)
    return np.stack([nx / ln, ny / ln, 1.0 / ln], -1).astype(np.float32)


def blend_normals(a, b, w):
    x = a[..., 0] + w * b[..., 0]
    y = a[..., 1] + w * b[..., 1]
    ln = np.sqrt(x * x + y * y + 1.0)
    return np.stack([x / ln, y / ln, 1.0 / ln], -1).astype(np.float32)


def decode_normal(path):
    return (read_rgb(path) * 2.0 - 1.0).astype(np.float32)


def voronoi(rng, G, X, Y):
    """Jittered G x G Voronoi on the periodic N x N grid, evaluated at (possibly warped) X, Y.
    Returns F1, F2 (distances in pixels) and the cell id of the nearest point per pixel."""
    cs = N / G
    jit = rng.uniform(0.15, 0.85, size=(G, G, 2)).astype(np.float32)
    X = np.mod(X, N).astype(np.float32)
    Y = np.mod(Y, N).astype(np.float32)
    cx = np.floor(X / cs).astype(np.int64)
    cy = np.floor(Y / cs).astype(np.int64)
    key = (cy * G + cx).ravel()
    order = np.argsort(key, kind="stable")
    bounds = np.concatenate([[0], np.cumsum(np.bincount(key, minlength=G * G))])
    Xf, Yf = X.ravel(), Y.ravel()
    F1 = np.zeros(N * N, np.float32)
    F2 = np.zeros(N * N, np.float32)
    ID = np.zeros(N * N, np.int64)
    for gy in range(G):
        for gx in range(G):
            g = gy * G + gx
            idx = order[bounds[g]:bounds[g + 1]]
            if idx.size == 0:
                continue
            px = Xf[idx][:, None]
            py = Yf[idx][:, None]
            qx, qy, qid = [], [], []
            for dy in range(-2, 3):
                for dx in range(-2, 3):
                    ry, rx = (gy + dy) % G, (gx + dx) % G
                    # unwrapped index gives the periodic copy of the point, so no wrap test is needed
                    qx.append((gx + dx + jit[ry, rx, 0]) * cs)
                    qy.append((gy + dy + jit[ry, rx, 1]) * cs)
                    qid.append(ry * G + rx)
            qx = np.array(qx, np.float32)[None, :]
            qy = np.array(qy, np.float32)[None, :]
            d = np.sqrt((px - qx) ** 2 + (py - qy) ** 2)
            part = np.partition(d, 1, axis=1)
            F1[idx] = part[:, 0]
            F2[idx] = part[:, 1]
            ID[idx] = np.array(qid)[np.argmin(d, axis=1)]
    return F1.reshape(N, N), F2.reshape(N, N), ID.reshape(N, N)


def grid_xy():
    a = np.arange(N, dtype=np.float32)
    return np.meshgrid(a, a)  # X varies along columns, Y along rows


# ---------- set builders: each returns linear albedo, normal, roughness, AO and height at N x N ----------

def flatten_wide(alb):
    """Remove large light and dark patches: divide by the colour's own wide periodic blur
    (sigma 130 px at 1024), clipped to about +-25 percent, so no big patch repeats in a tiling."""
    wide = gblur(luma(alb), 260.0)
    ratio = np.clip(wide.mean() / np.maximum(wide, 1e-6), 0.8, 1.25).astype(np.float32)
    return alb * ratio[..., None]


def make_frost(rng, src):
    mud = read_gray(src["mud_cracked_dry_03"]["Displacement"])   # cracks dark, plates grey and curled
    m = np.clip((mud - np.percentile(mud, 1)) / (np.percentile(mud, 99) - np.percentile(mud, 1)), 0, 1)
    gx = 0.5 * (np.roll(m, -1, 1) - np.roll(m, 1, 1))
    gy = 0.5 * (np.roll(m, -1, 0) - np.roll(m, 1, 0))
    gm = np.sqrt(gx * gx + gy * gy)
    rim = sstep(0.004, 0.02, gblur(gm, 3.0))             # curled, brighter plate rims
    gap = 1.0 - sstep(0.08, 0.20, m)                      # darker soil in the cracks
    salt = sstep(0.30, 0.65, m) * (1 - 0.7 * gap)         # salt crust on the plates

    soil = hexcol("#1f2430")                              # blue-grey soil in the gaps
    crust = hexcol("#d4d2e4")                             # grey-lavender crust, low saturation
    albedo = soil + (crust - soil) * salt[..., None]
    albedo += (0.35 * rim * salt)[..., None] * np.array([1.0, 1.0, 1.05], np.float32)
    sparkle = sstep(1.6, 2.6, pnoise(rng, 0.7))           # crystal grain glints
    albedo *= (1 + 0.05 * pnoise(rng, 1.0) + 0.10 * sparkle)[..., None]

    # feathery hoarfrost needles along the rims, drawn as short curved strokes
    canvas = Image.new("L", (N, N), 0)
    dr = ImageDraw.Draw(canvas)
    cand = 400000
    xs = rng.uniform(0, N, cand)
    ys = rng.uniform(0, N, cand)
    xi, yi = xs.astype(int) % N, ys.astype(int) % N
    keep = rng.random(cand) < 0.30 * rim[yi, xi]
    rim_dir = np.arctan2(gy, gx)[yi, xi] + np.pi / 2 + rng.normal(0, 0.45, cand)
    length = rng.uniform(8.0, 18.0, cand)
    bright = rng.uniform(150, 255, cand)
    for x, y, a, L, b in zip(xs[keep], ys[keep], rim_dir[keep], length[keep], bright[keep]):
        pts = []
        for s in (0.0, 0.5, 1.0):
            ang = a + 0.5 * np.sin(s * 3.0 + x * 0.01)
            pts.append((x + s * L * np.cos(ang), y + s * L * np.sin(ang)))
        for ox in ((-N, 0, N) if (x < L + 2 or x > N - L - 2) else (0,)):
            for oy in ((-N, 0, N) if (y < L + 2 or y > N - L - 2) else (0,)):
                dr.line([(px + ox, py + oy) for px, py in pts], fill=int(b), width=2)
    needle = np.asarray(canvas, np.float32) / 255.0
    albedo += (needle * 0.40)[..., None] * np.array([1.0, 1.0, 1.06], np.float32)

    h = 0.15 + 0.60 * m + 0.10 * rim + 0.12 * needle - 0.10 * gap
    h = np.clip(h, 0.0, 1.0).astype(np.float32)
    normal = normal_from_height(h, 7.0)
    mud_n = decode_normal(src["mud_cracked_dry_03"]["NormalGL"])
    normal = blend_normals(normal, mud_n, 0.3)
    cav = h - gblur(h, 6)
    scan_ao = read_gray(src["mud_cracked_dry_03"]["AmbientOcclusion"])
    ao = np.clip(1.0 + 3.0 * cav, 0.4, 1.0) * (0.7 + 0.3 * scan_ao) * (1 - 0.35 * gap)
    rough = np.clip(0.58 - 0.18 * salt - 0.14 * sparkle - 0.10 * needle + 0.03 * pnoise(rng, 1.2), 0.30, 0.70)
    albedo = flatten_wide(albedo)
    return dict(albedo=albedo, normal=normal, rough=rough.astype(np.float32),
                ao=ao.astype(np.float32), disp=h)


def make_plates(rng, src):
    marb = srgb_to_lin(read_rgb(src["marble_cliff_02"]["Color"]))
    ml = zscore(luma(marb))
    cloud = zscore(gblur(ml, 40))                         # cloudy depth inside each plate
    cloud_fine = zscore(gblur(ml, 14))
    vein = gblur(ml, 1.5) - gblur(ml, 6)
    vein = vein / (vein.std() + 1e-9)

    X0, Y0 = grid_xy()
    # slight low-frequency warp only, so the fractures stay straight-ish like broken glass or slate
    wx = 22 * pnoise(rng, 3.2)
    wy = 22 * pnoise(rng, 3.2)
    G = 5
    F1, F2, cid = voronoi(rng, G, X0 + wx, Y0 + wy)
    de = 0.5 * (F2 - F1)
    crack = 1.0 - sstep(1.2, 2.8, de)
    bev = sstep(2.5, 12.0, de)

    # secondary hairline cracks that stop inside the plates
    Fh1, Fh2, _ = voronoi(rng, 9, X0 + wx * 0.5, Y0 + wy * 0.5)
    hair = (1.0 - sstep(0.8, 1.8, 0.5 * (Fh2 - Fh1))) * sstep(-0.4, 0.4, pnoise(rng, 2.4))

    # a few plates broken into shards by a further straight-ish split
    broken = (rng.random(G * G) < 0.15)
    F31, F32, _ = voronoi(rng, 3, X0, Y0)
    split = (1.0 - sstep(1.2, 3.0, 0.5 * (F32 - F31))) * broken[cid]

    tone = rng.uniform(0, 1, G * G).astype(np.float32)[cid]
    A = hexcol("#4c5160")                                 # grey slate
    B = hexcol("#585a6c")                                 # grey with a cool violet cast
    albedo = A + (B - A) * (0.5 * tone)[..., None]
    albedo *= (1 + 0.12 * cloud + 0.05 * cloud_fine + 0.10 * vein + 0.04 * bev)[..., None]
    albedo *= (1 + 0.012 * pnoise(rng, 1.8))[..., None]
    dark = hexcol("#1e2230")
    fracture = np.maximum(np.maximum(crack, 0.8 * hair), 0.8 * split)
    albedo = albedo * (1 - fracture)[..., None] + dark * fracture[..., None]

    floor = 0.05 + 0.03 * sstep(-1, 1, pnoise(rng, 2.0))
    plate_h = 0.60 + 0.12 * rng.uniform(0, 1, G * G).astype(np.float32)[cid]
    bev_all = bev * (1 - 0.8 * np.maximum(0.8 * hair, 0.8 * split))
    h = floor + (plate_h - floor) * bev_all
    h = h + 0.006 * pnoise(rng, 2.0) * bev_all
    h = np.clip(h, 0.0, 1.0).astype(np.float32)
    normal = normal_from_height(h, 8.0)

    rough_plate = 0.17 + 0.10 * sstep(-1.5, 1.5, cloud) + 0.02 * tone
    rough = rough_plate * (1 - fracture) + 0.80 * fracture
    cav = h - gblur(h, 6)
    ao = (1.0 - 0.55 * fracture) * np.clip(1.0 + 3.0 * cav, 0.5, 1.0)
    albedo = flatten_wide(albedo)
    return dict(albedo=albedo.astype(np.float32), normal=normal, rough=rough.astype(np.float32),
                ao=ao.astype(np.float32), disp=h)


def make_shards(rng, src=None):
    rock = hexcol("#262b35")                              # dark blue-grey rock between clusters
    grain = pnoise(rng, 1.3)
    albedo = rock * (1 + 0.08 * grain)[..., None]
    H = (0.06 + 0.025 * sstep(-1, 1, grain)).astype(np.float32)
    R = np.clip(0.42 + 0.08 * grain, 0.30, 0.55).astype(np.float32)
    C = albedo.astype(np.float32).copy()

    smoky = hexcol("#4d4f5b")                             # smoky grey quartz
    amethyst = hexcol("#7d7196")                          # pale amethyst, low saturation
    white = hexcol("#e4e6ec")                             # clear tips
    h30 = np.cos(np.pi / 6)

    placed = 0
    for _ in range(90):                                   # radiating clusters from common centres
        cxy = rng.uniform(0, N, 2)
        cr = np.exp(rng.uniform(np.log(0.07), np.log(0.14))) * N
        n_in = int(rng.integers(8, 18))
        for _ in range(n_in):
            r = cr * np.sqrt(rng.random())
            phi = rng.uniform(0, 2 * np.pi)
            px_, py_ = cxy[0] + r * np.cos(phi), cxy[1] + r * np.sin(phi)
            if rng.random() < 0.08:
                length = 0.09 * N * rng.uniform(1.0, 1.35)      # a few big ones
            else:
                length = np.exp(rng.uniform(np.log(0.02), np.log(0.085))) * N
            Lh = length / 2.0
            Wh = Lh * rng.uniform(0.40, 0.60)                  # six-sided prism, chunky
            th = rng.uniform(0, 2 * np.pi) if rng.random() < 0.5 else phi + rng.normal(0, 0.7)   # mixed lean
            hmax = rng.uniform(0.45, 1.0)
            rough_s = 0.12 + 0.12 * rng.random()
            shade = 1 + rng.normal(0, 0.22, 6)                 # facets differ clearly in tone

            Rw = int(Lh) + 3
            o = np.arange(-Rw, Rw + 1)
            dx, dy = np.meshgrid(o, o)
            ca, sa = np.cos(th), np.sin(th)
            u = (dx * ca + dy * sa) / Lh                       # +u is toward the tip
            v = (-dx * sa + dy * ca) / Wh
            A = np.stack([u * h30 + 0.5 * v, v, -u * h30 + 0.5 * v])
            k = np.abs(A).argmax(0)
            val = np.take_along_axis(A, k[None], 0)[0]
            D = np.abs(val) / 0.866
            sector = 2 * k + (val > 0)
            f = np.clip(1.0 - D, 0.0, 1.0)
            taper = np.sqrt(np.clip((1.0 - u) / 1.25, 0.0, 1.0))  # pointed tip at +u
            tilt = 1.0 + 0.25 * v                              # top plane leans: facets differ
            hs = (hmax * np.clip(f * 2.0, 0.0, 1.0) * taper * tilt).astype(np.float32)
            hs = np.maximum(hs, 0)

            t = rng.beta(2.0, 2.0)
            col = smoky + (amethyst - smoky) * t
            tipw = np.clip((u - 0.35) / 0.65, 0.0, 1.0) ** 2 * 0.6
            colpix = (col[None, None, :] * shade[sector][..., None]
                      * (0.85 + 0.25 * np.clip(hs / hmax, 0, 1))[..., None])
            colpix = colpix * (1 - tipw[..., None]) + white[None, None, :] * tipw[..., None]
            colpix = colpix.astype(np.float32)

            ix, iy = int(px_) % N, int(py_) % N
            ry = (iy + o) % N
            rx = (ix + o) % N
            sub = np.ix_(ry, rx)
            cur = H[sub]
            upd = hs > cur
            if not upd.any():
                continue
            H[sub] = np.where(upd, hs, cur)
            C[sub] = np.where(upd[..., None], colpix, C[sub])
            R[sub] = np.where(upd, rough_s, R[sub])
            placed += 1

    cav = H - gblur(H, 10)
    ao = np.clip(1.0 + 2.5 * cav, 0.35, 1.0).astype(np.float32)
    albedo = C * (0.8 + 0.2 * ao)[..., None]
    normal = normal_from_height(H, 16.0)
    print(f"  shards stamped: {placed}")
    albedo = flatten_wide(albedo)
    return dict(albedo=albedo.astype(np.float32), normal=normal, rough=R,
                ao=ao, disp=np.clip(H, 0.0, 1.0).astype(np.float32))


BUILDERS = {"choir_frost": make_frost, "choir_plates": make_plates, "choir_shards": make_shards}


# ---------- output ----------

def shade_preview(maps, path):
    """2 x 2 repeats, lit from the upper left at 45 degrees, for an art check by eye."""
    alb = np.tile(maps["albedo_s"], (2, 2, 1))
    nrm = np.tile(maps["normal_s"], (2, 2, 1))
    ao = np.tile(maps["ao_s"], (2, 2))
    L = np.array([-1.0, 1.0, 1.414], np.float32)
    L /= np.linalg.norm(L)
    ndl = np.clip(nrm @ L, 0, 1)
    shade = alb * (ao * (0.25 + 0.75 * ndl / 0.707))[..., None]
    img = Image.fromarray(to8(lin_to_srgb(shade))).resize((1024, 1024), Image.LANCZOS)
    img.save(path, quality=90)


def save_set(name, maps, outroot, previewdir, src_texts):
    d = outroot / name
    d.mkdir(parents=True, exist_ok=True)
    target = TARGET_LUMA[name]
    alb = maps["albedo"]
    alb = alb * (target / float(luma(alb).mean()))
    alb = np.clip(alb, 0.0, 1.0)
    alb_s = down(alb)
    nrm = down(maps["normal"])
    nrm = nrm / np.linalg.norm(nrm, axis=-1, keepdims=True)
    rough_s = np.clip(down(maps["rough"]), 0, 1)
    ao_s = np.clip(down(maps["ao"]), 0, 1)
    disp_s = np.clip(down(maps["disp"]), 0, 1)

    Image.fromarray(to8(lin_to_srgb(alb_s))).save(d / f"{name}_Color.jpg", quality=95)
    Image.fromarray(to8(0.5 + 0.5 * nrm)).save(d / f"{name}_NormalGL.jpg", quality=95)
    Image.fromarray(to8(rough_s)).save(d / f"{name}_Roughness.jpg", quality=95)
    Image.fromarray(to8(ao_s)).save(d / f"{name}_AmbientOcclusion.jpg", quality=95)
    Image.fromarray(to8(disp_s)).save(d / f"{name}_Displacement.jpg", quality=95)
    (d / "SOURCE.txt").write_text(src_texts)

    shade_preview({"albedo_s": alb_s, "normal_s": nrm, "ao_s": ao_s},
                  Path(previewdir) / f"{name}_preview.jpg")
    print(f"{name}: mean linear luma {float(luma(alb_s).mean()):.3f}, "
          f"rough {rough_s.min():.2f}-{rough_s.max():.2f}, disp {disp_s.min():.2f}-{disp_s.max():.2f}")


def source_note(name, sources):
    lines = [f"{name}: made by our own script (tools/ground_textures/faction_choir.py, seed {SEED[name]}), "
             "numpy and pillow only, seeded and periodic. Height, cracks, Voronoi plates, needles and "
             "shards, normals and AO are the script's own work."]
    ids = SOURCE_IDS[name]
    if ids:
        lines.append("CC0 sets used as the starting point (recoloured and reworked by the script):")
        for sid in ids:
            lines.append("")
            lines.append(sources[sid].read_text().rstrip())
    else:
        lines.append("No scanned set used.")
    return "\n".join(lines) + "\n"


def load_sources(sources_dir):
    found = {}
    for sid in {s for ids in SOURCE_IDS.values() for s in ids}:
        d = Path(sources_dir) / f"polyhaven_{sid}"
        found[sid] = d / "SOURCE.txt"
        found[sid + "_dir"] = d
    return found


def main():
    if len(sys.argv) < 4:
        raise SystemExit(__doc__)
    outroot = Path(sys.argv[1])
    srcroot = Path(sys.argv[2])
    previewdir = Path(sys.argv[3])
    names = sys.argv[4:] or list(BUILDERS)
    sourcefiles = load_sources(srcroot)
    for name in names:
        print(name)
        rng = np.random.default_rng(SEED[name])
        src = {}
        for sid in SOURCE_IDS[name]:
            d = sourcefiles[sid + "_dir"]
            src[sid] = {m: next(d.glob(f"*_{m}.jpg")) for m in MAP_NAMES}
        maps = BUILDERS[name](rng, src) if src else BUILDERS[name](rng)
        texts = source_note(name, sourcefiles)
        save_set(name, maps, outroot, previewdir, texts)


if __name__ == "__main__":
    main()
