#!/usr/bin/env python3
"""Carrion Concord ground sets: concord_ash, concord_slabs, concord_bones.

Usage: python3 -I faction_concord.py [SETS_DIR] [PREVIEW_DIR] [SET_NAME ...]

Reads the CC0 Poly Haven sources already fetched with fetch.py into SETS_DIR
(mud_cracked_dry_riverbed_002, moon_dusted_03, monastery_stone_floor,
dirt_floor), writes SETS_DIR/<set>/ with five 1024 JPGs and a SOURCE.txt, and
writes shaded previews to PREVIEW_DIR. Everything is seeded and periodic, so
the sets tile. Work is done at 2048 and shrunk to 1024 with Lanczos over a
wrapped margin so the edges match.
"""
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image

DEFAULT_SETS = Path("sets")
DEFAULT_PREVIEW = Path("previews")
N = 2048      # working size
OUT = 1024    # shipped size
PAD = 32      # wrapped margin for resampling
LUMA = np.array([0.2126, 0.7152, 0.0722], np.float32)
WARM = np.array([1.03, 1.0, 0.93], np.float32)

# linear-light palettes
ASH_DARK = np.array([0.085, 0.082, 0.078], np.float32)
ASH_MID = np.array([0.17, 0.165, 0.155], np.float32)
ASH_PALE = np.array([0.31, 0.30, 0.28], np.float32)
ASH_POWDER = np.array([0.40, 0.39, 0.37], np.float32)
IVORY = np.array([0.42, 0.38, 0.30], np.float32)
BROWN = np.array([0.20, 0.155, 0.10], np.float32)
DIRT = np.array([0.07, 0.063, 0.05], np.float32)
SLAB_DARK = np.array([0.012, 0.012, 0.013], np.float32)
SLAB_MID = np.array([0.06, 0.06, 0.062], np.float32)
SLAB_LIGHT = np.array([0.15, 0.148, 0.142], np.float32)
JOINT_ASH = np.array([0.20, 0.195, 0.185], np.float32)
DUST = np.array([0.20, 0.195, 0.185], np.float32)
EXPOSED = np.array([0.13, 0.125, 0.12], np.float32)
GROUND_DARK = np.array([0.045, 0.042, 0.038], np.float32)
GROUND_MID = np.array([0.12, 0.113, 0.105], np.float32)
GROUND_LIGHT = np.array([0.25, 0.24, 0.225], np.float32)
BONE_DUST = np.array([0.42, 0.41, 0.39], np.float32)


# ---------------------------------------------------------------- colour
def srgb_to_lin(x):
    x = np.asarray(x, np.float32)
    return np.where(x <= 0.04045, x / 12.92, ((x + 0.055) / 1.055) ** 2.4).astype(np.float32)


def lin_to_srgb(x):
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, x * 12.92, 1.055 * np.power(x, 1 / 2.4) - 0.055).astype(np.float32)


def luma(rgb):
    return (rgb * LUMA).sum(-1).astype(np.float32)


def set_luma(col, target):
    """Scale linear colour so its mean linear luma is target."""
    m = float(luma(col).mean())
    return np.clip(col * (target / (m + 1e-9)), 0.0, 1.0).astype(np.float32)


def flatten(col, sigma=260.0):
    """Remove brightness variation wider than about a quarter of the image:
    divide by the colour's own wide wrapped blur (sigma 130 px at 1024)."""
    L = luma(col) + 1e-4
    B = blur(L, sigma) + 1e-4
    k = np.clip(float(L.mean()) / B, 0.5, 2.0)
    return (col * k[..., None]).astype(np.float32)


def ramp3(t, c0, c1, c2):
    t = np.clip(t, 0, 1)[..., None]
    lo = c0 + (c1 - c0) * np.clip(2 * t, 0, 1)
    hi = c1 + (c2 - c1) * np.clip(2 * t - 1, 0, 1)
    return np.where(t < 0.5, lo, hi).astype(np.float32)


def mixc(a, b, t):
    t = np.asarray(t, np.float32)
    if t.ndim == a.ndim - 1:
        t = t[..., None]
    return (a + (b - a) * t).astype(np.float32)


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return (t * t * (3 - 2 * t)).astype(np.float32)


def norm01(a):
    return ((a - a.min()) / (a.max() - a.min() + 1e-12)).astype(np.float32)


def norm_pct(a):
    lo, hi = np.percentile(a, [0.2, 99.8])
    return np.clip((a - lo) / (hi - lo + 1e-12), 0, 1).astype(np.float32)


# ---------------------------------------------------------------- resampling
def resize_wrap(a, out_n):
    """Lanczos resize of a periodic (H,W) or (H,W,C) array, using a wrapped margin."""
    h = a.shape[0]
    scale = out_n / h
    padded = np.pad(a, [(PAD, PAD), (PAD, PAD)] + [(0, 0)] * (a.ndim - 2), mode="wrap")
    crop = int(round(PAD * scale))
    size = out_n + 2 * crop
    chans = a.shape[2] if a.ndim == 3 else 1
    res = np.empty((size, size, chans), np.float32)
    for c in range(chans):
        src = padded[..., c] if a.ndim == 3 else padded
        im = Image.fromarray(np.ascontiguousarray(src, dtype=np.float32), mode="F")
        res[..., c] = np.asarray(im.resize((size, size), Image.Resampling.LANCZOS))
    res = res[crop:crop + out_n, crop:crop + out_n]
    return res if a.ndim == 3 else res[..., 0]


# ---------------------------------------------------------------- periodic noise
def freq_grids(n):
    fy = np.fft.fftfreq(n)[:, None]
    fx = np.fft.rfftfreq(n)[None, :]
    return fy, fx


def pnoise(n, beta, rng):
    """Periodic noise with power spectrum |k|^-beta, zero mean, unit std."""
    fy, fx = freq_grids(n)
    k = np.sqrt(fx * fx + fy * fy) * n
    k[0, 0] = 1.0
    amp = k ** (-beta / 2.0)
    amp[0, 0] = 0.0
    z = rng.standard_normal((n, n // 2 + 1)) + 1j * rng.standard_normal((n, n // 2 + 1))
    f = np.fft.irfft2(z * amp, s=(n, n))
    return ((f - f.mean()) / (f.std() + 1e-12)).astype(np.float32)


def blur(a, sigma):
    fy, fx = freq_grids(a.shape[0])
    g = np.exp(-2.0 * (np.pi * sigma) ** 2 * (fx * fx + fy * fy))
    return np.fft.irfft2(np.fft.rfft2(a) * g, s=a.shape).astype(np.float32)


def grad(h):
    gx = 0.5 * (np.roll(h, -1, 1) - np.roll(h, 1, 1))
    gy = 0.5 * (np.roll(h, -1, 0) - np.roll(h, 1, 0))
    return gx, gy


# ---------------------------------------------------------------- normals
def height_normals(h, slope):
    """Tangent-plane x and y from height, scaled so the RMS slope is `slope`.
    OpenGL convention: +y (green up) points to the top of the image, where row index falls."""
    gx, gy = grad(h)
    k = slope / (np.sqrt(np.mean(gx * gx + gy * gy)) + 1e-9)
    return -k * gx, k * gy


def combine_normals(nx, ny, scan_rgb, weight):
    sx = 2.0 * scan_rgb[..., 0] - 1.0
    sy = 2.0 * scan_rgb[..., 1] - 1.0
    X = nx + weight * sx
    Y = ny + weight * sy
    Z = np.ones_like(X)
    L = np.sqrt(X * X + Y * Y + Z * Z)
    return np.stack([0.5 + 0.5 * X / L, 0.5 + 0.5 * Y / L, 0.5 + 0.5 * Z / L], -1).astype(np.float32)


# ---------------------------------------------------------------- stamping
def patch(cx, cy, R):
    cx, cy = int(round(cx)) % N, int(round(cy)) % N
    o = np.arange(-R, R + 1)
    ys = (cy + o) % N
    xs = (cx + o) % N
    oy, ox = np.meshgrid(o, o, indexing="ij")
    return ys, xs, ox.astype(np.float32), oy.astype(np.float32)


def put_max(buf, ys, xs, val, cbuf=None, col=None):
    """Write val into buf where it is higher (wrapped indices); carry colour along."""
    ix = np.ix_(ys, xs)
    cur = buf[ix]
    m = val > cur
    buf[ix] = np.where(m, val, cur)
    if cbuf is not None:
        cbuf[ix] = np.where(m[..., None], col, cbuf[ix])


def profile(d, rr, hmax):
    """Rounded cross-section: height rises as a quarter circle from the edge of a shape of
    signed distance d (negative inside) over a rim of width rr."""
    t = np.clip(-d / rr, 0.0, 1.0)
    return (hmax * np.sqrt(np.clip(1.0 - (1.0 - t) ** 2, 0.0, 1.0))).astype(np.float32)


def capsule(ox, oy, ang, a, r):
    c, s = np.cos(ang), np.sin(ang)
    u = ox * c + oy * s
    v = -ox * s + oy * c
    cu = np.clip(u, -a, a)
    return (np.sqrt((u - cu) ** 2 + v * v) - r).astype(np.float32), u, v


def blob(buf, cx, cy, r, amp):
    R = int(3 * r) + 1
    ys, xs, ox, oy = patch(cx, cy, R)
    put_max(buf, ys, xs, (amp * np.exp(-(ox * ox + oy * oy) / (2 * r * r))).astype(np.float32))


def smin(a, b, k):
    h = np.maximum(k - np.abs(a - b), 0.0) / k
    return (np.minimum(a, b) - h * h * k * 0.25).astype(np.float32)


# ---------------------------------------------------------------- sources
def source(root, asset, suffix, grey):
    d = root / f"polyhaven_{asset}"
    hits = sorted(d.glob(f"*_{suffix}.jpg"))
    if len(hits) != 1:
        raise SystemExit(f"{d}: expected one *_{suffix}.jpg, found {len(hits)}")
    a = np.asarray(Image.open(hits[0]).convert("RGB")).astype(np.float32) / 255.0
    if a.shape[0] != N:
        a = resize_wrap(a, N)
    a = np.clip(a, 0.0, 1.0)  # Lanczos overshoots slightly
    return a[..., 0] if grey else a


def source_lines(root, assets):
    lines = ["source: Poly Haven (https://polyhaven.com), CC0 1.0 public domain dedication"]
    for a in assets:
        txt = (root / f"polyhaven_{a}" / "SOURCE.txt").read_text().splitlines()
        page = next((x[5:].strip() for x in txt if x.startswith("page:")), "")
        lines.append(f"base map: {a} ({page})")
    lines.append("made by our own script: tools/ground_textures/faction_concord.py "
                 "(height-driven reworking of the base maps, procedural shapes for the rest)")
    return lines


# ---------------------------------------------------------------- concord_ash
def build_ash(root, rng):
    mud, moon = "mud_cracked_dry_riverbed_002", "moon_dusted_03"
    mud_lin = srgb_to_lin(source(root, mud, "Color", False))
    hm = norm01(source(root, mud, "Displacement", True))
    mud_l = norm01(luma(mud_lin))
    mud_ao = source(root, mud, "AmbientOcclusion", True)
    mud_n = source(root, mud, "NormalGL", False)
    mh = norm01(source(root, moon, "Displacement", True))
    pd = mh - blur(mh, 6.0)
    pd = pd / (pd.std() + 1e-9)

    # a third of the area is drifted over smoothly; the rest keeps softened cracks
    # many small drifts (about 1/10 to 1/5 of the image each), soft irregular edges that
    # follow the height: powder settles in cracks and hollows first
    D = pnoise(N, 2.4, rng)
    thr = np.quantile(D, 2.0 / 3.0)
    drift = smoothstep(thr - 0.35, thr + 0.35, D + 0.8 * (0.5 - hm))
    hms = 0.5 * hm + 0.5 * blur(hm, 2.5)
    xg = np.arange(N, dtype=np.float32)[None, :]
    yg = np.arange(N, dtype=np.float32)[:, None]
    ripple = 0.006 * np.sin(2 * np.pi * (4 * xg + 3 * yg) / N + 3 * pnoise(N, 3.0, rng))
    hd = blur(hm, 6.0) + 0.02 * pnoise(N, 3.0, rng) + ripple
    H = (1 - drift) * hms + drift * hd + drift * 0.010 * pd
    # plates curl up a little at their edges (where the mud cracks run)
    gx_, gy_ = grad(hm)
    rim = norm01(np.hypot(gx_, gy_))
    H = H + 0.04 * rim * (hm > 0.35)
    # powder fills some of the cracks, in patches
    D2 = pnoise(N, 2.6, rng)
    crack = smoothstep(0.55, 0.25, hm)
    fill = smoothstep(0.2, 1.0, D2) * crack
    H = H + 0.15 * fill
    mud_s = (1 - drift) * mud_l + drift * blur(mud_l, 10.0)

    # charcoal specks and bone splinters pressed in
    Ch = np.zeros((N, N), np.float32)
    for _ in range(520):
        r = 0.8 + 2.0 * rng.random() ** 2
        cx, cy = rng.random(2) * N
        blob(Ch, cx, cy, r, 0.9)
    Sp = np.zeros((N, N), np.float32)
    SpC = np.zeros((N, N, 3), np.float32)
    for _ in range(230):
        L = 8 + 14 * rng.random()
        r = 0.9 + 0.7 * rng.random()
        ang = rng.random() * np.pi
        cx, cy = rng.random(2) * N
        ys, xs, ox, oy = patch(cx, cy, int(L) + 4)
        d, _, _ = capsule(ox, oy, ang, L / 2 - r, r)
        put_max(Sp, ys, xs, 0.02 * profile(d, r, 1.0), SpC, IVORY * (0.85 + 0.3 * rng.random()))
    H = H + Sp

    t = np.clip(0.5 * norm01(H) + 0.5 * mud_s, 0, 1)
    col = ramp3(t, ASH_DARK, ASH_MID, ASH_PALE)
    # plates differ: some paler, some darker
    col = col * (1 + 0.22 * np.clip(pnoise(N, 2.2, rng), -2, 2))[..., None]
    col = mixc(col, ASH_POWDER, np.clip(0.6 * drift * (0.6 + 0.4 * mh) + 0.5 * fill, 0, 1))
    col = col * (1 - 0.6 * Ch)[..., None]
    sm = np.clip(Sp / 0.01, 0, 1)
    col = mixc(col, SpC, 0.85 * sm)
    col = (col * WARM).astype(np.float32)
    col = set_luma(flatten(col), 0.14)

    nx, ny = height_normals(H, 0.22)
    nrm = combine_normals(nx, ny, mud_n, 0.6)
    cav = H - blur(H, 5.0)
    cav = cav / (cav.std() + 1e-9)
    ao = np.clip(1 + 0.12 * cav, 0.45, 1.0) * np.sqrt(mud_ao)
    rough = np.clip(0.9 - 0.08 * drift + 0.05 * pd, 0.55, 1.0)
    return col, nrm, rough, ao, norm_pct(H), [mud, moon]


# ---------------------------------------------------------------- concord_slabs
def build_slabs(root, rng):
    st, moon = "monastery_stone_floor", "moon_dusted_03"
    col0 = srgb_to_lin(source(root, st, "Color", False))
    hs = norm01(source(root, st, "Displacement", True))
    l = norm01(luma(col0))
    nsrc = source(root, st, "NormalGL", False)
    rsrc = norm01(source(root, st, "Roughness", True))
    aosrc = source(root, st, "AmbientOcclusion", True)
    mh = norm01(source(root, moon, "Displacement", True))

    # joints are the low ground between stones
    thr = np.quantile(hs, 0.25)
    J = smoothstep(thr + 0.03, thr - 0.03, hs)

    G = pnoise(N, 2.6, rng)
    grime = smoothstep(-0.2, 1.8, G)
    t = np.clip(0.75 * l + 0.25 * hs, 0, 1)
    col = ramp3(t, SLAB_DARK, SLAB_MID, SLAB_LIGHT)
    col = col * (1 - 0.22 * grime)[..., None]

    # ash packed in the joints, unevenly
    jc = np.clip(J * (0.75 + 0.25 * pnoise(N, 2.0, rng)), 0, 1)
    col = mixc(col, JOINT_ASH, 0.8 * jc)

    # dust settles in joints and hollows first, in small patches
    Dn = pnoise(N, 2.6, rng)
    dth = np.quantile(Dn, 0.70)
    w = np.clip(1.5 * blur(J, 6.0) + 0.4 * (1 - norm01(hs)), 0, 1)
    dust = smoothstep(dth - 0.3, dth + 0.3, Dn + 0.8 * w) * (0.7 + 0.3 * mh)
    col = mixc(col, DUST, np.clip(0.5 * dust, 0, 1))

    # chipped corners and edges, where joints meet stone
    gx, gy = grad(J)
    e = np.hypot(gx, gy)
    cand = np.argwhere(e > np.quantile(e, 0.985))
    chip = np.zeros((N, N), np.float32)
    for k in rng.choice(len(cand), size=min(90, len(cand)), replace=False):
        cy, cx = cand[k]
        r = 3 + 6 * rng.random()
        ys, xs, ox, oy = patch(cx, cy, int(3 * r) + 3)
        th = np.arctan2(oy, ox)
        rr = np.hypot(ox, oy)
        wob = 1 + 0.18 * np.sin(2 * th + 6.3 * rng.random()) + 0.12 * np.sin(3 * th + 6.3 * rng.random())
        put_max(chip, ys, xs, np.clip(-(rr - r * wob) / 1.2, 0, 1).astype(np.float32))
    col = mixc(col, EXPOSED, np.clip(chip, 0, 1) * 0.75)
    col = col * (1 + 0.06 * np.clip(pnoise(N, 1.2, rng), -2, 2))[..., None]   # worn speckle
    col = col * (1 + 0.12 * np.clip(pnoise(N, 2.4, rng), -2, 2) * 0.5)[..., None]  # slab to slab
    col = set_luma(flatten(col), 0.07)

    H = hs + 0.04 * jc - 0.03 * chip + 0.02 * dust
    nx, ny = height_normals(H, 0.20)
    nrm = combine_normals(nx, ny, nsrc, 1.0)
    cav = H - blur(H, 4.0)
    cav = cav / (cav.std() + 1e-9)
    ao = aosrc * np.clip(1 + 0.1 * cav, 0.5, 1.0) * (1 - 0.35 * J * (1 - jc))
    rough = np.clip(0.55 * rsrc + 0.4 + 0.08 * dust - 0.05 * jc, 0.4, 1.0)
    return col, nrm, rough, ao, norm_pct(H), [st, moon]


# ---------------------------------------------------------------- concord_bones
def bone_local(kind, L, ox, oy, ang, rng):
    """Signed distance (negative inside) of one bone in its own frame, its
    rim width rr and peak height hmax. u runs along the bone, v across it."""
    c, s = np.cos(ang), np.sin(ang)
    u = ox * c + oy * s
    v = -ox * s + oy * c
    ph = rng.random(2) * 2 * np.pi
    if kind == "long":
        rs = L * (0.05 + 0.02 * rng.random())
        rk = rs * (1.6 + 0.5 * rng.random())
        a = L / 2 - rk * 0.8
        cu = np.clip(u, -a, a)
        rad = rs * (0.85 + 0.15 * np.clip((u / a) ** 2, 0, 1))   # slimmer at the middle
        d_shaft = np.sqrt((u - cu) ** 2 + v * v) - rad
        d_knob = np.sqrt((np.abs(u) - a) ** 2 + v * v) - rk
        d = smin(d_shaft, d_knob, rs * 0.6)
        rr, hmax = rs, rs * 0.85
    elif kind == "skull":
        # cranium cap with two eye sockets cut through it
        a = L * 0.3
        b = a * 0.85
        e = np.sqrt((u / a) ** 2 + (v / b) ** 2)
        d_ell = (e - 1.0) * min(a, b)
        sock = np.minimum(
            np.sqrt((u - 0.35 * a) ** 2 + (v - 0.15 * b) ** 2) - 0.22 * a,
            np.sqrt((u + 0.35 * a) ** 2 + (v - 0.15 * b) ** 2) - 0.22 * a,
        )
        d = np.maximum(d_ell, -sock)
        rr, hmax = min(a, b) * 0.6, min(a, b) * 0.55
    elif kind == "plate":
        # shoulder-blade or pelvis plate: thin, with a notch cut into one edge
        a = L * 0.35
        b = L * 0.22
        e = np.sqrt((u / a) ** 2 + (v / b) ** 2)
        d_ell = (e - 1.0) * min(a, b)
        notch = np.sqrt((u - a) ** 2 + v * v) - 0.6 * b
        d = np.maximum(d_ell, -notch)
        rr, hmax = b * 0.4, b * 0.25
    elif kind == "rib":
        Ra = L * (0.3 + 0.08 * rng.random())
        alpha = 0.7 + 0.5 * rng.random()
        w = max(2.5, L * (0.045 + 0.015 * rng.random()))
        vv = v + Ra
        r_ = np.sqrt(u * u + vv * vv)
        th = np.arctan2(u, vv)
        d_arc = np.abs(r_ - Ra) - w
        d_end = np.minimum(
            np.hypot(u - Ra * np.sin(alpha), vv - Ra * np.cos(alpha)),
            np.hypot(u + Ra * np.sin(alpha), vv - Ra * np.cos(alpha)),
        ) - w
        d = np.where(np.abs(th) <= alpha, d_arc, d_end)
        rr, hmax = w, w * 0.9
    elif kind == "vert":
        a = L * (0.26 + 0.06 * rng.random())
        b = a * (0.75 + 0.15 * rng.random())
        e = np.sqrt((u / a) ** 2 + (v / b) ** 2)
        d_ell = (e - 1.0) * min(a, b)
        h0 = min(a, b) * (0.10 + 0.08 * rng.random())
        d_hole = np.sqrt(u * u + (v * 1.2) ** 2) - h0
        # most chunks are solid; a few keep the small canal, so they do not read as rings
        d = np.maximum(d_ell, -d_hole) if rng.random() < 0.35 else d_ell
        rr, hmax = min(a, b) * 0.6, min(a, b) * 0.6
    else:  # splinter, tapered at both ends
        rs = L * (0.045 + 0.025 * rng.random())
        a = L / 2
        taper = np.clip(1 - 0.8 * (np.abs(u) / a) ** 2, 0.2, 1)
        d_in = np.abs(v) - rs * taper
        d_out = np.sqrt((np.abs(u) - a) ** 2 + v * v) - rs * 0.2
        d = np.where(np.abs(u) <= a, d_in, d_out)
        rr, hmax = rs, rs * 0.8
    # weathering: the outline is never a clean curve
    wob = 0.5 if kind in ("skull", "plate") else 1.0   # keep these recognisable, not lumpy
    d = d + wob * rr * (0.2 * np.sin(u / (L * 0.23) * 2 * np.pi + ph[0])
                        + 0.12 * np.sin(v / (L * 0.11) * 2 * np.pi + ph[1]))
    return d.astype(np.float32), float(hmax), float(rr)


def build_bones(root, rng):
    dirt = "dirt_floor"
    dcol = srgb_to_lin(source(root, dirt, "Color", False))
    dl = norm01(luma(dcol))
    dh = norm01(source(root, dirt, "Displacement", True))
    dn = source(root, dirt, "NormalGL", False)
    dao = source(root, dirt, "AmbientOcclusion", True)
    grain = pnoise(N, 1.6, rng)
    crumb = pnoise(N, 1.2, rng)

    # ash level, varied by noise, that the bones are partly sunk into
    G = (4.5 * pnoise(N, 3.0, rng) + 1.2 * (dh - 0.5)).astype(np.float32)
    tg = np.clip(0.5 * dl + 0.5 * norm01(G), 0, 1)
    gcol = ramp3(tg, GROUND_DARK, GROUND_MID, GROUND_LIGHT) * WARM
    gcol = gcol * (1 + 0.08 * np.clip(crumb, -2, 2))[..., None]

    Hb = np.full((N, N), -1e9, np.float32)
    Cb = np.zeros((N, N, 3), np.float32)
    Dt = np.zeros((N, N), np.float32)
    Ct = np.zeros((N, N), np.float32)
    kinds = ["long", "rib", "skull", "plate", "splinter"]
    probs = [0.26, 0.18, 0.06, 0.06, 0.44]
    # bones cluster around a few spots, so some areas stay bare ash
    centres = rng.random((40, 2)) * N
    for _ in range(900):
        kind = kinds[rng.choice(len(kinds), p=probs)]
        if rng.random() < 0.03 or (kind == "long" and rng.random() < 0.1):
            L = N * 0.14                                  # a few large long bones
        else:
            L = N * (0.02 + 0.10 * rng.random() ** 2.2)  # 2% to 12% of the image
        if rng.random() < 0.8:
            c = centres[rng.integers(len(centres))]
            cx, cy = (c + rng.normal(0, N * 0.05, 2)) % N
        else:
            cx, cy = rng.random(2) * N
        ang = rng.random() * 2 * np.pi
        R = int(L * 0.75) + 16
        ys, xs, ox, oy = patch(cx, cy, R)
        d, hmax, rr = bone_local(kind, L, ox, oy, ang, rng)
        prof = profile(d, rr, hmax)
        inside = prof > 0
        tone = rng.random()
        base = (IVORY * (1 - tone) + BROWN * tone) * (0.85 + 0.3 * rng.random())
        g0 = G[int(round(cy)) % N, int(round(cx)) % N]
        sink = rng.uniform(0.1, 0.85)
        z = np.where(inside, g0 - sink * hmax + prof, -1e9).astype(np.float32)
        ix = np.ix_(ys, xs)
        cur = Hb[ix]
        m = z > cur
        Hb[ix] = np.where(m, z, cur)
        Cb[ix] = np.where(m[..., None], base, Cb[ix])
        tt = np.clip(prof / max(hmax, 1e-6), 0, 1)
        Dt[ix] = np.where(m, (1 - tt) ** 1.5 * (0.6 + 0.4 * rng.random()), Dt[ix])
        Ct[ix] = np.maximum(Ct[ix], 0.8 * np.exp(-np.maximum(d, 0) / 3.0))

    vis = smoothstep(-0.3, 0.6, Hb - G)
    partial = smoothstep(-2.0, 0.0, Hb - G) * (1 - vis)
    col = gcol * (1 - 0.6 * Ct * (1 - vis))[..., None]
    stain = smoothstep(0.5, 1.6, grain)
    bcol = Cb * (1 - 0.35 * stain)[..., None]
    bcol = mixc(bcol, DIRT, np.clip(0.8 * Dt + 0.3 * stain, 0, 1))
    col = mixc(col, bcol, vis)
    col = mixc(col, BONE_DUST, 0.5 * partial)
    col = set_luma(flatten(col), 0.13)

    H = np.maximum(G, Hb) + 0.25 * vis * grain
    nx, ny = height_normals(H, 0.35)
    nrm = combine_normals(nx, ny, dn, 0.5)
    cav = H - blur(H, 4.0)
    cav = cav / (cav.std() + 1e-9)
    ao = np.clip(1 + 0.2 * cav, 0.45, 1.0) * (1 - 0.5 * Ct * (1 - vis)) * np.sqrt(dao)
    rough = np.clip(0.92 - 0.3 * vis + 0.04 * grain, 0.4, 1.0)
    return col, nrm, rough, ao, norm_pct(H), [dirt]


# ---------------------------------------------------------------- output
def save_img(path, a):
    u8 = np.round(np.clip(a, 0, 1) * 255).astype(np.uint8)
    Image.fromarray(u8, "L" if u8.ndim == 2 else "RGB").save(path, quality=95)


def write_set(root, name, col_lin, nrm, rough, ao, disp, src_lines):
    d = root / name
    d.mkdir(parents=True, exist_ok=True)
    save_img(d / f"{name}_Color.jpg", lin_to_srgb(resize_wrap(col_lin, OUT)))
    save_img(d / f"{name}_NormalGL.jpg", resize_wrap(nrm, OUT))
    save_img(d / f"{name}_Roughness.jpg", resize_wrap(rough, OUT))
    save_img(d / f"{name}_AmbientOcclusion.jpg", resize_wrap(ao, OUT))
    save_img(d / f"{name}_Displacement.jpg", resize_wrap(disp, OUT))
    (d / "SOURCE.txt").write_text("\n".join(src_lines) + "\n")


def preview(d, name, gen):
    def ld(suffix, mode):
        return np.asarray(Image.open(d / f"{name}_{suffix}.jpg").convert(mode)).astype(np.float32) / 255.0

    col = srgb_to_lin(ld("Color", "RGB"))
    nrm = ld("NormalGL", "RGB") * 2 - 1
    nrm = nrm / (np.linalg.norm(nrm, axis=-1, keepdims=True) + 1e-9)
    ao = ld("AmbientOcclusion", "L")
    light = np.array([-0.5, 0.5, 0.7071], np.float32)
    dif = np.clip((nrm * light).sum(-1), 0, 1)
    lit = col * (0.28 + 0.8 * dif)[..., None] * (0.45 + 0.55 * ao)[..., None]
    shade = lin_to_srgb(lit)
    tiled = np.tile(shade, (2, 2, 1))
    Image.fromarray(np.round(tiled * 255).astype(np.uint8)).resize((1024, 1024), Image.Resampling.LANCZOS) \
        .save(gen / f"{name}_preview.jpg", quality=92)
    Image.fromarray(np.round(shade * 255).astype(np.uint8)).save(gen / f"{name}_closeup.jpg", quality=92)


def main(argv):
    root = Path(argv[1]) if len(argv) > 1 else DEFAULT_SETS
    gen = Path(argv[2]) if len(argv) > 2 else DEFAULT_PREVIEW
    only = set(argv[3:])
    gen.mkdir(parents=True, exist_ok=True)
    jobs = [
        ("concord_ash", build_ash, 101),
        ("concord_slabs", build_slabs, 202),
        ("concord_bones", build_bones, 303),
    ]
    for name, fn, seed in jobs:
        if only and name not in only:
            continue
        rng = np.random.default_rng(seed)
        col, nrm, rough, ao, disp, assets = fn(root, rng)
        write_set(root, name, col, nrm, rough, ao, disp, source_lines(root, assets))
        preview(root / name, name, gen)
        print(f"{name}: written and previewed")


if __name__ == "__main__":
    main(sys.argv)
