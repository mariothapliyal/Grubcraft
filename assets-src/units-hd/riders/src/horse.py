"""The shared Ember horse, sculpted on the game's horse joints (H_*). Anatomy: signed-distance muscles over a lofted trunk;
head, neck and mane: Poly Haven "Horse Head" (CC0 scan), bent onto the rig's neck. Writes the dense sculpt to an npz."""
import json, os, sys, base64
import numpy as np, trimesh
from scipy.spatial import cKDTree
from scipy.ndimage import gaussian_filter
from scipy.interpolate import PchipInterpolator
from sdf import Grid, cone, ell, smin

HEAD = '/tmp/ph/horse_head/horse_head_1k.gltf'
S = 3.35  # statue -> metres


def rot(a, b):
    """rotation about x taking 2D direction a to b, vectors are (y, z)"""
    t = np.arctan2(b[1], b[0]) - np.arctan2(a[1], a[0]); c, s = np.cos(t), np.sin(t)
    return np.array([[1, 0, 0], [0, c, -s], [0, s, c]])


SEG = [  # statue segment -> rig segment, (y, z)
    ((.17, .012), (.235, .018), (.545, 1.005), (.715, 1.165)),
    ((.235, .018), (.300, .040), (.715, 1.165), (.885, 1.335)),
    ((.300, .040), (.345, .085), (.885, 1.335), (1.035, 1.480)),
]
HA, HB = np.array([0, .345, .085]), np.array([0, 1.035, 1.480])


def warp(P):
    """statue space -> rig space"""
    out = np.zeros_like(P); w = np.zeros(len(P))
    # position along the neck: angle-ish measure in the statue
    ax = np.array([(.17, .012), (.235, .018), (.300, .040), (.345, .085)])
    t = np.full(len(P), 0.0); best = np.full(len(P), 9.0); cum = np.r_[0, np.cumsum(np.linalg.norm(np.diff(ax, axis=0), axis=1))]
    q = P[:, 1:]
    for i in range(3):
        a, b = ax[i], ax[i + 1]; ab = b - a; L = np.linalg.norm(ab); s = (q - a) @ ab / L
        lo = -9 if i == 0 else 0; s = np.clip(s, lo, L); d = np.linalg.norm(q - a - s[:, None] * ab / L, axis=1); m = d < best; best[m] = d[m]; t[m] = (cum[i] + s)[m]
    # head: everything ahead of a line through the throat latch and poll
    hd = 1 / (1 + np.exp(-((P[:, 2] - .066) * 0.96 + (P[:, 1] - .335) * 0.28) / .0065))
    Lm = [(cum[i] + cum[i + 1]) / 2 for i in range(3)]; W = np.zeros((len(P), 4))
    c = [Lm[0], Lm[1], Lm[2]]; k = np.interp(t, c, [0, 1, 2]); W[:, 0] = np.clip(1 - k, 0, 1); W[:, 1] = 1 - np.abs(k - 1); W[:, 2] = np.clip(k - 1, 0, 1)
    W[:, :3] *= (1 - hd)[:, None]; W[:, 3] = hd
    for i, (a, b, A, B) in enumerate(SEG):
        a, b, A, B = [np.array(v) for v in (a, b, A, B)]; R = rot(b - a, B - A); st = np.linalg.norm(B - A) / np.linalg.norm(b - a) / S
        d = (P - np.r_[0, a]); u = np.r_[0, (b - a) / np.linalg.norm(b - a)]; d = d + (d @ u)[:, None] * u * (st - 1)
        out += W[:, i:i + 1] * (d * S @ R.T + np.r_[0, A])
    th = np.radians(7); R = np.array([[1, 0, 0], [0, np.cos(th), -np.sin(th)], [0, np.sin(th), np.cos(th)]])     # nose slightly down
    out += W[:, 3:] * ((P - HA) * S @ R.T + HB)
    return out


def statue():
    s = trimesh.load(HEAD, force='mesh', process=False); uv = s.visual.uv; V = np.array(s.vertices); F = np.array(s.faces)
    j = trimesh.Trimesh(V, F, process=False).split  # noqa (kept simple: the plinth is cut by height)
    keep = (V[F][:, :, 1].max(1) > .0595); F = F[keep]
    return V, F, uv


def tail(G):
    """tail: a dock and falling locks, each a chain of tapering cones"""
    rng = np.random.default_rng(3); out = []
    sp = np.array([[0, .615, -.31], [0, .625, -.40], [0, .56, -.485], [0, .38, -.525], [0, .15, -.54], [0, -.08, -.535], [0, -.30, -.515]])
    tt = np.linspace(0, 1, len(sp)); C = PchipInterpolator(tt, sp)
    G.add(*cone(sp[0], sp[1], .042, .040), .03); G.add(*cone(sp[1], C(.36), .040, .034), .03)
    for i in range(26):
        a = rng.uniform(0, 2 * np.pi); r = np.sqrt(rng.uniform(.05, 1)); L = rng.uniform(.80, 1.02); tw = rng.uniform(-.6, .6); t0 = rng.uniform(.10, .30)
        ts = np.linspace(t0, L, 13); pts = []
        for t in ts:
            sw = np.interp(t, [0, .3, .6, .85, 1], [.026, .040, .062, .055, .030]) * r; aa = a + tw * t * 2
            pts.append(C(t) + [np.cos(aa) * sw * .95 + .010 * np.sin(7 * t + i), 0.01 * np.sin(5 * t + 2 * i), np.sin(aa) * sw * .9])
        rr = np.interp(np.linspace(0, 1, 13), [0, .3, .75, 1], [.014, .021, .016, .003])
        for u in range(12): G.add(*cone(pts[u], pts[u + 1], rr[u], rr[u + 1]), .006)


def trunk(x, y, z):
    st = np.array([  # z, top, bottom, half width, height of the widest point 0..1
        (-.375, .56, .44, .035), (-.34, .625, .34, .11), (-.28, .695, .30, .165), (-.18, .752, .27, .215), (-.05, .782, .265, .238), (.08, .772, .245, .232),
        (.25, .738, .200, .250), (.45, .716, .168, .268), (.62, .738, .165, .262), (.75, .788, .180, .232), (.86, .822, .200, .195), (.97, .775, .235, .170),
        (1.06, .69, .285, .140), (1.125, .58, .36, .080)])
    zz = np.clip(z, st[0, 0], st[-1, 0]); T, B, H = [PchipInterpolator(st[:, 0], st[:, i])(zz) for i in (1, 2, 3)]
    c = (T * .47 + B * .53); ry = np.where(y > c, T - c, c - B); u = np.abs(x) / H; v = np.abs(y - c) / ry
    e = np.where(y > c, 1.92, 2.15); r = (u ** e + v ** e) ** (1 / e)
    d = (r - 1) * np.minimum(H, ry) * .92; o = np.abs(z - zz)
    return np.where(o > 0, np.sqrt(np.maximum(d, 0) ** 2 + o ** 2), d)


def build(h=.005):
    G = Grid((-.36, -.80, -.66), (.36, 1.36, 2.04), h)
    G.add(trunk, (-.30, .15, -.38), (.30, .80, 1.13), 0)
    for s in (1, -1):
        def C(a, b, ra, rb, k=.03, sq=None): G.add(*cone((a[0] * s, a[1], a[2]), (b[0] * s, b[1], b[2]), ra, rb, sq), k)
        def E(c, r, k=.03, tilt=0): G.add(*ell((c[0] * s, c[1], c[2]), r, tilt), k)
        # shoulder blade, triceps, breast
        C((.095, .72, .83), (.175, .37, 1.035), .070, .082, .05, .75); C((.165, .47, .80), (.186, .27, .905), .088, .078, .035, .8)
        C((.07, .40, 1.075), (.095, .24, 1.02), .085, .070, .08); C((.17, .36, 1.03), (.187, .19, .965), .074, .070, .035)
        C((.16, .36, .86), (.13, .25, .76), .05, .045, .08)
        # foreleg
        C((.186, .20, .950), (.185, -.03, .962), .073, .046, .03); C((.185, -.03, .962), (.185, -.22, .972), .046, .037, .02)
        C((.198, .16, .995), (.190, -.10, .995), .040, .022, .02); C((.176, .15, .915), (.180, -.08, .940), .038, .022, .02)
        E((.185, -.262, .980), (.045, .060, .047), .02); E((.185, -.258, .945), (.024, .036, .024), .015)
        C((.185, -.31, .977), (.185, -.55, .962), .033, .030, .025); C((.185, -.30, .946), (.185, -.56, .930), .021, .023, .025)
        E((.185, -.603, .952), (.041, .043, .046), .02); C((.185, -.61, .958), (.185, -.695, 1.000), .035, .039, .02)
        # hind leg
        E((.115, .57, -.10), (.125, .165, .20), .05, 15); C((.140, .50, -.12), (.180, .22, -.060), .135, .088, .07, .85)
        C((.110, .54, -.275), (.165, .17, -.215), .090, .090, .06); C((.165, .17, -.235), (.183, -.05, -.335), .072, .036, .03)
        C((.185, .18, -.09), (.184, -.08, -.320), .088, .046, .035); C((.184, -.08, -.320), (.184, -.19, -.405), .046, .037, .02)
        E((.183, .16, -.02), (.048, .080, .05), .09); C((.184, .02, -.325), (.184, -.140, -.448), .024, .026, .03)
        E((.184, -.200, -.418), (.036, .058, .046), .02); C((.184, -.25, -.418), (.184, -.56, -.428), .036, .032, .025)
        C((.184, -.17, -.455), (.184, -.56, -.462), .022, .023, .025); E((.184, -.603, -.436), (.042, .043, .046), .02)
        C((.184, -.61, -.430), (.184, -.695, -.388), .035, .039, .02)
        # flank tuck to the stifle
        C((.17, .40, .08), (.165, .22, .00), .07, .06, .08)
        for z0, zf in ((1.004, 1.024), (-.386, -.366)):
            # hoof: a leaning cut cone with a coronet ridge
            def hoof(x, y, z, zc=z0, zg=zf):
                t = np.clip((y + .797) / .088, 0, 1); cz = zg + (zc - zg) * t; rx = .058 - .017 * t; rz = .068 - .022 * t
                back = np.clip((cz - z) / rz, 0, 1); r = np.sqrt(((x - s * .1848) / rx) ** 2 + ((z - cz) / rz) ** 2) + .10 * back ** 2
                return np.maximum((r - 1) * rx * .95, np.maximum(-.797 - y, y + .705))
            G.add(hoof, (s * .1848 - .07, -.80, zf - .09), (s * .1848 + .07, -.70, zf + .09), .006)
            G.add(*cone((s * .1848 - .026, -.700, z0 + .012), (s * .1848 + .026, -.700, z0 + .012), .028, .028), .012)
            # feather behind the fetlock
            for q in range(5):
                x0 = s * .1848 + (q - 2) * .012
                G.add(*cone((x0, -.600, zf - .080 + abs(q - 2) * .006), (x0 + (q - 2) * .003, -.705 - .012 * (q % 2), zf - .094 + abs(q - 2) * .012), .016, .005), .008)
    # soften the big muscles of the trunk into one skin, leaving the legs below the forearm crisp
    y = G.ax[1][None, :, None]; w = np.clip((y - .02) / .16, 0, 1)
    G.d = (G.d * (1 - w) + gaussian_filter(G.d, .013 / h) * w).astype('f4')
    # neck root, crest to withers, shoulder into neck
    G.add(*cone((0, .60, .90), (0, .80, 1.13), .185, .15, .80), .10); G.add(*cone((0, .735, .84), (0, .90, 1.02), .055, .06, .7), .10); G.add(*cone((0, .42, 1.05), (0, .62, 1.17), .115, .125, .95), .10)
    for s in (1, -1): G.add(*cone((s * .085, .70, .88), (s * .07, .52, 1.09), .085, .10, .8), .10)
    tail(G)
    # statue neck and head
    V, F, uv = statue(); X = warp(V); m = trimesh.Trimesh(X, F, process=False)
    lo, hi = np.array([-.36, .30, .60]), np.array([.36, 1.36, 2.04]); s = G.box(lo, hi); xx, yy, zz = G.xyz(s)
    from trimesh.ray.ray_pyembree import RayMeshIntersector
    ny, nz = yy.size, zz.size; Y, Z = np.meshgrid(yy.ravel(), zz.ravel(), indexing='ij'); O = np.stack([np.full(Y.size, -1.0), Y.ravel() + 1e-4, Z.ravel() + 1.3e-4], 1)
    loc, ri, _ = RayMeshIntersector(m).intersects_location(O, np.tile([1.0, 0, 0], (len(O), 1)), multiple_hits=True)
    cnt = np.zeros((xx.size + 1, ny * nz), 'i4'); np.add.at(cnt, (np.clip(np.searchsorted(xx.ravel(), loc[:, 0]), 0, xx.size), ri), 1)
    inside = (np.cumsum(cnt, 0)[:-1] % 2 == 1).reshape(xx.size, ny, nz)
    pts, fi = trimesh.sample.sample_surface_even(m, 900000, seed=1) if False else trimesh.sample.sample_surface(m, 900000, seed=1)
    tree = cKDTree(pts); d = np.full(inside.shape, .05, 'f4')
    near = np.zeros(inside.shape, bool); ip = np.round((pts - [xx.ravel()[0], yy.ravel()[0], zz.ravel()[0]]) / h).astype(int)
    ok = ((ip >= 0) & (ip < inside.shape)).all(1); near[tuple(ip[ok].T)] = True
    from scipy.ndimage import binary_dilation
    near = binary_dilation(near, iterations=5); I = np.argwhere(near); Q = np.stack([xx.ravel()[I[:, 0]], yy.ravel()[I[:, 1]], zz.ravel()[I[:, 2]]], 1)
    dq, _ = tree.query(Q, workers=4); d[near] = dq; d = np.where(inside, -d, d)
    # cut the bust off behind a plane across the neck base
    n = np.array([-.60, -.80]); cut = (yy - .53) * n[0] + (zz - 1.005) * n[1]
    d = -smin(-d, -cut.astype('f4') - .02, .10); G.d[s] = smin(G.d[s], d, .11)
    v, f = G.mesh()
    c = trimesh.Trimesh(v, f, process=False).split(only_watertight=False); m2 = max(c, key=lambda c: len(c.faces)); print('parts', len(c), len(m2.faces))
    return m2, (X, F, uv)


if __name__ == '__main__':
    m, st = build(float(sys.argv[2]) if len(sys.argv) > 2 else .005)
    v = trimesh.smoothing.filter_taubin(m, iterations=6).vertices
    if trimesh.Trimesh(v, m.faces, process=False).volume < 0: m.faces = m.faces[:, ::-1]      # marching cubes winds inwards here
    np.savez('/tmp/w/horse_hi.npz', V=v, F=m.faces, SX=st[0], SF=st[1], SU=st[2]); trimesh.Trimesh(v, m.faces, process=False).export(sys.argv[1]); print(m.bounds)
