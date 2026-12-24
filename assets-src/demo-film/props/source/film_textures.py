"""Textures for the film props (all original procedural work, or CC0 ambientCG regraded).
Usage: python film_textures.py AMBIENTCG_DIR OUT_DIR name [name ...]
names: sashimono_red sashimono_indigo nobori nobori_mud feather lacquer rust hat"""
import sys, os, glob
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, gaussian_filter1d, zoom

SRC, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
f32 = np.float32


def u8(a): return (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)


def save(name, albedo, normal, orm, q=92):
    Image.fromarray(u8(albedo)).save(f"{OUT}/{name}_albedo.jpg", quality=q, subsampling=0)
    Image.fromarray(u8(normal)).save(f"{OUT}/{name}_normal.jpg", quality=q, subsampling=0)
    Image.fromarray(u8(orm)).save(f"{OUT}/{name}_orm.jpg", quality=q, subsampling=0)
    print("saved", name, flush=True)


def lowfreq(H, W, cells, seed, octaves=4):
    """smooth noise 0..1 over (H, W) from random grids (not tileable; for banners)"""
    r = np.random.default_rng(seed); out = np.zeros((H, W), f32); amp = 1.0; tot = 0
    for o in range(octaves):
        cy, cx = max(2, int(cells[0] * 2 ** o)), max(2, int(cells[1] * 2 ** o))
        g = r.standard_normal((cy, cx)).astype(f32)
        out += amp * zoom(g, (H / cy, W / cx), order=3)[:H, :W]; tot += amp; amp *= 0.5
    out /= tot
    return np.clip(out * 1.2 + 0.5, 0, 1)


def luma(a): return (a * np.array([0.299, 0.587, 0.114], f32)).sum(-1)


def normal_from_h(h, strength):
    gx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * 0.5
    gy = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * 0.5
    n = np.stack([-gx * strength, gy * strength, np.ones_like(h)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return n * 0.5 + 0.5


# ---------------------------------------------------------------- woven cloth
def weave(W, H, pitch, seed):
    """Plain weave: returns height 0..1, per-pixel thread brightness, warp mask (True where a warp thread is on top)."""
    r = np.random.default_rng(seed)
    x = np.arange(W)[None, :]; y = np.arange(H)[:, None]
    i = x // pitch; j = y // pitch
    fx = ((x % pitch) + 0.5) / pitch; fy = ((y % pitch) + 0.5) / pitch
    par = ((i + j) & 1) == 0
    wb = np.sin(np.pi * fx) ** 0.65; fb = np.sin(np.pi * fy) ** 0.65
    top_w = wb * (0.62 + 0.38 * np.sin(np.pi * fy)); under_f = fb * 0.30
    top_f = fb * (0.62 + 0.38 * np.sin(np.pi * fx)); under_w = wb * 0.30
    h = np.where(par, np.maximum(top_w, under_f), np.maximum(top_f, under_w)).astype(f32)
    ni, nj = W // pitch + 1, H // pitch + 1
    # thread-to-thread and along-thread variation (slubs, uneven spinning)
    tw = gaussian_filter1d(r.standard_normal((ni, H)).astype(f32), 45, axis=1); tw /= tw.std() + 1e-6
    tf = gaussian_filter1d(r.standard_normal((nj, W)).astype(f32), 45, axis=1); tf /= tf.std() + 1e-6
    rw = r.normal(0, 0.07, ni).astype(f32); rf = r.normal(0, 0.07, nj).astype(f32)
    bw = 1 + 0.17 * tw[i, y] + rw[i]
    bf = 1 + 0.17 * tf[j, x] + rf[j]
    bright = (0.5 * (bw + bf) + 0.5 * np.where(par, bw - 1, bf - 1) * 0.6).astype(f32)
    return h, bright, par


def crest5(u, v, cx, cy, R):
    """Army crest: five broad rounded leaves with veins, small gaps between them, inside a thin ring.
    Returns bool mask (True = off-white). Same crest on the soldiers' maps, back banners and nobori."""
    dx = (u - cx) / R; dy = (v - cy) / R
    rr = np.sqrt(dx ** 2 + dy ** 2)
    ring = (rr < 1.0) & (rr > 0.93)
    out = np.zeros(dx.shape, bool)
    for k in range(5):
        a = -np.pi / 2 + k * 2 * np.pi / 5
        t = dx * np.cos(a) + dy * np.sin(a)
        w = -dx * np.sin(a) + dy * np.cos(a)
        e = np.clip(1 - ((t - 0.47) / 0.36) ** 2, 0, 1)
        leaf = (t > 0.11) & (t < 0.83) & (np.abs(w) < 0.245 * np.sqrt(e))
        veins = (t > 0.15) & (t < 0.78) & (np.abs(w) < 0.011)
        for t0 in (0.27, 0.40, 0.53):
            veins |= (t > t0) & (t < t0 + 0.2) & (np.abs(np.abs(w) - (t - t0) * 0.85) < 0.011)
        out |= leaf & ~veins
    return ring | out


def cloth(name, W, H, pitch, field_fn, wear_fn=None, seed=1, normal_strength=3.2, rough=0.86, fold_dark=None):
    h, bright, par = weave(W, H, pitch, seed)
    yy, xx = np.mgrid[0:H, 0:W].astype(f32)
    col = field_fn(xx, yy, W, H).astype(f32)
    # warp threads are a touch darker than weft (dye takes differently)
    col = col * np.where(par, 0.97, 1.02)[..., None]
    col = col * bright[..., None]
    ao = 0.62 + 0.38 * h
    col = col * (0.88 + 0.18 * h)[..., None]
    rg = np.full((H, W), rough, f32)
    if wear_fn is not None:
        col, rg = wear_fn(col, rg, xx, yy, W, H)
    nrm = normal_from_h(h, normal_strength)
    orm = np.stack([ao, rg, np.zeros_like(ao)], -1)
    save(name, np.clip(col, 0, 1), nrm, orm)


def sashimono(variant="red"):
    W, H = 2048, 5632
    cream = np.array([0.80, 0.72, 0.56], f32)
    indigo = np.array([0.04, 0.055, 0.15], f32); red = np.array([0.50, 0.06, 0.05], f32)
    ground = red if variant == "red" else indigo

    def field(x, y, W, H):
        mott = lowfreq(H, W, (6, 3), 5) * 0.5 + lowfreq(H, W, (30, 8), 6) * 0.5
        gain = (0.70 + 0.65 * mott) if variant == "indigo" else (0.78 + 0.55 * mott)
        base = ground[None, None] * gain[..., None]
        crest = crest5(x, y, W / 2, H * 0.34, W * 0.40)
        stripes = ((y > H * 0.70) & (y < H * 0.715)) | ((y > H * 0.735) & (y < H * 0.75)) | (y > H * 0.93)
        edge = ((x > W * 0.045) & (x < W * 0.06)) | ((x < W * 0.955) & (x > W * 0.94))
        paint = gaussian_filter((crest | stripes | edge).astype(f32), 1.4)
        cc = cream[None, None] * (0.78 + 0.35 * lowfreq(H, W, (9, 4), 8))[..., None]
        out = base * (1 - paint[..., None]) + cc * paint[..., None]
        sel = ((x < 10) | (x > W - 10)).astype(f32)
        return out * (1 - sel[..., None]) + np.array([0.62, 0.55, 0.42], f32) * sel[..., None]

    def wear(col, rg, x, y, W, H):
        dirt = lowfreq(H, W, (10, 4), 12)
        low = np.clip((y / H - 0.55) / 0.45, 0, 1) ** 1.6
        d = np.clip((dirt - 0.45) * 2.2, 0, 1) * (0.18 + 0.5 * low)
        col = col * (1 - 0.6 * d[..., None]) + np.array([0.12, 0.09, 0.06], f32) * (0.6 * d[..., None])
        return col, rg
    cloth("sashimono_" + variant, W, H, 4, field, wear, seed=3, normal_strength=2.6)


def nobori(mud=False):
    W, H = 1536, 6144

    def field(x, y, W, H):
        red = np.array([0.46, 0.055, 0.045], f32); cream = np.array([0.80, 0.70, 0.52], f32)
        base = red[None, None] * (0.72 + 0.6 * lowfreq(H, W, (14, 3), 15))[..., None]
        border = ((x > W * 0.045) & (x < W * 0.075)) | ((x < W * 0.955) & (x > W * 0.925)) | ((y > H * 0.012) & (y < H * 0.02)) | ((y < H * 0.988) & (y > H * 0.978))
        crest = crest5(x, y, W / 2, H * 0.23, W * 0.34)
        paint = gaussian_filter((border | crest).astype(f32), 1.4)
        cc = cream[None, None] * (0.75 + 0.4 * lowfreq(H, W, (10, 3), 16))[..., None]
        return base * (1 - paint[..., None]) + cc * paint[..., None]

    def wear(col, rg, x, y, W, H):
        # scorch at the free (lower) edge, smoke grey, and splashes of mud
        low = np.clip((y / H - 0.35) / 0.65, 0, 1)
        sc = np.clip(lowfreq(H, W, (20, 5), 21) * 1.5 - 0.5, 0, 1) * low ** 1.3
        col = col * (1 - 0.8 * sc[..., None]) + np.array([0.03, 0.025, 0.02], f32) * (0.8 * sc[..., None])
        m = lowfreq(H, W, (18, 5), 22) * 0.6 + lowfreq(H, W, (60, 16), 23) * 0.4
        thr = 0.45 if mud else 0.62
        mm = np.clip((m - thr) * (6 if mud else 5), 0, 1) * (0.35 + 0.65 * low)
        if mud: mm = np.maximum(mm, np.clip((low - 0.55) * 2.4, 0, 1) * 0.85)
        mcol = np.array([0.13, 0.095, 0.06], f32) * (0.7 + 0.6 * lowfreq(H, W, (80, 20), 24))[..., None]
        col = col * (1 - mm[..., None]) + mcol * mm[..., None]
        rg = rg * (1 - mm) + 0.42 * mm
        return col, rg
    cloth("nobori_mud" if mud else "nobori", W, H, 4, field, wear, seed=7, normal_strength=2.6)


# ---------------------------------------------------------------- feather, lacquer, rust
def feather():
    W = H = 2048
    r = np.random.default_rng(31)
    u = np.linspace(0, 1, W, dtype=f32)[None, :]; v = np.linspace(0, 1, H, dtype=f32)[:, None]
    # quill along the left edge (u=0.06); barbs sweep away from it at a slant
    phase = (u - 0.06) * 150 - v * 26 + 5 * lowfreq(H, W, (6, 4), 33)
    barb = 0.5 + 0.5 * np.sin(phase)
    h = barb ** 1.5
    h = np.where(u < 0.07, 1.0, h)
    brown = np.array([0.30, 0.20, 0.12], f32); cream = np.array([0.80, 0.74, 0.60], f32)
    band = np.clip(np.sin((v * 7 + 0.2) * np.pi) * 6, -1, 1) * 0.5 + 0.5      # bars across the vane
    pal = brown[None, None] * (1 - band[..., None]) + cream[None, None] * band[..., None]
    pal = pal * (0.8 + 0.4 * lowfreq(H, W, (20, 8), 34))[..., None]
    col = pal * (0.55 + 0.6 * h)[..., None]
    col = np.where((u < 0.075)[..., None], np.array([0.55, 0.5, 0.4], f32)[None, None] * (0.8 + 0.2 * h[..., None]), col)
    nrm = normal_from_h(gaussian_filter(h, 0.8), 2.2)
    orm = np.stack([0.55 + 0.45 * h, np.full((H, W), 0.7, f32), np.zeros((H, W), f32)], -1)
    save("feather", col, nrm, orm)


def scanned(name):
    def L(kind):
        f = glob.glob(f"{SRC}/{name}/{name}_2K-JPG_{kind}.jpg")[0]
        a = np.asarray(Image.open(f)).astype(f32) / 255
        return a[..., None] if a.ndim == 2 else a
    return L


def lacquer():
    L = scanned("Metal064"); c = L("Color"); n = L("NormalGL"); r = L("Roughness")[..., 0]
    g = luma(c)[..., None]
    col = np.array([0.025, 0.022, 0.02], f32) * (0.6 + 0.8 * g)       # black urushi with faint tooling marks
    n = n.copy(); n[..., :2] = 0.5 + (n[..., :2] - 0.5) * 0.35
    rg = np.clip(0.18 + 0.25 * r, 0, 1)
    scr = lowfreq(2048, 2048, (40, 40), 41)
    rg = np.clip(rg + 0.25 * (scr > 0.72), 0, 1)
    save("lacquer", col, n, np.stack([np.ones_like(rg), rg, np.zeros_like(rg)], -1))


def rust():
    L = scanned("Metal064"); c = L("Color"); n = L("NormalGL"); r = L("Roughness")[..., 0]
    m = lowfreq(2048, 2048, (6, 6), 51) * 0.55 + lowfreq(2048, 2048, (40, 40), 52) * 0.45
    ru = np.clip((m - 0.42) * 4.0, 0, 1)
    steel = np.array([0.30, 0.29, 0.28], f32) * (0.6 + 0.8 * luma(c)[..., None])
    orange = np.array([0.34, 0.14, 0.05], f32) * (0.6 + 0.8 * lowfreq(2048, 2048, (90, 90), 53))[..., None]
    col = steel * (1 - ru[..., None]) + orange * ru[..., None]
    rg = np.clip(r * (1 - ru) + 0.85 * ru + 0.1, 0, 1)
    metal = np.clip(0.85 * (1 - ru), 0, 1)
    n = n.copy(); n[..., :2] = 0.5 + (n[..., :2] - 0.5) * (1.0 + 0.8 * ru[..., None])
    save("rust", col, n, np.stack([1 - 0.35 * ru, rg, metal], -1))


def hat():
    """Woven bamboo-strip hat: diagonal plaited bands, 2K tiling."""
    N = 2048
    r = np.random.default_rng(61)
    y, x = np.mgrid[0:N, 0:N].astype(f32)
    p = 64  # strip pitch in pixels
    a = (x + y) / p; b = (x - y) / p
    ia, ib = np.floor(a), np.floor(b)
    fa, fb = a - ia, b - ib
    par = ((ia + ib) % 2) == 0
    wa = np.sin(np.pi * fa) ** 0.5; wb = np.sin(np.pi * fb) ** 0.5
    h = np.where(par, np.maximum(wa, 0.35 * wb), np.maximum(wb, 0.35 * wa)).astype(f32)
    # strip colour per strip
    ra = r.random((int(2 * N / p) + 4)).astype(f32); rb = r.random((int(2 * N / p) + 4)).astype(f32)
    sa = ra[(ia.astype(int)) % len(ra)]; sb = rb[(ib.astype(int)) % len(rb)]
    shade = np.where(par, sa, sb)
    base = np.array([0.50, 0.40, 0.24], f32)[None, None] * (0.7 + 0.5 * shade)[..., None]
    fibre = 0.9 + 0.1 * np.sin((np.where(par, x - y, x + y)) * 0.9 + 6 * shade)
    col = base * (0.55 + 0.55 * h)[..., None] * fibre[..., None]
    nrm = normal_from_h(h, 7.0)
    save("hat", col, nrm, np.stack([0.45 + 0.55 * h, np.full((N, N), 0.72, f32), np.zeros((N, N), f32)], -1))



def gilt():
    L = scanned("Metal064"); c = L("Color"); n = L("NormalGL"); r = L("Roughness")[..., 0]
    g = luma(c)[..., None]
    col = np.array([0.62, 0.45, 0.14], f32) * (0.65 + 0.7 * g)
    wear = lowfreq(2048, 2048, (30, 30), 71)
    col = col * (1 - 0.5 * np.clip((wear - 0.6) * 3, 0, 1))[..., None]
    n = n.copy(); n[..., :2] = 0.5 + (n[..., :2] - 0.5) * 0.5
    save("gilt", col, n, np.stack([np.ones_like(r), np.clip(0.28 + 0.3 * r, 0, 1), np.full_like(r, 0.95)], -1))

if __name__ == "__main__":
    for n in sys.argv[3:]:
        {"sashimono_red": lambda: sashimono("red"), "sashimono_indigo": lambda: sashimono("indigo"), "nobori": lambda: nobori(False), "nobori_mud": lambda: nobori(True), "feather": feather,
         "lacquer": lacquer, "rust": rust, "hat": hat, "gilt": gilt}[n]()
