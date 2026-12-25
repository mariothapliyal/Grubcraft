#!/usr/bin/env python3
"""Bake the interface's art: metal frames, icons, the wordmark, the grain.

Usage: bake_ui.py ICONS_JSON TEXTURES FONT OUT

ICONS_JSON is icons.json of the npm package @iconify-json/game-icons (icons
by the artists of game-icons.net, CC BY 3.0); TEXTURES holds the ambientCG
sets (CC0) as ambientcg_NAME folders; FONT is the title face. OUT gets

  ui-skin.png   the atlas: frames, ornaments and the wordmark, in colour
  ui-icons.png  the icons, white on clear, a cell each in icons.txt's order
  ui-grain.png  a tile of leather, iron and wear for the shader's surfaces
  ui-skin.txt   where each part of the atlas is (`gc_ui::skin` reads it)

Every frame is a height map lit here as metal, so rims, rivets and scrolls
are cut from one block and share one light: from the upper left, warm above
and dark below. Needs numpy, scipy, pillow and resvg-py.
"""

import io
import json
import pathlib
import sys

import numpy as np
import resvg_py
from PIL import Image, ImageChops, ImageDraw, ImageFont
from scipy import ndimage
from scipy.spatial import cKDTree

HERE = pathlib.Path(__file__).resolve().parent
# Texels to a UI pixel in the atlas, and how much finer it is worked out.
S, FINE = 3, 2
K = S * FINE
CELL = 96
COLUMNS = 16

BRONZE = np.array([0.95, 0.55, 0.23])
GOLD = np.array([1.0, 0.68, 0.29])
IRON = np.array([0.34, 0.33, 0.34])


def load(textures, name, part):
    path = next((textures / f"ambientcg_{name}").glob(f"*_{part}.jpg"))
    return np.asarray(Image.open(path).convert("RGB"), np.float32) / 255


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def grid(w, h):
    """Pixel centres, in UI pixels."""
    y, x = np.mgrid[0 : h * K, 0 : w * K]
    return (x + 0.5) / K, (y + 0.5) / K


def box(x, y, w, h, r, inset=0.0):
    """How far inside a rounded box a point is, in UI pixels."""
    r = max(r - inset, 0.5)
    qx = np.abs(x - w / 2) - (w / 2 - inset - r)
    qy = np.abs(y - h / 2) - (h / 2 - inset - r)
    out = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0))
    return r - out - np.minimum(np.maximum(qx, qy), 0)


def cut_box(x, y, w, h, c, inset=0.0):
    """The same for a box with its corners cut off at 45 degrees, `c` long."""
    qx = w / 2 - np.abs(x - w / 2) - inset
    qy = h / 2 - np.abs(y - h / 2) - inset
    return np.minimum(np.minimum(qx, qy), (qx + qy - c + inset * 0.6) * 0.7071)


def cord(d, at, half):
    """A half-round ridge along the line `at` inside the edge."""
    t = (d - at) / half
    return np.sqrt(np.clip(1 - t * t, 0, 1)) * half


class Plate:
    """A height map with a metal at every point."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.x, self.y = grid(w, h)
        self.z = np.zeros_like(self.x)
        self.alpha = np.zeros_like(self.x)
        self.metal = np.zeros(self.x.shape + (3,)) + IRON
        self.dull = np.full_like(self.x, 0.5)

    def add(self, height, mask, metal, dull=0.35, base=0.0):
        """Lay a piece on top: `height` where `mask`, of `metal`."""
        m = np.clip(mask, 0, 1)
        self.z = self.z * (1 - m) + (height + base) * m
        self.metal = self.metal * (1 - m[..., None]) + metal * m[..., None]
        self.dull = self.dull * (1 - m) + dull * m
        self.alpha = np.maximum(self.alpha, m)

    def curve(self, points, widths, metal, base, dull=0.3):
        """A tapering ridge along a run of points."""
        dist, near = cKDTree(points).query(
            np.stack([self.x, self.y], -1).reshape(-1, 2), distance_upper_bound=14
        )
        near = np.minimum(near, len(points) - 1)
        half = widths[near].reshape(self.x.shape)
        dist = np.minimum(dist, 99).reshape(self.x.shape)
        t = np.clip(dist / half, 0, 1)
        self.add(
            np.sqrt(1 - t * t) * half * 0.9,
            smooth(half + 0.15, half - 0.15, dist),
            metal,
            dull,
            base,
        )

    def lit(self, wear, relief=1.0):
        """The colour and alpha of the piece under the light."""
        h, w = self.z.shape
        tile = np.tile(wear, (h // wear.shape[0] + 1, w // wear.shape[1] + 1, 1))[:h, :w]
        worn = tile[..., 0]
        z = self.z * K * relief + (worn - 0.5) * 1.6
        gy, gx = np.gradient(ndimage.gaussian_filter(z, 0.7))
        n = np.stack([-gx, -gy, np.ones_like(gx)], -1)
        n /= np.linalg.norm(n, axis=-1, keepdims=True)
        # What a metal shows is what stands round it: a bright window upper
        # left, a warm floor glow below, dark between.
        r = 2 * n[..., 2:3] * n - np.array([0, 0, 1.0])
        key = np.array([-0.45, -0.75, 0.48])
        key /= np.linalg.norm(key)
        spec = np.clip(r @ key, 0, 1)
        sharp = spec ** 26 * 1.5 + spec ** 5 * 0.55
        sky = smooth(0.3, -0.9, r[..., 1]) * 0.42
        floor = smooth(0.35, 0.95, r[..., 1]) * 0.12
        diff = np.clip(n @ key, 0, 1) * 0.42
        # Hollows are dirty and dark, edges rubbed bright.
        low = ndimage.gaussian_filter(self.z, 1.5 * K)
        hollow = np.clip((low - self.z) / 1.6, 0, 1)
        proud = np.clip((self.z - low) / 1.2, 0, 1)
        shine = (1 - self.dull) * (0.55 + 0.75 * worn)
        light = diff + sky + floor + sharp * shine * (0.65 + 0.7 * proud)
        rgb = self.metal * light[..., None]
        rgb += np.array([1, 0.93, 0.8]) * (sharp * shine * 0.16)[..., None]
        dirt = np.array([0.045, 0.036, 0.03])
        cover = np.clip(hollow * 0.95 + (1 - worn) * 0.28, 0, 0.93)[..., None]
        rgb = rgb * (1 - cover) + dirt * cover
        # Verdigris in the hollows of the bronze.
        green = (tile[..., 1] * hollow * (self.metal[..., 0] > 0.6))[..., None] * 0.5
        rgb = rgb * (1 - green) + np.array([0.1, 0.17, 0.14]) * green
        return np.clip(rgb, 0, 1), self.alpha


def shrink(rgb, alpha):
    """Down to texels, sRGB, with clear texels keeping their neighbours' colour."""
    h, w = alpha.shape
    a = alpha.reshape(h // FINE, FINE, w // FINE, FINE).mean((1, 3))
    c = (rgb * alpha[..., None]).reshape(h // FINE, FINE, w // FINE, FINE, 3).mean((1, 3))
    c = c / np.maximum(a, 1e-4)[..., None]
    solid = a > 0.02
    if not solid.all():
        at = ndimage.distance_transform_edt(~solid, return_distances=False, return_indices=True)
        c = c[at[0], at[1]]
    c = np.clip(c, 0, 1) ** (1 / 2.2)
    return (np.dstack([c, a]) * 255 + 0.5).astype(np.uint8)


def inner_shade(plate, d, start, depth, strength, rgb, alpha):
    """A soft shadow the frame throws on what it holds, from `start` inward."""
    shade = np.where(d > start, np.exp(-(np.maximum(d - start, 0) / depth) ** 1.2) * strength, 0)
    a = np.maximum(alpha, 0)
    out = a + shade * (1 - a)
    rgb = rgb * (a / np.maximum(out, 1e-4))[..., None]
    return rgb, out


def spiral(start, heading, length, turn, taper, n=260):
    """A scroll: its bend tightens as it goes. Points and half widths."""
    t = np.linspace(0, 1, n)
    angle = heading + turn * t ** 2.1
    step = length / n
    pts = np.cumsum(np.stack([np.cos(angle), np.sin(angle)], -1) * step, 0) + np.array(start)
    half = taper[0] + (taper[1] - taper[0]) * t
    # The eye of the scroll swells again.
    half = half + 0.9 * smooth(0.93, 1.0, t)
    return pts, half


def mirrored(p, w, h):
    """The four corners' copies of a run of points."""
    x, y = p[:, 0], p[:, 1]
    return [np.stack(q, -1) for q in ((x, y), (w - x, y), (x, h - y), (w - x, h - y))]


def panel(wear, w=132, h=132, crown=False):
    """The great frame: iron slab, bronze cord, gold fillet, scrolled corners."""
    p = Plate(w, h)
    d = cut_box(p.x, p.y, w, h, 9)
    p.add(np.clip(d, 0, 2.2) * 0.8, smooth(-0.1, 0.2, d) * smooth(8.6, 8.3, d), IRON * 0.8, 0.55)
    p.add(cord(d, 4.2, 1.75) + 1.2, smooth(2.35, 2.6, d) * smooth(6.05, 5.8, d), BRONZE, 0.25)
    p.add(cord(d, 7.9, 0.55) + 0.6, smooth(7.2, 7.4, d) * smooth(8.6, 8.4, d), GOLD, 0.2)
    # Corner plates.
    u = np.minimum(p.x, w - p.x)
    v = np.minimum(p.y, h - p.y)
    arm = np.minimum(u, v)
    reach = np.maximum(u, v)
    plate = np.minimum(13.5 - arm, 33 - reach - np.abs(arm - 6) * 0.35)
    plate = np.minimum(plate, (u + v - 9 - 0.6) * 0.7071)
    plate = np.minimum(plate, arm - 0.8)
    p.add(np.clip(plate, 0, 1.6) * 0.9 + 1.4, smooth(-0.1, 0.2, plate), BRONZE * 0.62, 0.45)
    for start, heading, length, turn, taper in [
        ((9.5, 6.2), 0.0, 30, 7.4, (1.5, 0.55)),
        ((12, 10.6), 0.18, 17, -7.0, (1.05, 0.45)),
    ]:
        a, half = spiral(start, heading, length, turn, taper)
        for q in (a, a[:, ::-1]):
            for c in mirrored(q, w, h):
                p.curve(c, half, GOLD, 2.4)
    boss = np.hypot(u - 9.4, v - 9.4)
    p.add(np.sqrt(np.clip(1 - (boss / 5.2) ** 2, 0, 1)) * 3 + 2.6, smooth(5.3, 5.0, boss), BRONZE, 0.25)
    # A dark socket: the shader sets the side's gem in it.
    p.add(1.8 - np.sqrt(np.clip(1 - (boss / 3.1) ** 2, 0, 1)), smooth(3.2, 2.9, boss), IRON * 0.25, 0.7)
    rgb, a = p.lit(wear)
    rgb, a = inner_shade(p, d, 8.4, 9, 0.62, rgb, a)
    return shrink(rgb, a)


def plain(wear, w, h, cut, rim, metal, fillet=True, shade=0.5, dull=0.3):
    """A lighter frame: a cut iron edge with one cord."""
    p = Plate(w, h)
    d = cut_box(p.x, p.y, w, h, cut)
    p.add(np.clip(d, 0, 1.4), smooth(-0.1, 0.2, d) * smooth(rim + 2.0, rim + 1.8, d), IRON * 0.7, 0.6)
    p.add(cord(d, 1.1 + rim / 2, rim / 2) + 0.8, smooth(1.0, 1.2, d) * smooth(rim + 1.25, rim + 1.0, d), metal, dull)
    if fillet:
        p.add(cord(d, rim + 3.4, 0.42) + 0.4, smooth(rim + 2.9, rim + 3.1, d) * smooth(rim + 3.95, rim + 3.75, d), metal * 0.7, 0.4)
    rgb, a = p.lit(wear)
    rgb, a = inner_shade(p, d, rim + 1.6, 5, shade, rgb, a)
    return shrink(rgb, a)


def slot(wear, metal, rim, w=48, h=48):
    """A command button's frame: a stepped bevel round a sunk face."""
    p = Plate(w, h)
    d = box(p.x, p.y, w, h, 4.5)
    p.add(np.clip(d, 0, 1.2), smooth(-0.1, 0.2, d) * smooth(rim + 1.9, rim + 1.7, d), IRON * 0.6, 0.6)
    p.add(np.clip((d - 0.8) * 1.2, 0, 1.4) - np.clip((d - rim + 0.4) * 1.0, 0, 1.6) + 0.8,
          smooth(0.7, 0.95, d) * smooth(rim + 1.0, rim + 0.75, d), metal, 0.28)
    rgb, a = p.lit(wear)
    rgb, a = inner_shade(p, d, rim + 0.9, 3.6, 0.6, rgb, a)
    return shrink(rgb, a)


def ring(wear, side=72):
    """A round frame: a hero's portrait, a faction's crest."""
    p = Plate(side, side)
    r = np.hypot(p.x - side / 2, p.y - side / 2)
    d = side / 2 - 1 - r
    p.add(np.clip(d, 0, 2), smooth(-0.1, 0.2, d) * smooth(8.2, 7.9, d), IRON * 0.7, 0.55)
    p.add(cord(d, 3.4, 1.7) + 1, smooth(1.6, 1.9, d) * smooth(5.2, 4.9, d), BRONZE, 0.25)
    p.add(cord(d, 6.9, 0.5) + 0.5, smooth(6.3, 6.5, d) * smooth(7.5, 7.3, d), GOLD, 0.2)
    ang = np.arctan2(p.y - side / 2, p.x - side / 2)
    for k in range(16):
        a0 = k * np.pi / 8
        q = np.hypot(p.x - side / 2 - np.cos(a0) * (side / 2 - 4.4), p.y - side / 2 - np.sin(a0) * (side / 2 - 4.4))
        big = 1.9 if k % 4 == 0 else 1.0
        p.add(np.sqrt(np.clip(1 - (q / big) ** 2, 0, 1)) * big + 2.2, smooth(big + 0.1, big - 0.15, q), GOLD, 0.2)
    del ang
    rgb, a = p.lit(wear)
    rgb, a = inner_shade(p, np.maximum(d, 0), 7.4, 6, 0.6, rgb, np.where(d > -0.2, a, 0))
    a = np.where(d > -0.2, a, 0)
    return shrink(rgb, a)


def rule(wear, w=240, h=18):
    """A divider: a tapering bar with a cut stone in the middle and scrolls."""
    p = Plate(w, h)
    cx, cy = w / 2, h / 2
    x = np.abs(p.x - cx)
    half = 0.95 * smooth(w / 2, w / 2 - 70, x) + 0.05
    dy = np.abs(p.y - cy)
    p.add(np.sqrt(np.clip(1 - (dy / half) ** 2, 0, 1)) * half, smooth(half + 0.12, half - 0.12, dy) * smooth(w / 2, w / 2 - 40, x), BRONZE, 0.25)
    for sx in (-1, 1):
        for sy in (-1, 1):
            pts, wd = spiral((12, 0.6), 0.0, 24, 7.2, (0.95, 0.4))
            q = np.stack([cx + sx * pts[:, 0], cy + sy * pts[:, 1]], -1)
            p.curve(q, wd, GOLD, 0.8)
    gem = np.abs(p.x - cx) / 7.5 + np.abs(p.y - cy) / 7.5
    p.add((1 - gem) * 4 + 1, smooth(1.02, 0.97, gem), BRONZE, 0.2)
    p.add((0.6 - gem) * 5 + 2, smooth(0.6, 0.56, gem), np.array([0.75, 0.16, 0.08]), 0.1)
    return shrink(*p.lit(wear))


def track(wear, w=30, h=18):
    """What a meter lies in."""
    p = Plate(w, h)
    d = box(p.x, p.y, w, h, 3)
    p.add(np.clip(d, 0, 1), smooth(-0.1, 0.15, d) * smooth(2.1, 1.9, d), BRONZE * 0.7, 0.4)
    rgb, a = p.lit(wear)
    rgb, a = inner_shade(p, d, 1.9, 2.4, 0.7, rgb, a)
    return shrink(rgb, a)


def wordmark(wear, font, text, w=640, h=130):
    """The game's name cut in bronze: a rounded chisel with a dark rim."""
    img = Image.new("L", (w * K, h * K))
    d = ImageDraw.Draw(img)
    size = 90 * K
    face = ImageFont.truetype(str(font), size)
    widths = [face.getlength(c) for c in text]
    gap = 5 * K
    x = (w * K - sum(widths) - gap * (len(text) - 1)) / 2
    for i, c in enumerate(text):
        big = i in (0, len(text) - 1)
        f = ImageFont.truetype(str(font), int(size * 1.2)) if big else face
        d.text((x - (f.getlength(c) - widths[i]) / 2, h * K * 0.78), c, font=f, fill=255, anchor="ls")
        x += widths[i] + gap
    mask = np.asarray(img, np.float32) / 255
    inside = ndimage.distance_transform_edt(mask > 0.5) / K
    outside = ndimage.distance_transform_edt(mask <= 0.5) / K
    p = Plate(w, h)
    p.add(np.clip(2.6 - outside, 0, 1.3), smooth(2.7, 2.4, outside), IRON * 0.45, 0.6)
    face_z = np.minimum(inside * 0.95, 3.4)
    grad = np.clip((p.y - h * 0.2) / (h * 0.62), 0, 1)[..., None]
    p.add(ndimage.gaussian_filter(face_z, 1.5) + 1.3, mask, GOLD * (1 - grad) + BRONZE * 0.82 * grad, 0.2)
    rgb, a = p.lit(wear)
    halo = np.exp(-(np.maximum(outside - 2.4, 0) / 7) ** 1.1) * 0.6
    out = a + halo * (1 - a)
    rgb = rgb * (a / np.maximum(out, 1e-4))[..., None]
    return shrink(rgb, out)


def crest(wear, svg, side=96):
    """A faction's emblem struck in relief on a round shield."""
    p = Plate(side, side)
    r = np.hypot(p.x - side / 2, p.y - side / 2)
    d = side / 2 - 2 - r
    p.add(np.clip(d, 0, 3) * 0.8 + np.sqrt(np.clip(1 - (r / 60) ** 2, 0, 1)) * 5 - 3, smooth(-0.1, 0.2, d), IRON * 0.55, 0.5)
    p.add(cord(d, 3.6, 2.2) + 2.2, smooth(1.4, 1.7, d) * smooth(5.8, 5.5, d), BRONZE, 0.25)
    p.add(cord(d, 8, 0.6) + 2.2, smooth(7.3, 7.5, d) * smooth(8.7, 8.5, d), GOLD * 0.8, 0.25)
    inner = int(side * 0.62)
    m = np.zeros_like(p.x)
    o = int((side - inner) / 2 * K)
    m[o : o + inner * K, o : o + inner * K] = np.asarray(svg.resize((inner * K,) * 2, Image.LANCZOS), np.float32) / 255
    e = ndimage.distance_transform_edt(m > 0.5) / K
    p.add(ndimage.gaussian_filter(np.minimum(e, 1.9), 1.2) + 2.8, m, GOLD, 0.22)
    return shrink(*p.lit(wear))


def icon_mask(icons, name, side):
    body = icons[name]["body"].replace("currentColor", "#fff")
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{body}</svg>'
    png = resvg_py.svg_to_bytes(svg_string=svg, width=side, height=side)
    return Image.open(io.BytesIO(bytes(png))).convert("RGBA").getchannel("A")


def fitted(mask, cell):
    """The picture cropped to its ink and centred, at one weight for all."""
    ink = mask.getbbox()
    cut = mask.crop(ink)
    room = cell - 8
    k = room / max(cut.size)
    cut = cut.resize([max(1, round(s * k)) for s in cut.size], Image.LANCZOS)
    out = Image.new("L", (cell, cell))
    out.paste(cut, ((cell - cut.width) // 2, (cell - cut.height) // 2))
    return out


def grain(textures, side=512):
    """Red leather, green iron, blue wear, alpha a slow cloud; all tile."""
    def one(name, part, spread):
        g = Image.fromarray((load(textures, name, part) * 255).astype(np.uint8)).convert("L")
        a = np.asarray(g.resize((side, side), Image.LANCZOS), np.float32) / 255
        a = a - ndimage.gaussian_filter(a, side / 6, mode="wrap")
        return np.clip(0.5 + a / (a.std() * spread), 0, 1)

    rng = np.random.default_rng(7)
    cloud = ndimage.gaussian_filter(rng.standard_normal((side, side)), side / 14, mode="wrap")
    cloud = np.clip(0.5 + cloud / (cloud.std() * 5), 0, 1)
    parts = [one("Leather030", "Color", 7), one("Metal064", "Color", 7), one("Metal017", "Color", 5), cloud]
    return Image.fromarray((np.dstack(parts) * 255 + 0.5).astype(np.uint8), "RGBA")


def main(icons_json, textures, font, out):
    textures, out = pathlib.Path(textures), pathlib.Path(out)
    icons = json.load(open(icons_json))["icons"]
    names = [l.split("\t") for l in (HERE / "icons.txt").read_text().splitlines()]
    big = np.asarray(Image.fromarray((load(textures, "Metal017", "Color") * 255).astype(np.uint8)), np.float32) / 255
    bright = big.mean(-1)
    bright = np.clip(0.5 + (bright - bright.mean()) / (bright.std() * 4.5), 0, 1)
    green = np.clip((big[..., 1] - big[..., 0]) * 14 + 0.3, 0, 1)
    wear = np.dstack([bright, green])

    # Name, picture, and the corner a frame keeps whole, in UI pixels.
    parts = [
        ("Panel", panel(wear), 44),
        ("Tip", plain(wear, 48, 48, 6, 2.0, BRONZE), 14),
        ("Button", plain(wear, 60, 40, 7, 2.2, BRONZE * 0.8), 14),
        ("ButtonHot", plain(wear, 60, 40, 7, 2.6, GOLD * 1.15, dull=0.12), 14),
        ("Slot", slot(wear, IRON * 1.25, 2.6), 12),
        ("SlotHot", slot(wear, BRONZE, 2.6), 12),
        ("SlotGold", slot(wear, GOLD * 1.2, 3.0), 12),
        ("Map", plain(wear, 60, 60, 8, 3.2, BRONZE), 18),
        ("Track", track(wear), 6),
        ("Ring", ring(wear), 0),
        ("Rule", rule(wear), 0),
        ("Wordmark", wordmark(wear, font, "GRUBCRAFT"), 0),
    ]
    for name in ("Ember", "Brood", "Choir", "Concord"):
        source = dict(names)[name]
        parts.append((name + "Crest", crest(wear, fitted(icon_mask(icons, source, 768), 768)), 0))

    # Rows, tallest first, with room between for the smaller mips.
    side, pad = 2048, 16
    atlas = Image.new("RGBA", (side, side))
    x = y = row = 0
    where = []
    for name, px, corner in sorted(parts, key=lambda p: -p[1].shape[0]):
        h, w = px.shape[:2]
        if x + w + pad > side:
            x, y, row = 0, y + row + pad, 0
        atlas.paste(Image.fromarray(px, "RGBA"), (x + pad // 2, y + pad // 2))
        where.append((name, x + pad // 2, y + pad // 2, w, h, corner * S))
        x, row = x + w + pad, max(row, h)
    used = y + row + pad
    tall = -(-used // 64) * 64
    assert tall <= side
    atlas.crop((0, 0, side, tall)).save(out / "ui-skin.png", optimize=True)
    order = [p[0] for p in parts]
    where.sort(key=lambda p: order.index(p[0]))
    (out / "ui-skin.txt").write_text("".join("\t".join(map(str, p)) + "\n" for p in where))

    rows = -(-len(names) // COLUMNS)
    sheet = Image.new("L", (COLUMNS * CELL, rows * CELL))
    for i, (_, source) in enumerate(names):
        cell = fitted(icon_mask(icons, source, 512), CELL)
        if source == "plain-circle":  # an empty slot: only its rim
            hole = Image.new("L", (512, 512), 255)
            ImageDraw.Draw(hole).ellipse((70, 70, 442, 442), fill=0)
            cell = ImageChops.multiply(cell, hole.resize((CELL, CELL), Image.LANCZOS))
        sheet.paste(cell, (i % COLUMNS * CELL, i // COLUMNS * CELL))
    sheet.save(out / "ui-icons.png", optimize=True)
    grain(textures).save(out / "ui-grain.png", optimize=True)


if __name__ == "__main__":
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    main(*sys.argv[1:])
