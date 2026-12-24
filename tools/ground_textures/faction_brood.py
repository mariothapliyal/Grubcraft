#!/usr/bin/env python3
"""Brood faction ground sets: brood_flesh, brood_resin, brood_edge.

Usage: python3 -I faction_brood.py [flesh] [resin] [edge]   (no argument: all three)

Reads CC0 Poly Haven scans already fetched into SETS (polyhaven_<id> folders, made by
fetch.py) and writes SETS/brood_<part>/ with five 1024x1024 JPGs (Color sRGB, NormalGL,
Roughness, AmbientOcclusion, Displacement) and a SOURCE.txt.

numpy and pillow only, seeded, deterministic. Everything is periodic: noise is FFT-filtered
on a wrapped grid, warps sample with wrapped indices, Voronoi distances wrap, and the 2048 to
1024 and 1024 to 2048 resamples pad with wrapped pixels before Lanczos, so tiles join cleanly.
"""
import glob
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SETS = Path(os.environ.get("FACTION_SETS", "sets"))  # fetch.py's OUT_DIR
GEN = Path(os.environ.get("FACTION_PREVIEWS", "previews"))
W = 2048  # working size
OUT = 1024
LUMA = np.array([0.2126, 0.7152, 0.0722], np.float32)

# ---------------------------------------------------------------- grids and filters
_k = np.fft.fftfreq(W, d=1.0 / W).astype(np.float32)  # cycles per tile
KX, KY = np.meshgrid(_k, _k)
KR = np.sqrt(KX * KX + KY * KY)
KR[0, 0] = 0.0
_fp = np.fft.fftfreq(W).astype(np.float32)
_fx, _fy = np.meshgrid(_fp, _fp)
FR2 = (_fx * _fx + _fy * _fy).astype(np.float32)
_g = np.arange(W, dtype=np.float32)
GX, GY = np.meshgrid(_g, _g)


def noise(rng, k0, width=0.4):
    """Periodic noise centred on k0 cycles per tile (log-Gaussian band). Zero mean, unit std."""
    spec = np.fft.fft2(rng.standard_normal((W, W)))
    with np.errstate(divide="ignore"):
        m = np.exp(-0.5 * (np.log(np.maximum(KR, 1e-6) / k0) / width) ** 2)
    m[0, 0] = 0.0
    out = np.real(np.fft.ifft2(spec * m)).astype(np.float32)
    out -= out.mean()
    return out / (out.std() + 1e-12)


def blur(a, sigma):
    """Periodic Gaussian blur, sigma in pixels at working size."""
    h = np.exp(-2.0 * (np.pi * sigma) ** 2 * FR2)
    return np.real(np.fft.ifft2(np.fft.fft2(a) * h)).astype(np.float32)


def warp(a, dx, dy):
    """Periodic bilinear sample of a at (x + dx, y + dy)."""
    x = GX + dx
    y = GY + dy
    x0f = np.floor(x)
    y0f = np.floor(y)
    fx = (x - x0f).astype(np.float32)
    fy = (y - y0f).astype(np.float32)
    x0 = x0f.astype(np.int64) % W
    y0 = y0f.astype(np.int64) % W
    x1 = (x0 + 1) % W
    y1 = (y0 + 1) % W
    return (a[y0, x0] * (1 - fx) * (1 - fy) + a[y0, x1] * fx * (1 - fy)
            + a[y1, x0] * (1 - fx) * fy + a[y1, x1] * fx * fy)


def smooth(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def ramp(t, stops, cols):
    """Piecewise-linear sRGB gradient (cols in 0..255) indexed by t in 0..1. Returns sRGB 0..1."""
    cols = np.asarray(cols, np.float32)
    out = np.empty(t.shape + (3,), np.float32)
    for c in range(3):
        out[..., c] = np.interp(t, stops, cols[:, c])
    return out / 255.0


def srgb_to_lin(c):
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(np.float32)


def lin_to_srgb(c):
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.0031308, 12.92 * c, 1.055 * np.power(c, 1 / 2.4) - 0.055).astype(np.float32)


# ---------------------------------------------------------------- resampling (periodic)
def resample(a, out, inp, pad):
    """Wrap-pad by pad px, Lanczos resize to out, crop the pad. Keeps tile edges continuous."""
    pw = [(pad, pad), (pad, pad)] + [(0, 0)] * (a.ndim - 2)
    chans = a if a.ndim == 3 else a[..., None]
    res = []
    for c in range(chans.shape[2]):
        p = np.pad(chans[..., c].astype(np.float32), pw[:2], mode="wrap")
        size = (inp + 2 * pad) * out // inp
        im = Image.fromarray(p).resize((size, size), Image.LANCZOS)
        cut = pad * out // inp
        res.append(np.asarray(im, np.float32)[cut:cut + out, cut:cut + out])
    r = np.stack(res, axis=-1)
    return r if a.ndim == 3 else r[..., 0]


def to_work(a1k):
    """1024 scan array to 2048 working array, periodic."""
    return resample(a1k, W, 1024, 16)


def scan_path(set_id, suffix):
    hits = sorted(glob.glob(str(SETS / f"polyhaven_{set_id}" / f"*_{suffix}.jpg")))
    if not hits:
        raise SystemExit(f"missing scan {set_id} {suffix}: fetch it with fetch.py first")
    return hits[0]


def load_gray(set_id, suffix):
    im = Image.open(scan_path(set_id, suffix)).convert("L")
    return to_work(np.asarray(im, np.float32) / 255.0)


def load_rgb(set_id, suffix):
    im = Image.open(scan_path(set_id, suffix)).convert("RGB")
    return to_work(np.asarray(im, np.float32) / 255.0)


def scan_sources(set_id):
    lines = []
    for line in open(SETS / f"polyhaven_{set_id}" / "SOURCE.txt", encoding="utf-8"):
        if line.startswith(("page:", "licence line:", "asset:")):
            lines.append(line.rstrip())
    return lines


# ---------------------------------------------------------------- shared helpers
def height_normal(h, strength):
    """Wrapped gradient of height -> (nx, ny) GL-convention normal xy, RMS slope = strength."""
    hx = 0.5 * (np.roll(h, -1, 1) - np.roll(h, 1, 1))
    hy = 0.5 * (np.roll(h, 1, 0) - np.roll(h, -1, 0))  # d(h)/d(up); image row 0 is the top
    s = strength / (np.sqrt(hx * hx + hy * hy).std() + 1e-9)
    return (-hx * s).astype(np.float32), (-hy * s).astype(np.float32)


def cavity_ao(h, sigma, k):
    d = h - blur(h, sigma)
    return np.clip(1.0 + k * d / (d.std() + 1e-9), 0.35, 1.0).astype(np.float32)


def unit(x):
    return x / (np.sqrt(x[0] ** 2 + x[1] ** 2 + x[2] ** 2) + 1e-9)


def flatten_wide(lin, sigma=260):
    """Divide each colour channel by its own wide wrapped blur (sigma 130 px at 1024), so the
    shader adds the large light and hue patches and the repeat does not show them."""
    out = np.empty_like(lin)
    for c in range(3):
        ch = lin[..., c]
        out[..., c] = ch / np.maximum(blur(ch, sigma), 1e-4) * ch.mean()
    return out


def finish(name, col_srgb, rough, ao, disp, nxy_h, nxy_scan, scan_w, target_luma, sources):
    """scan_w is a scalar or a per-pixel weight on the scan normal xy."""
    """Calibrate mean linear luma, pack the maps, write the five JPGs and SOURCE.txt."""
    lin = srgb_to_lin(col_srgb)
    lin = flatten_wide(lin)
    m = float((lin @ LUMA).mean())
    lin = np.clip(lin * (target_luma / m), 0.0, 1.0)
    nx = nxy_h[0] + scan_w * nxy_scan[0]
    ny = nxy_h[1] + scan_w * nxy_scan[1]
    nz = np.ones_like(nx)
    nx, ny, nz = unit((nx, ny, nz))
    lo, hi = np.percentile(disp, [0.5, 99.5])
    disp = np.clip((disp - lo) / (hi - lo + 1e-9), 0.0, 1.0)

    col8 = lin_to_srgb(resample(lin, OUT, W, 32))
    nx1 = resample(nx, OUT, W, 32)
    ny1 = resample(ny, OUT, W, 32)
    nz1 = resample(nz, OUT, W, 32)
    nx1, ny1, nz1 = unit((nx1, ny1, nz1))
    rough1 = np.clip(resample(rough, OUT, W, 32), 0, 1)
    ao1 = np.clip(resample(ao, OUT, W, 32), 0, 1)
    disp1 = np.clip(resample(disp, OUT, W, 32), 0, 1)

    d = SETS / name
    d.mkdir(parents=True, exist_ok=True)
    q = 95
    Image.fromarray((np.clip(col8, 0, 1) * 255 + 0.5).astype(np.uint8), "RGB").save(d / f"{name}_Color.jpg", quality=q)
    nrm = np.stack([0.5 + 0.5 * nx1, 0.5 + 0.5 * ny1, 0.5 + 0.5 * nz1], -1)
    Image.fromarray((nrm * 255 + 0.5).astype(np.uint8), "RGB").save(d / f"{name}_NormalGL.jpg", quality=q)
    g = lambda a: Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8), "L")
    g(rough1).save(d / f"{name}_Roughness.jpg", quality=q)
    g(ao1).save(d / f"{name}_AmbientOcclusion.jpg", quality=q)
    g(disp1).save(d / f"{name}_Displacement.jpg", quality=q)
    (d / "SOURCE.txt").write_text("\n".join(sources) + "\n", encoding="utf-8")

    print(f"{name}: luma mean {float((srgb_to_lin(col8) @ LUMA).mean()):.4f}, "
          f"rough {rough1.mean():.3f} [{rough1.min():.2f},{rough1.max():.2f}], ao {ao1.mean():.3f}, "
          f"normal z {nz1.mean():.3f}")
    return col8, nx1, ny1, nz1, ao1


def preview(name, col8, nx, ny, nz, ao):
    """2x2 repeats at 512 each (1024 total), light from upper left at 45 degrees."""
    def half(a):
        return a.reshape(a.shape[0] // 2, 2, a.shape[1] // 2, 2, *a.shape[2:]).mean(axis=(1, 3))
    c = half(col8)
    n = [half(nx), half(ny), half(nz)]
    a = half(ao)
    nrm = unit(n)
    L = np.array([-1.0, 1.0, 1.4142], np.float32)
    L /= np.linalg.norm(L)
    lam = np.clip(nrm[0] * L[0] + nrm[1] * L[1] + nrm[2] * L[2], 0, 1)
    shade = (0.3 + 0.7 * lam) * a
    lin = srgb_to_lin(c) * shade[..., None]
    img = lin_to_srgb(lin)
    img = np.tile(img, (2, 2, 1))
    GEN.mkdir(parents=True, exist_ok=True)
    Image.fromarray((np.clip(img, 0, 1) * 255 + 0.5).astype(np.uint8)).save(GEN / f"{name}_preview.jpg", quality=92)


def edge_net(rng, n, width_px):
    """Wrapped Voronoi cell walls: exp falloff from each wall, weighted per cell so some walls die out."""
    f1, f2, idx, _, _ = voronoi(rng, n)
    keep = rng.random(n).astype(np.float32)
    return (np.exp(-(f2 - f1) / width_px) * (0.3 + 0.7 * keep[idx])).astype(np.float32)


# ---------------------------------------------------------------- brood_flesh
FLESH_STOPS = [0.0, 0.3, 0.55, 0.8, 1.0]
FLESH_COLS = [(30, 10, 12), (58, 16, 20), (84, 26, 28), (112, 44, 40), (146, 80, 68)]
BROWN_COLS = [(34, 20, 14), (60, 38, 24), (86, 56, 36), (110, 74, 48), (132, 92, 60)]


def make_flesh(rng):
    lumps = noise(rng, 9, 0.35)           # medium lumps, 6 to 12 across the image
    lumps2 = 0.4 * noise(rng, 20, 0.4)
    wx = noise(rng, 2, 0.6) * 70.0
    wy = noise(rng, 2, 0.6) * 70.0
    # branching sinew net: wrapped Voronoi walls at three widths, domain-warped
    v_thick = warp(edge_net(rng, 40, 60.0), wx, wy)
    v_mid = 0.8 * warp(edge_net(rng, 110, 26.0), 0.7 * wx, 0.7 * wy)
    v_fine = 0.4 * warp(edge_net(rng, 260, 12.0), 0.4 * wx, 0.4 * wy)

    pores = smooth(1.6, 2.5, noise(rng, 120, 0.2))
    h = 0.35 * lumps + 0.12 * lumps2 + 2.2 * v_thick + 0.8 * v_mid + 0.3 * v_fine - 0.12 * pores
    wet = smooth(-0.6, 0.8, -lumps)        # hollows hold the sheen
    rough = 0.5 - 0.22 * wet + 0.05 * v_thick - 0.04 * pores + 0.02 * noise(rng, 300, 0.3)
    rough = np.clip(rough, 0.25, 0.5).astype(np.float32)

    tig = load_rgb("tiger_rock", "Color")
    tl_hp = tig @ LUMA
    tl_hp = (tl_hp - blur(tl_hp, 12)) / (tl_hp.std() + 1e-9)

    # hollows near black-brown, lumps dull wine, pale sinew only on the veins
    lump_t = smooth(-1.4, 1.6, lumps)
    col = ramp(np.clip(lump_t + 0.04 * tl_hp, 0, 1), [0.0, 0.5, 1.0],
               [(16, 9, 7), (38, 18, 17), (60, 28, 27)])
    sinew = smooth(0.4, 0.85, v_thick) + 0.15 * smooth(0.5, 0.9, v_mid)
    sinew = np.clip(sinew, 0, 1)[..., None]
    col = col * (1 - 0.5 * sinew) + np.array([128, 98, 90], np.float32) / 255 * 0.5 * sinew
    col *= (1.0 - 0.4 * pores)[..., None]
    return h, rough, col, tig


def build_flesh():
    rng = np.random.default_rng(20261)
    h, rough, col, tig = make_flesh(rng)
    ao = cavity_ao(h, 14, 0.5)
    ao = np.clip(ao * (1 - 0.25 * smooth(1.6, 2.5, noise(rng, 120, 0.2))), 0.3, 1).astype(np.float32)
    snx, sny = height_normal(h, 0.42)
    scan_n = load_rgb("tiger_rock", "NormalGL") * 2 - 1
    # tiger_rock normal, its xy part, mixed in as fine grain
    sx, sy = scan_n[..., 0], scan_n[..., 1]
    disp = h
    sources = [
        "brood_flesh: made by our own script (tools/ground_textures/faction_brood.py)",
        "uses Poly Haven scan tiger_rock for colour mottling and fine normal grain:",
    ] + scan_sources("tiger_rock")
    return finish("brood_flesh", col, rough, ao, disp, (snx, sny), (sx, sy), 0.35, 0.045, sources)


# ---------------------------------------------------------------- brood_resin
def voronoi(rng, n):
    pts = rng.random((n, 2)).astype(np.float32) * W
    best = np.full((W, W), 1e9, np.float32)
    second = np.full((W, W), 1e9, np.float32)
    idx = np.zeros((W, W), np.int64)
    dxb = np.zeros((W, W), np.float32)
    dyb = np.zeros((W, W), np.float32)
    for i in range(n):
        dx = GX - pts[i, 0]
        dx -= W * np.round(dx / W)
        dy = GY - pts[i, 1]
        dy -= W * np.round(dy / W)
        d = np.sqrt(dx * dx + dy * dy)
        m = d < best
        second = np.where(m, best, np.minimum(second, d))
        best = np.where(m, d, best)
        idx = np.where(m, i, idx)
        dxb = np.where(m, dx, dxb)
        dyb = np.where(m, dy, dyb)
    return best, second, idx, dxb, dyb


def build_resin():
    rng = np.random.default_rng(20262)
    # two scales of wrapped Voronoi cells (very varied sizes) with edges bent by two domain warps
    fa1, fa2, ia, _, _ = voronoi(rng, 14)
    fb1, fb2, ib, dxb, dyb = voronoi(rng, 70)
    ea = fa2 - fa1
    eb = fb2 - fb1
    wx1 = noise(rng, 2.5, 0.5) * 220.0
    wy1 = noise(rng, 2.5, 0.5) * 220.0
    wx2 = noise(rng, 9, 0.4) * 35.0
    wy2 = noise(rng, 9, 0.4) * 35.0
    ea_w = warp(warp(ea, wx1, wy1), wx2, wy2)
    eb_w = warp(eb, 0.7 * wx2, 0.7 * wy2)
    # thick rounded melted-wax ridges between big cells, thinner ridges between small cells
    ridge_a = np.exp(-(ea_w / 80.0) ** 2).astype(np.float32)
    ridge_b = 0.12 * np.exp(-(eb_w / 26.0) ** 2).astype(np.float32)
    Ra = W / np.sqrt(14) * 0.5
    dome = np.clip(1 - (fa1 / (1.2 * Ra)) ** 2, 0, 1).astype(np.float32)
    plate = ((rng.random(14) - 0.5) * 0.7).astype(np.float32)[ia]

    # stretched strands across some small cells (no round pits)
    Rs = W / np.sqrt(70) * 0.5
    has = (rng.random(70) < 0.4).astype(np.float32)[ib]
    ang = (rng.random(70) * np.pi).astype(np.float32)[ib]
    along = dxb * np.cos(ang) + dyb * np.sin(ang)
    perp = -dxb * np.sin(ang) + dyb * np.cos(ang)
    strand = has * np.exp(-(perp / 4.0) ** 2) * np.exp(-(along / (0.9 * Rs)) ** 2)
    strand = strand.astype(np.float32)

    fine = noise(rng, 220, 0.3)
    h = (1.1 * ridge_a + ridge_b + 0.25 * dome + plate + 0.3 * strand + 0.02 * fine).astype(np.float32)

    # dark glossy brown-black resin; amber only in a thin translucent line along the crest
    t = np.clip(0.5 + 0.3 * noise(rng, 6, 0.4), 0, 1)
    col = ramp(np.clip(t * 0.6 + 0.5 * dome * 0.6 + 0.3 * ridge_a * 0.5, 0, 1), [0.0, 1.0], [(22, 16, 13), (62, 42, 32)])
    keep = smooth(0.2, 0.9, noise(rng, 12, 0.4))
    amber = np.clip(np.exp(-(ea_w / 5.0) ** 2) * keep, 0, 1)
    amber = (amber * 0.7)[..., None].astype(np.float32)
    col = col * (1 - amber) + np.array([200, 120, 50], np.float32) / 255 * amber
    rough = np.clip(0.2 + 0.1 * (1 - ridge_a) + 0.03 * fine, 0.12, 0.35).astype(np.float32)
    ao = cavity_ao(h, 20, 0.8)
    snx, sny = height_normal(h, 0.9)
    sources = [
        "brood_resin: made by our own script (tools/ground_textures/faction_brood.py)",
        "no scan used for this set",
    ]
    return finish("brood_resin", col, rough, ao, h, (snx, sny), (np.zeros_like(snx), np.zeros_like(sny)),
                  0.0, 0.03, sources)


# ---------------------------------------------------------------- brood_edge
def build_edge():
    rng = np.random.default_rng(20263)
    soil = load_rgb("brown_mud_dry", "Color")
    soil_r = load_gray("brown_mud_dry", "Roughness")
    soil_ao = load_gray("brown_mud_dry", "AmbientOcclusion")
    soil_d = load_gray("brown_mud_dry", "Displacement")
    soil_n = load_rgb("brown_mud_dry", "NormalGL") * 2 - 1

    # tendrils: dark roots cracks from the roots scan, plus a warped fine vein net of our own
    ro = load_gray("roots", "Color")
    dk = 1.0 - ro
    dk_hp = dk - blur(dk, 6)
    dk_hp = dk_hp / (dk_hp.std() + 1e-9)
    tend_scan = smooth(1.5, 2.6, dk_hp)
    wx = noise(rng, 3, 0.5) * 60
    wy = noise(rng, 3, 0.5) * 60
    fine = warp(noise(rng, 34, 0.3), wx, wy)
    v_f = np.exp(-(fine / 0.15) ** 2)
    tend_m = smooth(0.25, 0.6, noise(rng, 4, 0.4))
    tend = np.clip(0.9 * tend_scan + 1.1 * v_f, 0, 1) * (0.5 + 0.5 * tend_m)
    tend = np.clip(tend, 0, 1).astype(np.float32)

    # flesh skin patches, ragged edges, about a third of the ground
    # connected creeping tongues and roots of skin, about a third of the ground
    tongue = warp(edge_net(rng, 26, 70.0), 1.5 * wx, 1.5 * wy)
    root = warp(edge_net(rng, 90, 14.0), wx, wy)
    pm = np.maximum(tongue, 0.8 * root) + 0.12 * noise(rng, 40, 0.3)
    thr = np.percentile(pm, 64)
    mask = smooth(thr - 0.1, thr + 0.1, pm).astype(np.float32)
    wrinkle = noise(rng, 40, 0.3)

    tl_fl = np.clip(0.5 * noise(rng, 90, 0.3), -1, 1)
    fl_t = np.clip(0.32 + 0.14 * noise(rng, 5, 0.4) + 0.06 * v_f, 0, 1)
    flesh_col = ramp(fl_t, FLESH_STOPS, FLESH_COLS)
    flesh_col *= (0.8 + 0.25 * noise(rng, 22, 0.3) + 0.1 * tl_fl)[..., None]
    gray_f = (flesh_col @ LUMA)[..., None]
    flesh_col = flesh_col * 0.7 + gray_f * 0.3
    tend_col = ramp(np.clip(0.42 + 0.2 * tend, 0, 1), FLESH_STOPS, FLESH_COLS)

    gray = (soil @ LUMA)[..., None]
    soil_col = (soil * 0.75 * 0.75 + 0.25 * gray * 0.75) * 0.9
    col = soil_col * (1 - tend[..., None]) + tend_col * tend[..., None]
    col = col * (1 - mask[..., None]) + flesh_col * mask[..., None]

    rough = soil_r * (1 - tend) + 0.42 * tend
    rough = rough * (1 - mask) + (0.34 + 0.04 * wrinkle) * mask
    rough = np.clip(rough, 0.2, 0.9).astype(np.float32)

    disp = (0.25 * soil_d + 0.95 * tend + 0.22 * mask * (0.6 + 0.4 * np.clip(wrinkle, -1, 1))).astype(np.float32)
    ao = soil_ao * (1 - 0.25 * tend)
    ao = ao * cavity_ao(disp, 10, 0.3)
    ao = np.clip(ao, 0.25, 1).astype(np.float32)

    snx, sny = height_normal(disp, 0.7)
    # the soil scan normal shows on bare soil; tendrils and skin use the height normal
    w_scan = (0.7 * (1 - 0.7 * mask) * (1 - tend)).astype(np.float32)
    sources = [
        "brood_edge: made by our own script (tools/ground_textures/faction_brood.py)",
        "uses Poly Haven scans brown_mud_dry (soil base) and roots (tendril cracks):",
    ] + scan_sources("brown_mud_dry") + scan_sources("roots")
    sx = soil_n[..., 0] * w_scan
    sy = soil_n[..., 1] * w_scan
    return finish("brood_edge", col, rough, ao, disp, (snx, sny), (sx, sy), 1.0, 0.05, sources)


if __name__ == "__main__":
    which = sys.argv[1:] or ["flesh", "resin", "edge"]
    builders = {"flesh": build_flesh, "resin": build_resin, "edge": build_edge}
    for part in which:
        col8, nx, ny, nz, ao = builders[part]()
        preview(f"brood_{part}", col8, nx, ny, nz, ao)
