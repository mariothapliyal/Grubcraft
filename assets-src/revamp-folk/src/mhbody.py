"""MakeHuman (CC0) base body: shape targets, default skeleton, linear-blend skinning in numpy.
Metres, Y-up, character faces +Z, character's left = +X (MakeHuman: faces +Z, left = +X too)."""
import json, os
import numpy as np

MH = os.environ.get('MH_DIR', '/tmp/mh/makehuman-master/makehuman/data')
SC = 0.1  # decimetres -> metres


def load_obj(path):
    V, VT, F, FT, grp = [], [], [], [], []
    cur = None
    for l in open(path):
        if l.startswith('v '):
            V.append([float(x) for x in l.split()[1:4]])
        elif l.startswith('vt '):
            VT.append([float(x) for x in l.split()[1:3]])
        elif l.startswith('g '):
            cur = l.split()[1]
        elif l.startswith('f '):
            idx = [p.split('/') for p in l.split()[1:]]
            F.append([int(p[0]) - 1 for p in idx])
            FT.append([int(p[1]) - 1 if len(p) > 1 and p[1] else -1 for p in idx])
            grp.append(cur)
    return np.array(V) * SC, np.array(VT), F, FT, grp


def load_target(path):
    idx, d = [], []
    for l in open(path):
        if l.startswith('#') or not l.strip():
            continue
        p = l.split()
        idx.append(int(p[0])); d.append([float(p[1]), float(p[2]), float(p[3])])
    return np.array(idx, int), np.array(d).reshape(-1, 3) * SC


class Rest:
    """Shaped rest body + rig."""

    def __init__(self, gender=1.0, age=0.5, muscle=0.5, weight=0.5, asian=1.0, mods=None, child=False):
        V, VT, F, FT, grp = load_obj(f'{MH}/3dobjs/base.obj')
        self.VT = VT
        body = [i for i, g in enumerate(grp) if g == 'body']
        self.F = [F[i] for i in body]
        self.FT = [FT[i] for i in body]
        self.nbody = max(max(f) for f in self.F) + 1
        V = V.copy()
        # macro weights (MakeHuman macro model)
        male, female = gender, 1 - gender
        young = 1.0 if age <= 0.5 else 1 - (age - 0.5) / 0.5 * 1.0
        old = 0.0 if age <= 0.5 else (age - 0.5) / 0.5
        young = 1 - old
        mmax = max(0, (muscle - 0.5) * 2); mmin = max(0, (0.5 - muscle) * 2); mavg = 1 - mmax - mmin
        wmax = max(0, (weight - 0.5) * 2); wmin = max(0, (0.5 - weight) * 2); wavg = 1 - wmax - wmin
        T = f'{MH}/targets/macrodetails'
        for gname, gw in (('male', male), ('female', female)):
            for aname, aw in ((('young', young), ('old', old)) if not child else (('child', 1.0),)):
                for mname, mw in (('minmuscle', mmin), ('averagemuscle', mavg), ('maxmuscle', mmax)):
                    for wname, ww in (('minweight', wmin), ('averageweight', wavg), ('maxweight', wmax)):
                        w = gw * aw * mw * ww
                        if w > 1e-6:
                            i, d = load_target(f'{T}/universal-{gname}-{aname}-{mname}-{wname}.target')
                            V[i] += d * w
                for rname, rw in (('asian', asian), ('caucasian', 1 - asian)):
                    w = gw * aw * rw
                    if w > 1e-6:
                        i, d = load_target(f'{T}/{rname}-{gname}-{aname}.target')
                        V[i] += d * w
        for name, w in (mods or {}).items():
            i, d = load_target(f'{MH}/targets/{name}.target')
            V[i] += d * w
        self.Vall = V
        self.V = V[:self.nbody]
        # rig
        sk = json.load(open(f'{MH}/rigs/default.mhskel'))
        self.bones = sk['bones']
        self.names = list(self.bones)
        self.bi = {n: i for i, n in enumerate(self.names)}
        J = sk['joints']
        pos = lambda key: V[J[key]].mean(0)
        self.head = np.array([pos(self.bones[n]['head']) for n in self.names])
        self.tail = np.array([pos(self.bones[n]['tail']) for n in self.names])
        self.parent = [self.bi[self.bones[n]['parent']] if self.bones[n]['parent'] else -1 for n in self.names]
        # order so parents come first
        order, seen = [], set()
        def visit(i):
            if i in seen: return
            if self.parent[i] >= 0: visit(self.parent[i])
            seen.add(i); order.append(i)
        for i in range(len(self.names)): visit(i)
        self.order = order
        w = json.load(open(f'{MH}/rigs/default_weights.mhw'))['weights']
        W = np.zeros((self.nbody, len(self.names)))
        for bn, lst in w.items():
            if bn in self.bi:
                for vi, ww in lst:
                    if vi < self.nbody:
                        W[vi, self.bi[bn]] = ww
        s = W.sum(1, keepdims=True)
        self.W = W / np.maximum(s, 1e-9)
        # uniform scale to ~1.74 m (feet at y=0 afterwards)
        h = self.V[:, 1].max() - self.V[:, 1].min()
        self.scale = 1.74 / h
        self.shift_y = -self.V[:, 1].min() * self.scale
        for arr in (self.V, self.head, self.tail):
            arr *= self.scale
            arr[:, 1] += self.shift_y
        self.Vall = self.Vall * self.scale
        self.Vall[:, 1] += self.shift_y

    def J(self, name, which='head'):
        i = self.bi[name]
        return (self.head if which == 'head' else self.tail)[i].copy()

    def dir(self, name):
        i = self.bi[name]
        d = self.tail[i] - self.head[i]
        return d / np.linalg.norm(d)


def rot_between(a, b):
    a = a / np.linalg.norm(a); b = b / np.linalg.norm(b)
    v = np.cross(a, b); c = np.dot(a, b)
    if c < -0.999999:
        ax = np.cross(a, [1, 0, 0])
        if np.linalg.norm(ax) < 1e-6: ax = np.cross(a, [0, 1, 0])
        ax /= np.linalg.norm(ax)
        return axis_angle(ax, np.pi)
    vx = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]])
    return np.eye(3) + vx + vx @ vx / (1 + c)


def axis_angle(ax, ang):
    ax = np.asarray(ax, float) / np.linalg.norm(ax)
    K = np.array([[0, -ax[2], ax[1]], [ax[2], 0, -ax[0]], [-ax[1], ax[0], 0]])
    return np.eye(3) + np.sin(ang) * K + (1 - np.cos(ang)) * K @ K


class Pose:
    """FK with per-bone controls.
       dirs[name] = world direction the bone must point (applied after parent motion);
       local[name] = extra rotation matrix (world axes) applied about the bone head;
       frames[name] = full target rotation matrix (replaces dir logic);
       root_pos = new position of root head."""

    def __init__(self, rest, root_pos=None):
        self.r = rest
        self.dirs, self.local, self.frames, self.aim = {}, {}, {}, {}
        self.root_pos = root_pos

    def solve(self):
        self.fk()
        return self.skin()

    def fk(self):
        r = self.r
        n = len(r.names)
        R = [np.eye(3)] * n
        H = r.head.copy()
        for i in r.order:
            p = r.parent[i]
            name = r.names[i]
            if p < 0:
                Hi = r.head[i].copy() if self.root_pos is None else np.asarray(self.root_pos, float)
                Ri = self.local.get(name, np.eye(3))
            else:
                Hi = H[p] + R[p] @ (r.head[i] - r.head[p])
                Ri = R[p]
                if name in self.frames:
                    Ri = self.frames[name]
                elif name in self.dirs:
                    rest_d = (self.aim[name] if name in self.aim else r.tail[i]) - r.head[i]
                    cur = Ri @ rest_d
                    Ri = rot_between(cur, np.asarray(self.dirs[name], float)) @ Ri
                if name in self.local:
                    Ri = self.local[name] @ Ri
            R[i] = Ri
            H[i] = Hi
            # note: local rotation about head is automatic since R applies to (v - head)
        self.R, self.H = R, H

    def skin(self):
        r, R, H = self.r, self.R, self.H
        n = len(r.names)
        V = r.V
        out = np.zeros_like(V)
        for i in range(n):
            col = r.W[:, i]
            m = col > 1e-6
            if not m.any(): continue
            out[m] += col[m, None] * ((V[m] - r.head[i]) @ R[i].T + H[i])
        self.Vp = out
        return out

    def pt(self, name, which='head'):
        """posed position of bone head or tail"""
        i = self.r.bi[name]
        if which == 'head':
            return self.H[i].copy()
        return self.H[i] + self.R[i] @ (self.r.tail[i] - self.r.head[i])

    def allpos(self, rest_pt, bone):
        i = self.r.bi[bone]
        return self.H[i] + self.R[i] @ (np.asarray(rest_pt) - self.r.head[i])
