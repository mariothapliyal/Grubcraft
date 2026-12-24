"""Realistic building kit, part 4: reusable building parts at four detail levels (lod 0 close .. 3 far).

A Builder draws one state at one level.  Call the same function with the same key at every level and the
part keeps its place in the atlas.  `piece(name)` starts a new glb node (collapse pieces)."""
import numpy as np
from .core import Atlas, Mesh, Patch, plane, unit, seed_of

Z = np.array([0, 0, 1.0])


def rng(key):
    return np.random.RandomState(seed_of(key) % 2**31)


class Builder:
    cloth_gap = .005
    capfar = False      # close the ends of thin timbers at the farthest level too
    def __init__(s, atlas, state, lod, node='building'):
        s.atlas, s.state, s.lod, s.node = atlas, state, lod, node
        s.mesh = Mesh()
        s.prefix = ''       # set to 'D:' for parts whose damaged look has its own paint
        s.swap = {}         # material name -> another one: how a faction dresses the same shapes
        s.par = {}          # parameters added to every patch made (e.g. burn=...)

    def piece(s, name):
        s.node = name
        return s

    def patch(s, key, W, H, func, mat, dens=1.0, **par):
        key = s.prefix + key
        mat = s.swap.get(mat, mat)
        p = s.atlas.patches.get(key)
        if p is None:
            p = s.atlas.patches[key] = Patch(key, W, H, func, mat, dens, **{**s.par, **par})
            p.state = s.state
        else:       # same rectangle, perhaps drawn somewhere else (a fallen beam): keep this call's shape
            q = Patch(key, W, H, func, mat, dens, **par)
            q.W, q.H = p.W, p.H
            q.link = p
            q.__class__ = _Linked
            return q
        return p

    # ------------------------------------------------------------ surfaces
    def sheet(s, p, us, vs, prof=None, mask=None, group=None, skirt=0.0, rim='', clamp=None, flip=False, jitter=0.0,
              vnormal=None):
        """A grid over a patch. prof(u, v) pushes it out; mask(u, v, P) keeps cells; group(u, v, P) names the node
        of each cell; skirt closes broken edges (and the sides named in rim: b t l r) down by that much."""
        us, vs = np.asarray(us, float), np.asarray(vs, float)
        nu, nv = len(us), len(vs)
        U, V = np.meshgrid(us, vs)
        if jitter:
            r = rng(p.key + 'j')
            du, dv = np.diff(us).min(), np.diff(vs).min()
            U[:, 1:-1] += (r.rand(nv, nu - 2) - .5) * jitter * du
            V[1:-1] += (r.rand(nv - 2, nu) - .5) * jitter * dv
        if clamp is not None:
            V = np.minimum(V, clamp(U))
        uc, vc = (U[:-1, :-1] + U[1:, 1:]) / 2, (V[:-1, :-1] + V[1:, 1:]) / 2
        Pc = p.P(uc, vc)
        keep = np.ones(uc.shape, bool) if mask is None else mask(uc, vc, Pc)
        keep = keep & (V[1:, :-1] + V[1:, 1:] - V[:-1, :-1] - V[:-1, 1:] > 1e-6)
        lab = np.full(uc.shape, s.node, object) if group is None else group(uc, vc, Pc)
        d = np.zeros(U.shape) if prof is None else np.broadcast_to(prof(U, V), U.shape)
        idx = np.arange(nu * nv).reshape(nv, nu)
        a, b, c, e = idx[:-1, :-1], idx[:-1, 1:], idx[1:, 1:], idx[1:, :-1]
        kw = {}
        if flip or vnormal is not None:
            P, N, T = p.frame(U.ravel(), V.ravel())
            kw['normal'] = -N if vnormal is None else vnormal
        for g in np.unique(lab[keep]) if keep.any() else ():
            k = keep & (lab == g)
            q = np.concatenate([np.stack([a[k], b[k], c[k]], -1), np.stack([a[k], c[k], e[k]], -1)])
            s.mesh.add(g, p, U, V, q[:, ::-1] if flip else q, disp=d.ravel(), **kw)
            if skirt:
                pad = np.pad(k, 1)
                full = np.pad(keep, 1)
                E = []
                for name, da, db, i0, i1 in (('b', -1, 0, a, b), ('t', 1, 0, c, e), ('l', 0, -1, e, a), ('r', 0, 1, b, c)):
                    nb = pad[1 + da:pad.shape[0] - 1 + da, 1 + db:pad.shape[1] - 1 + db]
                    m = k & ~nb
                    side = np.zeros_like(k)
                    {'b': side[0:1], 't': side[-1:], 'l': side[:, :1], 'r': side[:, -1:]}[name][:] = True
                    if name not in rim:
                        m &= ~side
                    E.append(np.stack([i0[m], i1[m]], -1))
                E = np.concatenate(E)
                if len(E):
                    s._skirt(g, p, U.ravel(), V.ravel(), d.ravel(), E, skirt)

    def _skirt(s, g, p, U, V, d, E, t):
        P, N, T = p.frame(U, V)
        A, B = E[:, 0], E[:, 1]
        n = len(E)
        nrm = unit(np.cross(P[B] - P[A], N[A] + N[B]))
        u = np.concatenate([U[A], U[B], U[B], U[A]])
        v = np.concatenate([V[A], V[B], V[B], V[A]])
        # shift the texture inwards so the broken face takes its colour from the surface beside it
        cu, cv = np.tile(np.cross(N[A], nrm), 1), None
        dd = np.concatenate([N[A] * d[A][:, None], N[B] * d[B][:, None], N[B] * (d[B] - t)[:, None], N[A] * (d[A] - t)[:, None]])
        base = np.concatenate([P[A], P[B], P[B], P[A]])
        T0 = np.tile(T[A], (4, 1)); Bt = np.cross(np.tile(N[A], (4, 1)), T0)
        ins = np.tile(-nrm, (4, 1)) * np.r_[np.zeros(2 * n), np.full(2 * n, min(t, 0.05))][:, None]
        u2, v2 = np.clip(u + (ins * T0).sum(1), 0, p.W), np.clip(v + (ins * Bt).sum(1), 0, p.H)
        disp = base + dd - p.P(u2, v2)
        i = np.arange(n)
        q = np.concatenate([np.stack([i + n, i, i + 3 * n], -1), np.stack([i + n, i + 3 * n, i + 2 * n], -1)])
        s.mesh.add(g, p, u2, v2, q, disp=disp, normal=np.tile(nrm, (4, 1)))

    def quad(s, key, o, eu, ev, W, H, mat, nu=1, nv=1, dens=1.0, flip=False, **par):
        p = s.patch(key, W, H, plane(o, eu, ev), mat, dens, **par)
        s.sheet(p, np.linspace(0, W, nu + 1), np.linspace(0, H, nv + 1), flip=flip)
        return p

    # ------------------------------------------------------------ timber and blocks
    def beam(s, key, p0, p1, w, h, mat, up=Z, caps='01', jag='', dens=1.0, faces='+-ud', far=1.0, capmat=None, maxlod=3, **par):
        """A squared timber from p0 to p1, w wide and h along `up`. jag: which ends ('0', '1') are snapped off.
        far: extra thickness at the two far levels so that thin things stay visible."""
        if s.lod > maxlod:
            return
        p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
        L = np.linalg.norm(p1 - p0)
        l = (p1 - p0) / L
        up = np.asarray(up, float)
        if abs(l @ up) > .97:
            up = np.array([0, 1.0, 0]) if abs(l[1]) < .9 else np.array([1.0, 0, 0])
        a = unit(np.cross(up, l)); b = np.cross(l, a)
        k = far if s.lod >= 2 else 1.0
        r = rng(key)
        jl = .16
        e0 = -r.rand(8) * jl if '0' in jag and s.lod < 2 else np.zeros(8)
        e1 = r.rand(8) * jl if '1' in jag and s.lod < 2 else np.zeros(8)
        x0, x1 = (jl if '0' in jag else 0), (jl if '1' in jag else 0)
        H = L + x0 + x1
        ring = []
        # faces round the beam: +a, +b, -a, -b; corner k is shared by face k-1 and k
        F = [(a, w, h, '+'), (b, h, w, 'u'), (-a, w, h, '-'), (-b, h, w, 'd')]
        for f, (n, off, wid, tag) in enumerate(F):
            du = np.cross(l, n)
            o = p0 - l * x0 + n * off / 2 * k - du * wid / 2 * k
            nm = f'{key}/{tag}'
            if tag not in faces:
                continue
            p = s.patch(nm, wid, H, plane(o, du * k, l), mat, dens, **par)
            c = [(2 * f) % 8, (2 * f + 1) % 8, (2 * f + 2) % 8]
            if jag and s.lod < 2:
                u = np.array([0, wid / 2, wid] * 2)
                v = np.r_[x0 + e0[c], x0 + L + e1[c]]
                q = [(0, 1, 4), (0, 4, 3), (1, 2, 5), (1, 5, 4)]
            else:
                u, v = np.array([0, wid, 0, wid]), np.array([x0, x0, x0 + L, x0 + L])
                q = [(0, 1, 3), (0, 3, 2)]
            s.mesh.add(s.node, p, u, v, q)
        if s.lod == 3 and min(w, h) < .12 and not s.capfar:
            return
        for end in caps:
            sg = 1 if end == '1' else -1
            n, dv = l * sg, b
            du = np.cross(dv, n)
            o = (p1 if end == '1' else p0) - (du * w + dv * h) / 2
            broken = end in jag
            p = s.patch(f'{key}/c{end}', w, h, plane(o, du, dv), 'splinter' if broken else (capmat or mat), dens * (1 if broken else .6), **par)
            if broken and s.lod < 2:
                ee = e1 if end == '1' else e0
                pt = []
                for f, (nn, off, wid, tag) in enumerate(F):
                    d2 = np.cross(l, nn)
                    pt += [nn * off / 2 - d2 * wid / 2, nn * off / 2]
                pt = np.array(pt)
                base = p1 if end == '1' else p0
                X = np.r_[base + pt + l * ee[:, None], [base - l * sg * .04]]
                q3 = np.r_[pt, [[0, 0, 0]]]
                u, v = q3 @ du + w / 2, q3 @ dv + h / 2
                P = p.P(np.clip(u, 0, w), np.clip(v, 0, h))
                t = [(i, (i + 1) % 8, 8) if sg > 0 else ((i + 1) % 8, i, 8) for i in range(8)]
                s.mesh.add(s.node, p, np.clip(u, 0, w), np.clip(v, 0, h), t, disp=X - P)
            else:
                s.mesh.add(s.node, p, [0, w, w, 0], [0, 0, h, h], [(0, 1, 2), (0, 2, 3)])

    def box(s, key, c, size, mat, rot=0.0, tilt=None, dens=1.0, faces='nsewt', maxlod=3, nudge=0.0, **par):
        """Block centred at c, turned rot about Z (then by matrix `tilt`). faces: n s e w t b. nudge: rough corners."""
        if s.lod > maxlod:
            return
        c, sz = np.asarray(c, float), np.asarray(size, float)
        R = np.array([[np.cos(rot), -np.sin(rot), 0], [np.sin(rot), np.cos(rot), 0], [0, 0, 1]])
        if tilt is not None:
            R = tilt @ R
        X, Y, Zz = R.T
        F = dict(s=(-Y, X, Zz, 1, 0, 2), n=(Y, -X, Zz, 1, 0, 2), e=(X, Y, Zz, 0, 1, 2), w=(-X, -Y, Zz, 0, 1, 2),
                 t=(Zz, X, Y, 2, 0, 1), b=(-Zz, -X, Y, 2, 0, 1))
        r = rng(key).rand(8, 3) - .5
        for f in faces:
            n, du, dv, i, j, k = F[f]
            W, H = sz[j], sz[k]
            p = s.patch(f'{key}/{f}', W, H, plane(c + n * sz[i] / 2 - du * W / 2 - dv * H / 2, du, dv), mat, dens, **par)
            u, v = np.array([0, W, W, 0]), np.array([0, 0, H, H])
            disp = None
            if nudge and s.lod < 2:
                Q = p.P(u, v)
                corner = (((Q - c) @ R > 0) @ [1, 2, 4]).astype(int)
                disp = r[corner] @ R.T * nudge
            s.mesh.add(s.node, p, u, v, [(0, 1, 2), (0, 2, 3)], disp=disp)

    # ------------------------------------------------------------ round things
    def lathe(s, key, prof, c, mat, segs=(12, 8, 4, 3), axis=Z, dens=1.0, cap=True, smooth=True, maxlod=3, keep=None, squash=1.0, **par):
        """Turned shape: prof = [(radius, height along axis)], from bottom to top. keep: profile points used far away."""
        if s.lod > maxlod:
            return
        prof = np.asarray(prof, float)
        dl = np.maximum(np.linalg.norm(np.diff(prof, axis=0), axis=1), 1e-4)
        l = np.r_[0, np.cumsum(dl)]
        R = prof[:, 0].max()
        W = 2 * np.pi * R
        axis = unit(axis)
        a = unit(np.cross([0, 1.0, 0] if abs(axis[1]) < .9 else [1.0, 0, 0], axis)); b = np.cross(axis, a)
        c = np.asarray(c, float)

        def f(u, v):
            t = u / R
            r, z = np.interp(v, l, prof[:, 0]), np.interp(v, l, prof[:, 1])
            return c + (r * np.cos(t))[..., None] * a + (r * np.sin(t) * squash)[..., None] * b + z[..., None] * axis
        p = s.patch(key, W, l[-1], f, mat, dens, **par)
        n = segs[s.lod]
        vs = l if s.lod < 2 or keep is None else l[list(keep)]
        us = np.linspace(0, W, n + 1)
        U, V = np.meshgrid(us, vs)
        # smooth normals across the profile
        P = f(U, V)
        ph = U / R
        out = np.cos(ph)[..., None] * a + np.sin(ph)[..., None] * b * squash
        dr, dz = np.gradient(np.interp(vs, l, prof[:, 0])), np.gradient(np.interp(vs, l, prof[:, 1]))
        N = unit(out * dz[:, None, None] - axis * dr[:, None, None] + 1e-9 * out)
        T = -np.sin(ph)[..., None] * a + np.cos(ph)[..., None] * b
        i = np.arange(U.size).reshape(U.shape)
        q = np.concatenate([np.stack([i[:-1, :-1], i[:-1, 1:], i[1:, 1:]], -1).reshape(-1, 3),
                            np.stack([i[:-1, :-1], i[1:, 1:], i[1:, :-1]], -1).reshape(-1, 3)])
        s.mesh.add(s.node, p, U, V, q, disp=P.reshape(-1, 3) - p.P(U, V).reshape(-1, 3), normal=N.reshape(-1, 3), tangent=T.reshape(-1, 3))
        if cap and (s.lod < 2 or cap == 'both'):
            for row, z, sg in ((-1, l[-1], 1), (0, 0, -1)):
                if prof[row, 0] < .012 or (sg < 0 and cap != 'both'):
                    continue
                u = us[:-1]
                X = f(u, np.full(n, z))
                vv = np.full(n, np.clip(z - sg * .02, 0, l[-1]))
                t = [(0, k, k + 1) if sg > 0 else (0, k + 1, k) for k in range(1, n - 1)]
                s.mesh.add(s.node, p, u, vv, t, disp=X - p.P(u, vv), normal=axis * sg, tangent=a)

    def pole(s, key, p0, p1, r0, r1=None, mat='bark', segs=(8, 5, 3, 3), far=1.5, **k):
        """A round pole; at the two far levels a slightly fatter three-sided prism."""
        p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
        r1 = r0 if r1 is None else r1
        f = far if s.lod >= 2 else 1
        L = np.linalg.norm(p1 - p0)
        key2 = s.prefix + key
        # the patch belongs to the true radius
        if f != 1 and key2 not in s.atlas.patches:
            raise KeyError(key2 + ' must be drawn at the closest level first')
        s.lathe(key, [(r0 * f, 0), (r1 * f, L)], p0, mat, segs, p1 - p0, **k)

    def sweep(s, key, pts, prof, mat, nu, nv, up=Z, dens=1.0, scale=None, ends=False, **par):
        """A profile (closed or open list of (side, up) points) carried along a curve. nu, nv: per-level counts."""
        pts, prof = np.asarray(pts, float), np.asarray(prof, float)
        lp = np.r_[0, np.cumsum(np.linalg.norm(np.diff(pts, axis=0), axis=1))]
        lq = np.r_[0, np.cumsum(np.linalg.norm(np.diff(prof, axis=0), axis=1))]
        up = np.asarray(up, float)
        T = np.gradient(pts, lp, axis=0)

        def f(u, v):
            v0 = np.clip(v, 0, lp[-1])
            c = np.stack([np.interp(v0, lp, pts[:, i]) for i in range(3)], -1)
            t = unit(np.stack([np.interp(v0, lp, T[:, i]) for i in range(3)], -1))
            c = c + t * (v - v0)[..., None]
            sd = unit(np.cross(t, up)); q = np.cross(sd, t)
            k = np.ones_like(v) if scale is None else np.interp(v0, lp, scale)
            return c + (np.interp(u, lq, prof[:, 0]) * k)[..., None] * sd + (np.interp(u, lq, prof[:, 1]) * k)[..., None] * q
        p = s.patch(key, lq[-1], lp[-1], f, mat, dens, **par)
        us = lq if nu[s.lod] is None else np.linspace(0, lq[-1], nu[s.lod] + 1)
        vs = np.linspace(0, lp[-1], nv[s.lod] + 1)
        U, V = np.meshgrid(us, vs)
        # averaged normals along the profile keep round shapes round
        e = lq[-1] * .06
        A, B = f(np.clip(U - e, 0, lq[-1]), V), f(np.clip(U + e, 0, lq[-1]), V)
        C, D = f(U, V - 1e-3), f(U, V + 1e-3)
        N = unit(np.cross(B - A, D - C))
        i = np.arange(U.size).reshape(U.shape)
        q = np.concatenate([np.stack([i[:-1, :-1], i[:-1, 1:], i[1:, 1:]], -1).reshape(-1, 3),
                            np.stack([i[:-1, :-1], i[1:, 1:], i[1:, :-1]], -1).reshape(-1, 3)])
        s.mesh.add(s.node, p, U, V, q, normal=N.reshape(-1, 3))
        if ends and (s.lod < 3 or s.capfar):
            for row, sg in ((0, -1), (-1, 1)):
                X = f(us, np.full(len(us), vs[row]))
                t = [(0, k, k + 1) if sg > 0 else (0, k + 1, k) for k in range(1, len(us) - 1)]
                vv = np.full(len(us), np.clip(vs[row] - sg * .03, 0, lp[-1]))
                s.mesh.add(s.node, p, us, vv, t, disp=X - p.P(us, vv), normal=unit(X[1] - X[0]) * 0 + sg * unit(T[row]))
        return p

    def disc(s, key, c, n, r, mat, segs=(10, 6, 4, 3), dens=1.0, flat=None, **par):
        n = unit(n)
        du = unit(np.cross([0, 0, 1.0] if abs(n[2]) < .9 else [0, 1.0, 0], n)); dv = np.cross(n, du)
        p = s.patch(key, 2 * r, 2 * r, plane(np.asarray(c, float) - du * r - dv * r, du, dv), mat, dens, **par)
        k = segs[s.lod]
        a = np.arange(k) / k * 2 * np.pi + np.pi / k
        s.mesh.add(s.node, p, r + r * np.cos(a), r + r * np.sin(a), [(0, i, i + 1) for i in range(1, k - 1)])

    def cloth(s, key, W, H, func, nu, nv, dens=1.2, mask=None, **par):
        """Two-sided cloth."""
        p = s.patch(key, W, H, func, 'cloth', dens, **par)
        us, vs = np.linspace(0, W, nu[s.lod] + 1), np.linspace(0, H, nv[s.lod] + 1)
        s.sheet(p, us, vs, mask=mask, jitter=.7 if mask else 0)
        # the back stands 5 mm off, so the two sides never fight
        s.sheet(p, us, vs, prof=lambda u, v: 0 * u + s.cloth_gap, mask=mask, flip=True, jitter=.7 if mask else 0)


class _Linked(Patch):
    """A patch drawn again with another shape or place: paints nothing, borrows the first one's rectangle."""
    @property
    def rect(s):
        return s.link.rect

    @rect.setter
    def rect(s, v):
        pass


# ================================================================== roofs
class HipRoof:
    """Curved hipped roof over w x d at eave height z0, h tall, ridge half-length rx, corners lifted by `up`.
    Planes: 'S' 'N' (long sides) and 'E' 'W' (hip ends)."""
    PITCH, COURSE = 0.15, 0.2

    def __init__(s, w, d, h, z0, rx, up=.22, sag=.45):
        s.w, s.d, s.h, s.z0, s.rx, s.up, s.sag = w, d, h, z0, rx, up, sag
        s.runx = w / 2 - rx
        s.S = dict(S=np.hypot(d / 2, h), E=np.hypot(s.runx, h))
        s.S.update(N=s.S['S'], W=s.S['E'])
        s.L = dict(S=w, N=w, E=d, W=d)

    def phi(s, t):
        t = np.clip(t, -.2, 1.1)
        return (1 - s.sag) * t + s.sag * t * np.abs(t)

    def height(s, t, c):
        return s.z0 + s.h * s.phi(t) + s.up * np.clip(np.abs(c), 0, 1.15) ** 4 * np.clip(1 - t, 0, 1.2) ** 2

    def func(s, pl, lift=0.0):
        W, S = s.L[pl], s.S[pl]

        def f(u, v):
            x, t = u - W / 2, v / S
            if pl in 'SN':
                hw = np.maximum(s.w / 2 - t * s.runx, .02)
                z = s.height(t, x / hw)
                y = -s.d / 2 * (1 - t)
                q = np.stack([x, y, z + lift], -1)
                return q if pl == 'S' else q * [-1, -1, 1]
            hd = np.maximum(s.d / 2 * (1 - t), .02)
            z = s.height(t, x / hd)
            q = np.stack([s.w / 2 - t * s.runx, x, z + lift], -1)
            return q if pl == 'E' else q * [-1, -1, 1]
        return f

    def clamp(s, pl):
        W, S = s.L[pl], s.S[pl]
        if pl in 'SN':
            return lambda u: S * np.clip((s.w / 2 - np.abs(u - W / 2)) / s.runx, 0, 1)
        return lambda u: S * np.clip(1 - np.abs(u - W / 2) / (s.d / 2), 0, 1)

    def z_at(s, x, y):
        t = np.minimum((s.w / 2 - np.abs(x)) / s.runx, 1 - np.abs(y) / (s.d / 2))
        c = np.maximum(np.abs(x) / np.maximum(s.w / 2 - t * s.runx, .02), np.abs(y) / np.maximum(s.d / 2 * (1 - t), .02))
        return s.height(np.clip(t, 0, 1), np.where(t > .97, 0, c))

    def tiles(s, B, pl, mask=None, group=None, broken=False, key='roof', ends=True):
        tile_sheet(B, f'{key}/{pl}', s.L[pl], s.S[pl], s.func(pl), s.clamp(pl), mask, group, broken, ends=ends,
                   knees=[s.runx, s.w - s.runx] if pl in 'SN' else [s.d / 2])

    def under(s, B, pl, mask=None, group=None, mat='plank_old', key='soffit', lift=-.075, flip=True, nu=(14, 6, 2, 1), nv=(6, 4, 2, 1), jitter=0, skirt=0, dens=.45, **par):
        """The boarding under the tiles: seen from below (flip) or, with flip=False, from above on a half-laid roof."""
        if B.lod >= 2 and flip:
            lift -= .07        # coarse chords of a hollow roof rise above the tiles; keep clear of them
        if flip:       # own patch, mirrored so that its outward side faces down
            f0, W = s.func(pl, lift), s.L[pl]
            f, cl = (lambda u, v: f0(W - u, v)), s.clamp(pl)
        else:
            f, cl = s.func(pl, lift), s.clamp(pl)
        p = B.patch(f'{key}/{pl}', s.L[pl], s.S[pl], f, mat, dens, **par)
        us, vs = np.linspace(0, s.L[pl], nu[B.lod] * 2 + 1), np.linspace(0, s.S[pl], nv[B.lod] + 1)
        us = np.unique(np.r_[us, s.L[pl] / 2 - s.rx, s.L[pl] / 2 + s.rx]) if pl in 'SN' else us
        B.sheet(p, us, vs, clamp=cl, mask=mask, group=group, jitter=jitter, skirt=skirt)

    def eave(s, B, pl, z, n, inset=0.0):
        """n points along one eave, z above it."""
        W = s.L[pl]
        u = np.linspace(0, W, n)
        P = s.func(pl)(u, np.full(n, inset))
        return P + [0, 0, z]

    def fascia(s, B, pl, group=None, mat='wood', key='fascia', h=.085, drop=-.085):
        f0, W = s.func(pl), s.L[pl]
        k = 1.8 if B.lod >= 2 else 1.0        # the far levels' boarding hangs lower; close the gap down to it
        p = B.patch(f'{key}/{pl}', W, h, lambda u, v: f0(u, np.full_like(u, .015)) + ((v - h) * k + h + drop)[..., None] * Z, mat, .8)
        B.sheet(p, np.linspace(0, W, (16, 10, 6, 2)[B.lod] + 1), [0, h], group=group)

    def hip_pts(s, sx, sy, n=9, t0=-.015, t1=.985, z=0.0):
        t = np.linspace(t0, t1, n)
        x = s.w / 2 - t * s.runx
        y = s.d / 2 * (1 - t)
        return np.stack([sx * x, sy * y, s.height(t, np.ones(n)) + z], -1)

    def rafter(s, x, pl, z=-.13, t0=0.02, t1=1.0):
        """End, middle and top of a rafter under plane pl at offset x along the eave."""
        W, S = s.L[pl], s.S[pl]
        top = min(t1, float(s.clamp(pl)(np.array([x + W / 2]))[0] / S))
        v = np.array([t0, (t0 + top) / 2, top]) * S
        return s.func(pl)(np.full(3, x + W / 2), v) + [0, 0, z]


def tile_sheet(B, key, W, S, func, clamp=None, mask=None, group=None, broken=False, pitch=.15, course=.2, ends=True, rim='b', knees=()):
    """knees: places along the eave where the roof's outline turns, which the far levels must not cut off.
    Round-tile roofing over any surface: real rows close by, a smooth sheet far away (same paint)."""
    from .materials import tile_profile
    n = max(1, int(round(W / pitch)))
    pitch = W / n
    m = max(1, int(round(S / course)))
    course = S / m
    p = B.patch(key, W, S, func, 'tiles', 1.0, pitch=pitch, course=course, lift=.05)
    lod = B.lod
    if lod == 0:
        fr = np.array([0, .24, .37, .63, .76])
        us = np.r_[(np.arange(n)[:, None] + fr).ravel(), n] * pitch
        vs = np.linspace(0, S, (m if broken else max(2, (m + 1) // 2)) + 1)
    elif lod == 1:
        us = np.r_[(np.arange(n)[:, None] + [0, .5]).ravel(), n] * pitch
        vs = np.linspace(0, S, ((m + 1) // 2 if broken else 3) + 1)
    else:
        k = max(1, int(round(W / .5))) if lod == 2 else max(2, int(W / 1.2)) if W > 1.2 else 1
        us = np.linspace(0, W, k + 1)
        if W > 2.5 and lod == 3:
            us = np.array([0, W * .06, W * .94, W])
        vs = np.linspace(0, S, (4 if S > 1 else 2) + 1) if lod == 2 else np.linspace(0, S, (3 if S > 1 else 2))
        if broken and lod == 2:
            us, vs = np.linspace(0, W, n // 2 + 1), np.linspace(0, S, m // 2 + 1)
        if broken and lod == 3:
            us, vs = np.linspace(0, W, 9), np.linspace(0, S, 5)
        us = np.unique(np.r_[us, knees])
    prof = (lambda u, v: tile_profile(np.clip(u, 0, W - 1e-6), pitch)) if lod == 0 else \
        (lambda u, v: np.where(np.abs((u / pitch) % 1 - .5) < .1, .036, .004)) if lod == 1 else (lambda u, v: 0 * u + .012)
    B.sheet(p, us, vs, prof, mask=mask, group=group, clamp=clamp, skirt=.05 if lod < 2 else .06, rim=rim)
    if ends and lod < 2:
        r = pitch * .31
        i = np.arange(n)
        u = (i + .5) * pitch
        if clamp is not None:
            ok = clamp(u) > .08
        else:
            ok = np.ones(n, bool)
        P, N, T = p.frame(u, np.zeros(n))
        out = unit(np.cross(T, N))
        c = P + N * r * .75 + out * .012
        keep = ok if mask is None else ok & mask(u, np.full(n, course / 2), P)
        lab = [B.node] * n if group is None else group(u, np.full(n, course / 2), P)
        old = B.node
        for k in np.nonzero(keep)[0]:
            B.node = lab[k]
            # twelve painted ends, dealt out at random, so no row repeats
            B.disc(f'tile_end/{(seed_of(key) + k * 7) % 12}', c[k], out[k], r, 'tile_end', segs=(9, 5, 4, 3))
        B.node = old


RIDGE = np.array([(-.5, 0), (-.5, .55), (-.32, .62), (-.30, .82), (-.17, .97), (0, 1.02), (.17, .97), (.30, .82), (.32, .62), (.5, .55), (.5, 0)])


def ridge_cap(B, key, pts, w, h, group=None, nv=(8, 4, 2, 1)):
    """Stacked ridge tiles along a curve."""
    prof = RIDGE[::-1] * [w, h]     # sweep's side axis is to the right of travel
    B.sweep(key, pts, RIDGE * [w, h], 'ridge', (None, 6, 4, 2), nv, dens=.8, ends=True)


def stone_base(B, key, w, d, h, batter, top=None, deep=.9, part=None):
    """Battered base of fitted stone (four sides), its foot running `deep` below the ground."""
    from .materials import stone_field
    hw, hd, t = w / 2, d / 2, batter
    H = np.hypot(h, t)
    for pl, L, ex, n in (('S', w, (1, 0, 0), (0, -1, 0)), ('E', d, (0, 1, 0), (1, 0, 0)), ('N', w, (-1, 0, 0), (0, 1, 0)), ('W', d, (0, -1, 0), (-1, 0, 0))):
        ex, n = np.array(ex, float), np.array(n, float)
        o = -ex * L / 2 + n * (hd if pl in 'SN' else hw)

        def f(u, v, ex=ex, n=n, o=o, L=L):
            k = v / H
            x = L / 2 + (u - L / 2) * (1 - 2 * t / L * k)
            return o + x[..., None] * ex - (k * t)[..., None] * n + (k * h)[..., None] * Z
        p = B.patch(f'{key}/{pl}', L, H, f, 'stone_wall', 1.0, sx=.36, sy=.21, lift=.05)
        nu, nv = (int(L / .062), 9) if B.lod == 0 else ((int(L / .16), 4) if B.lod == 1 else (1, 1))
        us, vs = np.linspace(0, L, nu + 1), np.linspace(0, H, nv + 1)

        def prof(u, v, p=p, L=L):
            e = np.clip(np.minimum(u, L - u) / .08, 0, 1)
            q = getattr(p, 'link', p)
            return (stone_field(q, u, v)[0] - .02) * e
        B.sheet(p, us, vs, prof if B.lod < 2 else None, mask=part, skirt=.12 if part else 0)
        B.quad(f'{key}/foot{pl}', o - Z * deep, ex, Z, L, deep, 'stone_wall', dens=.18, sx=.36, sy=.21)
