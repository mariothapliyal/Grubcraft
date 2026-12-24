"""Back-banner (sashimono) cloth: 0.40 x 1.10 m, red and indigo, original pinwheel crest, folds, woven 2048 x 5632 maps.
Origin = middle of the top (pinned) edge, hangs down -Y, back of the cloth faces +Z. Usage: python build_banner_cloth.py OUTDIR"""
import sys, os
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from film_lib import Scene

W, H = 0.40, 1.10


def surf(U, V, wind=1.0):
    gather = np.exp(-V / 0.05)
    z = (0.030 * V ** 0.6 * np.sin(2 * np.pi * (2.4 * U + 0.35 * V) + 0.4)
         + 0.012 * V * np.sin(2 * np.pi * (5.3 * U - 0.9 * V) + 1.3)
         + 0.018 * gather * np.sin(2 * np.pi * 7 * U)
         + wind * 0.055 * np.sin(np.pi * U) * V ** 1.4)
    z += wind * 0.05 * np.clip(V - 0.6, 0, 1) * (U ** 1.5)          # lower free corner lifted by the wind
    x = (U - 0.5) * W * (1 - 0.06 * gather) + 0.006 * np.sin(2 * np.pi * (3 * V + U))
    y = -V * H * (1 - 0.02 * np.sin(np.pi * U) * V)
    return np.stack([x, y, z], -1)


def build():
    S = Scene("back_banner_cloth")
    S.sheet("sashimono", lambda U, V: surf(U, V), 120, 330, 0.004, label="cloth")
    return S


if __name__ == "__main__":
    out = sys.argv[1]; os.makedirs(out, exist_ok=True)
    S = build()
    # same mesh, two albedos; the indigo glb borrows the red one's normal and ORM maps (identical weave)
    for var, tex in (("red", ("sashimono_red",) * 3), ("indigo", ("sashimono_indigo", "sashimono_red", "sashimono_red"))):
        size = S.write(os.path.join(out, f"back_banner_cloth_{var}.glb"), textures={"sashimono": tex})
        print(var, f"{size/1e6:.2f} MB")
    print(S.report())
