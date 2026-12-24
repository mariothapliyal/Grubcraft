"""Atlas layout shared by geometry (UV) and texture painting. 2048 x 2560."""
import os
K = int(os.environ.get("ATLAS_SCALE", "1"))
W, H = 2048 * K, 3072 * K
S = W
# name -> (x, y, w, h) in pixels, y from the TOP of the image (glTF uv).
RECTS = {
    'face':    (0,    0,    512, 512),
    'skin':    (512,  0,    512, 512),
    'lacquer': (1024, 0,    512, 512),
    'lacing':  (1536, 0,    512, 512),
    'kimono':  (0,    512,  512, 512),
    'hakama':  (512,  512,  512, 512),
    'leather': (1024, 512,  512, 512),
    'metal':   (1536, 512,  512, 512),
    'hair':    (0,    1024, 512, 512),
    'straw':   (512,  1024, 512, 512),
    'tsuka':   (1024, 1024, 512, 512),
    'saya':    (1536, 1024, 512, 512),
    'blade':   (0,    1536, 1024, 128),
    'eye':     (0,    1664, 128, 128),
    'lame':    (1024, 1536, 512, 512),
    'brass':   (0,    1792, 512, 256),
    'cord':    (512,  1792, 512, 256),
    'tabi':    (1536, 1536, 512, 512),
    'banner':  (0,    2048, 1024, 512),
    'nobori':  (1024, 2048, 512, 512),
    'wood':    (1536, 2048, 512, 512),
    'lamep':   (0,    2560, 512, 512),   # lame plates with chipped, worn edges (skirt, shoulder)
    'teeth':   (1024, 2560, 256, 256),   # hero teeth: stained, off-white
    'lacqp':   (512,  2560, 512, 512),   # lacquer plates with chipped, worn edges (chest, forearm, shin)
}
RECTS = {k: tuple(v * K for v in r) for k, r in RECTS.items()}
PAD = 6 * K


def uvrect(mat):
    x, y, w, h = RECTS[mat]
    return ((x + PAD) / W, (y + PAD) / H, (w - 2 * PAD) / W, (h - 2 * PAD) / H)
