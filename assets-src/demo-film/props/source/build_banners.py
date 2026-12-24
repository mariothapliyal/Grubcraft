"""Battle debris, part 3: torn nobori banner on a leaning pole (torn_banner_pole.glb) and a fallen banner lying in mud
(fallen_banner.glb). Cloth is 0.55 x 2.2 m (maps are 1536 x 6144). Y-up metres, ground at y = 0, closed solids.
Usage: python build_banners.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene, rotx, roty, rotz, trans

WC, HC = 0.55, 2.2


def hang(u, v, lean_comp=0.0, wind=1.0):
    """Mid surface of the hanging cloth in the pole frame: u across (0 = pole edge), v down. Origin = pole/cloth top."""
    g = np.exp(-v / 0.05)
    z = (0.05 * v ** 0.5 * np.sin(2 * np.pi * (1.7 * u + 0.5 * v) + 0.6)
         + 0.02 * v * np.sin(2 * np.pi * (4.1 * u - 1.2 * v) + 1.0)
         + 0.012 * g * np.sin(2 * np.pi * 6 * u) + wind * 0.10 * np.sin(np.pi * np.clip(u, 0, 1)) * v ** 1.3)
    z += 0.10 * u * v ** 1.2
    x = u * WC * (1 - 0.05 * g) + lean_comp * v ** 1.4 + 0.012 * np.sin(2 * np.pi * (2.5 * v + u))
    y = -v * HC
    return np.stack([x, y, z], -1)


def noise1(u, seed):
    r = np.random.default_rng(seed); ph = r.uniform(0, 6.28, 4)
    return sum(np.sin(u * f * 6.28 + p) * a for f, p, a in zip((3, 7, 13, 29), ph, (0.5, 0.3, 0.2, 0.1)))


def torn_banner(S, lean_comp):
    """Pole frame: pole along +Y with its top at y=0.25 and the cloth hanging from y=0."""
    # main (still intact) upper cloth
    V1 = 0.30
    S.sheet("nobori", lambda U, V: hang(U, V * V1, lean_comp), 60, 90, 0.0035,
            label="cloth_top", uvfn=lambda U, V: np.stack([U, V * V1], -1))
    # torn strips below, each with its own ragged tail
    strips = [(0.0, 0.28, 0.86, 1), (0.31, 0.55, 0.62, 2), (0.585, 0.80, 0.77, 3), (0.835, 1.0, 0.46, 4)]
    for k, (u0, u1, vend, seed) in enumerate(strips):
        def vv(U, V, vend=vend, seed=seed, u0=u0, u1=u1):
            uu = u0 + U * (u1 - u0)
            ve = vend + 0.035 * noise1(uu, seed)
            return V1 + V * (ve - V1)

        def uu_(U, V, u0=u0, u1=u1):
            return u0 + U * (u1 - u0) * (1 - 0.0)
        S.sheet("nobori", lambda U, V, vv=vv, uu_=uu_: hang(uu_(U, V), vv(U, V), lean_comp), 24, 110, 0.0035,
                label=f"strip{k}", uvfn=lambda U, V, vv=vv, uu_=uu_: np.stack([uu_(U, V), vv(U, V)], -1))
    # crossbar and pole (bamboo), tie loops of rope
    S.tube("bamboo", (-0.02, 0.0, 0.0), (WC + 0.03, 0.0, 0.0), (0.011, 0.01), seg=10, label="crossbar")
    S.tube("bamboo", (-0.02, -2.9, 0.0), (-0.02, 0.28, 0.0), (0.022, 0.016), seg=12, label="pole")
    for y in (-0.01, -0.35, -0.7):
        S.tube("rope", (-0.02, y, 0.0), (-0.02, y - 0.02, 0.0), (0.026, 0.026), seg=10, label="tie")


def build_torn():
    S = Scene("torn_banner_pole")
    lean = 0.30                                   # rad, about 17 degrees
    # pole bottom buried 0.35 m: local origin (cloth top) sits ~2.55 m up the pole
    with S.at(trans(0, 0, 0) @ rotz(lean) @ trans(0.02, 2.55, 0)):
        torn_banner(S, -np.tan(lean) * 0.55)
    return S


def build_fallen():
    S = Scene("fallen_banner")
    rg = np.random.default_rng(11)
    ph = rg.uniform(0, 6.28, 6)

    def lie(U, V):
        L = HC * 0.72
        zz = V * L
        wander = 0.28 * np.sin(2.1 * V + 0.4) + 0.12 * np.sin(5.3 * V + ph[0])
        xx = (U - 0.5) * WC * (0.55 + 0.45 * np.cos(1.6 * V + 0.3 * np.sin(4 * U))) + wander
        fold = (0.018 * np.sin(2 * np.pi * (3.2 * U + 1.8 * V) + ph[1]) ** 2
                + 0.022 * np.sin(2 * np.pi * (1.4 * U - 3.1 * V) + ph[2]) ** 2
                + 0.012 * np.sin(2 * np.pi * (6.0 * V + 2 * U) + ph[3]))
        hump = 0.03 * np.exp(-((V - 0.35) / 0.12) ** 2) + 0.025 * np.exp(-((V - 0.72) / 0.09) ** 2)
        yy = 0.004 + np.abs(fold) + hump
        return np.stack([xx, yy, zz - 0.5 * L], -1)
    S.sheet("nobori_mud", lie, 70, 220, 0.004, label="cloth")
    # the pole lies alongside, snapped end splintered, a rope tie still on it
    S.tube("bamboo", (-0.52, 0.026, -1.05), (-0.34, 0.026, 0.95), (0.022, 0.017), seg=12, label="pole")
    S.tube("rope", (-0.43, 0.026, 0.2), (-0.429, 0.026, 0.22), (0.026, 0.026), seg=10, label="tie")
    for i in range(6):
        a = 2 * np.pi * i / 6
        base = np.array([-0.34, 0.026, 0.95]) + np.array([np.cos(a), np.sin(a), 0]) * 0.011
        tip = base + np.array([0.02 * np.cos(a), 0.03 * np.sin(a) + 0.004, 0.0]) + np.array([0, 0, 0.05 + 0.05 * (i % 3)])
        S.tube("bamboo", base - np.array([0, 0, 0.01]), tip, (0.0065, 0.0008), seg=5, label="splinter")
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    T = build_torn(); s1 = T.write(os.path.join(out, "torn_banner_pole.glb"), textures={"nobori": "nobori", "bamboo": "bamboo", "rope": "rope"})
    print(T.name, T.report(), f"{s1/1e6:.2f} MB")
    F = build_fallen(); s2 = F.write(os.path.join(out, "fallen_banner.glb"), textures={"nobori_mud": "nobori_mud", "bamboo": "bamboo", "rope": "rope"})
    print(F.name, F.report(), f"{s2/1e6:.2f} MB")
