"""Small closed-solid mesh builder + glb writer for the demo buildings (Y-up, metres).

Every add_solid() call takes one closed solid: it is checked (every edge shared by exactly two
triangles running in opposite directions, positive volume = faces point outward) and its winding is
flipped if it came out inside-out. A solid that is open raises, so no one-sided sheet can slip in.
"""
import json, os, struct
import numpy as np

TEXDIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "textures")

# metres of surface covered by one texture repeat
TILE = {"thatch": 3.0, "plaster": 2.0, "wood_frame": 1.0, "planks": 1.2, "stone": 1.2, "wood_grey": 1.0,
        "iron": 0.5, "linen": 0.4, "straw": 0.7, "bamboo": 0.8, "banner": 1.0, "tiles": 2.0, "plaster_white": 2.0, "rope": 0.4, "gilt": 0.5, "lacquer": 0.6, "rust": 0.5, "hat": 0.4, "feather": 1.0, "char": 1.0, "soot_plaster": 2.0, "burnt_thatch": 3.0, "ash": 2.0, "char_ember": 1.0, "ash_ember": 2.0, "mud": 0.5, "ishigaki": 14.0, "wood_fresh": 0.8}


def rotx(a):
    c, s = np.cos(a), np.sin(a); m = np.eye(4); m[1:3, 1:3] = [[c, -s], [s, c]]; return m
def roty(a):
    c, s = np.cos(a), np.sin(a); m = np.eye(4); m[0, 0] = c; m[0, 2] = s; m[2, 0] = -s; m[2, 2] = c; return m
def rotz(a):
    c, s = np.cos(a), np.sin(a); m = np.eye(4); m[0:2, 0:2] = [[c, -s], [s, c]]; return m
def trans(x, y, z):
    m = np.eye(4); m[:3, 3] = [x, y, z]; return m
def scale3(x, y=None, z=None):
    return np.diag([x, x if y is None else y, x if z is None else z, 1.0])


class _At:
    def __init__(self, S, M): self.S, self.M = S, M
    def __enter__(self):
        self.old = self.S.xf; self.S.xf = self.S.xf @ self.M; return self.S
    def __exit__(self, *a): self.S.xf = self.old


def unit(v):
    v = np.asarray(v, float)
    return v / np.linalg.norm(v, axis=-1, keepdims=True)


def calc_tangents(P, F, N, UV):
    e1 = P[F[:, 1]] - P[F[:, 0]]
    e2 = P[F[:, 2]] - P[F[:, 0]]
    du1 = UV[F[:, 1], 0] - UV[F[:, 0], 0]; dv1 = UV[F[:, 1], 1] - UV[F[:, 0], 1]
    du2 = UV[F[:, 2], 0] - UV[F[:, 0], 0]; dv2 = UV[F[:, 2], 1] - UV[F[:, 0], 1]
    d = du1 * dv2 - du2 * dv1
    d = np.where(np.abs(d) < 1e-12, 1e-12, d)
    t = (e1 * dv2[:, None] - e2 * dv1[:, None]) / d[:, None]
    b = (e2 * du1[:, None] - e1 * du2[:, None]) / d[:, None]
    T = np.zeros_like(P); B = np.zeros_like(P)
    for k in range(3):
        np.add.at(T, F[:, k], t); np.add.at(B, F[:, k], b)
    T = T - N * (T * N).sum(-1, keepdims=True)
    T = unit(T + 1e-12)
    # glTF: bitangent = cross(n, t) * w points toward decreasing v (image up)
    w = np.where((np.cross(N, T) * (-B)).sum(-1) >= 0, 1.0, -1.0)
    return np.concatenate([T, w[:, None]], 1)


def _ear_clip(poly):
    """Triangulate a simple 2D polygon (list of (x, y)); returns index triples."""
    P = np.asarray(poly, float); idx = list(range(len(P)))
    area = sum(P[i, 0] * P[(i + 1) % len(P), 1] - P[(i + 1) % len(P), 0] * P[i, 1] for i in range(len(P)))
    if area < 0: idx.reverse()
    out = []
    def inside(p, a, b, c):
        def s(p1, p2, p3): return (p1[0] - p3[0]) * (p2[1] - p3[1]) - (p2[0] - p3[0]) * (p1[1] - p3[1])
        d1, d2, d3 = s(p, a, b), s(p, b, c), s(p, c, a)
        return not ((d1 < 0 or d2 < 0 or d3 < 0) and (d1 > 0 or d2 > 0 or d3 > 0))
    guard = 0
    while len(idx) > 3 and guard < 10000:
        guard += 1
        for k in range(len(idx)):
            a, b, c = idx[k - 1], idx[k], idx[(k + 1) % len(idx)]
            cr = (P[b, 0] - P[a, 0]) * (P[c, 1] - P[a, 1]) - (P[b, 1] - P[a, 1]) * (P[c, 0] - P[a, 0])
            if cr <= 1e-12: continue
            if any(inside(P[m], P[a], P[b], P[c]) for m in idx if m not in (a, b, c)): continue
            out.append((a, b, c)); idx.pop(k); break
        else:
            break
    if len(idx) == 3: out.append(tuple(idx))
    return out


class Scene:
    texuri = "textures/"

    def __init__(self, name):
        self.name = name
        self.xf = np.eye(4)
        self.mats = {}  # material -> dict of arrays
        self.solids = []
        self.tris = 0

    # ---- checking ----
    @staticmethod
    def check(P, F, label):
        tri = P[F]
        keys = np.round(tri.reshape(-1, 3) / 1e-4).astype(np.int64)
        uniq, inv = np.unique(keys, axis=0, return_inverse=True)
        ids = inv.reshape(-1, 3)
        ok = (ids[:, 0] != ids[:, 1]) & (ids[:, 1] != ids[:, 2]) & (ids[:, 0] != ids[:, 2])
        ids = ids[ok]
        n = len(uniq)
        e = np.concatenate([ids[:, [0, 1]], ids[:, [1, 2]], ids[:, [2, 0]]])
        code = e[:, 0] * n + e[:, 1]
        rcode = e[:, 1] * n + e[:, 0]
        u, c = np.unique(code, return_counts=True)
        dup = int((c > 1).sum())
        missing = int((~np.isin(code, rcode)).sum())
        vol = float((np.einsum("ij,ij->i", tri[:, 0], np.cross(tri[:, 1], tri[:, 2])).sum()) / 6.0)
        if dup or missing:
            raise ValueError(f"solid '{label}' is not closed: {missing} unmatched edges, {dup} doubled edges")
        return vol

    def add_solid(self, mat, P, F, N, UV, T=None, label=""):
        P = np.asarray(P, np.float64); F = np.asarray(F, np.int64)
        N = np.asarray(N, np.float64); UV = np.asarray(UV, np.float64)
        if not np.allclose(self.xf, np.eye(4)):
            R = self.xf[:3, :3]; P = P @ R.T + self.xf[:3, 3]; N = unit(N @ R.T)
            if T is not None:
                T = np.concatenate([unit(T[:, :3] @ R.T), T[:, 3:]], 1)
        a = P[F]; ar = np.linalg.norm(np.cross(a[:, 1] - a[:, 0], a[:, 2] - a[:, 0]), axis=1)
        F = F[ar > 1e-12]
        vol = self.check(P, F, label or mat)
        if vol < 0:
            F = F[:, [0, 2, 1]]
            vol = -vol
        if vol < 1e-9:
            raise ValueError(f"solid '{label}' has no volume")
        if T is None:
            T = calc_tangents(P, F, N, UV)
        d = self.mats.setdefault(mat, {"P": [], "N": [], "UV": [], "T": [], "F": [], "n": 0})
        d["P"].append(P); d["N"].append(N); d["UV"].append(UV); d["T"].append(T)
        d["F"].append(F + d["n"]); d["n"] += len(P)
        self.tris += len(F)
        self.solids.append((label or mat, len(F), vol))

    # ---- primitives ----
    def box(self, mat, center, half, axes=None, grain=(1, 0, 0), jitter=0.0, seed=0, uvoff=None, tile=None, label="box"):
        """Oriented box. half = (hx,hy,hz) along axes (rows, default world). grain = world dir texture u follows."""
        c = np.asarray(center, float); h = np.asarray(half, float)
        A = np.eye(3) if axes is None else np.asarray(axes, float)
        tile = tile or TILE[mat]
        g = unit(grain)
        rng = np.random.default_rng(abs(int(seed)))
        off = rng.random(2) * 8 if uvoff is None else uvoff
        P = []; N = []; UV = []; F = []
        for ai in range(3):
            for sgn in (1, -1):
                n = A[ai] * sgn
                o1, o2 = [k for k in range(3) if k != ai]
                a, b = A[o1], A[o2]
                if np.cross(a, b) @ n < 0:
                    b = -b; hb = h[o2]; ha = h[o1]; tt = (o1, o2)
                else:
                    hb = h[o2]; ha = h[o1]
                # choose which of a,b follows the grain
                ua, ub = (a, b) if abs(a @ g) >= abs(b @ g) else (b, a)
                base = c + n * h[ai]
                q = [base - a * ha - b * hb, base + a * ha - b * hb, base + a * ha + b * hb, base - a * ha + b * hb]
                for p in q:
                    P.append(p); N.append(n)
                    UV.append([(p @ ua) / tile + off[0], (p @ ub) / tile + off[1]])
                k = len(P) - 4
                F += [[k, k + 1, k + 2], [k, k + 2, k + 3]]
        self.add_solid(mat, P, F, N, UV, label=label)

    def tube(self, mat, p0, p1, radii, seg=10, up=(0, 1, 0), cap=True, rings=None, grain_along=True, tile=None, label="tube"):
        """Round/elliptical tube from p0 to p1. radii: float, (r0,r1) or array of (ru, rs) per ring (ring count from `rings`).
        rings: number of cross-sections (default 2 or len(radii))."""
        p0 = np.asarray(p0, float); p1 = np.asarray(p1, float)
        L = np.linalg.norm(p1 - p0); a = (p1 - p0) / L
        up = np.asarray(up, float)
        u = up - a * (up @ a)
        if np.linalg.norm(u) < 1e-6:
            u = np.array([1.0, 0, 0]) - a * a[0]
        u = unit(u); s = np.cross(a, u)
        if np.isscalar(radii): radii = [(radii, radii), (radii, radii)]
        radii = [r if hasattr(r, "__len__") else (r, r) for r in radii]
        nr = rings or len(radii)
        if len(radii) != nr:
            ts = np.linspace(0, 1, len(radii)); tn = np.linspace(0, 1, nr)
            ru = np.interp(tn, ts, [r[0] for r in radii]); rs = np.interp(tn, ts, [r[1] for r in radii])
        else:
            ru = np.array([r[0] for r in radii], float); rs = np.array([r[1] for r in radii], float)
        tile = tile or TILE[mat]
        th = np.linspace(0, 2 * np.pi, seg + 1)
        P = []; N = []; UV = []; F = []
        dr = np.gradient(np.maximum(ru, rs), np.linspace(0, L, nr))
        circ = 2 * np.pi * float(np.mean(np.maximum(ru, rs)))
        for i in range(nr):
            t = i / (nr - 1)
            c = p0 + a * (L * t)
            for j, tj in enumerate(th):
                ct, st = np.cos(tj), np.sin(tj)
                p = c + u * (ru[i] * ct) + s * (rs[i] * st)
                nx = u * (ct / max(ru[i], 1e-6)) + s * (st / max(rs[i], 1e-6))
                nn = unit(unit(nx) - a * dr[i])
                P.append(p); N.append(nn)
                uu = (tj / (2 * np.pi)) * circ / tile; vv = (L * t) / tile
                UV.append([vv, uu] if grain_along else [uu, vv])
        W = seg + 1
        for i in range(nr - 1):
            for j in range(seg):
                k = i * W + j
                F += [[k, k + 1, k + W], [k + 1, k + W + 1, k + W]]
        if cap:
            for end, (i, nrm) in enumerate(((0, -a), (nr - 1, a))):
                cen = p0 + a * (L * (i / (nr - 1)))
                base = len(P)
                P.append(cen); N.append(nrm); UV.append([0.5, 0.5])
                for tj in th[:-1]:
                    p = cen + u * (ru[i] * np.cos(tj)) + s * (rs[i] * np.sin(tj))
                    P.append(p); N.append(nrm); UV.append([0.5 + (p - cen) @ u / tile, 0.5 + (p - cen) @ s / tile])
                m = seg
                for j in range(m):
                    f = [base, base + 1 + j, base + 1 + (j + 1) % m]
                    F.append(f[::-1] if end == 0 else f)
        # seam welding for validation handled by position keys; side vertices duplicate at the seam
        self.add_solid(mat, P, F, N, UV, label=label)

    def rbox(self, mat, center, half, r=0.05, axes=None, grain=(1, 0, 0), seed=0, tile=None, label="rbox"):
        """Rounded box: flat faces with a smooth-normal bevel of radius r (no poles)."""
        c = np.asarray(center, float); h = np.asarray(half, float)
        A = np.eye(3) if axes is None else np.asarray(axes, float)
        tile = tile or TILE[mat]
        g = unit(grain); rng = np.random.default_rng(abs(int(seed))); off = rng.random(2) * 8
        inner = h - r
        fr = inner / h
        P = []; N = []; UV = []; F = []
        for ai in range(3):
            for sgn in (1, -1):
                o1, o2 = [k for k in range(3) if k != ai]
                nvec = A[ai] * sgn
                a, b = A[o1], A[o2]
                if np.cross(a, b) @ nvec < 0:
                    b = -b
                ua, ub = (a, b) if abs(a @ g) >= abs(b @ g) else (b, a)
                v1 = np.array([-1, -fr[o1], 0, fr[o1], 1]); v2 = np.array([-1, -fr[o2], 0, fr[o2], 1])
                base = len(P)
                for va in v1:
                    for vb in v2:
                        pa = np.clip(va * h[o1], -inner[o1], inner[o1]); pb = np.clip(vb * h[o2], -inner[o2], inner[o2])
                        ea = np.sign(va) * max(0.0, abs(va) * h[o1] - inner[o1]) / r
                        eb = np.sign(vb) * max(0.0, abs(vb) * h[o2] - inner[o2]) / r
                        d = nvec + a * ea + b * eb
                        d = d / np.linalg.norm(d)
                        p = c + nvec * inner[ai] + a * pa + b * pb + d * r
                        P.append(p); N.append(d)
                        UV.append([(p @ ua) / tile + off[0], (p @ ub) / tile + off[1]])
                for i in range(4):
                    for j in range(4):
                        k = base + i * 5 + j
                        F += [[k, k + 1, k + 5], [k + 1, k + 6, k + 5]]
        self.add_solid(mat, P, F, N, UV, label=label)

    def sheet(self, mat, surf, nu, nv, thick, label="sheet", flip=False, uvfn=None):
        """Thin cloth as a closed solid. surf(u, v) -> (nu+1, nv+1, 3) positions of the mid surface for u,v in [0,1]
        (arrays). UV maps the whole texture 1:1 (u right, v down). Both faces, edges and corners are closed."""
        us = np.linspace(0, 1, nu + 1); vs = np.linspace(0, 1, nv + 1)
        U, V = np.meshgrid(us, vs, indexing="ij")
        M = np.asarray(surf(U, V), float)
        du = np.gradient(M, us, axis=0); dv = np.gradient(M, vs, axis=1)
        n = unit(np.cross(du, dv))
        if flip: n = -n
        h = thick / 2
        front = M + n * h; back = M - n * h
        P = []; N = []; UV = []; F = []
        uv = np.stack([U, V], -1) if uvfn is None else np.asarray(uvfn(U, V), float)
        def grid(pos, nrm, uvs, rev):
            b = sum(len(x) for x in P)
            P.append(pos.reshape(-1, 3)); N.append(nrm.reshape(-1, 3)); UV.append(uvs.reshape(-1, 2))
            idx = (np.arange((nu + 1) * (nv + 1)).reshape(nu + 1, nv + 1)) + b
            a, bb, c, d = idx[:-1, :-1], idx[1:, :-1], idx[1:, 1:], idx[:-1, 1:]
            t = np.concatenate([np.stack([a, bb, c], -1).reshape(-1, 3), np.stack([a, c, d], -1).reshape(-1, 3)])
            F.append(t[:, ::-1] if rev else t)
        grid(front, n, uv, False)
        grid(back, -n, uv, True)
        # edges
        for edge in ("u0", "u1", "v0", "v1"):
            if edge == "u0": f, b2, uu = front[0], back[0], uv[0]; en = -unit(du[0])
            elif edge == "u1": f, b2, uu = front[-1], back[-1], uv[-1]; en = unit(du[-1])
            elif edge == "v0": f, b2, uu = front[:, 0], back[:, 0], uv[:, 0]; en = -unit(dv[:, 0])
            else: f, b2, uu = front[:, -1], back[:, -1], uv[:, -1]; en = unit(dv[:, -1])
            k = len(f); b = sum(len(x) for x in P)
            P.append(np.concatenate([f, b2])); N.append(np.concatenate([en, en])); UV.append(np.concatenate([uu, uu]))
            i = np.arange(k - 1)
            t = np.concatenate([np.stack([i, i + 1, i + k], -1), np.stack([i + 1, i + 1 + k, i + k], -1)]) + b
            F.append(t[:, ::-1] if edge in ("v0", "u1") else t)
        self.add_solid(mat, np.concatenate(P), np.concatenate(F), np.concatenate(N), np.concatenate(UV), label=label)

    def prism(self, mat, poly_yz, x0, x1, tile=None, label="prism"):
        """Convex polygon given as (y, z) points, extruded along x from x0 to x1 (flat shaded)."""
        tile = tile or TILE[mat]
        pts = np.asarray(poly_yz, float); n = len(pts)
        # make the polygon counter-clockwise in (z, y) so the extrusion has consistent winding
        P = []; N = []; UV = []; F = []
        for x, nx in ((x0, -1.0), (x1, 1.0)):
            b = len(P)
            for y, z in pts:
                P.append([x, y, z]); N.append([nx, 0, 0]); UV.append([z / tile, y / tile])
            for i in range(1, n - 1):
                F.append([b, b + i, b + i + 1] if nx > 0 else [b, b + i + 1, b + i])
        for i in range(n):
            j = (i + 1) % n
            (y0, z0), (y1, z1) = pts[i], pts[j]
            e = np.array([0, y1 - y0, z1 - z0]); nn = unit(np.cross(e, [1, 0, 0]))
            b = len(P)
            for (x, y, z) in ((x0, y0, z0), (x1, y0, z0), (x1, y1, z1), (x0, y1, z1)):
                P.append([x, y, z]); N.append(nn); UV.append([(x + z) / tile, y / tile])
            F += [[b, b + 2, b + 1], [b, b + 3, b + 2]]
        self.add_solid(mat, P, F, N, UV, label=label)

    def torus(self, mat, center, axis, R, r, seg=32, rseg=8, tile=None, label="torus"):
        c = np.asarray(center, float); a = unit(axis)
        u = unit(np.cross(a, [0, 1, 0]) if abs(a[1]) < 0.9 else np.cross(a, [1, 0, 0])); s = np.cross(a, u)
        tile = tile or TILE[mat]
        P = []; N = []; UV = []; F = []
        for i in range(seg + 1):
            th = 2 * np.pi * i / seg
            ring = u * np.cos(th) + s * np.sin(th)
            for j in range(rseg + 1):
                ph = 2 * np.pi * j / rseg
                nn = ring * np.cos(ph) + a * np.sin(ph)
                P.append(c + ring * R + nn * r); N.append(nn)
                UV.append([th * R / tile, ph * r / tile])
        W = rseg + 1
        for i in range(seg):
            for j in range(rseg):
                k = i * W + j
                F += [[k, k + 1, k + W], [k + 1, k + W + 1, k + W]]
        self.add_solid(mat, P, F, N, UV, label=label)

    def at(self, M):
        """with S.at(trans(...) @ roty(...)): everything added inside is placed by M."""
        return _At(self, M)

    # ---- generic indexed mesh with automatic smoothing and box UVs ----
    def mesh_solid(self, mat, P, F, UV=None, smooth_deg=40, tile=None, label="mesh", T=None):
        P = np.asarray(P, float); F = np.asarray(F, int)
        tile = tile or TILE.get(mat, 1.0)
        fa, fb, fc = P[F[:, 0]], P[F[:, 1]], P[F[:, 2]]
        fn = np.cross(fb - fa, fc - fa); area = np.linalg.norm(fn, axis=1); fn = fn / np.maximum(area, 1e-20)[:, None]
        # orient outward by volume sign (so normals are right even if the mesh was wound inside out)
        vol = np.einsum("ij,ij->i", fa, np.cross(fb, fc)).sum() / 6
        if vol < 0:
            F = F[:, [0, 2, 1]]; fn = -fn
        keys = np.round(P / 1e-6).astype(np.int64)
        _, wid = np.unique(keys, axis=0, return_inverse=True)
        wid = wid.reshape(-1)
        nF = len(F)
        corner_v = F.reshape(-1); corner_w = wid[corner_v]; corner_f = np.repeat(np.arange(nF), 3)
        order = np.argsort(corner_w, kind="stable"); cw = corner_w[order]
        bounds = np.flatnonzero(np.diff(cw)) + 1; groups = np.split(order, bounds)
        cos_t = np.cos(np.radians(smooth_deg))
        N = np.zeros((nF * 3, 3))
        w_area = area
        for g in groups:
            fs = corner_f[g]; n = fn[fs]
            sim = n @ n.T >= cos_t
            acc = (sim * w_area[fs][None, :]) @ n
            N[g] = acc / np.maximum(np.linalg.norm(acc, axis=1, keepdims=True), 1e-20)
        Pc = P[corner_v]
        if UV is None:  # box projection per face
            ax = np.argmax(np.abs(fn), axis=1)
            Pf = Pc.reshape(-1, 3, 3)
            uvf = np.zeros((nF, 3, 2))
            for a, (i, j) in enumerate(((1, 2), (0, 2), (0, 1))):
                m = ax == a
                uvf[m, :, 0] = Pf[m][:, :, i] / tile; uvf[m, :, 1] = Pf[m][:, :, j] / tile
            UVc = uvf.reshape(-1, 2)
        else:
            UVc = np.asarray(UV, float)[corner_v]
        Fc = np.arange(nF * 3).reshape(-1, 3)
        self.add_solid(mat, Pc, Fc, N, UVc, T, label=label)

    def lathe(self, mat, profile, seg=48, arc=None, smooth_deg=50, tile=None, label="lathe", u_scale=None):
        """Revolve a closed (r, y) polygon about the Y axis. arc=(a0,a1) revolves part of the way and caps the ends."""
        tile = tile or TILE.get(mat, 1.0)
        prof = np.asarray(profile, float); n = len(prof)
        full = arc is None
        a0, a1 = (0.0, 2 * np.pi) if full else arc
        cols = seg + 1
        ang = np.linspace(a0, a1, cols)
        P = np.zeros((cols * n, 3)); UV = np.zeros((cols * n, 2))
        seglen = np.r_[0, np.cumsum(np.linalg.norm(np.diff(prof, axis=0), axis=1))]
        for k, a in enumerate(ang):
            P[k * n:(k + 1) * n] = np.stack([prof[:, 0] * np.cos(a), prof[:, 1], prof[:, 0] * np.sin(a)], -1)
            circ = (u_scale or np.mean(prof[:, 0]) * abs(a1 - a0))
            UV[k * n:(k + 1) * n] = np.stack([np.full(n, (a - a0) / (a1 - a0) * circ / tile), seglen / tile], -1)
        F = []
        for k in range(seg):
            for i in range(n):
                j = (i + 1) % n
                a, b, c, d = k * n + i, k * n + j, (k + 1) * n + j, (k + 1) * n + i
                F += [[a, b, c], [a, c, d]]
        if not full:
            tri = _ear_clip(prof)
            area = sum(prof[i, 0] * prof[(i + 1) % n, 1] - prof[(i + 1) % n, 0] * prof[i, 1] for i in range(n))
            for t in tri:
                if area >= 0:
                    F.append([t[0], t[2], t[1]]); F.append([seg * n + t[0], seg * n + t[1], seg * n + t[2]])
                else:
                    F.append([t[0], t[1], t[2]]); F.append([seg * n + t[0], seg * n + t[2], seg * n + t[1]])
        self.mesh_solid(mat, P, np.array(F), UV, smooth_deg=smooth_deg, tile=tile, label=label)

    def loft(self, mat, sections, cap=True, smooth_deg=40, tile=None, label="loft", closed=True):
        """sections: (K, n, 3) rings with the same vertex count, e.g. a blade or arrow head. Capped at both ends."""
        sec = np.asarray(sections, float); K, n, _ = sec.shape
        tile = tile or TILE.get(mat, 1.0)
        P = sec.reshape(-1, 3)
        # u around the ring, v along the length
        along = np.r_[0, np.cumsum(np.linalg.norm(np.diff(sec.mean(1), axis=0), axis=1))]
        ring = np.zeros((K, n))
        for k in range(K):
            r = np.linalg.norm(np.diff(np.vstack([sec[k], sec[k][:1]]), axis=0), axis=1)
            ring[k] = np.r_[0, np.cumsum(r)[:-1]]
        UV = np.stack([ring / tile, np.repeat(along[:, None], n, 1) / tile], -1).reshape(-1, 2)
        F = []
        for k in range(K - 1):
            for i in range(n):
                j = (i + 1) % n
                a, b, c, d = k * n + i, k * n + j, (k + 1) * n + j, (k + 1) * n + i
                F += [[a, b, c], [a, c, d]]
        if cap:
            for k, flip in ((0, True), (K - 1, False)):
                cen = len(P); P = np.vstack([P, sec[k].mean(0)]); UV = np.vstack([UV, [0, 0]])
                for i in range(n):
                    j = (i + 1) % n
                    F.append([cen, k * n + j, k * n + i] if flip else [cen, k * n + i, k * n + j])
        self.mesh_solid(mat, P, np.array(F), UV, smooth_deg=smooth_deg, tile=tile, label=label)


    # ---- output ----
    def write(self, path, textures=None, embed=None):
        """textures: {material: texture base name}. Writes a glb with embedded images."""
        textures = textures or {m: m for m in self.mats}
        embed = bool(os.environ.get("EMBED")) if embed is None else embed
        bin_chunks = []; views = []; accs = []; images = []; img_index = {}; tex = []; mats = []; prims = []
        off = 0

        def add_bytes(b, target=None):
            nonlocal off
            pad = (-off) % 4
            if pad: bin_chunks.append(b"\0" * pad); off += pad
            views.append({"buffer": 0, "byteOffset": off, "byteLength": len(b), **({"target": target} if target else {})})
            bin_chunks.append(bytes(b)); off += len(b)
            return len(views) - 1

        def image(fn):
            if fn not in img_index:
                mime = "image/jpeg" if fn.endswith("jpg") else "image/png"
                if embed:
                    images.append({"bufferView": add_bytes(open(os.path.join(TEXDIR, fn), "rb").read()), "mimeType": mime, "name": fn})
                else:  # standard glTF external reference, relative to the glb (models/ -> ../textures/)
                    images.append({"uri": self.texuri + fn, "mimeType": mime, "name": fn})
                img_index[fn] = len(images) - 1
                tex.append({"source": img_index[fn], "sampler": 0})
            return img_index[fn]

        for name, d in self.mats.items():
            base = textures[name]
            ba, bn, bo = base if isinstance(base, tuple) else (base, base, base)
            ia = image(ba + "_albedo.jpg"); inn = image(bn + "_normal.jpg"); io = image(bo + "_orm.jpg")
            emi = ba + "_emissive.jpg"
            extra = {}
            if os.path.exists(os.path.join(TEXDIR, emi)):
                extra = {"emissiveTexture": {"index": image(emi)}, "emissiveFactor": [1.0, 1.0, 1.0]}
            mats.append({**extra, "name": name, "doubleSided": False,
                         "pbrMetallicRoughness": {"baseColorTexture": {"index": ia}, "metallicFactor": 1.0, "roughnessFactor": 1.0,
                                                  "metallicRoughnessTexture": {"index": io}},
                         "normalTexture": {"index": inn}, "occlusionTexture": {"index": io}})
            P = np.concatenate(d["P"]).astype(np.float32); N = np.concatenate(d["N"]).astype(np.float32)
            UV = np.concatenate(d["UV"]).astype(np.float32); T = np.concatenate(d["T"]).astype(np.float32)
            F = np.concatenate(d["F"]).astype(np.uint32)
            attrs = {}
            for key, arr, typ in (("POSITION", P, "VEC3"), ("NORMAL", N, "VEC3"), ("TANGENT", T, "VEC4"), ("TEXCOORD_0", UV, "VEC2")):
                bv = add_bytes(arr.tobytes(), 34962)
                acc = {"bufferView": bv, "componentType": 5126, "count": len(arr), "type": typ}
                if key == "POSITION":
                    acc["min"] = P.min(0).tolist(); acc["max"] = P.max(0).tolist()
                accs.append(acc); attrs[key] = len(accs) - 1
            bv = add_bytes(F.tobytes(), 34963)
            accs.append({"bufferView": bv, "componentType": 5125, "count": int(F.size), "type": "SCALAR"})
            prims.append({"attributes": attrs, "indices": len(accs) - 1, "material": len(mats) - 1, "mode": 4})
        gltf = {"asset": {"version": "2.0", "generator": "grubcraft demo-hd glb_lib"},
                "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0, "name": self.name}],
                "meshes": [{"name": self.name, "primitives": prims}], "materials": mats, "textures": tex, "images": images,
                "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}],
                "accessors": accs, "bufferViews": views, "buffers": [{"byteLength": off}]}
        js = json.dumps(gltf, separators=(",", ":")).encode()
        js += b" " * ((-len(js)) % 4)
        binb = b"".join(bin_chunks); binb += b"\0" * ((-len(binb)) % 4)
        total = 12 + 8 + len(js) + 8 + len(binb)
        with open(path, "wb") as f:
            f.write(struct.pack("<III", 0x46546C67, 2, total))
            f.write(struct.pack("<II", len(js), 0x4E4F534A)); f.write(js)
            f.write(struct.pack("<II", len(binb), 0x004E4942)); f.write(binb)
        return total

    def min_y(self):
        """Lowest vertex of everything added so far (after any S.at transforms)."""
        return min(float(np.concatenate(d['P'])[:, 1].min()) for d in self.mats.values() if d['P'])

    def report(self):
        return {"triangles": self.tris, "solids": len(self.solids),
                "volume_m3": round(sum(v for _, _, v in self.solids), 2)}


def smooth_noise(shape_xy, freq, seed, n=64):
    """Smooth random field sampled at points (arrays X,Z) -> values ~ N(0,1)/2. freq in cycles per metre."""
    from scipy.ndimage import map_coordinates, gaussian_filter
    r = np.random.default_rng(seed)
    g = gaussian_filter(r.standard_normal((n, n)), 1.5, mode="wrap")
    g /= g.std() + 1e-9
    X, Z = shape_xy
    return map_coordinates(g, [(Z * freq * 3.0 + 1000) % n, (X * freq * 3.0 + 1000) % n], order=1, mode="wrap")
