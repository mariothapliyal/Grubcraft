#!/usr/bin/env python3
"""Decode the base mip of every layer in assets/terrain-ultra.pak and compare it with the layer images it was baked from.

Usage: python3 -I check_pak.py PAK LAYERS_DIR
Prints, per layer, the PSNR of albedo and height (array A) and of roughness and occlusion
(array B), and the mean and 99th percentile angular error of the normal in degrees. This is
how BC7's error on normals was measured (docs/31-surface-detail.md): Pillow reads BC7.
"""
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SIDE = 1024
BLOCKS = (4 * (SIDE // 4) ** 2 - 1) // 3
LAYERS = 13


def entries(pak: bytes):
    count, toc = struct.unpack_from("<IQ", pak, 12)
    for i in range(count):
        id_, off, size, kind, flags = struct.unpack_from("<QQQII", pak, toc + 32 * i)
        yield id_, off, size


def decode(blocks: bytes) -> np.ndarray:
    im = Image.frombytes("RGBA", (SIDE, SIDE), blocks, "bcn", 7)
    return np.asarray(im, dtype=np.float32)


def psnr(a, b):
    mse = float(np.mean((a - b) ** 2))
    return 99.0 if mse == 0 else 10 * np.log10(255.0**2 / mse)


def main():
    pak = Path(sys.argv[1]).read_bytes()
    layers = Path(sys.argv[2])
    sizes = sorted(entries(pak), key=lambda e: e[2])
    # The two tables: materials (small) and textures (big).
    tex = max(entries(pak), key=lambda e: e[2])
    body = pak[tex[1] + 16 : tex[1] + tex[2]]
    names = [p.name for p in sorted(layers.glob("*_a.png"))]
    print(f"{'layer':10} {'albedo':>7} {'height':>7} {'rough':>7} {'ao':>7} {'normal mean':>12} {'p99':>6}")
    for n, a_name in enumerate(names):
        for arr in (0, 1):
            at = (arr * LAYERS + n) * BLOCKS * 16
            dec = decode(body[at : at + (SIDE // 4) ** 2 * 16])
            src = np.asarray(Image.open(layers / a_name.replace("_a.png", "_a.png" if arr == 0 else "_b.png")).convert("RGBA"), dtype=np.float32)
            if arr == 0:
                rgb_psnr = psnr(dec[..., :3], src[..., :3])
                h_psnr = psnr(dec[..., 3], src[..., 3])
            else:
                def normal(x):
                    xy = x[..., :2] / 127.5 - 1.0
                    z = np.sqrt(np.maximum(1 - (xy**2).sum(-1), 0))
                    v = np.dstack([xy, z])
                    return v / np.maximum(np.linalg.norm(v, axis=2, keepdims=True), 1e-4)
                d = np.degrees(np.arccos(np.clip((normal(dec) * normal(src)).sum(-1), -1, 1)))
                r_psnr, o_psnr = psnr(dec[..., 2], src[..., 2]), psnr(dec[..., 3], src[..., 3])
        print(f"{a_name[3:-6]:10} {rgb_psnr:7.1f} {h_psnr:7.1f} {r_psnr:7.1f} {o_psnr:7.1f} {d.mean():10.2f}deg {np.percentile(d, 99):5.1f}")


if __name__ == "__main__":
    main()
