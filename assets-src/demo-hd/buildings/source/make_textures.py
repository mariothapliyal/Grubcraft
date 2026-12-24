"""Builds the 2K PBR texture set (albedo, normal GL, ORM) for the demo buildings.
CC0 sources: ambientCG (Plaster007, Wood060, Planks039, Rock030, Fabric030, Metal064).
Original work: thatch and straw (procedural strands). Usage: python make_textures.py SRC_DIR OUT_DIR"""
import sys, os, numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates

SRC, OUT = sys.argv[1], sys.argv[2]
os.makedirs(OUT, exist_ok=True)
N = 2048
rng = np.random.default_rng(7)

def load(name, kind, size=N):
    import glob
    f = glob.glob(f"{SRC}/{name}/{name}_2K-JPG_{kind}.jpg")[0]
    im = Image.open(f)
    a = np.asarray(im).astype(np.float32) / 255.0
    if a.ndim == 2: a = a[..., None]
    if a.shape[0] != a.shape[1]:  # tile non-square (2048x1024) into square
        a = np.tile(a, (a.shape[1] // a.shape[0], 1, 1))
    return a

def fbm(res=N, octaves=6, base=4, seed=0):
    """tileable noise 0..1 via FFT filtering"""
    r = np.random.default_rng(seed)
    out = np.zeros((res, res), np.float32); amp = 1.0; tot = 0
    for o in range(octaves):
        f = base * 2 ** o
        w = r.standard_normal((f, f)).astype(np.float32)
        # tileable upsample: wrap-pad bicubic-ish via fft zero padding
        F = np.fft.fftshift(np.fft.fft2(w)); P = np.zeros((res, res), np.complex64)
        c = res // 2; h = f // 2
        P[c - h:c - h + f, c - h:c - h + f] = F
        up = np.real(np.fft.ifft2(np.fft.ifftshift(P)))
        up = (up - up.mean()) / (up.std() + 1e-6)
        out += amp * up; tot += amp; amp *= 0.55
    out /= tot
    return np.clip(out * 0.25 + 0.5, 0, 1)

def normal_from_height(h, strength):
    gx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * 0.5
    gy = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * 0.5
    n = np.stack([-gx * strength, gy * strength, np.ones_like(h)], -1)  # +Y up (GL), image y down
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return n * 0.5 + 0.5

def save(name, albedo, normal, ao, rough, metal=None):
    metal = np.zeros_like(rough) if metal is None else metal
    def u8(a): return (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)
    Image.fromarray(u8(albedo)).save(f"{OUT}/{name}_albedo.jpg", quality=88, subsampling=0)
    Image.fromarray(u8(normal)).save(f"{OUT}/{name}_normal.jpg", quality=88, subsampling=0)
    orm = np.stack([ao, rough, metal], -1)
    Image.fromarray(u8(orm)).save(f"{OUT}/{name}_orm.jpg", quality=88, subsampling=0)
    print("saved", name, flush=True)

def luma(a): return (a * np.array([0.299, 0.587, 0.114])).sum(-1)
def grade(c, tint, sat=1.0, gain=1.0, grey=0.0):
    l = luma(c)[..., None]
    c = l + (c - l) * sat
    c = c * np.array(tint) * gain
    return np.clip(c, 0, 1)

# ---------------- ambientCG based ----------------
def scanned(name, tint, sat, gain, nstr, rough_scale=1.0, stain=0.0, seed=1):
    c = load(name, "Color"); nrm = load(name, "NormalGL"); ro = load(name, "Roughness")[..., 0]
    try: ao = load(name, "AmbientOcclusion")[..., 0]
    except Exception: ao = np.ones((N, N), np.float32)
    c = grade(c, tint, sat, gain)
    if stain:  # weathering: darker streaks + pale dust
        m = fbm(seed=seed, base=3, octaves=5)
        c = c * (1 - stain * (0.5 - m)[..., None])
    n = nrm.copy(); n[..., :2] = 0.5 + (n[..., :2] - 0.5) * nstr
    return c, n, ao, np.clip(ro * rough_scale, 0, 1)

def build_scanned():
    c, n, ao, r = scanned("Plaster007", (1.02, 0.88, 0.68), 0.75, 0.92, 1.0, 1.0, 0.5, 3)
    save("plaster", c, n, ao, np.maximum(r, 0.8))
    c, n, ao, r = scanned("Wood060", (0.82, 0.78, 0.74), 0.55, 0.78, 1.2, 1.0, 0.5, 4)
    save("wood_frame", c, n, ao, np.maximum(r, 0.65))
    c, n, ao, r = scanned("Planks039", (0.78, 0.76, 0.72), 0.35, 0.75, 1.0, 1.0, 0.45, 5)
    save("planks", c, n, ao, np.maximum(r, 0.7))
    c, n, ao, r = scanned("Rock030", (1.1, 1.05, 0.95), 0.9, 1.15, 1.0, 1.0, 0.3, 6)
    save("stone", c, n, ao, np.maximum(r, 0.75))
    # weathered silver-grey timber for fence, cart
    c, n, ao, r = scanned("Wood060", (0.9, 0.88, 0.84), 0.25, 1.05, 1.3, 1.0, 0.6, 8)
    save("wood_grey", c, n, ao, np.maximum(r, 0.78))
    # weathered bamboo (pale tan, long grain)
    c, n, ao, r = scanned("Wood060", (0.98, 0.92, 0.68), 0.5, 1.75, 1.1, 1.0, 0.35, 9)
    save("bamboo", c, n, ao, np.clip(np.maximum(r, 0.45) * 0.8, 0, 1))
    # dark iron
    c = load("Metal064", "Color"); n = load("Metal064", "NormalGL"); r = load("Metal064", "Roughness")[..., 0]
    c = grade(c, (0.5, 0.48, 0.46), 0.6, 0.55)
    save("iron", c, n, np.ones((N, N), np.float32), np.clip(r * 0.9 + 0.15, 0, 1), np.full((N, N), 0.75, np.float32))
    # rope / linen cloth (not dyed): Fabric030
    c = load("Fabric030", "Color"); n = load("Fabric030", "NormalGL"); r = load("Fabric030", "Roughness")[..., 0]
    c = grade(c, (1.85, 1.6, 1.25), 0.4, 1.0)
    save("linen", c, n, np.ones((N, N), np.float32), np.maximum(r, 0.85))

# ---------------- procedural strand textures ----------------
def strands(count, lmin, lmax, wmin, wmax, angle_jit, palette, depth_scale, orient='v', seed=0, courses=0, bright=0.18):
    r = np.random.default_rng(seed)
    H = np.zeros((N, N), np.float32); C = np.zeros((N, N, 3), np.float32) + np.array(palette[0]) * 0.4
    order = np.sort(r.random(count))
    for d in order:
        L = int(r.integers(lmin, lmax)); w = int(r.integers(wmin, wmax))
        x0 = int(r.integers(0, N)); y0 = int(r.integers(0, N))
        col = np.array(palette[int(r.integers(0, len(palette)))]) * (1 + bright * (r.random() - 0.5) * 2)
        prof = np.cos(np.linspace(-1, 1, w) * np.pi / 2) ** 0.7
        lenp = np.ones(L); k = max(2, L // 12); lenp[:k] = np.linspace(0.6, 1, k); lenp[-k:] = np.linspace(1, 0.5, k)
        hv = d * depth_scale + 0.35 * prof[None, :] * lenp[:, None]
        rows = (np.arange(L) + y0) % N
        shift = (np.arange(L) * np.tan(r.normal(0, angle_jit))).astype(int)
        cols = (np.arange(w)[None, :] + x0 + shift[:, None]) % N
        rr = np.broadcast_to(rows[:, None], cols.shape)
        # ambient: lighten the rounded centre
        shade = (0.78 + 0.35 * prof)[None, :] * (0.85 + 0.2 * lenp)[:, None]
        H[rr, cols] = hv
        C[rr, cols] = col[None, None, :] * shade[..., None]
    return H, C

def warp(a, amp=18, seed=0):
    r = np.random.default_rng(seed)
    dx = (fbm(seed=seed + 1, base=3, octaves=3) - 0.5) * 2 * amp
    dy = (fbm(seed=seed + 2, base=3, octaves=3) - 0.5) * 2 * amp
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    if a.ndim == 2:
        return map_coordinates(a, [(yy + dy) % N, (xx + dx) % N], order=1, mode='wrap')
    return np.stack([warp(a[..., i], amp, seed) for i in range(a.shape[-1])], -1)

def stretch_noise(seed, fx, fy):
    """tileable noise stretched along image y (down-slope streaks): fx cells across, fy cells down"""
    r = np.random.default_rng(seed)
    w = r.standard_normal((fy, fx)).astype(np.float32)
    F = np.fft.fftshift(np.fft.fft2(w)); P = np.zeros((N, N), np.complex64)
    cy, cx = N // 2, N // 2
    P[cy - fy // 2:cy - fy // 2 + fy, cx - fx // 2:cx - fx // 2 + fx] = F
    up = np.real(np.fft.ifft2(np.fft.ifftshift(P)))
    up = (up - up.mean()) / (up.std() + 1e-6)
    return np.clip(up * 0.25 + 0.5, 0, 1)

def build_thatch():
    """Old reed thatch: one continuous straw direction down the slope (image y), no courses,
    grey-brown weathering, dark down-slope streaks and moss patches."""
    pal = [(0.42, 0.36, 0.24), (0.36, 0.31, 0.23), (0.29, 0.26, 0.20), (0.47, 0.41, 0.30), (0.25, 0.22, 0.17), (0.40, 0.40, 0.34), (0.33, 0.29, 0.21)]
    H, C = strands(9500, 700, 1500, 5, 12, 0.012, pal, 1.2, seed=11, bright=0.25)
    H = warp(H, 10, 3); C = warp(C, 10, 3)
    # long bundles: brightness varies across the slope in bands about 12-25 cm wide, drifting slowly down it
    bundle = stretch_noise(61, 36, 5)
    C = C * (0.86 + 0.28 * bundle)[..., None]
    # weathering: dark streaks running down the slope, pale sun-bleached bands
    st = stretch_noise(62, 24, 4)
    C = C * (0.84 + 0.30 * st)[..., None]
    # moss in damp patches, more in the dark streaks
    m = stretch_noise(63, 12, 5) * 0.7 + fbm(seed=64, base=5, octaves=5) * 0.3
    moss = np.clip((m - 0.57) * 3.5, 0, 1) * np.clip(1.2 - st, 0, 1) * 0.75
    mcol = np.array([0.22, 0.25, 0.12]) * (0.7 + 0.6 * luma(C)[..., None] / 0.35)
    C = C * (1 - 0.85 * moss[..., None]) + mcol * 0.85 * moss[..., None]
    C = np.clip(C, 0, 1)
    Hs = gaussian_filter(H, 1.0, mode='wrap')
    cav = np.clip((gaussian_filter(H, 7, mode='wrap') - H) * 0.9 + 0.55, 0, 1)
    ao = 0.35 + 0.65 * cav ** 1.3
    C = C * (0.68 + 0.32 * ao[..., None])
    n = normal_from_height(Hs, 5.0)
    rough = np.clip(0.9 + 0.06 * fbm(seed=23) - 0.12 * moss, 0, 1)
    save("thatch", C, n, ao, rough)

def build_straw():
    pal = [(0.57, 0.49, 0.30), (0.62, 0.54, 0.35), (0.51, 0.44, 0.28), (0.65, 0.58, 0.40), (0.43, 0.38, 0.26), (0.53, 0.50, 0.38)]
    H, C = strands(11000, 160, 520, 4, 9, 0.35, pal, 1.0, seed=31, bright=0.22)
    # second batch rotated 90 degrees for chaotic bale surface
    H2, C2 = strands(6000, 160, 480, 4, 9, 0.35, pal, 1.0, seed=32, bright=0.22)
    H2, C2 = H2.T.copy(), np.transpose(C2, (1, 0, 2)).copy()
    mask = fbm(seed=33, base=9, octaves=4) > 0.5
    H = np.where(mask, H, H2); C = np.where(mask[..., None], C, C2)
    H = warp(H, 22, 5); C = warp(C, 22, 5)
    C = C * (0.85 + 0.3 * fbm(seed=34, base=3))[..., None]
    cav = np.clip((gaussian_filter(H, 6, mode='wrap') - H) * 0.9 + 0.55, 0, 1)
    ao = 0.4 + 0.6 * cav ** 1.3
    C = np.clip(C * (0.65 + 0.35 * ao[..., None]), 0, 1)
    n = normal_from_height(gaussian_filter(H, 0.8, mode='wrap'), 4.0)
    save("straw", C, n, ao, np.full((N, N), 0.92, np.float32))


def build_banner():
    """Nobori cloth 0.62 x 2.5 m on a 1024 x 4096 sheet (not tiling): dyed vermilion linen, cream border and mon."""
    W, H = 1024, 4096
    fc = Image.fromarray((load("Fabric030", "Color") * 255).astype(np.uint8)).resize((683, 683))
    fn = Image.fromarray((load("Fabric030", "NormalGL") * 255).astype(np.uint8)).resize((683, 683))
    def tile(im):
        a = np.asarray(im).astype(np.float32) / 255
        return np.tile(a, (7, 2, 1))[:H, :W]
    weave = luma(tile(fc)); weave = (weave - weave.mean()) / (weave.std() + 1e-6)
    n = tile(fn)
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    cloth = 1.0 + 0.10 * weave
    red = np.array([0.66, 0.09, 0.07]); cream = np.array([0.90, 0.84, 0.68])
    streak = fbm(res=N, seed=41, base=5, octaves=5)
    streak = np.asarray(Image.fromarray((streak * 255).astype(np.uint8)).resize((W, H))).astype(np.float32) / 255
    fade = 0.80 + 0.35 * streak
    col = red[None, None] * (cloth * fade)[..., None]
    # cream border 28 px in from the edges, 14 px wide (stitched hem)
    b = ((xx > 22) & (xx < 38)) | ((xx < W - 22) & (xx > W - 38)) | ((yy > 22) & (yy < 38)) | ((yy < H - 22) & (yy > H - 38))
    # mon: ring plus three tomoe-like discs
    cx, cy, R = W / 2, 1050, 300
    d = np.hypot(xx - cx, yy - cy)
    ring = (d < R) & (d > R - 46)
    tom = np.zeros_like(d, bool)
    for k in range(3):
        a = k * 2 * np.pi / 3 + 0.4
        px, py = cx + 150 * np.cos(a), cy + 150 * np.sin(a)
        tom |= np.hypot(xx - px, yy - py) < 78
        # tail curling round the ring
        for t in np.linspace(0, 1, 18):
            aa = a + 0.2 + t * 1.1; rr = 150 + 40 * t
            tom |= np.hypot(xx - (cx + rr * np.cos(aa)), yy - (cy + rr * np.sin(aa))) < (78 * (1 - t) + 6)
    paint = (b | ring | tom).astype(np.float32)
    paint = gaussian_filter(paint, 1.2)
    pc = cream[None, None] * (cloth * (0.85 + 0.2 * streak))[..., None]
    col = col * (1 - paint[..., None]) + pc * paint[..., None]
    # lower edge soiled
    soil = np.clip((yy - H * 0.72) / (H * 0.28), 0, 1) ** 1.5 * 0.35
    col = col * (1 - soil[..., None]) + np.array([0.18, 0.12, 0.08]) * soil[..., None]
    col = np.clip(col, 0, 1)
    nm = n.copy(); nm[..., :2] = 0.5 + (nm[..., :2] - 0.5) * 1.3
    ao = np.clip(1.0 - 0.18 * np.clip(-weave, 0, 2), 0, 1)
    def u8(a): return (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)
    Image.fromarray(u8(col)).save(f"{OUT}/banner_albedo.jpg", quality=90, subsampling=0)
    Image.fromarray(u8(nm)).save(f"{OUT}/banner_normal.jpg", quality=90, subsampling=0)
    Image.fromarray(u8(np.stack([ao, np.full_like(ao, 0.86), np.zeros_like(ao)], -1))).save(f"{OUT}/banner_orm.jpg", quality=90, subsampling=0)
    print("saved banner", flush=True)


def build_extra():
    c, n, ao, r = scanned("RoofingTiles012A", (0.80, 0.86, 0.98), 0.22, 0.62, 1.3, 1.0, 0.5, 21)
    save("tiles", c, n, ao, np.clip(np.maximum(r, 0.5) * 0.95, 0, 1))
    c, n, ao, r = scanned("Plaster007", (1.12, 1.06, 0.94), 0.35, 1.08, 1.0, 1.0, 0.35, 22)
    save("plaster_white", c, n, ao, np.maximum(r, 0.8))
    c = load("Fabric030", "Color"); nn = load("Fabric030", "NormalGL"); r = load("Fabric030", "Roughness")[..., 0]
    c = grade(c, (1.25, 1.02, 0.75), 0.5, 0.62)
    save("rope", c, nn, np.ones((N, N), np.float32), np.maximum(r, 0.9))

if __name__ == "__main__":
    which = sys.argv[3:] or ["scanned", "thatch", "straw"]
    if "scanned" in which: build_scanned()
    if "thatch" in which: build_thatch()
    if "straw" in which: build_straw()
    if "banner" in which: build_banner()
    if "extra" in which: build_extra()
