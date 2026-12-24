"""Grubfolk villagers on today's rig: farmer, porter, child. Heads and hands start from the MakeHuman CC0 body, clothes are ours."""
import sys, os
import numpy as np
from PIL import Image
from scipy.spatial import cKDTree
from kit import *
from mats import *
import mhbody
from mhbody import axis_angle
from hamlet import seam, logm

V3 = lambda *a: np.array(a, float); SK = '/mnt/project-files/assets-src/revamp/_shared/mhp/skins/'
WHO = {
    'farmer': dict(k=1.0, hs=1.0, rest=dict(asian=0, age=.85, weight=.62, muscle=.55), skin='old_caucasian_male/old_lightskinned_male_diffuse.png', tunic='#9a8255', trouser='#5d4c36', vest='#594a30', hair='#b9b2a4', big=1.0),
    'porter': dict(k=1.0, hs=1.0, rest=dict(asian=0, age=.62, weight=.78, muscle=.75), skin='middleage_caucasian_male/middleage_lightskinned_male_diffuse.png', tunic='#80704f', trouser='#4d4636', vest=None, hair='#5a3f28', big=.8),
    'child': dict(k=.68, hs=1.24, rest=dict(asian=0, weight=.62, muscle=.5, child=True), skin='young_caucasian_male/young_lightskinned_male_diffuse.png', tunic='#a24d36', trouser='#66573f', vest=None, hair='#6a4a30', big=.35)}


def tri(F): return np.array([t for f in F for t in ((f[0], f[1], f[2]), (f[0], f[2], f[3])) if len(f) == 4])


def person(sp, grip=None):
    """posed MakeHuman body with soft curled fingers; triangles; a dense cloud of (vertex pair weights, skin colour)"""
    b = sp['big']; m = {}
    for s in 'lr': m.update({f'ears/{s}-ear-scale-incr': .9 * b, f'ears/{s}-ear-wing-incr': .5 * b, f'cheek/{s}-cheek-volume-incr': .7})
    m.update({'nose/nose-volume-incr': .8 * b, 'nose/nose-point-width-incr': .9 * b, 'nose/nose-scale-horiz-incr': .5 * b, 'head/head-round': .5, 'chin/chin-width-incr': .4 * b, 'head/head-fat-incr': .5})
    r = mhbody.Rest(gender=1.0, mods=m, **sp['rest']); p = mhbody.Pose(r)
    for s in 'LR':
        for f in range(1, 6):
            for j in range(1, 4):
                n = f'finger{f}-{j}.{s}'; d = r.dir(n); pal = nz(np.cross(r.J(f'finger5-1.{s}') - r.J(f'finger2-1.{s}'), r.dir(f'finger3-1.{s}'))) * (1 if s == 'L' else -1)
                ax = nz(np.cross(d, -pal)) if f > 1 else nz(np.cross(d, -pal)) ; p.local[n] = axis_angle(ax, np.radians((38 if f > 1 else 14) if s not in (grip or '') else (72 if f > 1 else 34)))
    V = p.solve(); F = tri(r.F); return r, p, V, F


def cloud(r, V, sp):
    img = np.asarray(Image.open(SK + sp['skin']).convert('RGB'), float) / 255; h, w = img.shape[:2]; P, C = [], []; g = np.linspace(.03, .97, 7)
    F, FT = np.array([f for f in r.F if len(f) == 4]), np.array([f for f in r.FT if len(f) == 4]); a, t = V[F], r.VT[FT]
    for u in g:
        for v in g:
            q = np.array([(1 - u) * (1 - v), u * (1 - v), u * v, (1 - u) * v]); P.append(np.einsum('i,nij->nj', q, a)); uv = np.einsum('i,nij->nj', q, t); C.append(img[np.clip(((1 - uv[:, 1]) * h).astype(int), 0, h - 1), np.clip((uv[:, 0] * w).astype(int), 0, w - 1)])
    return np.concatenate(P), np.concatenate(C)


def skinmat(P, C, sp, head):
    T_ = cKDTree(P)
    def f(c):
        d, i = T_.query(c.P, k=3, workers=-1); q = 1 / (d + 1e-5); col = (C[i] * q[..., None]).sum(1) / q.sum(1)[:, None]; X = c.P.astype(float); n = noise(X, 60 / sp['k'], 4, 3); col = mix(col, col * hx('#f3dcb4') * 1.05, .35); po = cells(X, 900 / sp['k'], 5)[:, 0]
        if not head: col = mix(col, hx('#6d5138'), ss(.45, .75, n) * .35)
        return dict(c=col * (.80 + .20 * n + .1 * po)[:, None] * (.7 + .3 * ss(.1, .7, c.ao))[:, None], h=(po * .0004 + n * .0008) * sp['k'], r=.52 + .15 * n)
    return f


def crop(V, F, keep, n, M, mat, **kw):
    f = F[keep[F].all(1)]; u, i = np.unique(f, return_inverse=True); v, f = V[u] @ M[:3, :3].T + M[:3, 3], i.reshape(-1, 3); v, f = simp(v, f, n); kw["flow"] = np.tile(kw["flow"], (len(v), 1)).astype(float); return Part(v, f, mat, crease=180, **kw)


def cloth(base, sp, weave=900, patch=(), wrinkle=.006, stripe=None):
    """homespun: weave, folds, dirt at the hem, darned patches with lime stitches"""
    k = sp['k']
    def f(c):
        P = c.P.astype(float); a = np.arctan2(P[:, 0], P[:, 2] + 1e-6) * .2; w = np.abs(np.sin(a * weave)) * .5 + np.abs(np.sin(P[:, 1] * weave)) * .5; n = noise(P, 7 / k, 5, 3); fo = strands(P, c.flow.astype(float), 26 / k, .22 * k, 16, 7); col = hx(base) * (.70 + .22 * w + .35 * (n - .4) + .25 * (fo - .5))[:, None]; h = w * .0004 + fo * wrinkle
        for (x, y, z, r, cl) in patch:
            q = np.maximum(np.abs(P[:, 0] - x * k), np.abs(P[:, 1] - y * k) * .9) + (n - .5) * .012 * k; on = (np.sign(P[:, 2]) == np.sign(z)) * 1.; pt = ss(r * k, r * k * .96, q) * on; col = mix(col, hx(cl) * (.7 + .25 * w + .3 * (n - .4))[:, None], pt); st = ss(.006 * k, .003 * k, np.abs(q - r * k)) * on * (np.sin((P[:, 0] + P[:, 1]) * 420 / k) > -.1); col = mix(col, hx('#9fbd4c'), st); h = h + pt * .002 + st * .002
        fd = ss(.5, .8, noise(P, 3 / k, 4, 50)); col = mix(col, col * .65 + .22, fd * .3); mud = ss(.42 * k, .06 * k, P[:, 1] + (n - .5) * .3 * k); col = mix(col, hx('#4a3a28'), mud * .55); return dict(c=col * (.66 + .34 * ss(.1, .75, c.ao))[:, None], h=h * k, r=.93 + 0 * n)
    return f


def hairmat(col, k):
    def f(c): P = c.P.astype(float); s = strands(P, c.flow.astype(float), 420 / k, .05 * k, 16, 3); s2 = strands(P, c.flow.astype(float), 120 / k, .1 * k, 12, 5); return dict(c=hx(col) * (.35 + .75 * s + .35 * s2)[:, None] * (.6 + .4 * ss(.1, .7, c.ao))[:, None], h=(s * .001 + s2 * .004) * k, r=.62 + .2 * (1 - s))
    return f


def straw_hat(c):
    t = c.attr; P = c.P.astype(float); r = np.hypot(c.L[:, 0], c.L[:, 2]); th = np.arctan2(c.L[:, 0], c.L[:, 2]); row = r * 95 + c.L[:, 1] * 75; a = np.abs(np.sin(row * np.pi)); pl = np.sin(th * 110 + np.floor(row) * 2.1); n = noise(P, 12, 4, 3); return dict(c=mix(hx('#7d5f2c'), hx('#dcbc74'), a * .55 + .2 * pl + n * .45) * (.6 + .4 * ss(.1, .7, c.ao))[:, None], h=a * .0016 + pl * a * .0008, r=.82 + 0 * n)


def rb(a, b): return mhbody.rot_between(nz(a), nz(b))
def ik(sh, target, l1, l2, pole):
    """two-bone reach: directions of the upper and lower arm"""
    d = target - sh; n = min(np.linalg.norm(d), (l1 + l2) * .995); u = nz(d); c = (l1 * l1 + n * n - l2 * l2) / (2 * l1 * n); p = nz(pole - u * (u @ pole)); up = u * c + p * np.sqrt(max(0, 1 - c * c)); return up, nz(u * n - up * l1)


def reposes(rig, kind, k):
    """today's clips bend the elbows backwards; these are the arms again, elbows the right way (Spine's own frame)"""
    sm = lambda x: x * x * (3 - 2 * x); X = lambda a: axis_angle([1, 0, 0], np.radians(a)); Z = lambda a: axis_angle([0, 0, 1], np.radians(a))
    def arm(clips, s, fn):
        """fn(t) -> upper and lower arm rotations in the body's frame"""
        n = 'L' if s > 0 else 'R'; rig.pose(clips, f'Arm.{n}.U', lambda t: fn(t)[0]); rig.pose(clips, f'Arm.{n}.L', lambda t: fn(t)[0].T @ fn(t)[1])
    ru = lambda s: V3(.06 * s, -.20, 0); rl = lambda s: V3(.02 * s, -.18, .02); sh = lambda s: V3(.2 * s, .8, 0) * k
    def reach(s, target, pole): a, b = ik(sh(s), target, .209 * k, .185 * k, pole); return rb(ru(s), a), rb(rl(s), b)
    swing = lambda s, amp, ph, bend: lambda t: (lambda a: (X(-a) @ Z(6 * s), X(-a - bend) @ Z(2 * s)))(amp * np.sin(2 * np.pi * (t + ph)))
    P2 = 2 * np.pi
    if kind == 'porter':
        strap = lambda s: lambda t: reach(s, V3(.150 * s, .735, .205), V3(.8 * s, -.6, -.3))
        for s in (1, -1): arm(('Idle', 'Walk', 'Run', 'Cheer'), s, strap(s))
        def brow(t):
            d = sm(t / .2) if t < .2 else 1. if t < .7 else 1 - sm((t - .7) / .3); q = V3(-.150, .735, .205) * (1 - d) + V3(-.105 + .035 * np.sin(P2 * t * 3) * d, 1.035, .185) * d + V3(-.10, 0, .07) * np.sin(np.pi * d); return reach(-1, q, V3(-1, -.35 - .2 * d, .1))
        arm(('Cheer',), -1, brow)
    elif kind == 'child':
        for s in (1, -1):
            arm(('Idle',), s, swing(s, 3, 0 if s > 0 else .5, 14)); arm(('Walk',), s, swing(s, 24, .5 if s > 0 else 0, 26)); arm(('Run',), s, swing(s, 48, .5 if s > 0 else 0, 78))
            def wave(t, s=s): w = np.sin(P2 * t * 2 + (0 if s > 0 else 1)); return rb(ru(s), V3(s * (.80 + .12 * w), .52 - .1 * w, .12)), rb(rl(s), V3(s * (.22 + .45 * w), .9, .12))
            arm(('Cheer',), s, wave)
    else:
        hoe = lambda up, tot: (X(up) @ Z(-4), X(tot))
        arm(('Idle',), -1, lambda t: hoe(4, -84 + 1.5 * np.sin(P2 * t))); arm(('Walk',), -1, lambda t: hoe(2 + 6 * np.sin(P2 * t), -88 + 4 * np.sin(P2 * t))); arm(('Run',), -1, lambda t: hoe(-8 + 10 * np.sin(P2 * t), -112 + 5 * np.sin(P2 * t)))
        for c, a, b in (('Idle', 2, 14), ('Walk', 22, 24), ('Run', 42, 70)): arm((c,), 1, swing(1, a, .5, b))
        cyc = lambda t: .5 - .5 * np.cos(P2 * t); ch = lambda t: hoe(-62 + 58 * cyc(t), -138 + 126 * cyc(t)); arm(('Cheer',), -1, ch)
        def other(t):
            d = cyc(t); return reach(1, (V3(.20, .60, .20) * (1 - d) + V3(.13, .47, .24) * d) * k, V3(1, -.3, -.5))          # the free hand steadies in front: it is too short to cross to the shaft
        arm(('Cheer',), 1, other)


def make(kind):
    sp = WHO[kind]; k, hs = sp['k'], sp['hs']; S = lambda *p: V3(*p) * k; P = []
    r, ps, V, F = person(sp, {'farmer': 'R', 'porter': 'LR'}.get(kind)); cp, cc = cloud(r, V, sp)
    # ---- head: chin at .885, crown at 1.185 (in the 1.2 m folk's metres)
    nk = ps.pt('neck01'); hd = ps.pt('head'); top = V[:, 1].max(); wm = r.W[:, [r.bi[n] for n in r.names if n.startswith(('head', 'neck', 'jaw', 'eye', 'levator', 'oculi', 'orbic', 'oris', 'risor', 'temporal', 'tongue', 'special'))]].sum(1)
    chin = V[(np.abs(V[:, 0]) < .01) & (wm > .5)]; chin = chin[chin[:, 2] > np.percentile(chin[:, 2], 60)][:, 1].min(); s = .305 * hs * k / (top - max(chin, top - .27)); keep = (wm > .5) & (V[:, 1] > nk[1] - .005); c0 = V3(0, top, hd[2] + .02); M = T(V3(0, (.885 + .305) * k + (hs - 1) * .24 * k, .012 * k)) @ np.diag([s * 1.04, s, s, 1.]) @ T(-c0)
    A = lambda X: X @ M[:3, :3].T + M[:3, 3]; q = cp[:, 1] > nk[1] - .1; hm = skinmat(A(cp[q]), cc[q], sp, True); H = crop(V, F, keep, 5200, M, hm, bone=['Head', 'Neck'], share=2.0, dens=1.5, flow=(0, -1, 0)); P.append(H)
    hv = A(V[keep]); hc = V3(0, (hv[:, 1].max() + hv[:, 1].min()) / 2 + .04 * k, np.median(hv[:, 2])); eyes = []
    for sd in 'LR':
        e = A(ps.pt(f'eye.{sd}')[None])[0]; er = .0125 * s * 1.0; eyes.append(e); ec = e
        def em(c, e=ec, er=er):
            d = nz(c.P - e); a = np.degrees(np.arccos(np.clip(d @ nz(V3(0, -.02, 1)), -1, 1))); n = noise(c.P.astype(float), 500, 2, 3); col = mix(hx('#f4ebdc'), hx('#8a6a3c') * (.6 + .9 * n[:, None]), ss(27, 24, a)); col = mix(col, hx('#050404'), ss(10, 8.5, a)); col = mix(col, hx('#1c130c'), ss(22, 25, a) * ss(29, 26, a) * .7); return dict(c=col, h=0, r=.06)
        P.append(ball(e, er, em, res=2, bone='Head', keep=1, dens=2.5))
    # ---- hands and forearms
    grips = {}
    for sd, x in (('L', 1), ('R', -1)):
        w, el, k3, i2, l5 = ps.pt(f'wrist.{sd}'), ps.pt(f'lowerarm01.{sd}'), ps.pt(f'finger3-1.{sd}'), ps.pt(f'finger2-1.{sd}'), ps.pt(f'finger5-1.{sd}'); d = nz(w - el); th = nz(i2 - l5); th = nz(th - d * (th @ d)); src = np.stack([d, th, np.cross(d, th)], 1)
        el2, w2 = S(.26 * x, .60, 0), S(.279 * x, .435, .018); D = nz(w2 - el2); Th = nz(V3(-.25 * x, 0, 1)); Th = nz(Th - D * (Th @ D)); dst = np.stack([D, Th, np.cross(D, Th)], 1); R = dst @ src.T; hsz = .92 * k * (1.12 if kind == 'child' else 1)
        M2 = T(w2, R * hsz) @ T(-w); arm = r.W[:, [r.bi[n] for n in r.names if n.endswith('.' + sd) and n.startswith(('lowerarm', 'wrist', 'metacarpal', 'finger'))]].sum(1); ok = (arm > .6) & ((V - w) @ d > -.17); B2 = lambda X: X @ M2[:3, :3].T + M2[:3, 3]; q = (cp - w) @ d > -.2; q &= np.sign(cp[:, 0]) == x
        grips[sd] = lambda X, M=M2: M[:3, :3] @ X + M[:3, 3]
        P.append(crop(V, F, ok, 1500, M2, skinmat(B2(cp[q]), cc[q], sp, False), bone=f'Arm.{sd}.L', share=1.0, flow=(0, -1, 0)))
    # ---- clothes
    fat = 1.0 if kind != 'child' else .96; h = .0065 * k
    tw = lambda V_: nz(np.stack([V_[:, 0] * .25, -1 + 0 * V_[:, 0], V_[:, 2] * .2], 1))
    L = Body(); n = len(L.q); L.chain([S(.095, .52, 0), S(.105, .40, .005), S(.102, .27, .012), S(.102, .17, .004), S(.100, .12, 0)], [.100 * k, .092 * k, .076 * k, .072 * k, .064 * k], k=.02 * k); L.mirror(n); L.ell(S(0, .52, 0), S(.17, .10, .15), k=.04 * k)
    v, f = L.mesh(h, 2600, .004 * k, 14 / k); P.append(Part(v, f, cloth(sp['trouser'], sp, patch=[(.105, .29, 1, .042, '#7f7350')], wrinkle=.012), bone=['Root', 'Leg.L.U', 'Leg.L.L', 'Leg.R.U', 'Leg.R.L'], flow=tw(v), crease=180))
    B = Body(); B.ell(S(0, .705, .0), S(.205 * fat, .175, .165 * fat), k=.05 * k).ell(S(0, .61, .035), S(.205 * fat, .15, .175 * fat), k=.05 * k).cone(S(0, .60, .0), S(0, .425, .0), .205 * k * fat, .238 * k * fat, k=.04 * k, sq=.90).cone(S(0, .84, -.005), S(0, .885, .0), .085 * k, .078 * k, k=.04 * k)
    n = len(B.q); B.chain([S(.150, .815, -.005), S(.205, .79, 0), S(.243, .69, .0), S(.262, .59, .002), S(.270, .545, .007)], [.082 * k, .080 * k, .070 * k, .066 * k, .070 * k], k=.03 * k); B.mirror(n)
    B.ell(S(0, .30, 0), S(.60, .118, .60), k=.004 * k, cut=True).ell(S(0, .40, 0), S(.218, .13, .196), k=.01 * k, cut=True); n = len(B.q); B.cone(S(.273, .50, .010), S(.268, .548, .006), .066 * k, .054 * k, k=.008 * k, cut=True); B.mirror(n); v, f = B.mesh(h, 5200, .005 * k, 13 / k)
    v[:, [0, 2]] *= (1 + .035 * np.sin(np.arctan2(v[:, 0], v[:, 2]) * 9 + 1) * ss(.60 * k, .42 * k, v[:, 1]) * (np.abs(v[:, 0]) < .25 * k))[:, None]
    P.append(Part(v, f, cloth(sp['tunic'], sp, patch=[(.12, .47, 1, .050, '#7e8a55'), (-.12, .74, 1, .038, '#8f8c58'), (.05, .66, -1, .055, '#6f6748')], wrinkle=.012), bone=['Root', 'Spine', 'Neck', 'Arm.L.U', 'Arm.L.L', 'Arm.R.U', 'Arm.R.L', 'Leg.L.U', 'Leg.R.U'], flow=tw(v), crease=180, share=1.2))
    ring = lambda y, a, b, z=0, m=22: np.array([S(a * np.sin(t), y, z + b * np.cos(t)) for t in np.linspace(0, 2 * np.pi, m + 1)[:-1]])
    # hem and cuff stitching in grub-lime
    tv = v; hem = v[(v[:, 1] > .428 * k) & (v[:, 1] < .455 * k)]; ha_ = np.arctan2(hem[:, 0], hem[:, 2]); hr_ = np.hypot(hem[:, 0], hem[:, 2])
    for i in range(34): t = i * 2 * np.pi / 34 - np.pi; q = np.abs(np.angle(np.exp(1j * (ha_ - t)))) < .12; e = hr_[q].max() / k + .001 if q.any() else .22; a, z = np.sin(t) * e, np.cos(t) * e; P.append(tube([S(a * .985, .427, z * .985), S(a * 1.012, .440, z * 1.012), S(a * .985, .454, z * .985)], .0045 * k, seam, sides=4, n=3, prism=False, keep=0, bone=['Root', 'Leg.L.U', 'Leg.R.U'], share=.5))
    # belt, buckle, pouch, knife
    q = ring(.575, .222 * fat, .205 * fat, .018, 26); q[:, 1] += .008 * k * np.sin(np.arange(26) * .7); bl = tube(q, .021 * k, 'leather', sides=8, closed=True, squash=.32, side=(0, 1, 0), bone=['Root', 'Spine'], keep=2); P.append(bl); P.append(tube([S(-.026, .552, .226 * fat), S(.026, .552, .226 * fat), S(.026, .600, .226 * fat), S(-.026, .600, .226 * fat)], .0055 * k, 'iron', sides=6, closed=True, bone='Root', keep=0))
    b = Body().ell(S(.165, .515, .150), S(.045, .055, .032), k=.01).ell(S(.167, .535, .158), S(.047, .034, .034), k=.006); v, f = b.mesh(.004 * k, 260); P.append(Part(v, f, 'leather', bone='Root', keep=1, crease=180)); P.append(ball(S(.176, .522, .193), .007 * k, 'bone', res=1, bone='Root', keep=0))
    # neckerchief or collar roll
    q = ring(.872, .092, .090, .006, 18); q[:, 1] -= .016 * k * np.cos(np.linspace(0, 2 * np.pi, 19)[:-1]); P.append(tube(q, .020 * k, cloth('#8a8f62' if kind != 'child' else '#c9b98f', sp, wrinkle=.008), sides=8, closed=True, lump=.16, seed=4, bone=['Spine', 'Neck'], keep=2, crease=180))
    fz = lambda x, y, off: max(float(v_[np.hypot(v_[:, 0] - x, v_[:, 1] - y) < .02][:, 2].max()) for v_ in (tv,)) + off
    if sp['vest']:       # quilted, open down the front
        Q = Body(); Q.ell(S(0, .705, -.004), S(.232, .185, .196), k=.05).ell(S(0, .60, .030), S(.231, .13, .204), k=.05).cone(S(0, .84, -.01), S(0, .872, -.008), .100, .092, k=.03); n = len(Q.q); Q.ell(S(.165, .795, -.005), S(.085, .062, .085), k=.03); Q.mirror(n)
        Q.ell(S(0, .705, .0), S(.212, .20, .173), k=.004, cut=True).ell(S(0, .60, .034), S(.212, .16, .182), k=.004, cut=True).ell(S(0, .93, .02), S(.105, .115, .11), k=.01, cut=True).ell(S(0, .40, 0), S(.6, .12, .6), k=.006, cut=True)
        n = len(Q.q); Q.ell(S(.265, .74, 0), S(.066, .105, .095), k=.01, cut=True); Q.mirror(n); Q.ell(S(0, .66, .22), S(.080, .34, .14), k=.006, cut=True).ell(S(0, .87, .15), S(.105, .11, .11), k=.02, cut=True); v, f = Q.mesh(.0055, 3000)
        def quilt(c):
            X = c.P.astype(float); a = np.arctan2(X[:, 0], X[:, 2]) * .21; u, w = (a + X[:, 1]) * 17, (a - X[:, 1]) * 17; g = np.minimum(np.abs(np.sin(u * np.pi)), np.abs(np.sin(w * np.pi))); o = leather(c); n = noise(X, 8, 4, 3); return dict(c=o['c'] * hx('#c9bd98') * (.6 + .4 * ss(0, .5, g))[:, None], h=o['h'] + ss(0, .7, g) * .006, r=.78 + 0 * n)
        P.append(Part(v, f, quilt, bone='Spine', crease=60, keep=2, share=1.1))
        for i in range(5): y = .615 + i * .040; z = lambda x, o: fz(x, y, o); P.append(tube([V3(-.078, y + .01, z(-.078, .034)), V3(-.03, y + .003, z(-.03, .020)), V3(.03, y + .003, z(.03, .020)), V3(.078, y + .012, z(.078, .034))], .0055, seam, sides=5, n=7, bone='Spine', keep=0)); [P.append(ball(V3(s_ * .084, y + .011, z(s_ * .084, .032)), (.010, .010, .007), 'bone', res=1, bone='Spine', keep=0)) for s_ in (-1, 1)]
    # boots
    for sd, x in (('L', 1), ('R', -1)):
        b = Body(); b.chain([S(.100 * x, .215, .002), S(.100 * x, .10, .0)], [.074 * k, .060 * k], k=.02 * k).cone(S(.100 * x, .055, -.022), S(.106 * x, .042, .095), .056 * k, .052 * k, k=.03 * k).ell(S(.108 * x, .044, .115), S(.058, .046, .050), k=.02 * k).cone(S(.1 * x, .24, .002), S(.1 * x, .20, .002), .064 * k, .058 * k, k=.004 * k, cut=True).ell(S(.1 * x, -.10, .03), S(.4, .10, .4), k=.003 * k, cut=True); v, f = b.mesh(.0055 * k, 900, .002 * k, 30 / k); P.append(Part(v, f, 'leather', bone=f'Leg.{sd}.L', crease=70))
        o = [S(x * (.104 + .066 * np.cos(t) * (1 + .06 * np.sin(t))), 0, .038 + .128 * np.sin(t)) for t in np.linspace(0, 2 * np.pi, 19)[:-1]]; P.append(loft(np.array([np.array(o), np.array(o) + S(0, .016, 0)]), 'darkwood', crease=40, bone=f'Leg.{sd}.L', keep=1)); q = np.array([S(.1 * x + .067 * np.cos(t), .165 + .006 * np.sin(3 * t), .001 + .067 * np.sin(t)) for t in np.linspace(0, 2 * np.pi, 15)[:-1]]); P.append(tube(q, .009 * k, 'rope', sides=5, closed=True, bone=f'Leg.{sd}.L', keep=1))
    # ---- hair and hats
    c = hc; hw = np.percentile(np.abs(hv[:, 0]), 88); hz = np.ptp(hv[hv[:, 1] > c[1]][:, 2]) / 2; zc = (hv[hv[:, 1] > c[1] + .03 * k][:, 2].max() + hv[hv[:, 1] > c[1]][:, 2].min()) / 2; tp = hv[:, 1].max(); K = k * hs; rg = np.random.default_rng(5)
    def flowh(v): d = v - V3(0, tp - .02 * K, zc); return nz(np.stack([d[:, 0], -np.abs(d[:, 1]) - .6 * np.hypot(d[:, 0], d[:, 2]), d[:, 2]], 1))
    b = Body(); b.ell(V3(0, tp - .115 * K, zc - .006 * K), V3(hw * 1.13, .128 * K, hz * 1.09), k=.02 * K).ell(V3(0, tp - .185 * K, zc - .05 * K), V3(hw * .98, .10 * K, hz * .78), k=.03 * K)
    b.cone(V3(0, tp - .40 * K, zc + hz * 1.25), V3(0, tp - .12 * K, zc + hz * 1.45), .125 * K, .085 * K, k=.02 * K, cut=True); n = len(b.q); b.cone(V3(hw * .9, tp - .30 * K, zc + .05 * K), V3(hw * 1.2, tp - .165 * K, zc + .03 * K), .055 * K, .036 * K, k=.012 * K, cut=True); b.mirror(n); v, f = b.mesh(.0055 * K, 1700, .010 * K, 26 / K); P.append(Part(v, f, hairmat(sp['hair'], K), bone='Head', crease=180, flow=flowh(v), keep=3, share=1.1))
    if kind == 'child':
        for i in range(46):
            a = rg.uniform(0, 6.28); e = rg.uniform(.25, 1.35); d = V3(np.sin(a) * np.sin(e), np.cos(e), np.cos(a) * np.sin(e)); p0 = V3(0, tp - .115 * K, zc) + d * V3(hw * 1.05, .118 * K, hz * 1.02)
            if d[2] > .5 and d[1] < .62: continue
            g = nz(V3(d[0], -.55, d[2]) + rg.uniform(-.35, .35, 3)); P.append(tube([p0, p0 + g * .035 * K + d * .010 * K, p0 + g * .075 * K + d * rg.uniform(-.002, .010) * K], [.013 * K, .011 * K, .002 * K], hairmat(sp['hair'], K), sides=5, n=5, squash=.45, bone='Head', keep=0, prism=False, share=.5))
    elif kind == 'farmer':
        y0 = tp - .085; a = np.linspace(0, 2 * np.pi, 29)[:-1]; R = []
        for rr, y in ((.02, .165), (.075, .160), (.112, .125), (.128, .070), (.134, .022), (.20, -.002), (.285, -.030), (.318, -.046), (.315, -.054), (.20, -.012), (.137, .010), (.125, .055), (.06, .13)): R.append(np.stack([rr * np.sin(a) * 1.0, y + .012 * np.sin(a * 2 + 1) * (rr / .3) ** 2 + .006 * np.sin(a * 5) * (rr / .3) ** 2, rr * np.cos(a) * 1.04], 1))
        kx = max(1, (hw * 1.13) / .118); ha = loft(np.array(R) * [kx, 1, kx], straw_hat, bone='Head', crease=60, share=1.3).move(T((0, y0, zc), rot((1, 0, 0), -5))); qa = a[::4]; ha.prism = loft(np.array([np.stack([rr * np.sin(a[::3]), y + 0 * a[::3], rr * np.cos(a[::3])], 1) for rr, y in ((.03, .165), (.114, .125), (.136, .018), (.318, -.046), (.300, -.064), (.10, -.045))]) * [kx, 1, kx], straw_hat, bone='Head', crease=60).move(T((0, y0, zc), rot((1, 0, 0), -5))); P.append(ha)
        q = np.stack([.1375 * kx * np.sin(a), .030 + 0 * a, .143 * kx * np.cos(a)], 1); P.append(tube(q, .016, cloth('#8aa540', sp, wrinkle=.004), sides=6, closed=True, squash=.35, side=(0, 1, 0), bone='Head', keep=2).move(T((0, y0, zc), rot((1, 0, 0), -5))))
        for i in range(26): t = rg.uniform(0, 6.28); d = V3(np.sin(t), 0, np.cos(t)); o = V3(0, y0 - .046, zc) + d * .310 * kx; P.append(tube([o, o + d * rg.uniform(.01, .03) + V3(rg.uniform(-.01, .01), rg.uniform(-.012, .008), 0)], [.0028, .0010], 'straw', sides=3, n=2, prism=False, bone='Head', keep=0, share=.3).move(T((0, y0, zc)) @ T((0, 0, 0), rot((1, 0, 0), -5)) @ T((0, -y0, -zc))))
        # moustache
        mz = hv[(np.abs(hv[:, 0]) < .01 * K) & (hv[:, 1] < c[1] - .02)]; nt = hv[np.argmax(hv[:, 2])]
        for s_ in (1, -1): P.append(tube([V3(s_ * .004, nt[1] - .026, nt[2] - .026), V3(s_ * .026, nt[1] - .036, nt[2] - .030), V3(s_ * .050, nt[1] - .060, nt[2] - .050)], [.015, .017, .003], hairmat('#cfc8b8', 1), sides=7, n=7, lump=.12, bone='Head', keep=1))
    else:
        b = Body(); b.ell(V3(.012, tp - .055, zc - .012), V3(hw * 1.24, .092, hz * 1.17), k=.02).ell(V3(.035, tp + .012, zc - .045), V3(.07, .040, .075), k=.04).ell(V3(0, tp - .112 - .15, zc), V3(.5, .15, .5), k=.006, cut=True); v, f = b.mesh(.006, 1300, .006, 16); P.append(Part(v, f, cloth('#66744c', sp, wrinkle=.008), bone='Head', crease=180, flow=flowh(v)))
        a = np.linspace(0, 2 * np.pi, 21)[:-1]; P.append(tube(np.stack([hw * 1.22 * np.sin(a), tp - .100 + .008 * np.cos(a), zc - .012 + hz * 1.16 * np.cos(a)], 1), .017, cloth('#7f9440', sp, wrinkle=.004), sides=8, closed=True, lump=.10, seed=3, bone='Head', keep=2, crease=180))
    # ---- what they carry
    if kind == 'farmer':
        kn = np.mean([grips['R'](ps.pt(f'finger{f}-2.R')) for f in (2, 3, 4, 5)], 0); wr = S(-.279, .435, .018); g_ = kn * .72 + np.mean([grips['R'](ps.pt(f'finger{f}-3.R', 'tail')) for f in (2, 3, 4, 5)], 0) * .28; hx0, hy0 = g_[0], g_[1]; Y = lambda z, dy=0, dx=0: (hx0 + dx, hy0 + dy, g_[2] + z)
        P.append(tube([Y(-.52), Y(-.1, .004), Y(.35, -.003), Y(.76)], [.0155, .0145, .014, .013], 'pale', sides=8, n=11, lump=.06, bone='Arm.R.L', keep=3)); P.append(tube([Y(.70), Y(.775)], [.022, .020], 'iron', sides=8, n=2, bone='Arm.R.L', keep=1, crease=50))
        G = np.array([[Y(.738 - .10 * t ** 1.8, -.165 * t, w * u) for u in (-1, -.4, .4, 1)] for t, w in ((0, .016), (.2, .020), (.5, .040), (1, .052))]); P.append(sheet(G, .008, 'iron', bone='Arm.R.L', crease=40))
    if kind == 'porter':
        b = Body(); b.ell((0, .72, -.235), (.185, .215, .135), k=.06).ell((.02, .62, -.245), (.19, .13, .15), k=.05).ell((-.03, .84, -.225), (.13, .11, .10), k=.05).cone((0, .92, -.215), (.004, .955, -.215), .046, .036, k=.03).ell((.006, 1.0, -.215), (.075, .032, .062), k=.012); v, f = b.mesh(.0065, 2300, .010, 12); P.append(Part(v, f, cloth('#b09a6e', sp, weave=600, wrinkle=.022, patch=[(.05, .70, -1, .05, '#8a7a55')]), bone='Spine', crease=180, flow=tw(v)))
        for y in (.955, .966, .976): a = np.linspace(0, 2 * np.pi, 13)[:-1]; P.append(tube(np.stack([.004 + .041 * np.sin(a), y + 0 * a, -.215 + .041 * np.cos(a)], 1), .0065, 'rope', sides=5, closed=True, bone='Spine', keep=1))
        for s_ in (1, -1): P.append(tube([(.09 * s_, .90, -.18), (.115 * s_, .915, -.07), (.125 * s_, .88, .08), (.128 * s_, .77, .168), (.135 * s_, .65, .198), (.175 * s_, .60, .10), (.185 * s_, .60, -.07), (.15 * s_, .60, -.20)], .016, 'leather', sides=6, n=22, squash=.35, side=(1, 0, 0), bone='Spine', keep=2))
        a = np.linspace(0, 2 * np.pi, 25)[:-1]; P.append(tube(np.stack([.197 * np.sin(a), .68 + .02 * np.sin(2 * a), -.24 + .150 * np.cos(a)], 1), .009, 'rope', sides=6, closed=True, bone='Spine', keep=1))
    TA = {'Root': (S(0, .47, 0), S(0, .56, 0), .16 * k), 'Spine': (S(0, .62, 0), S(0, .82, 0), .15 * k), 'Neck': (S(0, .86, 0), S(0, .90, .008), .03 * k), 'Head': (S(0, .97, .01), S(0, 1.15, .02), .06 * k)}
    for sd, x in (('L', 1), ('R', -1)): TA[f'Arm.{sd}.U'] = (S(.205 * x, .79, 0), S(.255 * x, .62, 0), .04 * k); TA[f'Arm.{sd}.L'] = (S(.262 * x, .575, 0), S(.28 * x, .42, .02), .03 * k); TA[f'Leg.{sd}.U'] = (S(.1 * x, .44, 0), S(.1 * x, .29, .01), .05 * k); TA[f'Leg.{sd}.L'] = (S(.1 * x, .24, .01), S(.1 * x, .05, .0), .04 * k)
    n = 'folk-' + kind; rig = Rig(OLD + f'/creatures/{n}/{n}.glb'); reposes(rig, kind, k); build(n, P, (13500, 4600, 1300, 340), 2048, rig, rig.weights(TA, soft=.025 * k), sub='creatures', ao_dist=.35 * k)


if __name__ == '__main__':
    for a in sys.argv[1:] or WHO: make(a)
