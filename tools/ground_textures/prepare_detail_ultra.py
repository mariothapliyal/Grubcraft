#!/usr/bin/env python3
"""Prepare the Ultra detail classes gc_artbake --detail-ultra bakes into assets/detail-ultra.pak.

Usage: python3 -I prepare_detail_ultra.py MATERIALS_JSON SETS_DIR OUT_DIR
  MATERIALS_JSON  assets-src/detail-ultra/materials.json
  SETS_DIR        the directory fetch.py filled (one sub-directory per set)
  OUT_DIR         written: <class>_d.png and <class>_n.png for every class with a `set`
                  (the others are made by `scripts/gen_detail.py --ultra OUT_DIR`), and
                  classes.ron, the numbers of every class that gc_artbake reads

The pack's classes are the Standard detail's (docs/31-surface-detail.md, "How it works"), at
512 px, in the same two layers:
  _d.png  RGBA8, linear: rgb is a change to the baked colour (the shader multiplies by twice
          the value, so 0.5 leaves it), made from the set's colour as its ratio to its own mean
          with `contrast` applied to the lightness and only `chroma` of its hue kept (the baked
          atlas owns the colour, the detail adds grain: a brick set's red must not turn a grey
          stone red); alpha is the cavity (1 open), the set's occlusion map where it has one
          and the hollows of its height where it has not.
  _n.png  RGBA8, linear: the normal's x and y (OpenGL, green up), a roughness change (0.5 none:
          the set's roughness less its mean, times `rough`), and the height (displacement,
          stretched so its 1st to 99th percentile fills 0 to 1).
A set that is twice as wide as it is tall is shrunk to half and stacked twice, so it tiles both
ways; `zoom` (a whole number) repeats the set that many times across the layer, for a finer
pattern. Run with -I: the sets are untrusted downloads, never imported or executed.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image


def to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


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


def fit(channels, side, zoom):
    """`channels` is a list of 2-D float arrays of one picture (a set's maps). Returns them
    resampled to tile `zoom` times across `side` texels, whatever the set's shape (1:1 or 2:1)."""
    out = []
    for a in channels:
        h, w = a.shape
        cell = side // zoom
        if w == h:
            size = (cell, cell)
            reps = (zoom, zoom)
        elif w == 2 * h:
            size = (cell, cell // 2)
            reps = (2 * zoom, zoom)
        else:
            raise SystemExit(f"a set of {w} x {h} is neither square nor twice as wide")
        im = Image.fromarray(a.astype(np.float32), "F").resize(size, Image.LANCZOS)
        out.append(np.tile(np.asarray(im, dtype=np.float32), reps))
    return out


def load_gray(path):
    return np.asarray(Image.open(path).convert("L"), dtype=np.float32) / 255.0


def main():
    cfg = json.loads(Path(sys.argv[1]).read_text())
    sets, out = Path(sys.argv[2]), Path(sys.argv[3])
    out.mkdir(parents=True, exist_ok=True)
    side = cfg["side"]
    print(f"{'class':9} {'set':28} {'seam':>5} {'cavity mean':>11} {'lightness sd':>12}")
    ron = [f"(side: {side}, unit_maps: {cfg['unit_maps']}, classes: ["]
    for c in cfg["classes"]:
        ron.append(
            f'  (name: "{c["name"]}", depth: {float(c["depth"])}, rows: {float(c["rows"])}, '
            f'phase: {float(c["phase"])}, jitter: {float(c["jitter"])}, vary: {float(c["vary"])}, '
            f'normal: {float(c["normal"])}, unit_tiles: {float(c["unit_tiles"])}),'
        )
        if "set" not in c:
            continue
        name, set_dir = c["name"], sets / c["set"]
        zoom = int(c.get("zoom", 1))
        cpath, npath = find(set_dir, "Color"), find(set_dir, "NormalGL")
        if cpath is None or npath is None:
            raise SystemExit(f"{set_dir}: needs a colour and a GL normal map")
        col = np.asarray(Image.open(cpath).convert("RGB"), dtype=np.float32) / 255.0
        nor = np.asarray(Image.open(npath).convert("RGB"), dtype=np.float32) / 127.5 - 1.0
        nor /= np.maximum(np.linalg.norm(nor, axis=2, keepdims=True), 1e-4)
        dpath, rpath, apath = find(set_dir, "Displacement"), find(set_dir, "Roughness"), find(set_dir, "AmbientOcclusion")
        disp = load_gray(dpath) if dpath else np.full(col.shape[:2], 0.5, np.float32)
        rough = load_gray(rpath) if rpath else np.full(col.shape[:2], 0.8, np.float32)
        occ = load_gray(apath) if apath else np.ones(col.shape[:2], np.float32)
        cr, cg, cb, nx, ny, nz, disp, rough, occ = fit(
            [col[..., 0], col[..., 1], col[..., 2], nor[..., 0], nor[..., 1], nor[..., 2], disp, rough, occ], side, zoom
        )

        # Colour: ratio to the mean, in linear light.
        lin = to_linear(np.dstack([cr, cg, cb]))
        ratio = lin / np.maximum(lin.reshape(-1, 3).mean(axis=0), 1e-4)
        light = luma(ratio)
        light = np.clip(1.0 + (light - 1.0) * c.get("contrast", 1.0), 0.25, 2.0)
        hue = ratio / np.maximum(luma(ratio), 1e-3)[..., None]
        rgb = np.clip(light[..., None] * (1.0 + c.get("chroma", 0.35) * (hue - 1.0)), 0.0, 2.0)

        # Height, and the cavity: the occlusion map where there is one, else its hollows.
        h = blur_wrap(disp, 0.8)
        lo, hi = np.percentile(h, [1, 99])
        h = np.clip((h - lo) / max(hi - lo, 1e-4), 0.0, 1.0)
        hollow = np.clip(blur_wrap(h, 6.0) - h, 0.0, 1.0)
        cav = 1.0 - c.get("cavity", 0.6) * np.clip(hollow * 3.0, 0.0, 1.0)
        if apath:
            occ = np.clip(occ * (0.95 / max(float(occ.mean()), 1e-4)), 0.0, 1.0)
            cav = cav * occ
        cav = np.clip(cav, 0.35, 1.0)

        n = np.dstack([nx, ny, nz])
        n /= np.maximum(np.linalg.norm(n, axis=2, keepdims=True), 1e-4)
        rd = np.clip(0.5 + (rough - rough.mean()) * c.get("rough", 1.0), 0.0, 1.0)

        def q(a):
            return np.round(np.clip(a, 0.0, 1.0) * 255.0).astype(np.uint8)

        d = np.dstack([q(rgb * 0.5), q(cav)])
        nn = np.dstack([q(n[..., 0] * 0.5 + 0.5), q(n[..., 1] * 0.5 + 0.5), q(rd), q(h)])
        Image.fromarray(d, "RGBA").save(out / f"{name}_d.png", optimize=True)
        Image.fromarray(nn, "RGBA").save(out / f"{name}_n.png", optimize=True)
        print(f"{name:9} {c['set']:28} {seam_ratio(rgb):5.2f} {cav.mean():11.3f} {light.std():12.3f}")
    ron.append("])")
    (out / "classes.ron").write_text("\n".join(ron) + "\n")
    print(f"wrote the real classes and classes.ron to {out}")


if __name__ == "__main__":
    main()
