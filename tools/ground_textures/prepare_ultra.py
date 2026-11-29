#!/usr/bin/env python3
"""Prepare the Ultra ground layers gc_artbake --terrain bakes into assets/terrain-ultra.pak.

Usage: python3 -I prepare_ultra.py MATERIALS_JSON SETS_DIR OUT_DIR
  MATERIALS_JSON  assets-src/terrain-ultra/materials.json
  SETS_DIR        the directory fetch.py filled (one sub-directory per set)
  OUT_DIR         written: NN_name_a.png, NN_name_b.png and layers.ron

For each layer, from the set's 1K JPG maps:
  _a.png  RGBA8: sRGB albedo, and the height in alpha (the displacement map, lightly
          blurred so 8-bit steps do not band, then stretched so its 1st to 99th
          percentile fills 0 to 1)
  _b.png  RGBA8, all linear: the normal's x and y (OpenGL, green up, renormalised after
          an optional per-layer high-pass of its slopes and the layer's strength are applied),
          roughness, ambient occlusion
A layer can also flatten its albedo's wide light and dark ("flatten", a blur radius in texels:
Ground054's footprints would read as craters at Ultra's size) and high-pass its normal.
Colour is matched between sets here, not in the shader: an optional per-layer RGB gain, and
an optional target mean luma (linear) that scales the albedo to it (Rock035's albedo is
near black and is used for its light and dark only, so it is lifted to use the 8-bit range).
layers.ron carries what the shaders need to know about each layer, including the linear mean
of the albedo as stored, which turns a texel into a ratio to its own mean.
Run with -I: the sets are untrusted downloads, never imported or executed.
"""
import hashlib
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image


def to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def to_srgb(l):
    l = np.clip(l, 0.0, 1.0)
    return np.where(l <= 0.0031308, l * 12.92, 1.055 * np.power(l, 1 / 2.4) - 0.055)


def luma(rgb):
    return rgb @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)


def blur_wrap(a, sigma):
    """Gaussian blur that wraps at the edges, so a tiling map keeps tiling."""
    r = int(np.ceil(sigma * 3))
    k = np.exp(-0.5 * (np.arange(-r, r + 1) / sigma) ** 2)
    k /= k.sum()
    for axis in (0, 1):
        a = sum(w * np.roll(a, s, axis=axis) for w, s in zip(k, range(-r, r + 1)))
    return a


def seam_ratio(a):
    """Mean step across the wrap edge against the mean step inside: 1 is seamless."""
    g = luma(a) if a.ndim == 3 else a
    edge = np.abs(g[:, 0] - g[:, -1]).mean() + np.abs(g[0, :] - g[-1, :]).mean()
    inner = np.abs(np.diff(g, axis=1)).mean() + np.abs(np.diff(g, axis=0)).mean()
    return edge / max(inner, 1e-6)


def find(set_dir: Path, kind: str):
    hits = sorted(set_dir.glob(f"*{kind}.jpg"))
    return hits[0] if hits else None


def gray(path, side):
    im = Image.open(path)
    if im.size != (side, side):
        raise SystemExit(f"{path}: {im.size}, expected {side} x {side}")
    return np.asarray(im.convert("L"), dtype=np.float32) / 255.0


def main():
    cfg = json.loads(Path(sys.argv[1]).read_text())
    sets, out = Path(sys.argv[2]), Path(sys.argv[3])
    out.mkdir(parents=True, exist_ok=True)
    side = cfg["side"]
    ron = [f"(side: {side}, layers: ["]
    print(f"{'layer':10} {'set':34} {'seam':>5} {'height lo..hi':>14} {'albedo mean (linear)':>26}")
    for n, layer in enumerate(cfg["layers"]):
        name, set_dir = layer["name"], sets / layer["set"]
        color_path = find(set_dir, "Color")
        if color_path is None:
            raise SystemExit(f"{set_dir}: no colour map")
        im = Image.open(color_path).convert("RGB")
        if im.size != (side, side):
            raise SystemExit(f"{color_path}: {im.size}, expected {side} x {side}")
        lin = to_linear(np.asarray(im, dtype=np.float32) / 255.0)
        lin = lin * np.array(layer.get("gain", [1, 1, 1]), dtype=np.float32)
        if "luma" in layer:
            lin = lin * (layer["luma"] / max(float(luma(lin).mean()), 1e-6))
        if "flatten" in layer:
            # Divide out the variation wider than this many texels, keeping the mean colour
            mean0 = lin.reshape(-1, 3).mean(axis=0)
            lin = lin * (mean0 / np.maximum(blur_wrap(lin, layer["flatten"]), 1e-4))
        lin = np.clip(lin, 0.0, 1.0)
        srgb8 = np.round(to_srgb(lin) * 255.0).astype(np.uint8)
        mean = to_linear(srgb8.astype(np.float32) / 255.0).reshape(-1, 3).mean(axis=0)

        disp = find(set_dir, "Displacement")
        h = gray(disp, side) if disp else np.full((side, side), 0.5, np.float32)
        h = blur_wrap(h, 0.8)
        lo, hi = np.percentile(h, [1, 99])
        h = np.clip((h - lo) / max(hi - lo, 1e-4), 0.0, 1.0)

        npath = find(set_dir, "NormalGL")
        nm = np.asarray(Image.open(npath).convert("RGB"), dtype=np.float32) / 127.5 - 1.0
        if "highpass" in layer:
            # Drop the slopes wider than this many texels (soil's footprints read as craters)
            nm[..., :2] -= blur_wrap(nm[..., :2], layer["highpass"])
        nm[..., :2] *= layer["normal"]
        nm /= np.maximum(np.linalg.norm(nm, axis=2, keepdims=True), 1e-4)
        rpath, apath = find(set_dir, "Roughness"), find(set_dir, "AmbientOcclusion")
        rough = gray(rpath, side) if rpath else np.full((side, side), 0.8, np.float32)
        ao = gray(apath, side) if apath else np.ones((side, side), np.float32)

        a = np.dstack([srgb8, np.round(h * 255.0).astype(np.uint8)])
        b = np.dstack(
            [
                np.round((nm[..., 0] * 0.5 + 0.5) * 255.0),
                np.round((nm[..., 1] * 0.5 + 0.5) * 255.0),
                np.round(rough * 255.0),
                np.round(ao * 255.0),
            ]
        ).astype(np.uint8)
        Image.fromarray(a, "RGBA").save(out / f"{n:02}_{name}_a.png", optimize=True)
        Image.fromarray(b, "RGBA").save(out / f"{n:02}_{name}_b.png", optimize=True)
        seam = seam_ratio(lin)
        print(f"{name:10} {layer['set']:34} {seam:5.2f} {lo:6.3f}..{hi:6.3f}   {mean[0]:.4f} {mean[1]:.4f} {mean[2]:.4f}")
        ron.append(
            f'  (name: "{name}", mean: ({mean[0]:.5f}, {mean[1]:.5f}, {mean[2]:.5f}), '
            f'chroma: {layer["chroma"]}, own: {layer["own"]}, tile: {layer["tile"]}, '
            f'normal: {layer["normal"]}, height_k: {layer["height_k"]}),'
        )
    ron.append("])")
    (out / "layers.ron").write_text("\n".join(ron) + "\n")
    digest = hashlib.sha256((out / "layers.ron").read_bytes()).hexdigest()[:12]
    print(f"wrote {len(cfg['layers'])} layers and layers.ron ({digest}) to {out}")


if __name__ == "__main__":
    main()
