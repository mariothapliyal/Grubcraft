"""Regions of the MakeHuman body, closed solids cut from it, and ray casting against it."""
import numpy as np
from geom import Part, nz


def descendants(rest, root_name):
    out = {rest.bi[root_name]}
    changed = True
    while changed:
        changed = False
        for i, p in enumerate(rest.parent):
            if p in out and i not in out:
                out.add(i); changed = True
    return sorted(out)


def region_mask(rest, bone_names, thr=0.5):
    idx = []
    for b in bone_names:
        idx += descendants(rest, b)
    idx = sorted(set(idx))
    return rest.W[:, idx].sum(1) >= thr


def class_masks(rest):
    """vertex class by dominant ancestor: head, handL/R, footL/R, armL/R, legL/R, torso"""
    cl = {}
    cl['head'] = region_mask(rest, ['neck01'], 0.5)
    for s in 'LR':
        cl['hand' + s] = region_mask(rest, ['wrist.' + s], 0.5)
        cl['foot' + s] = region_mask(rest, ['foot.' + s], 0.5)
        cl['arm' + s] = region_mask(rest, ['clavicle.' + s], 0.5) & ~cl['hand' + s]
        cl['leg' + s] = region_mask(rest, ['pelvis.' + s], 0.5) & ~cl['foot' + s]
    taken = np.zeros(rest.nbody, bool)
    for k in cl:
        taken |= cl[k]
    cl['torso'] = ~taken
    return cl


def tri_list(rest):
    F = []
    for f in rest.F:
        if len(f) == 4:
            F += [[f[0], f[1], f[2]], [f[0], f[2], f[3]]]
        else:
            F.append(list(f[:3]))
    return np.array(F)


def solid_from_mask(rest, Vp, mask, name, mat, uv=None):
    """Closed solid from the body faces fully inside `mask`: boundary loops are capped with fans."""
    F = tri_list(rest)
    keep = mask[F].all(1)
    F = F[keep]
    used = np.unique(F)
    remap = -np.ones(len(Vp), int)
    remap[used] = np.arange(len(used))
    V = Vp[used]
    F = remap[F]
    # boundary edges: directed edges whose reverse is absent
    e = np.concatenate([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 0]]])
    es = set(map(tuple, e.tolist()))
    bnd = [(a, b) for a, b in es if (b, a) not in es]
    nxt = {}
    for a, b in bnd:
        nxt.setdefault(a, []).append(b)
    loops = []
    seen = set()
    for a, b in bnd:
        if (a, b) in seen:
            continue
        loop = [a]
        cur = b
        seen.add((a, b))
        guard = 0
        while cur != a and guard < 5000:
            loop.append(cur)
            cands = [c for c in nxt.get(cur, []) if (cur, c) not in seen]
            if not cands:
                break
            seen.add((cur, cands[0]))
            cur = cands[0]
            guard += 1
        loops.append(loop)
    Vc = [V]
    Fc = [F]
    n = len(V)
    for loop in loops:
        if len(loop) < 3:
            continue
        c = V[loop].mean(0)
        Vc.append(c[None])
        for i in range(len(loop)):
            Fc.append(np.array([[loop[(i + 1) % len(loop)], loop[i], n]]))
        n += 1
    V = np.concatenate(Vc)
    F = np.concatenate(Fc)
    UVv = np.zeros((len(V), 2)) if uv is None else None
    return V, F, used, len(loops)


class Caster:
    """Moller-Trumbore against a triangle subset, many rays at once."""

    def __init__(self, Vp, F):
        self.v0 = Vp[F[:, 0]]
        self.e1 = Vp[F[:, 1]] - self.v0
        self.e2 = Vp[F[:, 2]] - self.v0

    def hit(self, o, d, tmax=0.6, first=True):
        """o: (3,), d: (M,3) -> t (M,) nearest positive hit (inf if none)"""
        d = np.asarray(d)
        pv = np.cross(d[:, None, :], self.e2[None], axis=2)           # M,T,3
        det = np.einsum('tj,mtj->mt', self.e1, pv)
        ok = np.abs(det) > 1e-12
        inv = np.where(ok, 1.0 / np.where(ok, det, 1), 0)
        tv = o[None, None, :] - self.v0[None]                          # 1,T,3
        u = np.einsum('mtj,mtj->mt', np.broadcast_to(tv, pv.shape), pv) * inv
        qv = np.cross(np.broadcast_to(tv, pv.shape), self.e1[None], axis=2)
        v = np.einsum('mj,mtj->mt', d, qv) * inv
        t = np.einsum('tj,mtj->mt', self.e2, qv) * inv
        good = ok & (u >= 0) & (v >= 0) & (u + v <= 1) & (t > 1e-5) & (t < tmax)
        t = np.where(good, t, np.inf)
        return t.min(1)
