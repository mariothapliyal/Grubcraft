"""Atlas layout shared by geometry (UV) and texture painting. 2048x2048."""
S = 2048
# name -> (x, y, w, h) in pixels. y measured from the TOP of the image.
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
    'blade':   (0,    1536, 1024, 256),
    'lame':    (1024, 1536, 512, 512),
    'brass':   (0,    1792, 512, 256),
    'cord':    (512,  1792, 512, 256),
    'tabi':    (1536, 1536, 512, 512),
}
PAD = 6


def uvrect(mat):
    """(u0, v0, du, dv) in glTF UV space (v down from top) with padding."""
    x, y, w, h = RECTS[mat]
    return ((x + PAD) / S, (y + PAD) / S, (w - 2 * PAD) / S, (h - 2 * PAD) / S)
