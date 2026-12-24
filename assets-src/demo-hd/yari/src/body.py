"""MakeHuman (CC0) base body: shape targets, default skeleton + weights, FK/IK posing with linear blend skinning."""
import json, os, numpy as np
from hdlib import unit, rot_axis, rot_x, rot_y, rot_z
MH = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'mh')

def read_target(fn, n):
    d = np.zeros((n, 3))
    for line in open(fn):
        if line.startswith('#') or not line.strip(): continue
        p = line.split()
        if len(p) == 4: d[int(p[0])] = [float(p[1]), float(p[2]), float(p[3])]
    return d

def rot_between(a, b):
    a, b = unit(a), unit(b); c = np.dot(a, b)
    if c > 1 - 1e-9: return np.eye(3)
    if c < -1 + 1e-9:
        ax = unit(np.cross(a, [1, 0, 0] if abs(a[0]) < .9 else [0, 1, 0])); return rot_axis(ax, np.pi)
    ax = np.cross(a, b); return rot_axis(ax, np.arccos(np.clip(c, -1, 1)))

class Rig:
    def __init__(self, shape=(), height=1.62):
        """shape: list of (target file stem, weight)."""
        lines = open(f'{MH}/base.obj').read().split('\n')
        v, vt, faces, grp = [], [], [], None
        for ln in lines:
            if ln.startswith('v '): v.append([float(x) for x in ln.split()[1:4]])
            elif ln.startswith('vt '): vt.append([float(x) for x in ln.split()[1:3]])
            elif ln.startswith('g '): grp = ln.split()[1]
            elif ln.startswith('f ') and grp == 'body':
                faces.append([tuple(int(i) - 1 for i in t.split('/')[:2]) for t in ln.split()[1:]])
        V = np.array(v); self.nbody = 13380
        for stem, w in [('t_asian', 1.0)] + list(shape):
            fn = f'{MH}/{stem}.target' if stem == 't_asian' else f'{MH}/{stem}.target'
            V = V + w * read_target(fn, len(V))
        self.Vall = V
        # skeleton joints (centroids of cube vertex groups)
        sk = json.load(open(f'{MH}/default.mhskel'))
        self.joints = {k: V[idx].mean(0) for k, idx in sk['joints'].items()}
        # scale to metres: feet on y=0
        body = V[:self.nbody]
        ymin = body[:, 1].min(); ymax = body[:, 1].max()
        self.scale = height / (ymax - ymin); self.y0 = ymin
        self.tf = lambda P: (np.asarray(P) - np.array([0, ymin, 0])) * self.scale
        self.V0 = self.tf(body)
        self.J = {k: self.tf(p) for k, p in self.joints.items()}
        self.bones = {}
        for b, d in sk['bones'].items():
            self.bones[b] = dict(parent=d['parent'], head=self.J[d['head']], tail=self.J[d['tail']])
        # topological order
        self.order = []; seen = set()
        def visit(b):
            if b in seen: return
            p = self.bones[b]['parent']
            if p: visit(p)
            seen.add(b); self.order.append(b)
        for b in self.bones: visit(b)
        # weights
        wj = json.load(open(f'{MH}/default_weights.mhw'))['weights']
        self.names = [b for b in self.order if b in wj]
        self.W = {b: (np.array([i for i, _ in wj[b]]), np.array([w for _, w in wj[b]])) for b in wj}
        n = self.nbody; self.Wm = np.zeros((n, len(self.order)))
        bi = {b: i for i, b in enumerate(self.order)}; self.bi = bi
        for b, (ix, w) in self.W.items():
            ok = ix < n; self.Wm[ix[ok], bi[b]] += w[ok]
        s = self.Wm.sum(1, keepdims=True); self.Wm /= np.maximum(s, 1e-9)
        # faces -> expanded verts
        self.uv = np.array(vt)
        key = {}; self.vi = []; self.ti = []; self.tris = []
        for f in faces:
            ids = []
            for (a, t) in f:
                if (a, t) not in key: key[(a, t)] = len(self.vi); self.vi.append(a); self.ti.append(t)
                ids.append(key[(a, t)])
            for k in range(1, len(ids) - 1): self.tris.append([ids[0], ids[k], ids[k + 1]])
        self.vi = np.array(self.vi); self.ti = np.array(self.ti); self.tris = np.array(self.tris)
        self.keep = self.vi < n
    def head(self, b): return self.bones[b]['head']
    def tail(self, b): return self.bones[b]['tail']
    def dir0(self, b): return unit(self.tail(b) - self.head(b))

    def pose(self, spec):
        """spec: dict bone -> ('R', matrix local-delta) | ('aim', target_dir, twist) ; root: ('T', translation, matrix). Returns R[b], H[b] posed."""
        R, H = {}, {}
        for b in self.order:
            p = self.bones[b]['parent']; h0 = self.head(b)
            Rp = R[p] if p else np.eye(3)
            Hp = H[p] if p else None
            hp = (Hp + Rp @ (h0 - self.head(p))) if p else h0.copy()
            op = spec.get(b)
            if op is None: Rb = Rp
            elif op[0] == 'L': Rb = Rp @ op[1]
            elif op[0] == 'aim':
                d0 = self.dir0(b); Rb = rot_between(Rp @ d0, op[1]) @ Rp
                if len(op) > 2 and op[2]: Rb = Rb @ rot_axis(d0, op[2])
            elif op[0] == 'abs': Rb = op[1]
            elif op[0] == 'T':
                Rb = op[2]; hp = hp + op[1]
            R[b], H[b] = Rb, hp
        return R, H

    def skin(self, R, H, V=None):
        V = self.V0 if V is None else V
        out = np.zeros_like(V)
        for b in self.order:
            i = self.bi[b]; w = self.Wm[:, i]
            m = w > 0
            if not m.any(): continue
            out[m] += w[m, None] * ((V[m] - self.head(b)) @ R[b].T + H[b])
        return out
