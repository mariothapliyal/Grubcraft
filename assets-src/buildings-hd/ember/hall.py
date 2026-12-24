"""Any Ember building made of storeys, tiled or thatched roofs and a stone base, in every state and detail level.

A building is a subclass of Hall with a few tables (BASE, STOREYS, ROOFS, PORCH, DAMAGE, ...) and a `dressing`
method for what only it has.  States are the Dojo's: stage1 foundation, stage2 frame, stage3 nearly done, final,
damaged, pieces (the damaged building cut into falling parts).  Upgrades (the Keep and Citadel) have no 1 or 2."""
import json, os, sys, time
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ember_parts import *      # noqa: F401,F403
from ember_parts import V3, rotx, roty, rotz
from kit.core import Atlas, Patch, plane, write_glb
from kit.core import seed_of
from kit.materials import noise, stone_field, tile_profile
from kit.parts import Builder, HipRoof, Z, rng, ridge_cap, stone_base, tile_sheet, unit, RIDGE
import town_mats      # noqa: F401  (adds its materials to the table)

POST = .16


class Bld(Builder):
    """Builder with an origin that can be moved for parts which are only patches (bases, chimneys)."""
    off = None
    thrift = False

    def patch(s, key, W, H, func, mat, dens=1.0, **par):
        if s.off is not None:
            f, o = func, s.off
            func = lambda u, v: f(u, v) + o
        return Builder.patch(s, key, W, H, func, mat, dens, **par)


    def sheet(s, p, us, vs, prof=None, mask=None, group=None, skirt=0.0, rim='', clamp=None, flip=False, **k):
        if flip and prof is None:       # the back of a thin sheet lies a hair behind its front
            prof = lambda u, v: 0 * u + .005
        Builder.sheet(s, p, us, vs, prof, mask, group, skirt, rim, clamp, flip, **k)

    def cloth(s, key, W, H, func, nu, nv, dens=1.2, mask=None, **par):
        """Cloth with a front and a back that lie a hair apart, so that neither shows through the other."""
        p = s.patch(key, W, H, func, 'cloth', dens, **par)
        us, vs = np.linspace(0, W, nu[s.lod] + 1), np.linspace(0, H, nv[s.lod] + 1)
        for flip in (False, True):
            s.sheet(p, us, vs, lambda u, v: 0 * u + .006, mask=mask, flip=flip, jitter=.7 if mask else 0)


class Roof(HipRoof):
    """The kit's hipped roof, centred on (0, oy) and, for a skirt round an upper storey, cut off at `tmax`."""
    def __init__(s, key, w, d, h, z0, rx=.5, up=.22, sag=.45, oy=0.0, tmax=1.0, top='fish', gables=(), mat='tiles', stage=3, fish=1.0, split='front'):
        HipRoof.__init__(s, w, d, h, z0, rx, up, sag)
        s.key, s.oy, s.tmax, s.top, s.gables, s.mat, s.fish, s.split = key, oy, tmax, top, gables, mat, fish, split
        s.done = stage             # first building stage in which the roof is whole (4 = half laid in stage 3)
        s.Sf = dict(s.S)
        s.S = {k: v * tmax for k, v in s.Sf.items()}

    @staticmethod
    def skirt(key, w, d, rise, z0, X, Y, over=.05, **k):
        """Lower roof that dies into the walls X, Y (half sizes) of the storey above, `rise` higher than its eaves."""
        t = 1 - (Y - over) / (d / 2)
        rx = w / 2 - (w / 2 - (X - over)) / t
        sag = k.get('sag', .45)
        return Roof(key, w, d, rise / ((1 - sag) * t + sag * t * t), z0, rx, tmax=t, top=None, **k)

    def func(s, pl, lift=0.0):
        W, S = s.L[pl], s.Sf[pl]
        o = np.array([0, s.oy, 0])

        def f(u, v):
            x, t = u - W / 2, v / S
            if pl in 'SN':
                hw = np.maximum(s.w / 2 - t * s.runx, .02)
                q = np.stack([x, -s.d / 2 * (1 - t), s.height(t, x / hw) + lift], -1)
                return (q if pl == 'S' else q * [-1, -1, 1]) + o
            hd = np.maximum(s.d / 2 * (1 - t), .02)
            q = np.stack([s.w / 2 - t * s.runx, x, s.height(t, x / hd) + lift], -1)
            return (q if pl == 'E' else q * [-1, -1, 1]) + o
        return f

    def clamp(s, pl):
        W, S = s.L[pl], s.Sf[pl]
        m = s.S[pl]
        if pl in 'SN':
            return lambda u: np.minimum(S * np.clip((s.w / 2 - np.abs(u - W / 2)) / s.runx, 0, 1), m)
        return lambda u: np.minimum(S * np.clip(1 - np.abs(u - W / 2) / (s.d / 2), 0, 1), m)

    def z_at(s, x, y):
        return HipRoof.z_at(s, np.asarray(x, float), np.asarray(y, float) - s.oy)

    def hip_pts(s, sx, sy, n=9, t0=-.015, t1=.985, z=0.0):
        return HipRoof.hip_pts(s, sx, sy, n, t0, min(t1, s.tmax), z) + [0, s.oy, 0]

    def rafter(s, x, pl, z=-.13, t0=0.02, t1=1.0):
        W, S = s.L[pl], s.Sf[pl]
        top = min(t1, float(s.clamp(pl)(np.array([x + W / 2]))[0] / S))
        v = np.array([t0, (t0 + top) / 2, top]) * S
        return s.func(pl)(np.full(3, x + W / 2), v) + [0, 0, z]

    def edges(s, pl):
        """Where the plane's outline turns: the ridge ends, or the peak of a hip end."""
        x = s.w / 2 - s.tmax * s.runx if pl in 'SN' else s.d / 2 * (1 - s.tmax)
        W = s.L[pl]
        return np.array([W / 2 - x, W / 2 + x]) if x > .02 else np.array([W / 2])

    def strips(s, pl, near, step=.45):
        """Split a plane across its width into runs (u0, u1, hurt): only the hurt runs need a fine grid."""
        W, S = s.L[pl], s.S[pl]
        n = max(2, int(round(W / step)))
        e = np.linspace(0, W, n + 1)
        f, cl, out = s.func(pl), s.clamp(pl), []
        for a, b in zip(e[:-1], e[1:]):
            U, V = np.meshgrid(np.linspace(a, b, 5), np.linspace(0, 1, 24))
            bad = bool(near(f(U, V * cl(U))).any())
            if out and out[-1][2] == bad:
                out[-1][1] = b
            else:
                out.append([a, b, bad])
        return out

    def far_grid(s, pl, lod):
        W, S = s.L[pl], s.S[pl]
        if lod == 2:
            us = np.linspace(0, W, max(4, int(round(W / .5))) + 1)
            return np.unique(np.r_[us, s.edges(pl)]), np.linspace(0, S, (4 if S > 1 else 2) + 1)
        us = [0, W * .07, *s.edges(pl), W * .93, W]
        return np.unique(us), np.linspace(0, S, 3 if S > 1 else 2)

    def tiled(s, B, pl, mask=None, group=None, near=None):
        """The tile rows, fine only where the roof is broken; one smooth sheet at the two far levels."""
        lod = B.lod
        if lod < 2 and mask is None:
            s.tiles(B, pl, key=s.key, group=group, ends=False)
            return s.eave_ends(B, pl, None, group)
        W, S, cl = s.L[pl], s.S[pl], s.clamp(pl)
        n, m = max(1, int(round(W / .15))), max(1, int(round(S / .2)))
        pitch, course = W / n, S / m
        p = B.patch(f'{s.key}/{pl}', W, S, s.func(pl), 'tiles', 1.0, pitch=pitch, course=course, lift=.05)
        flat = lambda u, v: 0 * u + .012
        if mask is None or lod == 3:
            us, vs = s.far_grid(pl, lod) if lod > 1 else (np.linspace(0, W, n + 1), np.linspace(0, S, 4))
            return B.sheet(p, us, vs, flat, group=group, clamp=cl, skirt=.06, rim='b')
        for a, b, bad in s.strips(pl, near):
            i0, i1 = int(round(a / pitch)), int(round(b / pitch))
            if i1 <= i0:
                continue
            k = np.arange(i0, i1)[:, None]
            if lod == 0:
                us, vs = np.r_[((k + ([0, .28, .5, .72] if B.thrift else [0, .24, .37, .63, .76])).ravel()), i1] * pitch, np.linspace(0, S, (m if bad else max(2, (m + 1) // 2)) + 1)
                prof = lambda u, v: tile_profile(np.clip(u, 0, W - 1e-6), pitch)
            elif lod == 1:
                us, vs = np.r_[((k + [0, .5]).ravel()), i1] * pitch, np.linspace(0, S, (m if bad else 3) + 1)
                prof = lambda u, v: np.where(np.abs((u / pitch) % 1 - .5) < .1, .036, .004)
            else:
                g = s.far_grid(pl, 2)
                us = np.unique(np.r_[i0 * pitch, g[0][(g[0] > i0 * pitch) & (g[0] < i1 * pitch)], i1 * pitch, np.linspace(i0, i1, max(1, (i1 - i0) // 3) + 1) * pitch if bad else i0 * pitch])
                vs, prof = np.linspace(0, S, (max(3, m * 2 // 5) if bad else len(g[1]) - 1) + 1), flat
            B.sheet(p, us, vs, prof, mask=mask if bad else None, group=group, clamp=cl, skirt=.05, rim='b')
        if lod < 2:
            s.eave_ends(B, pl, mask, group)

    def eave_ends(s, B, pl, mask, group):
        """The round end tiles along an eave, level with their rows so that no back shows from above."""
        if B.thrift and B.lod:
            return
        W, cl = s.L[pl], s.clamp(pl)
        n = max(1, int(round(W / .15)))
        pitch = W / n
        u, v = (np.arange(n) + .5) * pitch, np.full(n, .1)
        p = Patch('x', W, s.S[pl], s.func(pl), 'tiles')
        P, N, T = p.frame(u, np.zeros(n))
        out = unit(np.cross(T, N))
        out = unit(out * [1, 1, 0] + [0, 0, .06])       # upright, not leaning out with the slope
        c = P - N * .004 + out * .012
        keep = (cl(u) > .08) & (True if mask is None else mask(u, v, P))
        lab = [B.node] * n if group is None else group(u, v, P)
        old = B.node
        for j in np.nonzero(keep)[0]:
            B.node = lab[j]
            B.disc(f'tile_end/{(seed_of(s.key + pl) + j * 7) % 12}', c[j], out[j], pitch * .31, 'tile_end', segs=(6 if B.thrift else 9, 5, 4, 3))
        B.node = old

    def lining(s, B, pl, key, lift, down, mask=None, group=None, near=None, mat='plank_old', dens=.4, skirt=0.0):
        """Boarding under the tiles, seen from inside (down) or through a hole from outside."""
        lod, W, S, cl = B.lod, s.L[pl], s.S[pl], s.clamp(pl)
        f0 = s.func(pl, lift - (.03 if lod == 2 else 0))
        f = (lambda u, v: f0(W - u, v)) if down else f0
        p = B.patch(f'{s.key}/{key}/{pl}', W, S, f, mat, dens, **({} if down else dict(along='u')))
        runs = [(0, W, False)] if mask is None else s.strips(pl, near)
        for a, b, bad in runs:
            if mask is not None and not bad and not down:
                continue
            if down:
                a, b = W - b, W - a
            st = (.15, .28, .5)[lod] if bad else (.42, .6, .7)[lod]
            us = np.linspace(a, b, max(1, int(np.ceil((b - a) / st))) + 1)
            e = s.edges(pl)
            us = np.unique(np.r_[us, e[(e > a) & (e < b)]])
            vs = np.linspace(0, S, ((10, 6, 4) if bad else (4, 3, 4))[lod] + 1)
            vs[0] = .05 if down else 0      # the boards stop just short of the tiles' edge
            B.sheet(p, us, vs, mask=mask if bad else None, group=group, clamp=cl, skirt=skirt if bad else 0, jitter=.5 if bad and lod < 2 else 0)

    def cover(s, B, pl, **k):
        if s.mat == 'tiles':
            return s.tiled(B, pl, k.get('mask'), k.get('group'), k.get('near'))
        # thatch: a thick, softly rounded mat
        W, S = s.L[pl], s.S[pl]
        p = B.patch(f'{s.key}/{pl}', W, S, s.func(pl), 'thatch', 1.0, lift=.05)
        br = k.get('broken')
        nu, nv = ((36, 16) if br else (26, 12), (24, 11) if br else (14, 6), (12, 6) if br else (6, 4), (3, 2))[B.lod]
        us = np.unique(np.r_[np.linspace(0, W, nu + 1), W / 2 - s.rx, W / 2 + s.rx]) if pl in 'SN' else np.unique(np.r_[np.linspace(0, W, nu + 1), W / 2])
        lump = lambda u, v: .16 * np.clip(v / .16 + .25, 0, 1) ** .5 + .035 * (noise(u, v, 2.6, 2, 4) - .5)
        B.sheet(p, us, np.r_[0, np.linspace(.05, S, nv)], lump if B.lod < 3 else (lambda u, v: 0 * u + .13), mask=k.get('mask'), group=k.get('group'), clamp=s.clamp(pl), skirt=.14 if B.lod < 2 else .20, rim='b')


class Storey:
    def __init__(s, key, rect, z0, z1, bays, boards=.40, rail=False, skin='plaster', wallmat='plank_old', post=POST, win=(.50, .50), stage=3, timber='wood', glow=1.0, off=None):
        """rect x0 y0 x1 y1 on the post lines; bays: side -> [(kind, relative width)], seen from outside, left to right."""

        s.bays = bays
        s.key, s.rect, s.z0, s.z1, s.h_boards, s.rail, s.skin, s.wallmat, s.post, s.win = key, rect, z0, z1, boards, rail, skin, wallmat, post, win
        s.stage, s.timber, s.glow = stage, timber, glow
        x0, y0, x1, y1 = rect
        geo = dict(S=(V3(x0, y0, 0), V3(1, 0, 0), V3(0, -1, 0), x1 - x0), E=(V3(x1, y0, 0), V3(0, 1, 0), V3(1, 0, 0), y1 - y0),
                   N=(V3(x1, y1, 0), V3(-1, 0, 0), V3(0, 1, 0), x1 - x0), W=(V3(x0, y1, 0), V3(0, -1, 0), V3(-1, 0, 0), y1 - y0))
        s.sides = {}
        for pl, (o, ex, n, L) in geo.items():
            b = [(k, 1.0) if isinstance(k, str) else k for k in bays[pl]]
            c = np.r_[0, np.cumsum([w for _, w in b])]
            s.sides[pl] = (o, ex, n, L, c / c[-1] * L, [k for k, _ in b])


def plane_(o, ex):
    return plane(o, ex, Z)


OPEN = ('door', 'open')


class Hall:
    SIZE = (4, 4)               # footprint
    BASE = dict(w=3.7, d=3.1, h=.5, t=.1, oy=0.0)
    STEPS = dict(n=3, w=1.9)
    STOREYS, ROOFS = [], []
    PORCH = None
    SCAF = ()                   # (stages, xs, ys, z0, h, levels)
    ROOF_HOLES, WALL_HOLES, BURN, DEBRIS = {}, [], [], []
    FISH_LOST = 1
    UPGRADE = False

    def __init__(s, atlas, state, lod):
        s.B = Bld(atlas, 'damaged' if state == 'pieces' else state, lod, 'building')
        s.state, s.lod = state, lod
        s.hurt, s.cut = state in ('damaged', 'pieces'), state == 'pieces'
        s.n = {'stage1': 1, 'stage2': 2, 'stage3': 3}.get(state, 4)
        if s.hurt:
            s.B.par = dict(burn=s.BURN)
        s.thrift = s.hurt and s.UPGRADE       # one model's four levels may hold 65,536 corners in all
        s.B.thrift = s.thrift
        s.far = lod == 3 or lod == 2 and not s.cut
        s.build()

    def skin(s, on=True):
        s.B.prefix = 'D:' if s.hurt and on else ''
        return s.B

    def node(s, name):
        s.B.node = name if s.cut else 'building'

    def build(s):
        s.node('static_base'); s.base()
        if s.n == 1:
            return s.site1()
        for st in s.STOREYS:
            s.frame(st)
            if s.n >= st.stage:
                s.walls(st)
            if st.rail and s.n >= st.stage:
                s.rail(st)
        for r in s.ROOFS:
            s.roof(r)
        s.extra_frame()
        if s.n < 4:
            s.site23()
        if s.n == 4 or s.UPGRADE:
            if s.PORCH:
                s.porch(**s.PORCH)
            s.lower_dressing()
        if s.n == 4:
            s.dressing()
        if s.hurt:
            s.node('static_debris'); s.debris()

    def extra_frame(s):         # chimneys, open bays: anything that stands from stage 2
        pass

    def lower_dressing(s):      # shown in an upgrade's stage 3 as well
        pass

    def dressing(s):
        pass

    # ---------------------------------------------------------------- damage
    def gap(s, r, P, grow=0.0):
        x, y = P[..., 0], P[..., 1]
        n = (noise(x + 7, y + 3, 4.5, 3, 11) - .5) * .42
        return np.any([np.hypot(x - a, y - b) + n < q + grow for a, b, q in s.ROOF_HOLES[r.key]], axis=0)

    def tile_gone(s, r):
        q = np.random.RandomState(4).rand(4096)

        def f(u, v, P):
            k = (np.floor(P[..., 0] / .15).astype(int) * 61 + np.floor(P[..., 1] / .15).astype(int) * 17) % 4096
            return ~(s.gap(r, P) | (s.gap(r, P, .20) & (q[k] < .36)) | (s.gap(r, P, .33) & (q[k] < .07)))
        return f

    def wall_ok(s, grow):
        def f(u, v, P):
            n = (noise(P[..., 0] * 1.0 + P[..., 1], P[..., 2], 6, 3, 5) - .5) * .30
            return ~np.any([np.sqrt(((P - [a, b, c]) ** 2).sum(-1)) + n < r + grow for a, b, c, r in s.WALL_HOLES], axis=0)
        return f

    def panel_hurt(s, p, W, H):
        U, V = np.meshgrid(np.linspace(0, W, 12), np.linspace(0, H, 12))
        return not s.wall_ok(.12)(U, V, p.P(U, V)).all()

    def st_hurt(s, st):
        return s.hurt and any(st.z0 < c < st.z1 and st.rect[0] - .15 < a < st.rect[2] + .15 and st.rect[1] - .15 < b < st.rect[3] + .15 for a, b, c, r in s.WALL_HOLES)

    # ---------------------------------------------------------------- stone
    def base(s):
        B, lod = s.skin(False), s.lod
        b = s.BASE
        w, d, h, t, oy = b['w'], b['d'], b['h'], b.get('t', .1), b.get('oy', 0.0)
        off = V3(0, oy, 0)
        X, Y = w / 2 - t, d / 2 - t
        if s.n == 1:
            H = np.hypot(h, t)
            z = h * .48
            B.off = off
            stone_base(B, 'base', w, d, h, t, part=(lambda u, v, P: v < H * (.36 + .24 * noise(P[..., 0] * 1.0 + 5, P[..., 1] * 1.0, 1.3, 2, 3))) if lod < 2 else (lambda u, v, P: v < 0))
            B.quad('core/top', (-X - .02, -Y - .02, z), (1, 0, 0), (0, 1, 0), 2 * X + .04, 2 * Y + .04, 'earth', *((14, 12) if lod < 2 else (3, 3) if lod == 2 else (1, 1)), dens=.8)
            if lod >= 2:
                for k, (n, e, L, o) in dict(S=((0, -1, 0), (1, 0, 0), w, Y), N=((0, 1, 0), (-1, 0, 0), w, Y), E=((1, 0, 0), (0, 1, 0), d, X), W=((-1, 0, 0), (0, -1, 0), d, X)).items():
                    B.sheet(B.patch(f'base/{k}', L, H, lambda u, v, n=V3(*n), e=V3(*e), L=L, o=o: n * (o + .02) + (u - L / 2)[..., None] * e * (L - 2 * t + .04) / L + v[..., None] * Z, 'stone_wall'), [0, L], [0, z])
            B.off = None
            s.corners(1)
            return
        B.off = off
        B.lod = max(lod, int(s.thrift))
        stone_base(B, 'base', w, d, h, t)
        B.lod = lod
        B.quad('floor/pave', (-X - .02, -Y - .02, h), (1, 0, 0), (0, 1, 0), 2 * X + .04, 2 * Y + .04, 'paving', dens=.55, sx=.5, sy=.45)
        B.off = None
        s.corners(int(h / .155))
        r = rng('kerb')
        for pl, L, ex, n, o in (('S', 2 * X + .02, V3(1, 0, 0), V3(0, -1, 0), Y - .02), ('E', 2 * Y + .02, V3(0, 1, 0), V3(1, 0, 0), X - .02), ('N', 2 * X + .02, V3(-1, 0, 0), V3(0, 1, 0), Y - .02), ('W', 2 * Y + .02, V3(0, -1, 0), V3(-1, 0, 0), X - .02)):
            a = np.arctan2(ex[1], ex[0])
            if lod >= 2:
                if lod == 2:
                    B.box(f'kerb/far{pl}', off + n * o + Z * (h - .015), (L, .22, .11), 'stone_block', rot=a, faces='st', dens=.35)
                continue
            k = int(round(L / .46))
            c = np.r_[0, np.sort((np.arange(1, k) + (r.rand(k - 1) - .5) * .45) / k), 1] * L - L / 2
            for i in range(k):
                q = r.rand(3)
                if s.hurt and pl == 'S' and i == k - 2:
                    continue
                B.box(f'kerb/{pl}{i}', off + n * (o + .008 * q[0]) + ex * (c[i] + c[i + 1]) / 2 + Z * (h - .02 + .012 * q[1]), (c[i + 1] - c[i] - .008, .23, .11), 'stone_block', rot=a + (q[2] - .5) * .02, faces='sntew', nudge=.012)
        if s.STEPS:
            N, sw, dep = s.STEPS['n'], s.STEPS['w'], s.STEPS.get('depth', .17)
            for k in range(N):
                z1, y0, W = h * (N - k) / N, oy - Y - dep * (k + .5), sw + .1 * k
                if lod >= 2:
                    B.box(f'step/far{k}', (0, y0, (z1 - .2) / 2), (W, dep, z1 + .2), 'stone_block', faces='stew' if lod == 2 else 'st', dens=.4)
                    continue
                c = np.array([-W / 2, -W / 2 + W * (.30 + .06 * (k % 3)), W * (.18 - .07 * (k % 3)), W / 2])
                for i in range(3):
                    B.box(f'step/{k}{i}', ((c[i] + c[i + 1]) / 2, y0 + .004 * (i % 2), z1 / 2 - .1), (c[i + 1] - c[i] - .006, dep, z1 + .2), 'stone_block', faces='st' + ('w' if i == 0 else '') + ('e' if i == 2 else ''), nudge=.01, tread=i == 1)

    def corners(s, n):
        if s.lod > 1:
            return
        B, b = s.B, s.BASE
        w, d, h, t0, oy = b['w'] / 2, b['d'] / 2, b['h'], b.get('t', .1), b.get('oy', 0.0)
        for q, (sx, sy) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
            for k in range(n):
                z = .075 + k * .155
                t = t0 * z / h
                lx, ly = (.42, .23) if (k + q) % 2 else (.23, .42)
                B.box(f'quoin/{q}{k}', (sx * (w + .012 - t - lx / 2), oy + sy * (d + .012 - t - ly / 2), z - (.05 if k == 0 else 0)), (lx, ly, .148 + (.1 if k == 0 else 0)), 'stone_block', faces=('e' if sx > 0 else 'w') + ('n' if sy > 0 else 's') + 't' + ('w' if sx > 0 else 'e') + ('s' if sy > 0 else 'n'), nudge=.022)

    # ---------------------------------------------------------------- timber
    def frame(s, st):
        h = s.st_hurt(st)
        B = s.skin(h)
        far = s.far and s.n >= st.stage
        lod3 = s.lod == 3
        K, z0, z1, q0 = st.key, st.z0, st.z1, st.post
        bare = s.n < st.stage
        for pl, (o, ex, n, L, cut, kinds) in st.sides.items():
            for i in range(len(kinds)):
                if far and i:
                    continue
                p = o + ex * cut[i]
                s.node(f'post_{K}{pl}{i}')
                B.beam(f'post/{K}{pl}{i}', p + Z * (z0 - .01), p + Z * (z1 + .04), q0, q0, st.timber, caps='', up=n)
                if s.lod == 0 and st is s.STOREYS[0]:
                    B.box(f'foot/{K}{pl}{i}', p + Z * (z0 + .03), (.27, .27, .09), 'stone_block', faces='nsewt', dens=.7, nudge=.02)
            if far:
                continue
            if lod3 and s.n > 2:
                continue
            q = o + n * .02
            s.node(f'beam_{K}{pl}')
            B.beam(f'head/{K}{pl}', q - ex * .12 + Z * (z1 - .06), q + ex * (L + .12) + Z * (z1 - .06), .15, .15, st.timber, faces='+-ud' if bare or s.hurt else '+-d', caps='01' if s.lod < 2 else '')
            j = i = 0
            while i < len(kinds):
                if kinds[i] in OPEN:
                    if kinds[i] == 'door':
                        s.node(f'beam_{K}{pl}')
                        B.beam(f'lintel/{K}{pl}{i}', q + ex * cut[i] + Z * (z1 - .19), q + ex * cut[i + 1] + Z * (z1 - .19), .15, .10, 'lacquer', caps='')
                    i += 1; continue
                e = i
                while e < len(kinds) and kinds[e] not in OPEN and (kinds[e] == 'full') == (kinds[i] == 'full'):
                    e += 1
                a, b = cut[i], cut[e]
                s.node(f'rail_{K}{pl}{j}')
                B.beam(f'sill/{K}{pl}{j}', q + ex * a + Z * (z0 + .07), q + ex * b + Z * (z0 + .07), .14, .12, st.timber, caps='', faces='+-ud' if bare else '+-u')
                if st.h_boards and kinds[i] != 'full' and not lod3:
                    zz = z0 + .15 + st.h_boards
                    B.beam(f'mid/{K}{pl}{j}', q + ex * a + Z * zz, q + ex * b + Z * zz, .13, .085, st.timber, caps='', faces='+-ud')
                j += 1; i = e

    def walls(s, st):
        h = s.st_hurt(st)
        lod, K, z0, z1 = s.lod, st.key, st.z0, st.z1
        x0, y0, x1, y1 = st.rect
        s.node('static_base' if st is s.STOREYS[0] else f'floor_{K}')
        if lod < 3:
            s.skin(False).quad(f'floor/{K}', (x0 + .06, y0 + .06, z0 + .03), (1, 0, 0), (0, 1, 0), x1 - x0 - .12, y1 - y0 - .12, 'plank_old', dens=.3, along='u')
        B = s.skin(h)
        if s.far:
            for pl, (o, ex, n, L, cut, kinds) in st.sides.items():
                W = L + st.post
                start = .20 if 'door' in kinds else .12
                B.quad(f'far{s.n}/{K}{pl}', o - ex * st.post / 2 + n * .085 + Z * z0, ex, Z, W, z1 - z0, 'impostor', dens=.55, start=start)
            if h:
                for q in 'SENW':
                    s.inner(st, q, h)
            return
        zb = z0 + .12 + st.h_boards + (.085 if st.h_boards else 0)       # foot of the plaster
        zt = z1 - .13
        for pl, (o, ex, n, L, cut, kinds) in st.sides.items():
            for i, kind in enumerate(kinds):
                if kind in OPEN:
                    continue
                a, W = o + ex * (cut[i] + st.post / 2), cut[i + 1] - cut[i] - st.post
                up, low = f'wall_{K}{pl}{i}_upper', f'wall_{K}{pl}{i}_lower'
                grid = h and lod < 2
                full = kind == 'full'
                if st.h_boards or full:
                    s.node(low)
                    H = zt - z0 - .12 if full else st.h_boards
                    p = B.patch(f'boards/{K}{pl}{i}', W, H, plane_(a + n * .045 + Z * (z0 + .12), ex), st.wallmat, 1.0, w=.105)
                    bad = grid and s.panel_hurt(p, W, H)
                    grid = grid and bad
                    g = (max(3, int(W / .09)), max(3, int(H / .1))) if grid else (1, 1)
                    B.sheet(p, np.linspace(0, W, g[0] + 1), np.linspace(0, H, g[1] + 1), mask=s.wall_ok(-.02) if grid else None, skirt=.03 if h else 0, jitter=.7 if grid else 0)
                if full:
                    continue
                s.node(up)
                H = zt - zb
                p = B.patch(f'plaster/{K}{pl}{i}', W, H, plane_(a + n * .022 + Z * zb, ex), st.skin, 1.0)
                grid = h and lod < 2 and s.panel_hurt(p, W, H)
                g = ((8, 8) if s.thrift else (11, 11)) if grid and lod == 0 else (5, 5) if grid else (1, 1)
                B.sheet(p, np.linspace(0, W, g[0] + 1), np.linspace(0, H, g[1] + 1), mask=s.wall_ok(.05) if grid else None, skirt=.02 if grid else 0, jitter=.9 if grid else 0)
                if grid and lod == 0:
                    U, V = np.meshgrid(np.linspace(0, W, 12), np.linspace(0, H, 12))
                    if not s.wall_ok(.12)(U, V, p.P(U, V)).all():
                        q = B.patch(f'lath/{K}{pl}{i}', W, H, plane_(a + n * .004 + Z * zb, ex), 'lath', .8)
                        B.sheet(q, np.linspace(0, W, g[0] + 1), np.linspace(0, H, g[1] + 1), mask=s.wall_ok(-.10), skirt=.035, jitter=.8)
                if kind in ('win', 'bars', 'wide'):
                    ww = min(st.win[0] * (1.35 if kind == 'wide' else 1), W - .16)
                    s.window(st, f'{K}{pl}{i}', a + ex * W / 2 + n * .022 + Z * (zb + H * .5), ex, n, ww, min(st.win[1], H - .14), bars=max(4, int(ww / .09)) if kind == 'bars' else 0, h=h and (grid or lod > 1))
        for pl in st.sides:
            s.node(f'beam_{K}{pl}')
            s.inner(st, pl, h)

    def inner(s, st, pl, h):
        B = s.B
        if s.lod == 3:
            return
        o, ex, n, L, cut, kinds = st.sides[pl]
        T = st.z1 - st.z0 - .05
        i = j = 0
        while i < len(kinds):
            if kinds[i] in OPEN:
                i += 1; continue
            e = i
            while e < len(kinds) and kinds[e] not in OPEN:
                e += 1
            a, b = cut[i], cut[e]
            W = b - a
            p = B.patch(f'inner/{st.key}{pl}{j}', W, T, plane_(o + ex * b - n * .05 + Z * st.z0, -ex), 'plaster', .35)
            grid = h and s.lod < 2
            grp = None
            split = .15 + st.h_boards
            if s.cut:
                def grp(u, v, P, b=b, i=i, e=e):
                    k = np.clip(np.searchsorted(cut, b - u) - 1, i, e - 1)
                    return np.array([[f'wall_{st.key}{pl}{q}_{"upper" if vv > split and kinds[q] != "full" else "lower"}' for q, vv in zip(r, w)] for r, w in zip(k, v)], object)
            grid = grid and s.panel_hurt(p, W, T)
            us = np.linspace(0, W, int(W / (.25 if s.lod else .14)) + 1) if grid else np.sort(b - cut[i:e + 1]) if s.cut else np.array([0, W])
            vs = np.linspace(0, T, 6 if s.lod else 10) if grid else np.array([0, split, T]) if s.cut else np.array([0, T])
            B.sheet(p, us, vs, mask=s.wall_ok(.13 if s.lod else .0) if grid else None, group=grp)
            i = e; j += 1
        if pl == 'N' and s.lod < 2 and s.n == 4 and not (h and s.lod) and st is s.STOREYS[0] and 'door' in st.sides['S'][5]:
            w = min(.76, (L - .3) / 2)
            for k in (-1, 1):
                q = V3((st.rect[0] + st.rect[2]) / 2 + k * (w / 2 + .04) - w / 2, st.rect[3] - .062, st.z0 + .06)
                B.quad(f'screen/{k}', q, V3(1, 0, 0), Z, w, min(1.15, T - .15), 'shoji', dens=.6, nx=4, ny=6, glow=.0 if h else .8)

    def window(s, st, key, c, ex, n, w, h_, bars=0, h=False):
        B, lod = s.B, s.lod
        grid = h and lod < 2
        d = .012 if bars else .018
        p = B.patch(f'win/{key}', w, h_, plane_(c - ex * w / 2 - Z * h_ / 2 + n * d, ex), 'shoji', 1.1, nx=max(2, int(round(w / .125))), ny=max(2, int(round(h_ / .125))), glow=0.0 if h else st.glow)
        g = (8, 4)[lod] if grid else 1
        k0 = (sum(map(ord, key)) * 7) % 50
        ok = s.wall_ok(.03) if h else None
        torn = (lambda u, v, P: ok(u, v, P) & (noise(u + k0, v, 7, 2, 9) < .60)) if grid else None
        B.sheet(p, np.linspace(0, w, g + 1), np.linspace(0, h_, g + 1), mask=torn)
        if grid:
            B.quad(f'win/{key}/void', c - ex * w / 2 - Z * h_ / 2 + n * .004, ex, Z, w, h_, 'dark', dens=.2)
        t = .045
        for nm, a, b in (('b', c - ex * (w / 2 + t) - Z * h_ / 2, c + ex * (w / 2 + t) - Z * h_ / 2), ('t', c - ex * (w / 2 + t) + Z * h_ / 2, c + ex * (w / 2 + t) + Z * h_ / 2),
                         ('l', c - ex * w / 2 - Z * h_ / 2, c - ex * w / 2 + Z * h_ / 2), ('r', c + ex * w / 2 - Z * h_ / 2, c + ex * w / 2 + Z * h_ / 2)):
            B.beam(f'win/{key}/{nm}', a + n * .03, b + n * .03, .055, t, st.timber, up=Z if nm in 'bt' else ex, caps='01' if nm in 'bt' else '', faces='+-ud' if not s.thrift else '+', maxlod=0 if s.thrift else 1)
        for i in range(bars):
            x = (i + .5) / bars * w - w / 2
            B.beam(f'win/{key}/{i}', c + ex * x + n * .035 - Z * h_ / 2, c + ex * x + n * .035 + Z * h_ / 2, .03, .03, st.timber, up=n, caps='', maxlod=1)

    def rail(s, st):
        """A narrow gallery with a lacquered rail round an upper storey."""
        B, lod, K = s.skin(False), s.lod, st.key
        x0, y0, x1, y1 = st.rect
        g, z = .20, st.z0 + .02
        gone = s.st_hurt(st)
        for pl, (o, ex, n, L, cut, kinds) in st.sides.items():
            s.node(f'gallery_{K}{pl}')
            a = o - ex * g + n * g
            W = L + 2 * g
            B.beam(f'gal/{K}{pl}/deck', o - ex * g + n * g / 2 + Z * z, o + ex * (L + g) + n * g / 2 + Z * z, g + .06, .05, 'wood', caps='', faces='+-ud' if lod < 2 else '+u', dens=.7)
            if gone and pl == 'E':
                continue
            if lod < 3:
                B.beam(f'gal/{K}{pl}/top', a - ex * .10 + Z * (z + .30), a + ex * (W + .10) + Z * (z + .30), .045, .045, 'lacquer', caps='01', far=1.4)
            if lod < 2:
                B.beam(f'gal/{K}{pl}/low', a + Z * (z + .16), a + ex * W + Z * (z + .16), .03, .03, 'lacquer', caps='')
                k = max(2, int(round(W / (.9 if s.thrift else .55))))
                for i in range(k):
                    q = a + ex * W * i / k
                    B.beam(f'gal/{K}{pl}/{i}', q + Z * z, q + Z * (z + (.36 if i == 0 else .30)), .045, .045, 'lacquer', caps='1' if i == 0 else '', up=n)

    # ---------------------------------------------------------------- roofs
    def slab(s, r, pl):
        if not s.cut:
            return None
        W, S = r.L[pl], r.S[pl]
        nx = max(2, int(round(W / 1.0)))
        two = S > .95

        def g(u, v, P):
            x, y = P[..., 0], P[..., 1] - r.oy
            a = (x if pl in 'SN' else y) + W / 2
            t = (1 - np.abs(y) / (r.d / 2) if pl in 'SN' else (r.w / 2 - np.abs(x)) / r.runx) / r.tmax
            jj = (t + .10 * np.sin(np.floor(a / .30) * 2.1) > .48).astype(int) * two
            ii = np.clip(np.floor((a + .16 * np.sin(np.floor(t * 9) * 1.9 + jj)) / W * nx), 0, nx - 1).astype(int)
            return np.vectorize(lambda i, j: f'roof_{r.key}_{pl}{i}{"ab"[j]}', otypes=[object])(ii, jj) if np.size(ii) else np.zeros(np.shape(ii), object)
        return g

    def roof(s, r):
        lod, n = s.lod, s.n
        h = s.hurt and r.key in s.ROOF_HOLES
        B = s.skin(h)
        half = n == 3 and r.done == 4
        bare = n < r.done - 1 or n == 2 or (n == 3 and r.done == 5)
        if bare or (half and lod < 2) or h:
            s.rafters(r, h, bare)
        if bare:
            return
        T = r.mat == 'tiles'
        for pl in 'SENW':
            g = s.slab(r, pl)
            s.node(f'roof_{r.key}_{pl}')
            reach = .40 if T or lod == 0 else (0, .5, .75)[min(lod, 2)]
            near = lambda P: s.gap(r, P, reach)
            if half:
                if pl == 'S':
                    laid = lambda u, v, P: (P[..., 0] < r.w * .14 - .30 * np.floor(v / .4) + .15 * np.sin(np.floor(v / .2) * 2.3))
                    r.cover(B, pl, mask=laid, broken=True, near=lambda P: np.abs(P[..., 0]) < r.w * .32)
                r.under(B, pl, mat='plank_new', key=r.key + '/deck', lift=-.02, flip=False, nu=(8, 5, 3, 1), nv=(6, 4, 4, 2), dens=.5, along='u')
            else:
                hh = h and lod < 3
                r.cover(B, pl, mask=s.tile_gone(r) if hh else None, group=g, broken=hh, near=near)
                if hh:
                    r.lining(B, pl, 'deck', -.012, False, mask=lambda u, v, P: s.gap(r, P, reach) & ~s.gap(r, P, -.13), group=g, near=near, skirt=.02, dens=.5)
            if lod < 3:
                m = (lambda u, v, P: ~s.gap(r, P, -.02)) if h else None
                r.lining(B, pl, 'soffit', -.075 if T else (-.05, -.06, -.06)[lod], True, mask=m, group=g, near=near)
            if (lod < 3 or n == 3) and T:
                r.fascia(B, pl, group=g, key=r.key + '/fascia')
            if lod == 0 and not s.thrift:
                W = r.L[pl]
                for i, x in enumerate(np.arange(-W / 2 + .22, W / 2 - .2, .26)):
                    q = r.rafter(x, pl, z=-.115, t0=.03, t1=.24)
                    if g is not None:
                        s.node(g(np.array([0.]), np.array([.1]), q[:1])[0])
                    B.beam(f'tail/{i % 6}', q[0], q[2], .055, .07, 'wood', caps='0', faces='+-d', dens=.8)
        if half:
            return
        s.ridges(r, h)

    def ridges(s, r, h):
        B, lod = s.B, s.lod
        O = V3(0, r.oy, 0)
        z = r.z0 + r.h
        if r.mat == 'thatch':
            prof = np.array([(-.24, -.10), (-.20, .06), (-.10, .15), (0, .18), (.10, .15), (.20, .06), (.24, -.10)])[::-1]
            xs = np.linspace(-r.rx - .16, r.rx + .16, 7)
            s.node('ridge_' + r.key)
            B.sweep(f'{r.key}/ridge', np.stack([xs, 0 * xs + r.oy, 0 * xs + z + .10], -1), prof[::-1], 'thatch', (None, 4, 3, 2), (6, 3, 1, 1), ends=True)
            if lod < 2:
                for i, x in enumerate(np.linspace(-r.rx, r.rx, 5)):
                    B.sweep(f'{r.key}/tie{i % 2}', np.array([(x, r.oy + a, z + .10 + b + .015) for a, b in prof]), np.array([(-1, 0), (0, 1), (1, 0), (0, -1), (-1, 0)]) * .022, 'rope', (None, None, 2, 2), (6, 4, 1, 1), up=(1, 0, 0), dens=.7)
            for i, (sx, sy) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
                pts = r.hip_pts(sx, sy, z=.10)
                if h:
                    pts = pts[~s.gap(r, pts, .05)]
                if len(pts) > 2:
                    B.sweep(f'{r.key}/hip{i}', pts, prof[::-1] * .55, 'thatch', (None, 4, 2, 2), (6, 3, 2, 1), ends=True)
            return
        if r.tmax >= 1 and r.rx > .05:
            s.node('ridge_' + r.key)
            xs = np.linspace(-r.rx - .07, r.rx + .07, 9)
            ridge_cap(B, f'{r.key}/ridge', np.stack([xs, 0 * xs + r.oy, z - .015 + .05 * np.abs(xs / r.rx) ** 3], -1), .17, .20)
        for i, (sx, sy) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
            s.node(f'ridge_{r.key}{i}')
            pts = r.hip_pts(sx, sy, z=-.05)
            if h and lod < 3 and s.gap(r, pts, .08).any():
                k, run, runs = ~s.gap(r, pts, .08), [], []
                for q, ok in zip(pts, k):
                    if ok:
                        run.append(q)
                    else:
                        runs.append(run); run = []
                for j, q in enumerate([q for q in runs + [run] if len(q) > 1]):
                    ridge_cap(B, f'{r.key}/hip{i}{"abc"[j]}', q, .13, .175, nv=(4, 2, 2, 1))
            else:
                ridge_cap(B, f'{r.key}/hip{i}', pts, .13, .175)
            tip, d = pts[0], unit(pts[0] - pts[1])
            if lod < 2:
                B.box(f'{r.key}/end{i}', tip + d * .02 + Z * .105, (.13, .075, .17), 'ridge', rot=np.arctan2(d[1], d[0]) + np.pi / 2)
                B.lathe(f'{r.key}/tip{i}', [(.02, 0), (.052, .02), (.056, .05), (.03, .085), (.004, .10)], tip + d * .05 + Z * .10, 'bronze', (8, 6, 3, 3), axis=unit(d * V3(1, 1, .2)), cap=False)
        if r.tmax < 1 and lod < 3:      # a course of ridge tile where the roof meets the wall above
            X, Y = r.w / 2 - r.tmax * r.runx, r.d / 2 * (1 - r.tmax)
            zz = float(r.height(np.array(r.tmax), np.array(0.)))
            s.node(f'ridge_{r.key}_top')
            c = [V3(-X, -Y, zz), V3(X, -Y, zz), V3(X, Y, zz), V3(-X, Y, zz)]
            for i in range(4):
                ridge_cap(B, f'{r.key}/top{i}', [c[i] + O, (c[i] + c[(i + 1) % 4]) / 2 + O, c[(i + 1) % 4] + O], .13, .09, nv=(2, 1, 1, 1))
        if r.top == 'fish':
            for sx in (-1, 1):
                if s.hurt and s.FISH_LOST == sx:
                    continue
                s.node('fish_l' if sx < 0 else 'fish_r')
                s.skin(False); shachi(B, f"fish/{sx}", (sx * (r.rx + .02), r.oy, z + .165), sx, r.fish); s.skin(h)
        elif r.top == 'finial':
            s.node('finial')
            B.lathe(f'{r.key}/finial', [(.17, -.06), (.17, .06), (.09, .10), (.06, .16), (.11, .22), (.115, .28), (.07, .36), (.012, .46)], (0, r.oy, z), 'bronze', (12, 7, 4, 3), keep=(0, 2, 5, 7))
        for g in r.gables:
            s.gable(r, h=h, **g)

    def gable(s, r, side, half, h_, out, back, wall='plaster', h=False):
        """Triangular dormer gable on a roof plane; out/back: distances from the roof's middle."""
        B = s.B
        f = dict(E=(1, 0), W=(-1, 0), S=(0, -1), N=(0, 1))[side]
        z = float(r.z_at(f[0] * (out - .12), f[1] * (out - .12) + r.oy)) - .03
        s.node(f'gable_{r.key}_{side}')
        key = f'{r.key}/gable{side}'
        if side in 'EW':
            old = B.off; B.off = None
            side_gable(B, key, f[0], back, out, half, z, h_, wall=wall)
            B.off = old
        else:
            front_gable(B, key, f[1], back, out, half, z, h_, r.oy, wall)

    def rafters(s, r, hurt, bare):
        B, lod, n = s.B, s.lod, s.n
        mat = 'raw_wood' if not hurt else 'wood'
        z = -.125

        def bent(key, q, w, h, jag='', m=mat):
            if lod >= 2 or np.linalg.norm(q[2] - q[0]) < .5:
                B.beam(key, q[0], q[2], w, h, m, caps='0' if lod < 2 else '', jag=jag if lod < 2 else '')
            else:
                B.beam(key + 'a', q[0], q[1], w, h, m, caps='0')
                B.beam(key + 'b', q[1], q[2], w, h, m, caps='1' if '1' in jag else '', jag=jag)
        for pl in 'SENW':
            W = r.L[pl]
            for i, x in enumerate(np.arange(-W / 2 + .30, W / 2 - .25, .33)):
                if lod == 2 and i % 2 or lod == 3 and i % 5 != 2:
                    continue
                q = r.rafter(x, pl, z)
                if np.linalg.norm(q[2] - q[0]) < .3:
                    continue
                s.node(f'rafter_{r.key}{pl}{i}')
                if hurt:
                    if lod > 2:
                        continue
                    P = r.func(pl)(np.full(9, x + W / 2), np.linspace(.1, .9, 9) * r.S[pl])
                    if not s.gap(r, P, .05).any():
                        continue
                    brk = rng(f'{pl}{i}').rand() < .45
                    if brk:
                        q = r.rafter(x, pl, z, t1=(.40 + .2 * rng(f'b{pl}{i}').rand()) * r.tmax)
                    bent(f'{r.key}/rafter/{pl}{i}', q, .07, .09, '1' if brk else '', 'charred')
                else:
                    bent(f'rafter/{pl}{i}' if False else f'{r.key}/rafter/{pl}{i % 7}', q, .065, .085)
        O = V3(0, r.oy, 0)
        s.node(f'rafter_{r.key}_ridge')
        if r.tmax >= 1 and r.rx > .05 and (not hurt or lod < 2):
            B.beam(f'{r.key}/ridgepole', O + V3(-r.rx - .05, 0, r.z0 + r.h - .13), O + V3(r.rx + .05, 0, r.z0 + r.h - .13), .10, .13, mat, dens=.8)
        if bare or (hurt and lod < 2):
            for i, (sx, sy) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
                if hurt and i in (1, 3):
                    continue
                s.node(f'rafter_{r.key}_hip{i}')
                bent(f'{r.key}/hipraft/{i}', r.hip_pts(sx, sy, 3, .01, .99, z - .01), .09, .11, '', 'charred' if hurt else mat)
            if r.tmax >= 1:
                s.node(f'rafter_{r.key}_ties')
                xs = (-r.rx, r.rx) if r.rx > .3 else (0,)
                for i, x in enumerate(xs):
                    hy = r.d / 2 - .4
                    B.beam(f'{r.key}/tie/{i}', O + V3(x, -hy, r.z0 - .03), O + V3(x, hy, r.z0 - .03), .12, .13, mat, caps='01' if bare and lod < 2 else '', dens=.6)
                    B.beam(f'{r.key}/king/{i}', O + V3(x, 0, r.z0 + .03), O + V3(x, 0, r.z0 + r.h - .15), .10, .10, mat, caps='', dens=.6)
        if bare and lod < 3:
            for pl in 'SENW':
                sg = -1 if pl in 'SW' else 1
                t = .02
                zz = float(r.height(np.array(t), np.array(0.0))) - .19
                a, b = (r.w / 2 * .9, r.d / 2 * (1 - t)) if pl in 'SN' else (r.d / 2 * .9, r.w / 2 - t * r.runx)
                p0, p1 = (V3(-a, sg * b, zz), V3(a, sg * b, zz)) if pl in 'SN' else (V3(sg * b, -a, zz), V3(sg * b, a, zz))
                B.beam(f'{r.key}/purlin/{pl}', O + p0, O + p1, .06, .06, mat, dens=.6)

    # ---------------------------------------------------------------- front
    def porch(s, yw, y, x, half, z, h, back, door=1.42, noren=.56, nbase=None):
        """Flowing-gabled porch: wall line yw, post line y, posts at +-x, roof half-width, eave height z, rise h."""
        dmg = s.hurt
        B, lod = s.skin(dmg), s.lod
        b = s.BASE['h'] if nbase is None else nbase
        for sx in (-1, 1):
            s.node('porch_post_' + ('l' if sx < 0 else 'r'))
            B.beam(f'porch/post{sx}', (sx * x, y, b - .02), (sx * x, y, z), .125, .125, 'lacquer', caps='')
            if lod < 2:
                B.box(f'porch/foot{sx}', (sx * x, y, b + .03), (.20, .20, .09), 'stone_block', nudge=.012)
                B.box(f'porch/shoe{sx}', (sx * x, y, b + .12), (.137, .137, .09), 'bronze', faces='nsew')
                B.beam(f'porch/arm{sx}', (sx * x, y, z - .10), (sx * x, yw, z - .10), .09, .12, 'lacquer', caps='')
                B.box(f'porch/bracket{sx}', (sx * x, y, z), (.24, .15, .07), 'lacquer', faces='nsewb')
        s.node('porch_roof')
        w = half - .04
        B.beam('porch/beam', (-w, y, z - .085), (w, y, z - .085), .12, .145, 'lacquer', caps='01' if lod < 2 else '')
        if lod < 2:
            for sx in (-1, 1):
                B.box(f'porch/cap{sx}', (sx * (w + .005), y, z - .085), (.03, .132, .157), 'bronze', faces='nsewtb')
        gone = (lambda u, v, P: ~((P[..., 0] > half * .47) & (P[..., 1] < y + .14 + .1 * np.sin(P[..., 0] * 30)))) if dmg and lod < 3 else None
        curved_porch(B, 'porch/roof', 0, y - .22, back, half, z, h, mask=gone, broken=dmg)
        if gone:                # the bare boards where its tiles have slid off
            W, H = .75, half * .62
            t = lambda v: 1.02 - v / half
            p = B.patch('porch/bared', W, H, lambda u, v: np.stack([half * t(v), y - .22 + u, z + h * (.5 + .5 * np.cos(np.pi * np.clip(t(v), 0, 1.05))) + .05 * np.clip(t(v), 0, 1.1) ** 6 - .012], -1), 'plank_old', .8, along='u')
            B.sheet(p, np.linspace(0, W, 2), np.linspace(0, H, (8, 5, 3, 1)[lod] + 1), skirt=.03, rim='bl')
        if s.far or not noren:
            return
        s.node('noren')
        s.noren(0, yw - .105, z - .10, door, noren, dmg)

    def noren(s, xc, y, z, W, H, dmg, key='noren', n=None):
        B = s.B
        n = n or max(3, int(round(W / .285)))
        w = W / n
        if s.lod > 1:
            if key != 'noren':
                B.cloth(f'{key}/far', W, H, lambda u, v: np.stack([xc - W / 2 + u, 0 * u + y, z - H + v], -1), (1,) * 4, (1,) * 4, crests=[((i + .5) * w, H * .5, w * .33) for i in range(n)])
            return
        if s.lod == 0 and key != 'noren':
            B.patch(f'{key}/far', W, H, lambda u, v: np.stack([xc - W / 2 + u, 0 * u + y, z - H + v], -1), 'cloth', 1.0, crests=[((i + .5) * w, H * .5, w * .33) for i in range(n)])
        B.pole(f'{key}/rod', (xc - W / 2 - .02, y, z), (xc + W / 2 + .02, y, z), .014, mat='wood', segs=(6, 4, 3, 3), maxlod=1)
        for i in range(n):
            x0 = xc - W / 2 + i * w

            def f(u, v, x0=x0, i=i):
                d = (H - v) / H
                return np.stack([x0 + .006 + u * .97 + .006 * np.sin(v * 9 + i), y - .012 + .022 * d * np.sin(u / w * 6.28 + i * 1.7) + .03 * d * d * np.sin(i * 2.3 + 1), z - H + v], -1)
            m = None
            if dmg:
                if i == 3:
                    continue
                cut = (.10, .30, .06, 0, .36, .2, .1, .3)[i % 8]
                m = lambda u, v, P, cut=cut, i=i: v > cut * H / .56 + .10 * np.sin(u * 55 + i * 2)
            B.cloth(f'{key}/{i}', w, H, f, (5, 2, 1, 1), (5, 2, 1, 1), mask=m, crests=[(w / 2, H * .5, w * .33)])

    def banners(s, x, y, h=2.75, broken=True, z=0.0, tag=''):
        """A pair of war banners; the right one is snapped in the damaged state."""
        for sx, nm in ((-1, 'l'), (1, 'r')):
            s.node(f'nobori{tag}_{nm}')
            if s.hurt and sx > 0 and broken:
                nobori(s.skin(), f'nobori{tag}/r', x, y, h, side=-1, z=z, broken=True)
            else:
                nobori(s.skin(False), f'nobori{tag}/{nm}', sx * x, y, h, side=-sx, z=z)

    def lanterns(s, x, y, z=0.0, k=1.0):
        s.node('static_base')
        for sx in (-1, 1):
            stone_lantern(s.skin(False), f'lantern/{sx}', sx * x, y, z, k)

    def hang(s, key, x, y, z, both=True, r=.085):
        if s.lod < 3:
            for sx in (-1, 1) if both else (1,):
                if s.hurt and sx > 0 and both:
                    continue
                s.node(f'lantern_{key}{sx}'); chochin(s.skin(False), f'chochin/{key}{sx}', sx * x, y, z, r)

    # ---------------------------------------------------------------- sites and ruins
    def site1(s):
        B, b = s.skin(False), s.BASE
        z = b['h'] * .48
        oy = b.get('oy', 0.0)
        r = rng('stakes')
        fx, fy = s.SIZE[0] / 2 - .04, s.SIZE[1] / 2 - .04
        pts = [(-fx, -fy), (-fx * .35, -fy), (fx * .35, -fy), (fx, -fy), (fx, 0), (fx, fy), (0, fy), (-fx, fy), (-fx, 0)]
        for i, (x, y) in enumerate(pts):
            B.beam(f'stake/{i}', (x, y, -.12), (x + .02 * r.rand(), y, .42), .04, .04, 'raw_wood', dens=.7, caps='1', far=1.6)
            if s.lod < 2:
                a, e = V3(x, y, .36), V3(*pts[(i + 1) % len(pts)], .36)
                B.sweep(f'stake/r{i}', [a, (a + e) / 2 - Z * .05, e], np.array([(-1, 0), (0, 1), (1, 0), (0, -1), (-1, 0)]) * .009, 'rope', (None, None, 2, 2), (2, 2, 1, 1), dens=.5)
        st = s.STOREYS[0]
        for pl, (o, ex, n, L, cut, kinds) in st.sides.items():
            for i in range(len(kinds)):
                if s.lod < 3:
                    B.box(f'foot/{st.key}{pl}{i}', o + ex * cut[i] + Z * (z + .02), (.27, .27, .09), 'stone_block', faces='nsewt', dens=.7, nudge=.02)
        k = min(b['w'] / 3.7, 1.25)
        kd = min(b['d'] / 3.1, 1.25)
        Q = lambda x, y, zz=z: (x * k, oy + y * kd, zz)
        log_pile(B, 'site/logs', Q(-.85, .35), 1.45 * kd, 1.45, 6, .08)
        plank_pile(B, 'site/planks', Q(.75, -.45), 1.25 * k, .15, 8)
        stone_pile(B, 'site/stones', Q(1.05, .72), 9, .25 * k)
        stone_pile(B, 'site/stones2', (-b['w'] / 2 + .25, -s.SIZE[1] / 2 + .22, 0), 5, .20)
        sawhorse(B, 'site/horse', Q(-.35, -.85), .35)
        for i, (x, y, a, q) in enumerate(((.05, .95, .1, 0), (.12, .68, .0, 0), (.08, .82, .05, 1))):
            bale(B, f'site/bale{i}', Q(x, y, z + q * .22), a)
        B.pole('site/pole', Q(.2, .1, z - .1), V3(*Q(.2, .1, 1.75)) + [.04, .02, 0], .03, .024, 'bark', far=1.5)
        c = V3(*Q(.2, .1, 0))
        B.cloth('site/flag', .30, .42, lambda u, v: np.stack([c[0] + .05 + u, c[1] + .01 + .03 * np.sin(u * 14 + v * 4) * u / .3, 1.28 + v - .06 * u], -1), (6, 3, 1, 1), (4, 2, 1, 1), crests=[(.15, .21, .11)])

    def site23(s):
        B = s.skin(False)
        for i, (stages, xs, ys, z0, h, lev) in enumerate(s.SCAF):
            if s.n in stages:
                scaffold_up(B, f'scaf{i}', xs, ys, z0, h, lev)
        fy = -s.SIZE[1] / 2
        fx = s.SIZE[0] / 2
        log_pile(B, 'site/logs', (-fx + .65, -fy - .16, 0), 1.0, .05, 4 if s.n == 2 else 2, .07)
        if s.n == 2:
            stone_pile(B, 'site/stones2', (fx - .55, -fy - .16, 0), 5, .20)
            sawhorse(B, 'site/horse', (-fx + .62, fy + .16, 0), .1)
        else:
            plank_pile(B, 'site/planks', (fx - .7, -fy - .16, 0), .95, .03, 4)
            for i in range(3):
                tile_stack(B, f'site/tiles{i}', (-fx + .50 + .02 * i, fy + .16, .215 * i), 0, 5 - i)

    def debris(s):
        B, b = s.skin(False), s.BASE
        w, d, oy, h = b['w'] / 2, b['d'] / 2, b.get('oy', 0.0), b['h']
        inside = lambda o: abs(o[0]) < w + .03 and abs(o[1] - oy) < d + .03
        way = lambda o: abs(o[0]) < .75 and o[1] < oy - d + .3
        lim = lambda o: abs(o[0]) > s.SIZE[0] / 2 - .08 or abs(o[1]) > s.SIZE[1] / 2 - .08      # units walk right up to the edge
        fy, fx = -s.SIZE[1] / 2, s.SIZE[0] / 2
        for k, (x, y, n, sp) in enumerate(((w - .3, oy - d - .15, 26, .6), (w + .15, oy - .6, 20, .5), (-w - .15, oy + .8, 14, .5), (-.8, oy + d + .15, 10, .4))):
            shards(B, f'deb/{k}', (x, y, 0), n if s.lod == 0 else n // 2, sp, avoid=lambda o: inside(o) or way(o) or lim(o))
        for k, (x, y, z, n, sp) in enumerate(s.DEBRIS):
            shards(B, f'deb/in{k}', (x, y, z), n if s.lod == 0 else n // 2, sp)
        if s.lod < 3:
            e = min(w + .16, s.SIZE[0] / 2 - .15)
            B.beam('deb/b0', (e, oy - d + .05, .03), (w - .10, oy - d + .95, h + .42), .085, .095, 'charred', jag='01')
            B.beam('deb/b1', (w - .55, fy + .20, .045), (e - .04, oy - d + .35, .06), .08, .09, 'charred', jag='01')
            B.beam('deb/b3', (-e, oy + .3, .04), (-e + .06, oy + 1.1, .05), .075, .085, 'wood', jag='01')
        fr = [r for r in s.ROOFS if r.top == 'fish']
        if s.lod < 2 and fr and s.FISH_LOST:
            shachi(B, f'fish/{s.FISH_LOST}', (w - .85, fy + .15, .12), 1, fr[0].fish, rotz(1.62) @ rotx(1.45))


def front_gable(B, key, sy, y0, y1, half, z0, h, oy=0.0, wall='plaster'):
    """side_gable turned to a long side: sy -1 front, +1 back; y1 = its face, y0 = where it dies into the roof."""
    S, W = np.hypot(half, h), y1 - y0
    for sg in (1, -1):
        def f(u, v, sg=sg):
            t = v / S
            a = (y1 - u) if sg * -sy > 0 else (y0 + u)
            return np.stack([sg * half * (1 - t), oy + sy * a, z0 + h * (.82 * t + .18 * t * np.abs(t)) + .04 * np.clip(1 - t, 0, 1.2) ** 3], -1)
        tile_sheet(B, f'{key}/{sg}', W, S, f, rim='blr')
    p = B.patch(f'{key}/face', 2 * half, h, lambda u, v: np.stack([-sy * (u - half), np.full_like(u, oy + sy * (y1 - .11)), z0 + v], -1), wall, 1.0)
    B.sheet(p, [0, half, 2 * half], [0, h], clamp=lambda u: h * (1 - np.abs(u - half) / half) + 1e-4)
    for sg in (1, -1):
        B.beam(f'{key}/barge{sg}', (sg * (half + .02), oy + sy * (y1 - .02), z0 - .045), (0, oy + sy * (y1 - .02), z0 + h - .05), .04, .10, 'wood', caps='', faces='+-d' if B.lod < 2 else '+-')
    ridge_cap(B, f'{key}/ridge', [(0, oy + sy * (y1 + .02), z0 + h), (0, oy + sy * (y0 + y1) / 2, z0 + h), (0, oy + sy * y0, z0 + h)], .10, .10, nv=(2, 1, 1, 1))
    gegyo(B, f'{key}/gegyo', (0, oy + sy * (y1 + .012), z0 + h - .16), (0, sy, 0), .10)


def scaffold_up(B, key, xs, ys, z0, h, levels):
    """Pole scaffold on three sides, standing at z0 (the ground, or a lower roof) and h tall, with plank walks."""
    r = rng(key)
    (x0, x1), (y0, y1) = xs, ys
    corners = [V3(x0, y1, 0), V3(x0, y0, 0), V3(x1, y0, 0), V3(x1, y1, 0)]
    for i, p in enumerate(corners):
        B.pole(f'{key}/c{i}', p + Z * (z0 - .15), p + V3(.03 * (r.rand() - .5), .03 * (r.rand() - .5), z0 + h + .2 * r.rand()), .036, .028, 'bark', segs=(7, 5, 3, 3), far=1.4)
    for k in range(3):
        a, b = corners[k], corners[k + 1]
        d = unit(b - a); out = np.cross(d, Z); L = np.linalg.norm(b - a)
        m = max(2, int(round(L / 1.1)))
        ts = np.arange(1, m) / m
        if k == 1:
            ts = np.array([.24, .76]) if L > 2 else np.array([])
        for i, t in enumerate(ts):
            p = a + d * L * t
            B.pole(f'{key}/{k}p{i}', p + Z * (z0 - .15), p + V3(.04 * (r.rand() - .5), .04 * (r.rand() - .5), z0 + h + .25 * r.rand()), .034, .026, 'bark', segs=(7, 5, 3, 3), far=1.4)
            if B.lod < 2:
                for j, z in enumerate(levels):
                    B.box(f'{key}/{k}k{i}{j}', p + Z * (z0 + z), (.10, .10, .055), 'rope', faces='nsew', dens=.7, rot=.4)
        for j, z in enumerate(levels):
            zz = Z * (z0 + z)
            B.pole(f'{key}/{k}l{j}', a - d * .14 + out * .045 + zz, b + d * .14 + out * .045 + zz + Z * .03 * r.rand(), .028, .024, 'bark', segs=(6, 4, 3, 3), far=1.4, cap='both')
            if (j == len(levels) - 1 or j == 1) and k != 1:
                for q in range(2):
                    c = -out * (.07 + .15 * q) + zz + Z * .045
                    B.beam(f'{key}/{k}w{j}{q}', a + d * .05 + c, b - d * (.05 + .12 * q) + c, .135, .026, 'raw_wood', dens=.6, caps='01' if B.lod < 2 else '')
        if k != 1:
            B.pole(f'{key}/{k}x', a + d * L * .06 + Z * (z0 + .1) + out * .07, a + d * L * .62 + Z * (z0 + h - .1) + out * .07, .024, .02, 'bark', segs=(6, 4, 3, 3), far=1.4, cap='both')
    if z0 < .1:
        ladder(B, key + '/ladder', (x1 - .55, y0 - .36, 0), (x1 - .55, y0 + .02, levels[-1] + .15))


STATES = ['final', 'damaged', 'stage3', 'stage2', 'stage1', 'pieces']


def make(cls, out, tag, size=4096, bake_it=True, lods=4):
    from kit.bake import bake
    t0 = time.time()
    at, M = Atlas(size), {}
    states = [s for s in STATES if not (cls.UPGRADE and s in ('stage1', 'stage2'))]
    for lod in range(lods):
        for st in states:
            if st != 'pieces':
                M[st, lod] = cls(at, st, lod).B.mesh
            elif lod:           # falling pieces are only seen for moments: one level lighter throughout
                M[st, lod - 1] = cls(at, st, lod).B.mesh
    if lods == 4:
        M['pieces', 3] = M['pieces', 2]
    print(tag, 'patches', len(at.patches), 'density', round(at.pack(), 1), 'texels/m', round(time.time() - t0, 1), 's')
    os.makedirs(out, exist_ok=True)
    tex = {k: f'{k}.png' for k in ('albedo', 'normal', 'orm', 'emissive')}
    tris = {}
    for (st, lod), m in M.items():
        tris.setdefault(st, []).append(m.triangles())
        nm = tag if st == 'final' else f'{tag}_{st}'
        write_glb(f'{out}/{nm}_lod{lod}.glb', m, at, tex, nm, pivots=st == 'pieces')
    box = np.concatenate([c[3] for n in M['final', 0].nodes.values() for c in n])
    box = box[box[:, 2] > -.05]
    info = dict(footprint=cls.SIZE, metres_min=box.min(0).round(2).tolist(), metres_max=box.max(0).round(2).tolist(), triangles=tris, piece_nodes=len(M['pieces', 0].nodes) if lods > 1 else 0, texels_per_metre=round(at.density))
    for k, v in tris.items():
        print(' ', k, v)
    print('  box', info['metres_min'], info['metres_max'], 'pieces', info['piece_nodes'])
    json.dump(info, open(f'{out}/facts.json', 'w'), indent=1)
    if bake_it:
        bake(at, {st: M[st, 0] for st in states if st != 'pieces'}, out)
        for k in ('albedo', 'normal', 'orm', 'team', 'emissive'):
            os.remove(f'{out}/{k}_2k.png')
        print('  baked', round(time.time() - t0, 1), 's', flush=True)
