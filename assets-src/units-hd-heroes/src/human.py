"""The shared MakeHuman body (body.py) as unit parts: skin, eyes, teeth, brows; plus shape helpers for giants."""
import numpy as np, os
import rv
from rv import nz, sm, noise
from body import SK, P as JP, fit, spine_weights
from mhbody import Rest, MH, load_obj

_o = None
def groups():
    global _o
    if _o is None: _o = load_obj(f'{MH}/3dobjs/base.obj')
    return _o

class Human:
    def __init__(self, age=.6, muscle=.7, weight=.5, mods=None, asian=1., gender=1.):
        mods = {k: v for k, v in (mods or {}).items()}; both = {}
        for k, v in mods.items():
            if '/L-' in k: both[k.replace('/L-', '/l-')] = v; both[k.replace('/L-', '/r-')] = v
            elif '-LR-' in k: both[k.replace('-LR-', '-left-')] = v; both[k.replace('-LR-', '-right-')] = v
            else: both[k] = v
        self.r = r = Rest(gender=gender, age=age, muscle=muscle, weight=weight, asian=asian, mods=both)
        self.V, self.W, self.info = fit(r); self.F = r.F; self.VT, self.FT = r.VT, r.FT
        V, VT, F, FT, g = groups(); self.gF = {}; self.gFT = {}
        for f, t, k in zip(F, FT, g): self.gF.setdefault(k, []).append(f); self.gFT.setdefault(k, []).append(t)

    def helper(self, *names):
        """helper groups (eyes, teeth, tongue) carried along with the head"""
        F = [f for n in names for f in self.gF[n]]; u, inv = np.unique(np.concatenate(F), return_inverse=True); k = 0; out = []
        for f in F: out.append(tuple(inv[k:k + len(f)])); k += len(f)
        return self.info['torso'](self.r.Vall[u]), out

    def eyes(self):
        out = []
        for s in 'lr':
            V, F = self.helper(f'helper-{s}-eye'); lo, hi = V.min(0), V.max(0); out.append(((lo + hi) / 2, float((hi - lo).mean() / 2)))
        return out

    def bulk(self, fac, default=1.):
        """push every vertex away from the bones that move it"""
        kids = {'Body': 'Hips', 'Hips': 'Abdomen', 'Abdomen': 'Torso', 'Torso': 'Chest', 'Chest': 'Neck', 'Neck': 'Head'}
        for s in 'LR':
            kids.update({f'Shoulder.{s}': f'UpperArm.{s}', f'UpperArm.{s}': f'LowerArm.{s}', f'LowerArm.{s}': f'Wrist.{s}', f'UpperLeg.{s}': f'LowerLeg.{s}'})
            for f in ('Index', 'Middle', 'Ring', 'Pinky'): kids.update({f'{f}{q}.{s}': f'{f}{q + 1}.{s}' for q in (1, 2, 3)})
            kids.update({f'Thumb{q}.{s}': f'Thumb{q + 1}.{s}' for q in (1, 2)})
        mv = np.zeros_like(self.V)
        for i, n in enumerate(SK.names):
            w = self.W[:, i]; m = w > 1e-4
            if not m.any(): continue
            b = n.split('.')[0]; f = fac.get(n, fac.get(b, default if b[-1].isdigit() is False else fac.get('finger', 1.)))
            a = JP[n]; c = JP[kids[n]] if n in kids else (a + [0, .15, 0] if n == 'Head' else a + [0, -.001, .16] if b == 'Foot' else a + [.12 * np.sign(a[0]), 0, 0] if b == 'Wrist' else a + [0, 0.001, 0])
            if b == 'LowerLeg': c = np.array([a[0], .08, .035])
            d = c - a; t = np.clip(((self.V[m] - a) @ d) / (d @ d), 0, 1); p = a + t[:, None] * d; mv[m] += w[m, None] * (self.V[m] - p) * (np.asarray(f) - 1)
        self.V = self.V + mv

    def sharpen(self, k=.8, it=8, mask=None):
        T = np.array([(f[0], f[a], f[a + 1]) for f in self.F for a in range(1, len(f) - 1)]); s = rv.lap_smooth(self.V, T, it); d = (self.V - s) * k; self.V = self.V + (d if mask is None else d * mask[:, None])

    def tris(self): return np.array([(f[0], f[a], f[a + 1]) for f in self.F for a in range(1, len(f) - 1)])

    def region(self, keep):
        """faces whose centre passes keep(C, N) -> V, F, vertex index map"""
        C = np.array([self.V[list(f)].mean(0) for f in self.F]); n = rv.vnormals(self.V, self.tris()); N = np.array([n[list(f)].mean(0) for f in self.F]); ok = keep(C, N); F = [f for f, k in zip(self.F, ok) if k]
        u = np.unique(np.concatenate(F)); m = -np.ones(len(self.V), int); m[u] = np.arange(len(u)); return self.V[u].copy(), [tuple(m[list(f)]) for f in F], u, n[u]

    def ref(self): return (self.V, self.F, self.VT, self.FT)
    def weights(self, **k): return rv.from_body(self.V, self.W, **k)

    def section(self, y, dy=.02, xmax=.42):
        m = (np.abs(self.V[:, 1] - y) < dy) & (np.abs(self.V[:, 0]) < xmax); p = self.V[m]; return np.abs(p[:, 0]).max(), p[:, 2].min(), p[:, 2].max()

    def hull(self, y, a, dy=.025, xmax=.42):
        """support radius of the torso cross-section at height y in direction a (0 = front)"""
        m = (np.abs(self.V[:, 1] - y) < dy) & (np.abs(self.V[:, 0]) < xmax); p = self.V[m][:, [0, 2]]; c = np.array([0, (p[:, 1].min() + p[:, 1].max()) / 2]); d = np.stack([np.sin(a), np.cos(a)], -1); return ((p - c) @ d.T).max(0), c

    def ring(self, y, n=48, off=.01, dy=.025, xmax=.42, a=None):
        """closed ring round the torso, just outside the body"""
        a = np.arange(n) * 2 * np.pi / n if a is None else np.asarray(a); r, c = self.hull(y, a, dy, xmax)
        # support function -> convex curve
        d = 1e-3; rp = (self.hull(y, a + d, dy, xmax)[0] - self.hull(y, a - d, dy, xmax)[0]) / (2 * d); s, k = np.sin(a), np.cos(a); r = r + off
        return np.stack([r * s + rp * k, np.full(len(a), y), c[1] + r * k - rp * s], 1)
