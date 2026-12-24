"""A shed husk: an empty, curled carapace, ribbed across like a woodlouse's back, standing on its end."""
from works_parts import *
def husk(at, L, W, roll, yaw, seed, thick=.042):
    """at: middle; L tall, W wide; it bows outwards (+x), roll tips it sideways, yaw turns it (degrees)."""
    g = np.random.default_rng(seed); n = 5 + seed % 2; ph = g.uniform(0, 1); tip = 1 if seed % 3 else -1; M = rot('z', yaw) @ rot('x', roll * 2.2) @ rot('y', g.uniform(-12, 12)); at = np.array(at, float)
    def Q(p, q):
        p = np.asarray(p, float); q = np.asarray(q, float); a = q * 2.5; h = p if tip > 0 else 1 - p; w = W * .58 * (smooth(-.25, .30, h) * (1 - .72 * clamp((h - .30) / .72) ** 2.6)); saw = np.mod((h + .10 * np.cos(a * 1.2)) * n + ph, 1.0); rib = .024 * smooth(0, .75, saw) * (1 - smooth(.75, 1.0, saw))
        x = (w / W / .58) * (.50 * W) * np.cos(a) - .22 * W + .10 * np.sin(np.pi * p) + rib * np.cos(a) - .012 * np.exp(-(q / .035) ** 2); P = np.stack(np.broadcast_arrays(x, w * np.sin(a) / np.sin(1.25) + rib * np.sin(a), L * 1.1 * (.5 - p)), -1); return P @ M.T + at
    return plate(body(Q, at - M @ np.array([.4 * W, 0, 0])), .01, .985, -.5, .5, thick=thick, lift=0, keel=0, wave=.008, seed=seed, edge=.03)
