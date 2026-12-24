"""War-machine kit: parts are grids of points (rings x stations) with one UV rectangle each.

Work space is the old sources' space: metres, Z up, front = -Y. Export turns it to glTF (Y up, front +Z).
Every detail level picks rows and columns of the closest level's grid, so all four share one baked atlas.
"""
import os, json, zlib
import numpy as np
from collections import defaultdict

V3 = lambda *a: np.array(a, float)
def nz(v): v = np.asarray(v, float); return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-12)
def rngof(name): return np.random.default_rng(zlib.crc32(name.encode()))
def rotm(axis, deg):
    a = nz(axis); t = np.radians(deg); K = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return np.eye(3) + np.sin(t) * K + (1 - np.cos(t)) * K @ K
def pick(n, k):
    """k of n grid lines, ends kept"""
    k = max(2, min(n, k)); return np.unique(np.round(np.linspace(0, n - 1, k)).astype(int))


class Chart:
    __slots__ = 'key P su sv w h mat edge dens rect rot name bone kw'.split()


class Kit:
    def __init__(self, name):
        self.name = name; self.charts = {}; self.faces = [[] for _ in range(4)]; self.occ = []; self.prefix = ''
        self.raw = [[] for _ in range(4)]; self.images = {}; self.xf = None; self.tag = '4'; self.tags = {}

    # ------------------------------------------------------------------ core: one grid
    def grid(self, name, P, su, sv, mat, bone, cols, rows, closed=False, dens=1.0, edge=None, uvkey=None, flip=False,
             lods=(0, 1, 2, 3), size=None, occ=True, **kw):
        """P (nv, nu, 3). closed: the last column repeats the first. cols/rows: 4 index lists. bone: name or f(points)->{bone: w}"""
        P = np.asarray(P, float)
        if self.xf is not None: P = P @ self.xf[0].T + self.xf[1]
        name = self.prefix + name; key = uvkey or name; self.tags[name] = self.tag
        nv, nu = P.shape[:2]
        if size is None:
            w = np.linalg.norm(np.diff(P, axis=1), axis=2).sum(1).max(); h = np.linalg.norm(np.diff(P, axis=0), axis=2).sum(0).max()
        else: w, h = size
        if key not in self.charts:
            c = Chart(); c.key, c.P, c.su, c.sv, c.w, c.h, c.mat, c.edge, c.dens, c.name, c.bone, c.kw = key, P, np.asarray(su, float), np.asarray(sv, float), max(w, .004), max(h, .004), mat, edge, dens, name, bone, kw
            c.rot = False; c.kw['flip'] = flip; self.charts[key] = c
        for l in range(4):
            if l not in lods: continue
            C, R = cols[l], rows[l]
            G = P[np.ix_(R, C)]; U = np.stack(np.broadcast_arrays(np.asarray(su)[C][None, :], np.asarray(sv)[R][:, None]), 2)
            r, c_ = len(R), len(C); i = np.arange(r * c_).reshape(r, c_)
            a, b, c2, d = i[:-1, :-1].ravel(), i[:-1, 1:].ravel(), i[1:, 1:].ravel(), i[1:, :-1].ravel()
            T = np.concatenate([np.stack([a, b, c2], 1), np.stack([a, c2, d], 1)])
            if flip: T = T[:, ::-1]
            self.faces[l].append((key, name, G.reshape(-1, 3), U.reshape(-1, 2), T, bone))
            if l == 0 and occ and not kw.get('ghost'): self.occ.append(G.reshape(-1, 3)[T])

    def cap(self, name, ring, mat, bone, cols, out, dens=1.0, uvkey=None, lods=(0, 1, 2, 3), center=None, **kw):
        """a flat end: ring (n,3) without the repeated point; `out` the outward direction"""
        ring = np.asarray(ring, float); out = nz(out); c = ring.mean(0) if center is None else np.asarray(center, float)
        if self.xf is not None: ring = ring @ self.xf[0].T + self.xf[1]; out = self.xf[0] @ out; c = self.xf[0] @ c + self.xf[1]
        x = ring[0] - c; x = nz(x - out * (x @ out)); y = np.cross(out, x)
        q = np.stack([(ring - c) @ x, (ring - c) @ y], 1); lo, hi = q.min(0), q.max(0); s = np.maximum(hi - lo, 1e-4)
        name = self.prefix + name; key = uvkey or name; self.tags[name] = self.tag
        if key not in self.charts:
            ch = Chart(); g = np.zeros((2, 2, 3))
            for j in (0, 1):
                for i in (0, 1): g[j, i] = c + x * (lo[0] + i * s[0]) + y * (lo[1] + j * s[1])
            ch.key, ch.P, ch.su, ch.sv, ch.w, ch.h, ch.mat, ch.edge, ch.dens, ch.name, ch.bone, ch.kw = key, g, np.array([0, 1.]), np.array([0, 1.]), s[0], s[1], mat, None, dens, name, bone, dict(kw, cap=(q - lo) / s, flip=False, capn=out)
            ch.rot = False; self.charts[key] = ch
        for l in range(4):
            if l not in lods: continue
            k = cols[l]; k = k[k < len(ring)]; k = np.unique(k); n = len(k)
            if n < 3: continue
            G = ring[k]; U = (q[k] - lo) / s
            area = np.cross(G - c, np.roll(G, -1, 0) - c).sum(0) @ out
            T = np.stack([np.zeros(n - 2, int), np.arange(1, n - 1), np.arange(2, n)], 1)
            if area < 0: T = T[:, ::-1]
            self.faces[l].append((key, name, G, U, T, bone))
            if l == 0: self.occ.append(G[T])

    # ------------------------------------------------------------------ solids
    def loft(self, name, rings, mat, bone, secs=(None, 8, 4, 3), rows=(None, 4, 2, 2), caps=(1, 1), capmat=None, corners=None, dens=1.0,
             lods=(0, 1, 2, 3), uvkey=None, vlen=None, su=None, **kw):
        """rings (nv, nu, 3), open lists: closes the seam itself"""
        R = np.asarray(rings, float); nv, nu = R.shape[:2]
        # outward?
        ax = R[-1].mean(0) - R[0].mean(0); m = R[nv // 2]; cc = m.mean(0)
        turn = np.cross(m - cc, np.roll(m, -1, 0) - cc).sum(0) @ ax
        if turn < 0: R = np.roll(R[:, ::-1], 1, axis=1); corners = None if corners is None else sorted((-c) % nu for c in corners)
        P = np.concatenate([R, R[:, :1]], 1)
        per = np.linalg.norm(np.diff(P, axis=1), axis=2).mean(0); s = np.r_[0, np.cumsum(per)]; s /= s[-1]
        ln = np.linalg.norm(np.diff(P.mean(1), axis=0), axis=1); t = np.r_[0, np.cumsum(ln)]
        t = t / t[-1] if t[-1] > 1e-6 else np.linspace(0, 1, nv)
        cols = [np.arange(nu + 1)]
        for k in [q or n for q in secs[1:]]:
            if corners is not None and k == 4: c = np.unique(np.r_[0, sorted(corners)[1:], nu]) if 0 in corners else np.r_[0, sorted(corners), nu]
            else: c = np.unique(np.r_[np.round(np.arange(k) * nu / k).astype(int), nu])
            cols.append(c)
        if secs[0]: cols[0] = np.unique(np.r_[np.round(np.arange(secs[0]) * nu / secs[0]).astype(int), nu])
        rws = [pick(nv, k or nv) for k in rows]
        edge = None if corners is None else sorted(kw.pop('edge_at', None) or [s[c] for c in range(nu + 1)])
        self.grid(name, P, s, t, mat, bone, cols, rws, True, dens, edge, uvkey, lods=lods, **kw)
        kw.pop('size', None)
        if caps[0]: self.cap(name + '_a', R[0], capmat or mat, bone, cols, -(R[1].mean(0) - R[0].mean(0)), dens, uvkey and uvkey + '_a', lods, **kw)
        if caps[1]: self.cap(name + '_b', R[-1], capmat or mat, bone, cols, R[-1].mean(0) - R[-2].mean(0), dens, uvkey and uvkey + '_b', lods, **kw)

    def beam(self, name, a, b, w, h, mat='timber', bone='Body', up=(0, 0, 1), bev=None, bow=0.0, rough=1.0, nseg=None, capmat='endgrain', taper=1.0, **kw):
        """a hand-hewn squared timber: chamfered, a little uneven along its length"""
        a, b = np.asarray(a, float), np.asarray(b, float); r = rngof(self.prefix + name); d = nz(b - a); L = np.linalg.norm(b - a)
        up = np.asarray(up, float); up = up - d * (up @ d)
        if np.linalg.norm(up) < 1e-3: up = np.cross(d, [1, 0, 0]) if abs(d[0]) < .9 else np.cross(d, [0, 1, 0])
        up = nz(up); x = np.cross(up, d)
        bev = min(w, h) * 0.12 if bev is None else bev; hw, hh = w / 2, h / 2
        sec = np.array([(hw - bev, -hh), (hw, -hh + bev), (hw, hh - bev), (hw - bev, hh), (-hw + bev, hh), (-hw, hh - bev), (-hw, -hh + bev), (-hw + bev, -hh)])
        n = nseg or max(3, min(9, int(L / 0.45) + 2)); t = np.linspace(0, 1, n); amp = min(w, h) * 0.035 * rough
        jit = r.normal(0, amp, (n, 8, 2)) * 0.6; jit[[0, -1]] *= 0.5; cj = r.normal(0, amp, (n, 2)); cj[0] = cj[-1] = 0
        sag = np.sin(t * np.pi) * bow; tw = r.normal(0, .02 * rough, n)
        rings = []
        for i in range(n):
            q = (sec * (1 + (taper - 1) * t[i]) + jit[i]); c, s = np.cos(tw[i]), np.sin(tw[i]); q = q @ np.array([[c, s], [-s, c]]) + cj[i]
            rings.append(a + d * L * t[i] + x * q[:, :1] + up * (q[:, 1:] + sag[i]))
        self.loft(name, rings, mat, bone, secs=(None, 4, 4, 4), rows=(None, 3, 2, 2), corners=[0, 2, 4, 6], capmat=capmat, **kw)

    def pole(self, name, a, b, r0, r1=None, mat='pole', bone='Body', n=10, bow=0.0, nseg=None, capmat='endgrain', rough=1.0, secs=None, up=(0, 0, 1), **kw):
        a, b = np.asarray(a, float), np.asarray(b, float); r1 = r0 if r1 is None else r1; r = rngof(self.prefix + name); d = nz(b - a); L = np.linalg.norm(b - a)
        x = np.cross(d, [0, 0, 1.]) if abs(d[2]) < .9 else np.cross(d, [0, 1., 0]); x = nz(x); y = np.cross(d, x)
        m = nseg or max(3, min(8, int(L / 0.5) + 2)); t = np.linspace(0, 1, m); an = np.arange(n) * 2 * np.pi / n
        ph = r.random(3) * 6.28; rings = []
        side = x * np.cos(ph[0]) + y * np.sin(ph[0])
        for i in range(m):
            R = (r0 + (r1 - r0) * t[i]) * (1 + rough * (0.05 * np.sin(2 * an + ph[1] + 3 * t[i]) + 0.03 * np.sin(3 * an + ph[2] + 7 * t[i]) + r.normal(0, .02)))
            c = a + d * L * t[i] + side * (bow * np.sin(np.pi * t[i])) + (side * r.normal(0, r0 * .05 * rough) if 0 < i < m - 1 else 0)
            rings.append(c + x * (R * np.cos(an))[:, None] + y * (R * np.sin(an))[:, None])
        self.loft(name, rings, mat, bone, secs=secs or (None, 6, 4, 3), rows=kw.pop('rows', (None, 3, 2, 2)), capmat=capmat, **kw)

    def tube(self, name, path, rad, mat, bone='Body', n=8, secs=None, rows=None, caps=(1, 1), **kw):
        p = np.asarray(path, float); rad = np.broadcast_to(np.asarray(rad, float), len(p)); T = nz(np.gradient(p, axis=0))
        u = np.cross(T[0], [0, 0, 1.]);
        if np.linalg.norm(u) < .1: u = np.cross(T[0], [0, 1., 0])
        u = nz(u); an = np.arange(n) * 2 * np.pi / n; rings = []
        for i in range(len(p)):
            u = nz(u - T[i] * (u @ T[i])); v = np.cross(T[i], u)
            rings.append(p[i] + rad[i] * (u * np.cos(an)[:, None] + v * np.sin(an)[:, None]))
        m = len(p)
        self.loft(name, rings, mat, bone, secs=secs or (None, 5, 4, 3), rows=rows or (None, max(2, m // 2 + 1), max(2, m // 4 + 1), max(2, m // 6 + 1)), caps=caps, **kw)

    def lathe(self, name, prof, c, axis, mat, bone='Body', n=16, secs=(None, 10, 6, 4), rows=None, caps=(0, 0), corners=False, up=None, wob=0.0, **kw):
        """prof [(radius, along axis)], going along +axis (outward side = away from the axis)"""
        c = np.asarray(c, float); ax = nz(axis); x = np.cross(ax, [0, 0, 1.]) if abs(ax[2]) < .9 else np.cross(ax, [0, 1., 0]); x = nz(x); y = np.cross(ax, x)
        an = np.arange(n) * 2 * np.pi / n; p = np.asarray(prof, float); r = rngof(self.prefix + name); wb = 1 + wob * (np.sin(2 * an + r.random() * 6) * .6 + np.sin(3 * an + r.random() * 6) * .4)
        P = np.stack([c + ax * z + (x * np.cos(an)[:, None] + y * np.sin(an)[:, None]) * (rr * wb)[:, None] for rr, z in p])
        P = np.concatenate([P, P[:, :1]], 1); s = np.linspace(0, 1, n + 1)
        ln = np.hypot(*np.diff(p, axis=0).T); t = np.r_[0, np.cumsum(ln)]; t /= t[-1]
        cols = [np.arange(n + 1)] + [np.unique(np.r_[np.round(np.arange(k) * n / k).astype(int), n]) for k in [q or n for q in secs[1:]]]
        rws = [pick(len(p), k or len(p)) for k in (rows or (None, len(p), len(p), len(p)))]
        # outward test on the widest ring
        kw.setdefault('size', (2 * np.pi * p[:, 0].max() * .85, ln.sum()))
        self.grid(name, P, s, t, mat, bone, cols, rws, True, edge=list(s) if corners else None, **kw)
        for k, on in ((0, caps[0]), (-1, caps[1])):
            if on: self.cap(f'{name}_c{k}', P[k][:-1], mat, bone, cols, ax * (-1 if k == 0 else 1), **{q: v for q, v in kw.items() if q in ('dens', 'lods')})

    def sheet(self, name, P, mat, bone='Body', th=0.006, back=True, cols=None, rows=None, share=True, dens=1.0, lods=(0, 1, 2, 3), uvkey=None, rim=True, **kw):
        """cloth, hide or paper with thickness. P (nv, nu, 3): front face normal = dP/du x dP/dv"""
        P = np.asarray(P, float); nv, nu = P.shape[:2]
        N = nz(np.cross(np.gradient(P, axis=1), np.gradient(P, axis=0))); du = np.linalg.norm(np.diff(P, axis=1), axis=2).mean(0); dv = np.linalg.norm(np.diff(P, axis=0), axis=2).mean(1)
        su = np.r_[0, np.cumsum(du)]; su /= su[-1]; sv = np.r_[0, np.cumsum(dv)]; sv /= sv[-1]
        cols = cols or (None, nu // 2 + 1, max(3, nu // 5 + 1), 2); rows = rows or (None, nv // 2 + 1, max(2, nv // 4 + 1), 2)
        C = [pick(nu, k or nu) for k in cols]; R = [pick(nv, k or nv) for k in rows]; key = uvkey or self.prefix + name
        self.grid(name, P, su, sv, mat, bone, C, R, dens=dens, lods=lods, uvkey=uvkey, sheet=True, **kw)
        if back:
            Q = P - N * th
            self.grid(name + '_bk', Q, su, sv, mat, bone, C, R, dens=dens, lods=lods, uvkey=key if share else None, flip=True, sheet=True, occ=False, **kw)
            if rim:
                loop = [(0, slice(None)), (slice(None), -1), (-1, slice(None, None, -1)), (slice(None, None, -1), 0)]
                for k, (i, j) in enumerate(loop):
                    e, f = P[i, j], Q[i, j]; s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(e, axis=0), axis=1))]; s = s / max(s[-1], 1e-6)
                    # the rim borrows a sliver of the front's chart
                    lo = 0.004
                    U = {0: (s, None), 1: (None, s), 2: (s[::-1], None), 3: (None, s[::-1])}
                    fl = [0]; n = len(e); cc = np.arange(n)
                    G = np.stack([e, f]); i2 = np.arange(2 * n).reshape(2, n)
                    if k == 0: UV = np.stack([np.stack([su, 0 * su + lo], 1), np.stack([su, 0 * su], 1)])
                    if k == 1: UV = np.stack([np.stack([0 * sv + 1 - lo, sv], 1), np.stack([0 * sv + 1, sv], 1)])
                    if k == 2: UV = np.stack([np.stack([su[::-1], 0 * su + 1 - lo], 1), np.stack([su[::-1], 0 * su + 1], 1)])
                    if k == 3: UV = np.stack([np.stack([0 * sv + lo, sv[::-1]], 1), np.stack([0 * sv, sv[::-1]], 1)])
                    if self.xf is not None: G = G @ self.xf[0].T + self.xf[1]
                    a, b, c, d = i2[0, :-1], i2[0, 1:], i2[1, 1:], i2[1, :-1]
                    T = np.concatenate([np.stack([a, c, b], 1), np.stack([a, d, c], 1)])
                    if 0 in lods: self.faces[0].append((key, self.prefix + name, G.reshape(-1, 3), UV.reshape(-1, 2), T, bone))

    def disc(self, name, c, r, normal, mat, bone='Body', n=20, r_in=0.0, **kw):
        nn = nz(normal); x = np.cross(nn, [0, 0, 1.]) if abs(nn[2]) < .9 else np.cross(nn, [0, 1., 0]); x = nz(x); y = np.cross(nn, x); an = np.arange(n) * 2 * np.pi / n
        ring = np.asarray(c) + r * (x * np.cos(an)[:, None] + y * np.sin(an)[:, None])
        self.cap(name, ring, mat, bone, [np.arange(n)] + [np.unique(np.round(np.arange(k) * n / k).astype(int)) for k in (10, 6, 4)], nn, **kw)

    def lash(self, name, c, axis, r, turns=4, rr=0.013, bone='Body', cross=False, lods=(0, 1), n=12, sq=None, k=None, **kw):
        """rope wound round a joint: one bulging sleeve whose map carries the turns; sq = (half x, half y, x axis) for a square post"""
        c = np.asarray(c, float); ax = nz(axis); H = turns * rr * 2
        x = nz(np.cross(ax, [0, 0, 1.])) if abs(ax[2]) < .9 else nz(np.cross(ax, [0, 1., 0])); y = np.cross(ax, x); an = np.arange(n) * 2 * np.pi / n
        if sq is not None:
            x = nz(sq[2]); y = np.cross(ax, x); hx, hy = sq[0] + rr, sq[1] + rr; b = rr * 1.3
            q = np.array([(hx, -hy + b), (hx, hy - b), (hx - b, hy), (-hx + b, hy), (-hx, hy - b), (-hx, -hy + b), (-hx + b, -hy), (hx - b, -hy)]); 
        else: q = (r + rr) * np.stack([np.cos(an), np.sin(an)], 1)
        rs = []; k = k or max(3, min(turns * 2 + 1, 9))
        for i in range(k):
            t = i / (k - 1); g = 1 - (0.10 if i in (0, k - 1) else 0.02 * (i % 2)); rs.append(c + ax * H * (t - .5) + x * (q[:, :1] * g) + y * (q[:, 1:] * g))
        self.loft(name, rs, 'lashing', bone, secs=(None, 6, 4, 3), rows=(None, 2, 2, 2), caps=(1, 1), capmat='rope', lods=lods, turns=turns, **kw)

    def rope(self, name, path, r=0.014, bone='Body', n=6, **kw):
        kw.setdefault('rows', None); self.tube(name, path, r, 'rope', bone, n=n, secs=(None, 4, 3, 3), **kw)

    # ------------------------------------------------------------------ atlas
    def pack(self, W, H=None, pad=3, reserve=()):
        """scale all charts to fill W x W; returns pixels per metre"""
        ch = list(self.charts.values()); im = list(self.images.values())
        def attempt(s):
            it = []
            for c in ch:
                w, h = max(4, c.w * c.dens * s), max(4, c.h * c.dens * s); w, h = min(w, W - 2 * pad - 2), min(h, W - 2 * pad - 2); it.append((c, int(np.ceil(w)), int(np.ceil(h))))
            for c in im: it.append((c, int(c['px'][0]), int(c['px'][1])))
            out = []
            B = []
            for c, w, h in it:
                rot = h > w; a, b = (h, w) if rot else (w, h); B.append((b + 2 * pad, a + 2 * pad, rot, c))
            B.sort(key=lambda q: (-q[0], -q[1]))
            # skyline
            sky = [(0, 0, W)]
            for b, a, rot, c in B:
                best = None
                for i in range(len(sky)):
                    x = sky[i][0]
                    if x + a > W: break
                    y = 0; j = i; rem = a
                    while rem > 0 and j < len(sky): y = max(y, sky[j][1]); rem -= sky[j][2]; j += 1
                    if y + b <= W and (best is None or (y, x) < best[:2]): best = (y, x, i)
                if best is None: return None
                y, x, i = best; new = (x, y + b, a); k = []
                for (sx, sy, sw) in sky:
                    if sx + sw <= x or sx >= x + a: k.append((sx, sy, sw)); continue
                    if sx < x: k.append((sx, sy, x - sx))
                    if sx + sw > x + a: k.append((x + a, sy, sx + sw - x - a))
                k.append(new); k.sort(); m = [k[0]]
                for q in k[1:]:
                    if q[1] == m[-1][1]: m[-1] = (m[-1][0], q[1], m[-1][2] + q[2])
                    else: m.append(q)
                sky = m; out.append((c, x + pad, y + pad, a - 2 * pad, b - 2 * pad, rot))
            return out
        lo, hi = 20.0, 3000.0
        for _ in range(16):
            mid = (lo * hi) ** .5
            if attempt(mid): lo = mid
            else: hi = mid
        for c, x, y, w, h, rot in attempt(lo):
            if isinstance(c, dict): c['rect'], c['rot'] = (x, y, w, h), rot
            else: c.rect, c.rot = (x, y, w, h), rot
        self.W, self.ppm, self.pad = W, lo, pad
        return lo

    def uv(self, key, U):
        c = self.charts[key]; x, y, w, h = c.rect; s, t = U[:, 0], U[:, 1]
        # pixel centres: the map's outer texels sit on the chart border
        a, b = (t, s) if c.rot else (s, t)
        return np.stack([(x + a * w) / self.W, (y + b * h) / self.W], 1)

    # ------------------------------------------------------------------ meshes
    def mesh(self, l, names, crease=None):
        """one skinned mesh for detail level l: P, N, T, U, J, W, I in glTF space"""
        crease = crease or (48., 66., 75., 75.)[l]
        Ps, Us, Fs, Ws, Gs = [], [], [], [], []; off = 0; ni = {n: i for i, n in enumerate(names)}
        gid = {}
        for key, name, P, U, T, bone in self.faces[l]:
            w = np.zeros((len(P), len(names)))
            if callable(bone):
                for b, v in bone(P).items(): w[:, ni[b]] = v
            else: w[:, ni[bone]] = 1
            base = name.split('_a')[0].split('_b')[0]; g = gid.setdefault(name.removesuffix('_a').removesuffix('_b'), len(gid))
            Ps.append(P); Us.append(self.uv(key, U)); Fs.append(T + off); Ws.append(w); Gs.append(np.full(len(P), g)); off += len(P)
        P, U, F, W, G = np.concatenate(Ps), np.concatenate(Us), np.concatenate(Fs), np.concatenate(Ws), np.concatenate(Gs)
        a, b, c = P[F[:, 0]], P[F[:, 1]], P[F[:, 2]]; fn = np.cross(b - a, c - a); ok = np.linalg.norm(fn, axis=1) > 1e-10; F, fn = F[ok], fn[ok]
        out = [finish(P, U, F, W, G, crease)]
        for r in self.raw[l]:
            uv = r['U'](self) if callable(r['U']) else r['U']
            w = np.zeros((len(r['P']), len(names)))
            for b, v in r['W'].items(): w[:, ni[b]] += v
            out.append(finish(r['P'], uv, r['F'], w, np.zeros(len(r['P']), int), 75.0))
        m = {k: [] for k in 'PNTUW'}; I = []; o = 0
        for q in out:
            for k in 'PNTUW': m[k].append(q[k])
            I.append(q['I'] + o); o += len(q['P'])
        m = {k: np.concatenate(v) for k, v in m.items()}; m['I'] = np.concatenate(I)
        R = np.array([[1, 0, 0], [0, 0, 1], [0, -1, 0.]])          # (x, y, z) -> (x, z, -y)
        m['P'] = m['P'] @ R.T; m['N'] = m['N'] @ R.T; m['T'][:, :3] = m['T'][:, :3] @ R.T
        J = np.argsort(-m['W'], 1)[:, :4]; w = np.take_along_axis(m['W'], J, 1); w[w < .01] = 0; w /= w.sum(1, keepdims=True)
        m['J'], m['W'] = np.where(w > 0, J, 0), w
        return m


def finish(P, U, F, W, G, crease):
    a, b, c = P[F[:, 0]], P[F[:, 1]], P[F[:, 2]]; fn = np.cross(b - a, c - a); L = np.linalg.norm(fn, axis=1); k = L > 1e-11; F, fn, L = F[k], fn[k], L[k]; un = fn / L[:, None]
    _, weld = np.unique(np.c_[np.round(P * 20000), G], axis=0, return_inverse=True); weld = weld.ravel()
    cw = weld[F].ravel(); cf = np.repeat(np.arange(len(F)), 3); o = np.argsort(cw, kind='stable'); cw_s = cw[o]
    st = np.r_[0, np.nonzero(np.diff(cw_s))[0] + 1]; cnt = np.diff(np.r_[st, len(cw_s)])
    A, B = [], []
    for n in np.unique(cnt):
        s = st[cnt == n]; idx = o[s[:, None] + np.arange(n)]          # corners per welded vertex
        A.append(np.repeat(idx, n, 1).ravel()); B.append(np.tile(idx, (1, n)).ravel())
    A, B = np.concatenate(A), np.concatenate(B)
    m = (un[cf[A]] * un[cf[B]]).sum(1) > np.cos(np.radians(crease)); N = np.zeros((len(cw), 3)); np.add.at(N, A[m], fn[cf[B[m]]]); N = nz(N)
    ci = F.ravel(); _, first, inv = np.unique(np.c_[ci, np.round(N * 200)], axis=0, return_index=True, return_inverse=True); inv = inv.ravel()
    vi = ci[first]; P2, U2, N2, W2 = P[vi], U[vi], N[first], W[vi]; I = inv.reshape(-1, 3)
    # tangents: +u across the image, green up
    e1, e2 = P2[I[:, 1]] - P2[I[:, 0]], P2[I[:, 2]] - P2[I[:, 0]]; d1, d2 = U2[I[:, 1]] - U2[I[:, 0]], U2[I[:, 2]] - U2[I[:, 0]]
    det = d1[:, 0] * d2[:, 1] - d1[:, 1] * d2[:, 0]; r = np.where(np.abs(det) > 1e-14, 1 / np.where(det == 0, 1, det), 0)[:, None]
    t = (e1 * d2[:, 1:] - e2 * d1[:, 1:]) * r; bt = (e2 * d1[:, :1] - e1 * d2[:, :1]) * r
    t, bt = nz(t), nz(bt); T = np.zeros_like(P2); Bt = np.zeros_like(P2)
    for q in range(3): np.add.at(T, I[:, q], t); np.add.at(Bt, I[:, q], bt)
    T = T - N2 * (T * N2).sum(1, keepdims=True); bad = np.linalg.norm(T, axis=1) < 1e-6
    alt = np.where(np.abs(N2[:, :1]) < .9, [[1., 0, 0]], [[0, 1., 0]]); T[bad] = np.cross(N2, alt)[bad]; T = nz(T)
    w = np.where((np.cross(N2, T) * -Bt).sum(1) < 0, -1.0, 1.0)
    return dict(P=P2, N=N2, T=np.c_[T, w], U=U2, W=W2, I=I)
