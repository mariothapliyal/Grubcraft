"""Grubfolk Caravan: a village wagon in timber, wicker and undyed cloth on the Concord Caravan's rig and clips, drawn by a stout pony, a farmer at the reins."""
import sys; sys.path.insert(1, '/tmp/w/src_cc')
import numpy as np, trimesh
from scipy.spatial import cKDTree
import wm, bake as B, parts, beasts, fall
from wm import V3, nz, rngof, rotm
from bake import C, ss, noise, mix
UP = V3(0, 0, 1); c_ = 'Cart'
def H(h): c = np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)]) / 255; return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)
def wicker(x, tone=H('#a98a58'), pu=.085, pv=.022):
    """upright stakes with split willow woven over and under"""
    u, v = x.s / pu, x.t / pv; r = np.floor(v); i = np.floor(u); f = v - r; o = np.cos(np.pi * (u + r)); n = noise(r * 3.1 + x.s * 6, r * 7.7, 5); n2 = noise(x.s * 30, r * 5 + f * 3, 7, 2); rod = np.sqrt(np.clip(1 - (2 * f - 1) ** 2, 0, 1)); st = ss(.16, .10, np.abs(u - np.round(u))); over = ss(-.25, .25, o)
    hh = rod * (.35 + .65 * over); col = tone * (.35 + .75 * hh)[..., None] * (.60 + .75 * n)[..., None] * (.8 + .4 * n2)[..., None]; k = st * (1 - over) * ss(.45, .2, rod * over); col = mix(col, H('#6e5636') * (.7 + .5 * n2)[..., None], k * .8); return col, .78 + .1 * n2, 0 * u, hh * .0075, None, None
def canvas(x):
    col, ro, me, h, t, e = B.cloth(x, H('#cdbf9f'), False, dirt=.65); n = noise(x.s * 2.5, x.t * 2.5, 6); col = mix(col, H('#8d7a55') + 0 * col, ss(.5, .8, n) * .4)
    for (cx, cy, a, w, q) in ((.24, .30, .15, .13, '#a8916a'), (.70, .62, .12, .16, '#8c8a72'), (.58, .16, .10, .08, '#b39f7d')):
        px, py = x.s - cx * x.size[0], x.t - cy * x.size[1]; d = np.maximum(np.abs(px) - a, np.abs(py) - w); m = ss(.002, -.002, d); col = mix(col, H(q) * (.75 + .5 * noise(x.s * 90, x.t * 90, 3, 2))[..., None], m); st = ss(.004, .002, np.abs(d + .012)) * (np.sin((px + py) * 2 * np.pi / .03) > 0); col = mix(col, H('#4a3b28') + 0 * col, st * .9); h = h + m * .0012 - st * .0006
    return col, ro, me, h, None, None
def burlap(x): col, ro, me, h, t, e = B.cloth(x, H('#a58a5e'), False, sid='Fabric062', dirt=.5, ); w = np.sin(x.s * 2 * np.pi / .010) * np.sin(x.t * 2 * np.pi / .010); return col * (.88 + .16 * w)[..., None], .95 + 0 * ro, me, h * 1.4 + w * .0004, None, None
def blanket(x):
    col, ro, me, h, t, e = B.cloth(x, dirt=.25); d = np.minimum(np.minimum(x.s, x.size[0] - x.s), np.minimum(x.t, x.size[1] - x.t)); m = np.maximum(ss(.006, .003, np.abs(d - .05)), ss(.018, .014, d)); return mix(col, H('#cdbf9f') * (.8 + .3 * noise(x.s * 60, x.t * 60, 4))[..., None], m), ro, me, h, t * (1 - m), None
def apples(x): n = noise(x.s * 9, x.t * 9, x.r.integers(99)); return mix(H('#8c2a1c') * (.7 + .6 * n)[..., None], H('#9a9a3c') + 0 * n[..., None], ss(.45, .7, n)), .35 + 0 * n, 0 * n, 0 * n, None, None
def turnip(x): v = x.t / x.size[1]; n = noise(x.s * 20, x.t * 20, 3); return mix(H('#d8cfb4') * (.8 + .3 * n)[..., None], H('#7d3b62') * (.8 + .4 * n)[..., None], ss(.45, .65, v + .1 * (n - .5))), .55 + 0 * n, 0 * n, 0 * n, None, None
def clay(x): n = noise(x.s * 14, x.t * 40, 5); return H('#8f5434') * (.7 + .5 * n)[..., None], .75 + .1 * n, 0 * n, n * .0008, None, None
PAINT = dict(wicker=wicker, canvas=canvas, burlap=burlap, teamc=blanket, apple=apples, turnip=turnip, clay=clay, timber=lambda x: B.wood(x, H('#8a6a45'), .5), plank=lambda x: B.wood(x, H('#977a54'), .65), dark=lambda x: B.wood(x, H('#5f462e'), .3), leather=lambda x: B.hide(x, H('#4a2f1c'), .35), hay=B.straw); B.PAINT.update(PAINT)

# ------------------------------------------------------------------ the pony
MAP = {'H_Back': 'H_Pelvis', 'H_BackShoulder.L': 'H_Pelvis', 'H_BackShoulder.R': 'H_Pelvis', 'H_Tail1': 'H_Tail1', 'H_Tail3': 'H_Tail2', 'H_Tail5': 'H_Tail3', 'H_Tail7': 'H_Tail3', 'H_Torso': 'H_Spine1', 'H_Torso2': 'H_Spine2', 'H_Torso3': 'H_Spine2', 'H_Neck1': 'H_Neck1', 'H_Neck2': 'H_Neck1', 'H_Neck3': 'H_Neck2', 'H_Head': 'H_Head', 'H_Ear1.L': 'H_Head', 'H_Ear1.R': 'H_Head'}
def pony(l):
    P, F, U, W, names, at = beasts.load('ember/horse', 'horse', l); ix = {n: i for i, n in enumerate(names)}
    hind = sum(W[:, ix[n]] for n in names if n.startswith('H_Back') and 'Leg' in n); y, z = -P[:, 1], P[:, 2] + .797                   # y forward here
    y = -.46 + (y + .171) * .804; z = z * .883; y = y + hind * np.interp(z, [0, .2, .5, .82, 1.1], [.075, .075, .11, .06, 0]); Q = np.stack([P[:, 0] * .92, -y, z], 1); w = {}
    def add(n, v): w[n] = w.get(n, 0) + v
    for n in names:
        v = W[:, ix[n]]
        if not v.any(): continue
        s = n[-2:]
        if n in MAP: add(MAP[n], v)
        elif 'FrontShoulder' in n: add('H_Spine2', v)
        elif 'FrontUpperLeg' in n: k = ss(.98, .80, z); a = ss(1.20, 1.0, z); add('H_Spine2', v * (1 - a)); add('H_FUpper' + s, v * a * (1 - k)); add('H_FLower' + s, v * a * k)
        elif 'FrontLowerLeg' in n or 'FF' in n and 'FFB' not in n or 'IKFront' in n: k = ss(.24, .16, z); add('H_FCannon' + s, v * (1 - k)); add('H_FHoof' + s, v * k)
        elif 'BackLeg' in n and 'IK' not in n: add('H_HUpper' + s, v)
        elif 'BackUpperLeg' in n: add('H_HLower' + s, v)
        elif 'BackLowerLeg' in n or 'FFB' in n or 'IKBack' in n: k = ss(.24, .16, z); add('H_HCannon' + s, v * (1 - k)); add('H_HHoof' + s, v * k)
        else: add('H_Spine2', v)
    return Q, F, U, w
# ------------------------------------------------------------------ the driver, sat down
SEAT = V3(0, 1.62, 1.50)
def driver(l):
    P, F, U, W, names, at = beasts.load('wild/folk-farmer', 'folk-farmer', l); ix = {n: i for i, n in enumerate(names)}
    F = beasts.drop(P, F, W, lambda p, w: p[:, 1].min() < -.5 and w[:, ix['Arm.R.L']].mean() > .8)                          # the hoe stays at home
    par = dict(zip(names, [None, 'Root', 'Leg.L.U', 'Root', 'Leg.R.U', 'Root', 'Spine', 'Arm.L.U', 'Spine', 'Arm.R.U', 'Spine', 'Neck'])); X = (1, 0, 0); rot = {n: np.eye(3) for n in names}      # forward is -y: a turn of -90 about x lifts a hanging leg forward
    for s, q in (('L', 1), ('R', -1)): rot[f'Leg.{s}.U'] = rotm((0, 0, 1), q * 9) @ rotm(X, -78); rot[f'Leg.{s}.L'] = rotm(X, 62); rot[f'Arm.{s}.U'] = rotm(X, -30); rot[f'Arm.{s}.L'] = rotm((0, 0, 1), -q * 22) @ rotm(X, -58)
    G = {}
    for n in names:
        o = at[n]; p = par[n]; Rp, tp = G[p] if p else (np.eye(3), np.zeros(3)); w = Rp @ o + tp; R = Rp @ rot[n]; G[n] = (R, w - R @ o)
    Q = sum(W[:, ix[n]][:, None] * (P @ G[n][0].T + G[n][1]) for n in names); Q = Q - at['Root'] + SEAT + V3(0, 0, .02); return Q, F, U, {c_: np.ones(len(Q))}

def sack(K, n, c, r, h_, lean, seed, uv):
    j = rngof(n); a = np.arange(12) * np.pi / 6; prof = [(.55, 0), (.92, .05), (1.06, .22), (1.0, .50), (.80, .74), (.42, .88), (.20, .93), (.34, 1.0), (.30, 1.06)]; rings = [np.asarray(c) + lean * t * h_ + V3(1, 0, 0) * (r * k * (1 + .07 * np.sin(3 * a + seed + t * 3)) * np.cos(a))[:, None] + V3(0, 1, 0) * (r * k * (1 + .07 * np.sin(2 * a + seed * 2)) * np.sin(a))[:, None] + UP * (h_ * t) for k, t in prof]
    K.loft(n, rings, 'burlap', c_, secs=(None, 7, 5, 4), rows=(None, 5, 4, 3), uvkey=uv, dens=1.1); K.lash(n + 't', np.asarray(c) + lean * .93 * h_ + UP * h_ * .93, UP, r * .19, 2, .008, c_, lods=(0,), k=3, uvkey='sackt')
def basket(K, n, c, r, h_, what, seed=0):
    c = np.asarray(c, float); K.lathe(n, [(.001, .0), (r * .78, 0), (r * .92, h_ * .4), (r, h_ * .92), (r * 1.06, h_ * .96), (r * 1.06, h_ * 1.02), (r * .95, h_ * 1.03), (r * .92, h_ * .70)], c, UP, 'wicker', c_, n=14, secs=(None, 9, 6, 5), rows=(None, 6, 5, 4), dens=1.1, uvkey='bask'); j = rngof(n)
    g = np.array([[c + V3(r * .95 * q * np.cos(t), r * .95 * q * np.sin(t), h_ * (.78 + .22 * (1 - q * q))) for t in np.linspace(0, 2 * np.pi, 9)] for q in (1, .55, .01)]); K.grid(n + 'f', g, np.linspace(0, 1, 9), np.linspace(0, 1, 3), what, c_, [np.arange(9), np.arange(0, 9, 2), np.arange(0, 9, 2), np.arange(0, 9, 2)], [np.arange(3), np.array([0, 2]), np.array([0, 2]), np.array([0, 2])], True, dens=.6)
    for i in range(11): q = r * .78 * np.sqrt((i + .5) / 11); t = i * 2.4 + seed; s = r * j.uniform(.24, .31); K.lathe(f'{n}a{i}', [(.001, -s * .9), (s * .75, -s * .55), (s, 0), (s * .72, s * .62), (.001, s * .8)], c + V3(q * np.cos(t), q * np.sin(t), h_ * (.98 + .20 * (1 - (q / r) ** 2))), nz(V3(j.normal(0, .4), j.normal(0, .4), 1)), what, c_, n=7, secs=(None, 5), lods=(0, 1) if i % 2 == 0 else (0,), uvkey=f'{what}{i % 3}')
def barrel(K, n, c, r, h_, ax=UP):
    K.lathe(n, [(.001, .03), (r * .78, .03), (r * .80, 0), (r * .84, 0), (r * .97, h_ * .28), (r, h_ * .5), (r * .97, h_ * .72), (r * .84, h_), (r * .80, h_), (r * .78, h_ - .03), (.001, h_ - .03)], c, ax, 'timber', c_, n=14, secs=(None, 9, 6, 5), rows=(None, 9, 6, 4), paint=parts.ringwood(12, H('#7d5f3c')), dens=1.0); [K.lathe(f'{n}h{i}', [(r * k, -.018), (r * k + .008, -.016), (r * k + .008, .016), (r * k, .018)], np.asarray(c) + nz(ax) * h_ * t, ax, 'dark', c_, n=14, secs=(None, 9), lods=(0, 1), uvkey='hoop') for i, (t, k) in enumerate(((.12, .90), (.33, .985), (.67, .985), (.88, .90)))]

def build(K):
    bm = lambda n, p, q, w, t, mat='timber', **kw: K.beam(n, p, q, w, t, mat, kw.pop('bone', c_), **{'dens': .8, **kw}); y0, y1 = 1.32, 4.08
    beasts.image(K, 'pony', 'ember/horse', 900, 'albedo_grey.png', (.92, .86, .76)); beasts.image(K, 'farmer', 'wild/folk-farmer', 900)
    for l in range(4): Q, F, U, w = pony(l); K.raw[l].append(dict(P=Q, F=F, U=beasts.uvf('pony', U), W=w, tri=Q[F])); Q, F, U, w = driver(min(l + 1, 3)); K.raw[l].append(dict(P=Q, F=F, U=beasts.uvf('farmer', U), W=w, tri=Q[F]))
    # running gear
    for k, (y, s, n) in enumerate(((1.85, 1, 'Wheel0.L'), (1.85, -1, 'Wheel0.R'), (3.2, 1, 'Wheel1.L'), (3.2, -1, 'Wheel1.R'))): parts.wheel(K, f'W{k}', (s * .64, y, .62 - .13 + .003), s, .49, .095, n, spokes=8, hub=.07, share='w', fw=.075)
    for y in (1.85, 3.2): bm(f'ax{y}', (-.58, y, .49), (.58, y, .49), .10, .11, lods=(0, 1, 2)); bm(f'bol{y}', (-.46, y, .64), (.46, y, .64), .11, .20, 'dark', lods=(0, 1, 2))
    bm('perch', (0, 1.6, .56), (0, 3.6, .56), .09, .09, lods=(0, 1), bow=-.01)
    for s in (-1, 1):
        bm(f'sill{s}', (s * .46, y0 - .10, .80), (s * .46, y1 + .06, .80), .10, .13)
        K.pole(f'shaft{s}', (s * .36, 1.55, .80), (s * .33, -.62, 1.03), .040, .028, 'pole', c_, n=8, nseg=5, rows=(None, 4, 3, 3), bow=.03, capmat='endgrain')
        for i, y in enumerate((y0 + .02, 2.05, 2.75, 3.42, y1)): bm(f'st{s}{i}', (s * .50, y, .80), (s * .60, y, 1.42), .055, .065, lods=(0, 1, 2), nseg=2)
        o = V3(s, 0, 0); a, b = (y0, y1) if s < 0 else (y1, y0); a, b = b, a
        P = np.array([[V3(s * (.505 + .085 * v), a + (b - a) * u, .88 + .46 * v + .012 * np.sin(u * 20 + s)) for u in np.linspace(0, 1, 13)] for v in np.linspace(0, 1, 4)]); nn = np.cross(P[0, 1] - P[0, 0], P[1, 0] - P[0, 0]); P = P if nn[0] * s > 0 else P[:, ::-1]; K.sheet(f'side{s}', P, 'wicker', c_, th=.018, cols=(None, 7, 4, 2), rows=(None, 2, 2, 2), hang=False, dens=1.15)
        K.pole(f'rail{s}', (s * .60, y0 - .05, 1.385), (s * .60, y1 + .06, 1.385), .032, .028, 'pole', c_, n=7, nseg=4, rows=(None, 3, 2, 2)); [K.lash(f'rl{s}{i}', (s * .598, y, 1.375), (0, 1, 0), .034, 4, .008, c_, lods=(0,), uvkey='rl') for i, y in enumerate((y0 + .02, 2.05, 2.75, 3.42, y1))]
    for i in range(5): bm(f'fl{i}', (-.44 + .22 * i, y0, .885), (-.44 + .22 * i, y1, .885), .212, .035, 'plank', lods=(0, 1), nseg=3, rough=.7)
    g = np.array([[V3(x, y, .885) for x in (-.5, .5)] for y in (y0, y1)]); K.grid('flf', g, [0, 1], [0, 1], 'plank', c_, [np.arange(2)] * 4, [np.arange(2)] * 4, lods=(2, 3), dens=.4, occ=False); K.grid('flu', g[::-1] - UP * .03, [0, 1], [0, 1], 'dark', c_, [np.arange(2)] * 4, [np.arange(2)] * 4, dens=.2, occ=False)
    for e, y in (('f', y0), ('b', y1)): P = np.array([[V3(x * (.50 + .09 * v), y, .88 + .40 * v) for x in np.linspace(-1, 1, 7)] for v in np.linspace(0, 1, 3)]); P = P if e == 'f' else P[:, ::-1]; K.sheet(f'end{e}', P, 'wicker', c_, th=.018, cols=(None, 4, 2, 2), rows=(None, 2, 2, 2), hang=False, dens=1.1); K.pole(f'er{e}', (-.61, y, 1.30), (.61, y, 1.30), .028, .028, 'pole', c_, n=7, nseg=2, lods=(0, 1, 2))
    # bench
    bm('bench', (-.50, 1.66, 1.43), (.50, 1.66, 1.43), .34, .045, 'plank', nseg=3); [bm(f'bl{s}', (s * .42, 1.70, .90), (s * .42, 1.70, 1.41), .05, .26, nseg=2, lods=(0, 1, 2)) for s in (-1, 1)]; bm('foot', (-.48, 1.24, 1.02), (.48, 1.24, 1.02), .20, .035, 'plank', nseg=2)
    [bm(f'fb{s}', (s * .36, 1.45, .92), (s * .36, 1.16, 1.0), .05, .05, nseg=2, lods=(0, 1)) for s in (-1, 1)]
    # hood: bent willow bows under undyed canvas
    bow = lambda y, r, a, k=0: V3(.60 * np.cos(a) * (1 + r), y + k, 1.36 + (1.02 + r) * np.sin(a) ** .85 if np.sin(a) > 0 else 1.36)
    for i, y in enumerate((2.12, 2.75, 3.38, 4.02)): K.tube(f'bow{i}', [bow(y, -.015, a) for a in np.linspace(0, np.pi, 13)], .018, 'pole', c_, n=6, secs=(None, 4, 3, 3), rows=(None, 7, 5, 5), lods=(0, 1, 2) if i in (0, 3) else (0,), uvkey='bow')
    A = np.linspace(.02, np.pi - .02, 21); Y = np.linspace(2.04, 4.10, 14); P = np.array([[bow(y, .012 - .035 * (np.sin((y - 2.12) / .63 * np.pi) ** 2) * np.sin(a) + .006 * np.sin(a * 9 + y * 5), a) + V3(0, .05 * np.sin(a) * (1 if y > 3 else -1) * (abs(y - 3.07) > .95), 0) for a in A] for y in Y]); nn = np.cross(P[6, 11] - P[6, 10], P[7, 10] - P[6, 10]); P = P if nn[2] > 0 else P[:, ::-1]
    K.sheet('hood', P, 'canvas', c_, th=.008, cols=(None, 11, 7, 5), rows=(None, 7, 3, 2), hang=False, dens=1.0)
    for s in (-1, 1): [K.rope(f'tie{s}{i}', [V3(s * .60, y, 1.42), V3(s * .635, y + .02, 1.38), V3(s * .62, y, 1.24)], .007, c_, n=4, lods=(0,)) for i, y in enumerate((2.2, 2.8, 3.4, 4.0))]
    # load
    sack(K, 's0', (-.24, 2.42, .90), .24, .62, V3(.05, .05, 0), 1, 'sk0'); sack(K, 's1', (.24, 2.55, .90), .25, .58, V3(-.04, 0, 0), 2, 'sk1'); sack(K, 's2', (0, 2.98, .90), .25, .64, V3(0, -.08, 0), 3, 'sk0'); sack(K, 's3', (.27, 3.42, .90), .23, .55, V3(-.05, 0, 0), 4, 'sk1'); basket(K, 'b0', (-.27, 3.42, .90), .23, .40, 'apple'); basket(K, 'b1', (-.24, 3.86, .90), .20, .50, 'turnip', 1); barrel(K, 'ba', (.26, 3.86, .90), .19, .52)
    basket(K, 'b2', (0, 2.05, .90), .17, .34, 'apple', 2); barrel(K, 'wb', (.80, 2.52, 1.02), .13, .34); bm('wbs', (.62, 2.52, 1.0), (.94, 2.52, 1.0), .16, .03, 'plank', nseg=2, lods=(0, 1)); K.lash('wbl', (.80, 2.52, 1.19), UP, .128, 2, .008, c_, lods=(0, 1), k=3)
    for i, (y, r) in enumerate(((2.45, .065), (2.62, .05), (3.0, .07))): K.lathe(f'pot{i}', [(.001, -r), (r * .8, -r * .85), (r, 0), (r * .6, r * .8), (r * .5, r), (r * .7, r * 1.2)], (-.68, y, 1.13), UP, 'clay', c_, n=10, secs=(None, 6), lods=(0, 1), uvkey='pot'); K.rope(f'por{i}', [(-.68, y, 1.13 + r), (-.64, y, 1.38)], .005, c_, n=4, lods=(0,))
    a = 5; K.loft('hay', [V3(0, 4.20, .98) + V3(x, 0, 0) + r * (V3(0, 1, 0) * np.cos(np.arange(10) * np.pi / 5)[:, None] + UP * np.sin(np.arange(10) * np.pi / 5)[:, None]) for x, r in ((-.42, .10), (-.36, .15), (-.15, .12), (.15, .12), (.36, .16), (.42, .10))], 'hay', c_, secs=(None, 6, 5, 4), rows=(None, 4, 3, 2)); [K.lash(f'hayl{x}', (x, 4.20, .98), (1, 0, 0), .12, 2, .009, c_, lods=(0, 1), k=3, uvkey='hayl') for x in (-.15, .15)]
    # pole with the village's pennant in its lord's colour
    K.pole('flag', (-.56, 4.02, .9), (-.56, 4.05, 3.0), .020, .013, 'pole', c_, n=6, nseg=3, secs=(None, 4, 3, 3), rows=(None, 2, 2, 2)); s = np.linspace(0, 1, 10); P = np.array([[V3(-.56 + .05 * np.sin(u * 8) * u, 4.06 + .62 * u, 2.95 - .34 * (.5 - .5 * (1 - .5 * u) + v * (1 - .5 * u)) - .05 * u * u) for u in s] for v in np.linspace(0, 1, 5)]); K.sheet('pen', P, 'teamc', c_, th=.005, cols=(None, 5, 3, 2), rows=(None, 3, 2, 2), hang=False, dens=1.2)
    harness(K)
def harness(K):
    Q, F, U, w = pony(0); M = trimesh.Trimesh(Q, F, process=False); t = cKDTree(Q); W = {b: v for b, v in w.items()}
    def bone(P):
        d, i = t.query(P, k=6); k = 1 / (d + 1e-3); k /= k.sum(1, keepdims=True); return {b: (v[i] * k).sum(1) for b, v in W.items() if v[i].any()}
    def belt(n, c, ax, x, a0, a1, width, off, mat, k=24, closed=False, up_=None, **kw):
        """a strap laid on the hide: rays from c, turning about ax from x"""
        ax = nz(ax); x = nz(x); y = np.cross(ax, x); A = np.linspace(a0, a1, k); D = x * np.cos(A)[:, None] + y * np.sin(A)[:, None]; rows = []
        for q in (-.5, 0, .5):
            O = np.asarray(c) + ax * width * q; loc, ri, _ = M.ray.intersects_location(np.tile(O, (k, 1)) + D * 1.2, -D, multiple_hits=False); r = np.full(k, np.nan); r[ri] = np.linalg.norm(loc - O, axis=1); g = ~np.isnan(r); r = np.interp(A, A[g], r[g]); rows.append(O + D * (r + off + (.006 if q == 0 else 0))[:, None])
        P = np.array(rows); nn = np.cross(P[0, 1] - P[0, 0], P[1, 0] - P[0, 0]); P = P if nn @ (P[1, 0] - np.asarray(c)) > 0 else P[::-1]; K.sheet(n, P, mat, bone, th=.010, cols=(None, 11, 7, 5), rows=(None, 2, 2, 2), hang=False, **kw)
    Y = V3(0, 1, 0); tau = 2 * np.pi
    belt('rug', (0, .06, 1.0), Y, UP, -1.35, 1.35, .62, .012, 'teamc', k=17, dens=1.0); belt('girth', (0, -.22, 1.0), Y, UP, 0, tau, .06, .010, 'leather', lods=(0, 1, 2)); belt('back', (0, .02, 1.0), Y, UP, -1.7, 1.7, .05, .028, 'leather', lods=(0, 1, 2)); belt('breast', (0, -.30, 1.0), nz(V3(0, .12, 1)), -Y, -1.9, 1.9, .075, .012, 'leather', lods=(0, 1, 2))
    for s in (-1, 1): K.tube(f'loop{s}', [V3(s * (.335 + .055 * np.cos(a)), .02, 1.0 - .02 + .07 * np.sin(a)) for a in np.linspace(0, tau, 9)], .010, 'leather', c_, n=5, lods=(0, 1), rows=(None, 5, 3, 3), caps=(0, 0)); K.rope(f'rein{s}', [V3(s * .085, -1.08, 1.50), V3(s * .16, -.75, 1.52), V3(s * .17, -.2, 1.42)], .007, bone, n=4, lods=(0, 1)); K.rope(f'reinb{s}', [V3(s * .17, -.2, 1.42), V3(s * .17, .5, 1.50), V3(s * .16, 1.20, 1.75)], .007, lambda P, s=s: {'H_Spine2': np.clip((.5 - P[:, 1]) / .7, 0, 1), c_: 1 - np.clip((.5 - P[:, 1]) / .7, 0, 1)}, n=4, lods=(0, 1))
def main(emit, REF, root):
    K = wm.Kit('grubfolk-caravan'); build(K); emit(K, 'grubfolk-caravan', 'Grubfolk Caravan', root + '/grubfolk-caravan', f'{REF}/caravan/caravan.glb', 'all', 2048, patch=fall.patch, painters=PAINT)
