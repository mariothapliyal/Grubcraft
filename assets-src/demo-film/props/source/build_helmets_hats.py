"""Battle debris, part 2: dropped kabuto helmet, lacquered jingasa conical hats, woven sugegasa straw hat.
Y-up metres, closed solids, items resting on y = 0. Usage: python build_helmets_hats.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene, rotx, roty, rotz, trans


def shell(outer, t):
    """Closed (r, y) polygon of a thin shell from an outer profile (apex first or last at r~0)."""
    o = np.array(outer, float)
    inner = o.copy(); inner[:, 0] = np.maximum(inner[:, 0] - t * 1.2, 0.002); inner[:, 1] -= t
    return np.vstack([o, inner[::-1]])


def jingasa(S, M, dent=0.0):
    prof = [(0.215, 0.0), (0.185, 0.012), (0.12, 0.045), (0.06, 0.078), (0.025, 0.094), (0.003, 0.099)]
    with S.at(M):
        S.lathe("lacquer", shell(prof, 0.004), seg=64, label="jingasa")
        S.lathe("gilt", [(0.003, 0.097), (0.032, 0.092), (0.032, 0.098), (0.014, 0.108), (0.003, 0.112)], seg=24, label="crest")
        # chin cord running off the rim
        S.tube("rope", (0.18, 0.012, 0.0), (0.30, -0.0, 0.12), (0.004, 0.004), seg=8, label="cord")
        S.tube("rope", (-0.18, 0.012, 0.0), (-0.28, 0.0, 0.18), (0.004, 0.004), seg=8, label="cord")


def kabuto(S, M):
    bowl = [(0.106, 0.0), (0.112, 0.03), (0.103, 0.07), (0.075, 0.105), (0.035, 0.124), (0.004, 0.128)]
    with S.at(M):
        S.lathe("lacquer", shell(bowl, 0.004), seg=48, label="bowl")
        S.lathe("iron", [(0.104, 0.0), (0.118, 0.0), (0.119, -0.006), (0.104, -0.006)], seg=48, label="rim")
        # lamellar neck guard: five flaring plates around the back
        for i, (r0, y0) in enumerate([(0.112, -0.006), (0.128, -0.04), (0.145, -0.074), (0.162, -0.108)]):
            S.lathe("lacquer", [(r0, y0), (r0 + 0.012, y0), (r0 + 0.026, y0 - 0.044), (r0 + 0.014, y0 - 0.046)], seg=40,
                    arc=(np.pi * 0.62, np.pi * 2.38), label=f"shikoro{i}")
        # visor
        S.lathe("lacquer", [(0.108, 0.0), (0.108, 0.006), (0.15, 0.0), (0.15, -0.006)], seg=24, arc=(-0.6, 0.6), label="visor")
        # gilt horns (maedate): two tapered curved tubes
        for sgn in (-1, 1):
            pts = [(sgn * (0.02 + 0.09 * t), 0.11 + 0.03 * t, 0.115 - 0.01 * t) for t in np.linspace(0, 1, 2)]
            prev = None
            for k in range(7):
                t = k / 6.0
                p = np.array([sgn * (0.035 + 0.16 * np.sin(1.1 * t * np.pi / 2)), 0.105 + 0.19 * (1 - np.cos(1.2 * t * np.pi / 2)), 0.085 + 0.01 * t])
                if prev is not None:
                    S.tube("gilt", prev[0], p, (0.012 * (1 - 0.8 * prev[1]) + 0.002, 0.012 * (1 - 0.8 * t) + 0.002), seg=8, label="horn")
                prev = (p, t)
        S.lathe("gilt", [(0.0, 0.12), (0.026, 0.125), (0.026, 0.135), (0.0, 0.145)], seg=20, label="boss") if False else None


def sugegasa(S, M):
    prof = [(0.30, 0.0), (0.26, 0.016), (0.17, 0.05), (0.08, 0.078), (0.03, 0.09), (0.004, 0.094)]
    with S.at(M):
        S.lathe("hat", shell(prof, 0.006), seg=72, tile=0.4, label="sugegasa")
        S.tube("rope", (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)) if False else None


def build():
    S = Scene("helmets_hats")
    # kabuto lying on its side, neck guard toward us
    jingasa(S, trans(0.0, 0.0, 0.0))                                        # jingasa lying right way up
    jingasa(S, trans(0.55, 0.115, -0.1) @ rotz(np.pi) )                       # a second one upside down (the bowl resting on its brim edge)
    kabuto(S, trans(-0.38, 0.12, 0.38) @ roty(0.5) @ rotx(-1.35))            # kabuto tipped over on its side
    sugegasa(S, trans(0.15, 0.0, -0.62) @ roty(0.3))
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    S = build(); size = S.write(os.path.join(out, "helmets_hats.glb"))
    print(S.report(), f"{size/1e6:.2f} MB")
