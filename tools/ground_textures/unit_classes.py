#!/usr/bin/env python3
"""Make the soldier materials' class maps gc_artbake --detail-ultra bakes into assets/detail-ultra.pak.

Usage: python3 -I unit_classes.py MODELS_RON SHARED_DIR OUT_DIR
  MODELS_RON  assets-src/models.ron (its textured models, in order, are the pack's materials:
              two models with the same maps share one)
  SHARED_DIR  the shared assets folder (the `shared:` sources of models.ron)
  OUT_DIR     written: units/NN.png, one 256 x 256 greyscale map per material

A unit's atlas has no class vertices (only the buildings were baked with them), so the Ultra
shader asks this map which detail class each texel of the atlas wears. A texel's value is its
class (`gc_assets::detail::DetailClass`, 0 for none) in the low four bits and, in the high four,
how strongly the detail applies (15 inside a region, less at its edges, so classes fade into each
other and into the bare atlas and do not meet in a hard line).

The class is decided from the atlas's own maps: metalness (the ORM map's blue) makes iron or
bronze, the team mask makes cloth, emitted light and near black make none, and the rest is
sorted by colour (skin takes a fine leather grain at half strength, dark browns are leather, saturated mid browns wood, pale
greys and creams cloth or bone), with a palette per faction: the Ember Clans' soldiers are cloth,
leather, iron and wood; the Choir's are glass (crystal) and iron; the Concord's add bone; the
Brood's are chitin, soft organic parts, and bone. It is a heuristic and an honest one: it will
label some texels wrongly, and the detail is subtle enough that a wrong class shows as the wrong
grain and not as a wrong colour. Run with -I.
"""
import re
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SIDE = 256
STONE, BRICK, WOOD, PLANKS, PLASTER, TILE, CLOTH, LEATHER, IRON, BRONZE, BONE, CHITIN, ORGANIC, CRYSTAL, EARTH = range(1, 16)


def materials(models_ron: str):
    """The textured models' maps, in the order gc_artbake bakes their materials."""
    text = Path(models_ron).read_text()
    seen, order = {}, []
    for m in re.finditer(r'name: "([^"]+)",.*?textures: Some\(\((.*?)\)\)', text, re.S):
        key = re.sub(r"\s+", " ", m.group(2))
        if key in seen:
            continue
        seen[key] = len(order)
        maps = {k: v for k, v in re.findall(r'(\w+): (?:Some\()?"shared:([^"]+)"', m.group(2))}
        order.append((m.group(1), maps))
    return order


def load(shared: Path, rel, mode):
    im = Image.open(shared / rel).convert(mode).resize((SIDE, SIDE), Image.LANCZOS)
    return np.asarray(im, dtype=np.float32) / 255.0


def hsv(rgb):
    mx, mn = rgb.max(axis=2), rgb.min(axis=2)
    d = mx - mn
    h = np.zeros_like(mx)
    r, g, b = rgb[..., 0], rgb[..., 1], rgb[..., 2]
    nz = d > 1e-5
    h = np.where(nz & (mx == r), ((g - b) / np.maximum(d, 1e-5)) % 6, h)
    h = np.where(nz & (mx == g), (b - r) / np.maximum(d, 1e-5) + 2, h)
    h = np.where(nz & (mx == b), (r - g) / np.maximum(d, 1e-5) + 4, h)
    return h / 6.0, d / np.maximum(mx, 1e-5), mx


def classify(faction, rgb, team, rough, metal, glow):
    h, s, v = hsv(rgb)
    out = np.zeros(rgb.shape[:2], np.uint8)
    warm_metal = (rgb[..., 0] > 1.25 * rgb[..., 2]) & (s > 0.35)
    skin = (h < 0.11) & (s > 0.18) & (s < 0.6) & (v > 0.5)
    brown = (h >= 0.03) & (h < 0.13) & (s > 0.25)
    pale = (s < 0.28) & (v > 0.68)
    dark = v < 0.05
    out[:] = CLOTH if faction in ("ember", "concord") else 0
    if faction in ("ember", "concord"):
        out = np.where(brown & (v <= 0.45), LEATHER, out)
        out = np.where(brown & (v > 0.45) & ~skin & (s > 0.42), WOOD, out)
        out = np.where(skin, 0, out)
        if faction == "concord":
            out = np.where(pale, BONE, out)
    elif faction == "choir":
        out = np.where(rough < 0.55, CRYSTAL, 0).astype(np.uint8)
        out = np.where(brown & (v <= 0.45), LEATHER, out)
    elif faction == "brood":
        soft = (rough > 0.6) | skin
        out = np.where(soft, ORGANIC, CHITIN).astype(np.uint8)
        out = np.where(pale, BONE, out)
    out = np.where(team > 0.5, CLOTH if faction != "choir" else CRYSTAL, out)
    out = np.where(metal > 0.5, np.where(warm_metal, BRONZE, IRON), out)
    out = np.where((glow > 0.3) | dark, 0, out)
    # Bare skin (a hero's arm in first person) takes a fine leather grain, a half as strongly
    # as the rest: pores and the sheen of a hide, not a wrinkled one.
    bare = skin & (metal <= 0.5) & (team <= 0.5) & (glow <= 0.3) & ~dark & (faction in ("ember", "concord"))
    out = np.where(bare, LEATHER, out)
    return out.astype(np.uint8), bare


def smooth(classes):
    """The commonest class of each texel's 3 x 3 neighbourhood (no speckle), and how pure it is
    over 5 x 5 (how far from another class: the strength at region edges)."""
    pad = np.pad(classes, 2, mode="edge")
    counts = np.zeros((16,) + classes.shape, np.float32)
    for c in range(16):
        one = (pad == c).astype(np.float32)
        counts[c] = sum(one[2 + dy : 2 + dy + SIDE, 2 + dx : 2 + dx + SIDE] for dy in (-1, 0, 1) for dx in (-1, 0, 1))
    mode = counts.argmax(axis=0).astype(np.uint8)
    pm = np.pad(mode, 2, mode="edge")
    same = sum(
        (pm[2 + dy : 2 + dy + SIDE, 2 + dx : 2 + dx + SIDE] == mode).astype(np.float32)
        for dy in range(-2, 3)
        for dx in range(-2, 3)
    ) / 25.0
    strength = np.clip((same - 0.5) / 0.5, 0.0, 1.0)
    return mode, np.round(strength * 15.0).astype(np.uint8)


def main():
    ron, shared, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    (out / "units").mkdir(parents=True, exist_ok=True)
    names = "none stone brick wood planks plaster tile cloth leather iron bronze bone chitin organic crystal earth".split()
    for n, (name, maps) in enumerate(materials(ron)):
        faction = maps["albedo"].split("/")[1] if maps["albedo"].split("/")[0] == "grubcraft" and "/" in maps["albedo"] else "ember"
        parts = maps["albedo"].split("/")
        faction = parts[1] if parts[0] == "grubcraft" else parts[0]
        if faction == "yari-ashigaru":
            faction = "ember"
        rgb = load(shared, maps["albedo"], "RGB")
        team = load(shared, maps["team"], "L") if "team" in maps else np.zeros((SIDE, SIDE), np.float32)
        if "orm" in maps:
            orm = load(shared, maps["orm"], "RGB")
            rough, metal = orm[..., 1], orm[..., 2]
        else:
            rough, metal = np.full((SIDE, SIDE), 0.7, np.float32), np.zeros((SIDE, SIDE), np.float32)
        glow = load(shared, maps["emissive"], "RGB").max(axis=2) if "emissive" in maps else np.zeros((SIDE, SIDE), np.float32)
        raw, bare = classify(faction, rgb, team, rough, metal, glow)
        cls, strength = smooth(raw)
        # Skin: the commonest of its 3 x 3, at half strength.
        pad = np.pad(bare.astype(np.float32), 1, mode="edge")
        share = sum(pad[1 + dy : 1 + dy + SIDE, 1 + dx : 1 + dx + SIDE] for dy in (-1, 0, 1) for dx in (-1, 0, 1)) / 9.0
        strength = np.where(share > 0.5, np.minimum(strength, 7), strength).astype(np.uint8)
        strength = np.where(cls == 0, 0, strength)
        Image.fromarray((cls | (strength << 4)).astype(np.uint8), "L").save(out / "units" / f"{n:02}.png", optimize=True)
        hist = np.bincount(cls.ravel(), minlength=16) / cls.size
        top = ", ".join(f"{names[c]} {hist[c]*100:.0f}%" for c in np.argsort(-hist)[:4] if hist[c] > 0.01)
        print(f"{n:02} {name:24} {faction:10} {top}")


if __name__ == "__main__":
    main()
