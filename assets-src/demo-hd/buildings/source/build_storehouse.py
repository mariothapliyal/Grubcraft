"""Plastered storehouse (kura) with a heavy tiled gable roof, 4.8 x 3.6 m walls. Y-up, metres, door faces +Z.
Usage: python build_storehouse.py OUTDIR [lod ...]"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from glb_lib import Scene
from build_farmhouse import roof_solid, roof_z

LODS = {"lod0": dict(nx=80, nz=56, d=2), "lod1": dict(nx=24, nz=20, d=1), "lod2": dict(nx=4, nz=8, d=0)}
WX, WZ = 2.4, 1.8
PL, WT = 0.5, 3.4
HX, HZ = 3.0, 2.85
ZB, SLAB, SLOPE = 3.3, 0.30, 0.52


def build(lod):
    c = LODS[lod]; d = c["d"]
    S = Scene("storehouse_" + lod)
    # stone plinth + step
    S.rbox("stone", (0, PL / 2, 0), (WX + 0.18, PL / 2, WZ + 0.18), r=0.04, grain=(1, 0, 0), tile=1.3, label="plinth")
    S.rbox("stone", (0, 0.13, WZ + 0.55), (0.95, 0.13, 0.36), r=0.04, tile=1.0, label="step")
    # body
    S.box("plaster_white", (0, (PL + WT) / 2, 0), (WX, (WT - PL) / 2, WZ), label="walls")
    S.prism("plaster_white", [(3.2, -WZ), (3.2, WZ), (3.95, WZ), (4.85, 0.0), (3.95, -WZ)], -WX, WX, label="gable block")
    # black plank wainscot and cornice
    S.box("planks", (0, 0.5 + 0.45, -(WZ + 0.02)), (WX + 0.03, 0.45, 0.03), grain=(1, 0, 0), label="wainscot", tile=1.2)
    for sx in (-1, 1):   # front wainscot stops at the door frame
        S.box("planks", (sx * (0.97 + WX + 0.03) / 2, 0.95, WZ + 0.02), ((WX + 0.03 - 0.97) / 2, 0.45, 0.03), grain=(1, 0, 0), label="wainscot", tile=1.2)
    for x in (-1, 1):
        S.box("planks", (x * (WX + 0.02), 0.95, 0), (0.03, 0.45, WZ + 0.03), grain=(0, 0, 1), label="wainscot", tile=1.2)
    S.box("plaster_white", (0, 3.3, 0), (WX + 0.12, 0.1, WZ + 0.12), label="cornice")
    # front doors in a heavy plastered frame
    zf = WZ
    for sx in (-1, 1):
        S.box("plaster_white", (sx * 0.82, 1.78, zf + 0.1), (0.15, 1.3, 0.14), label="jamb")
    S.box("plaster_white", (0, 3.0, zf + 0.1), (0.98, 0.18, 0.14), label="lintel")
    S.box("plaster_white", (0, 1.0 + 0.0, zf + 0.1), (0.98, 0.04, 0.14), label="sill") if False else None
    for sx in (-1, 1):
        S.box("wood_frame", (sx * 0.34, 1.76, zf + 0.0), (0.33, 1.13, 0.05), grain=(0, 1, 0), label="door", tile=1.0)
    if d >= 1:
        for sx in (-1, 1):
            for r in range(5 if d >= 2 else 2):
                for q in range(3 if d >= 2 else 2):
                    S.box("iron", (sx * 0.34 + (q - 1) * 0.2, 0.95 + r * 0.45, zf + 0.055), (0.025, 0.025, 0.015), label="stud")
        S.box("iron", (0, 1.7, zf + 0.06), (0.5, 0.02, 0.012), label="bar")
    # windows with plaster surrounds and iron bars (sides and back)
    wins = [(-1, 0.4), (1, -0.5), (0, 0)]
    for k, (sx, off) in enumerate(wins):
        if sx == 0:
            cx, cz, ax = 0, -WZ, (0, 0, -1)
        else:
            cx, cz = sx * WX, off
        horiz = sx == 0
        def bxw(mat, along, up, out, ha, hy, ho, label):
            if horiz: S.box(mat, (along, up, -WZ - out), (ha, hy, ho), label=label)
            else: S.box(mat, (sx * (WX + out), up, cz + along), (ho, hy, ha), label=label)
        yy = 2.45
        bxw("plaster_white", -0.34, yy, 0.07, 0.1, 0.36, 0.1, "win jamb")
        bxw("plaster_white", 0.34, yy, 0.07, 0.1, 0.36, 0.1, "win jamb")
        bxw("plaster_white", 0, yy + 0.3, 0.07, 0.44, 0.1, 0.1, "win head")
        bxw("plaster_white", 0, yy - 0.3, 0.07, 0.44, 0.06, 0.1, "win sill")
        bxw("wood_frame", 0, yy, 0.0, 0.25, 0.24, 0.03, "win dark")
        if d >= 1:
            for q in range(-2, 3):
                bxw("iron", q * 0.1, yy, 0.05, 0.012, 0.25, 0.012, "bar")
    # roof: tiles on a thin slab, plain gable, ridge capped
    roof_solid(S, HX, HZ, ZB, SLAB, SLOPE, c["nx"], c["nz"], seed=21, tile=2.0, label="tile roof", noise=0.3 if d >= 2 else 0, roll=0.0,
               mat="tiles", gable=True, slab=SLAB, ridge_r=0.08, soft=0.02)
    peak = float(roof_z(np.array([0.0]), np.array([0.0]), HX, HZ, ZB, SLAB, SLOPE, noise=0, roll=0.0, gable=True, ridge_r=0.08, soft=0.02)[0][0])
    S.tube("tiles", (-HX - 0.02, peak + 0.03, 0), (HX + 0.02, peak + 0.03, 0), [(0.13, 0.26)] * 2, seg={2: 12, 1: 8, 0: 4}[d], up=(0, 1, 0), tile=1.0, label="ridge tiles")
    for sx in (-1, 1):
        S.box("tiles", (sx * (HX - 0.05), peak + 0.2, 0), (0.1, 0.2, 0.17), label="onigawara") if d >= 1 else None
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    for lod in (sys.argv[2:] or LODS):
        S = build(lod)
        size = S.write(os.path.join(out, f"storehouse_{lod}.glb"))
        print(lod, S.report(), f"{size/1e6:.2f} MB", flush=True)
