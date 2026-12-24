"""The Old Mouth, boss of the Titan-spawn camps, on the skeleton and clips it borrows from the Colossus Maw.

    python old_mouth.py OUT_DIR [--size 2048] [--holes]

A length of the dead Titan's own gullet, still hungry: bare muscle on a spine of old bone, dragging itself on its
ribs, with a cracked skull-ring round a mouth of worn, ancient teeth. Lit blood red inside, never the Brood's lime."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from titan_parts import *
RIG = os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/brood/maw/maw.glb')
cr = Creature('old-mouth', RIG); rg = np.random.default_rng(5); RED = '#ff5a24'
J = [(0, 3.74, .10), (0, 3.10, .19), (0, 2.60, .28), (0, 2.10, .37), (0, 1.60, .47), (0, 1.15, .60), (0, .80, .92), (0, .55, 1.35), (0, .38, 1.78), (0, .30, 2.20), (0, .20, 2.60), (0, .02, 2.78), (0, -.21, 2.89)]
BN = ['B5', 'B4', 'B3', 'B2', 'B1', 'Root', 'F1', 'F2', 'F3', 'F4', 'Head', 'Head']
_c = chain([b + str(i) for i, b in enumerate(BN)], J, .16)
def W(X):
    o = {}
    for k, w in _c(X).items(): b = k.rstrip('0123456789') if k.startswith(('Root', 'Head')) else k[:2]; o[b] = o.get(b, 0) + w
    return o
def at_bone(p): w = {b: float(x[0]) for b, x in W(np.array([p])).items()}; return max(w, key=w.get)
bp = Path([V(*j) for j in J[:10]] + [V(0, .275, 2.38)]); L = bp.length
RP = PchipInterpolator([0, .03, .10, .25, .42, .55, .68, .82, .93, 1], [.05, .12, .20, .31, .45, .57, .52, .43, .385, .37])
R = lambda t: float(RP(np.clip(t, 0, 1)))
def frame(t, a, o=0.0):          # a point on the hide: a = 0 the left side, 90 the back, degrees
    C, D, S, U = [np.asarray(x) for x in bp.at(np.asarray(t, float))]; a = np.radians(a); r = RP(np.clip(t, 0, 1)) + o; return C + S * (r * np.cos(a))[..., None] + U * (r * np.sin(a))[..., None]
NR = 17; body = ringed(bp, R, NR, groove=.09, xs=lambda a, t: 1 + .035 * np.abs(np.sin(a * 5 + 6 * np.sin(t * 9))) ** .6 - .02 - .10 * np.exp(-((np.sin(a) + 1) / .3) ** 2) * smooth(.62, .5, t))
def bf(u, v): t = body.t_of(v); k = np.mod(t * NR, 1); return dict(fib=u * 26 + .25 * np.sin(t * 30), k=k, dirt=.9 * smooth(-.35, -.8, np.sin(2 * np.pi * u)) * smooth(.62, .5, t))
def hide(c):
    r = muscle(tone=('#2c0f10', '#8a3f34'), amp=.007, fat=.25)(c); k = c.get('k', .5); g = np.maximum(smooth(.16, .0, k), smooth(.9, 1, k)); n = noise(c.P, 9, 2, 3); r['h'] = r['h'] - .006 * g; r['col'] = mix(r['col'], srgb('#c98d72'), smooth(.25, .5, k) * smooth(.85, .6, k) * clamp(.22 + .3 * n)); r['col'] = mix(r['col'], srgb('#1d090b'), g * .6); return r
cr.add('Body', body, [(34, body.k0), (18, body.k1), (10, body.k2[::2] if len(body.k2) % 2 else np.r_[body.k2[::2], 1]), (6, [0, .06, .3, .55, .95, 1])], hide, W, feat=bf, dens=.85)
# ---- the old spine: a knobbed vertebra and a leaning spur for each ring
VT = [(i + .45) / NR for i in range(1, NR)]; sp, vb = [], []
for i, t in enumerate(VT):
    C, D, S, U = [np.asarray(x) for x in bp.at(np.array(t))]; r = R(t); b = at_bone(C); h = (.10 + .30 * r) * (1 + .25 * np.sin(i * 1.7)); q = .26 * r + .02; p = C + U * (r + .015); M = np.stack([D, U, S], 1)
    vb.append((blob(p, (q * .80, q * .62, q * 1.35), M, xs=lambda x: 1 + .16 * np.cos(2 * np.arctan2(x[..., 1], x[..., 0])) + .10 * np.cos(4 * np.arctan2(x[..., 1], x[..., 0]))), b))
    sp.append((spike(p, p + U * h - D * h * .75, q * .50, bend=U * .12, up=tuple(S), flat=.55, sink=.03, flare=q * .25, tip_r=.012), b))
BM = bone(moss=.05, crack=1.2, stain=1.3)
many(cr, 'Vertebrae', vb, [(12, 7), (8, 5), (5, 3), None], BM, 'Root', dens=1.2)
horns(cr, 'Spurs', sp, 'Root', r=8, lods=(5, 3), far=((4, (.5,)), None), mat=BM, dens=1.2)
# ---- ribs: they grip the flank, then run out free as hooked walking ends
rb = []
for i, t in enumerate(VT[1:]):
    r = R(t); q = .050 + .060 * r
    for s in (0, 1):
        an = np.array([78, 50, 22, -4, -24]); of = np.array([.02, .045, .06, .10, .20]) * (.5 + 1.2 * r); tt = t + np.array([0, .003, .010, .022, .040]) * 1.0; P = np.array([frame(np.array(x), a if s == 0 else 180 - a, o) for x, a, o in zip(tt, an, of)]); P[:, 2] = np.maximum(P[:, 2], .03)
        rb.append((spike(None, None, q, up=(0, 0, 1), sink=.04, tip_r=.008, power=.45, n=9, pts=P, flat=.62, xs=lambda a, x: 1 + .05 * np.sin(x * 21)), at_bone(np.asarray(bp.at(np.array(t))[0]))))
for i in range(2): horns(cr, f'Ribs{i}', rb[i::2], 'Root', r=9, lods=(8, 4), far=((4, (.35, .75)), (3, (.5,)) if i == 0 else None), mat=BM, dens=1.1)
# ---- the mouth
hp = Path([V(*j) for j in J[9:]], up=(0, 1, 0)); hl = hp.length; m0 = np.array(J[-1]); hd = unit(m0 - np.array(J[-2])); hs = V(1, 0, 0); hu = np.cross(hs, hd); hu = hu * np.sign(hu[2])
cup = [(0, 0), (0, .30), (.12, .36), (.30, .39), (.50, .44), (.68, .51), (.84, .575), (.95, .615), (1.0, .59), (.99, .55), (.93, .52), (.80, .46), (.66, .38), (.52, .29), (.40, .20), (.38, .0)]
hx = lambda a, t: 1 + .03 * np.sin(5 * a + 1) + .02 * np.sin(11 * a) + .05 * np.exp(-((np.sin(a) + 1) / .5) ** 2) * smooth(.6, 1, t)
cf = sweep(hp, cup, xs=hx); ck = cf.kv
def cupmat(c):
    v = c.v; i = smooth(ck[7], ck[9], v); a = muscle(tone=('#2c0f10', '#8a3f34'), amp=.008, fat=.2)(c); g = flesh(tone=('#3a1018', '#a8504e'), fold=34, amp=.012)(c); r = {k: mix(a[k], g[k], i) for k in a}; lp = np.exp(-((v - ck[8]) / .03) ** 2); r['col'] = mix(r['col'], srgb('#b8766a'), lp * .5)
    dp = smooth(ck[11], ck[14], v); r['col'] = mix(r['col'], srgb('#3a0a08'), dp * .7); e = dp ** 1.6 * clamp(.55 + .5 * noise(c.P, 7, 1, 3)); r['emis'] = (e * .9)[..., None] * srgb(RED); return r
cr.add('Maw', cf, [(40, np.unique(np.r_[ck, (ck[1:-2] + ck[2:-1]) / 2])), (22, ck), (12, ck[[0, 1, 3, 5, 7, 8, 9, 11, 13, 14, 15]]), (8, ck[[0, 1, 5, 8, 11, 14, 15]])], cupmat, W, feat=lambda u, v: dict(fib=u * 24, len=2.2), dens=1.15)
def ring(n, t, r, ln, q, inn, ph=0, jit=.18):       # teeth set in a ring, leaning in over the throat
    o = []; C = np.asarray(hp.at(np.array(t))[0])
    for i in range(n):
        a = 2 * np.pi * (i + ph) / n + rg.uniform(-jit, jit) / n * 3; d = hs * np.cos(a) + hu * np.sin(a); l = ln * rg.uniform(.72, 1.2); b = C + d * r * hx(np.array(a), np.array(t)); o.append((b, unit(hd * (1 - inn) - d * inn), d, l, q * rg.uniform(.85, 1.12)))
    return o
TM = bone(tone=('#5a4326', '#d9c79a'), moss=0, crack=1.5, stain=2.0)
def teeth(c): r = TM(c); t = c.get('t'); r['col'] = mix(r['col'], srgb('#4a1a14'), smooth(.30, .06, t) * .8); r['col'] = mix(r['col'], srgb('#efe3bf'), smooth(.7, 1, t) * .35); r['rough'] = r['rough'] * .55; return r
fang = lambda L_: [spike(b, b + a * l, q, bend=-d * .16, up=tuple(d), flat=.8, sink=.05, tip_r=.008, power=.6) for b, a, d, l, q in L_]
def molar(b, a, d, l, q):         # a worn, square, cracked grinder
    s = np.cross(a, d); p = Path([b - a * .06, b + a * l], up=tuple(d), straight=True); return sweep(p, [(0, 0), (0, q * .8), (.35, q * .92), (.75, q * 1.08), (.93, q), (1, q * .70), (.95, q * .25), (.95, 0)], rx=1.25, ry=.8, xs=lambda t, z: (np.abs(np.cos(t)) ** 4 + np.abs(np.sin(t)) ** 4) ** -.22 * (1 + .04 * np.sin(3 * t + q * 900)))
horns(cr, 'Fangs', fang(ring(11, .97, .585, .30, .050, .30)), 'Head', r=9, lods=(7, 3), far=((4, (.5,)), (3, ())), mat=teeth, dens=1.5)
mo = [molar(*x) for x in ring(15, .88, .50, .12, .062, .55, .5)]; mk = mo[0].kv
cr.add('Molars', mo[0], [(12, mk), (8, mk[[0, 1, 3, 5, 6, 7]]), (4, mk[[0, 1, 4, 5, 7]]), None], teeth, 'Head', inst=[(x, 'Head') for x in mo], feat=lambda u, v: dict(t=np.minimum(v * 1.4, 1), len=.2), dens=1.6)
horns(cr, 'Gullet', fang(ring(13, .72, .41, .17, .030, .62) + ring(11, .58, .32, .13, .024, .72, .5)), 'Head', r=6, lods=(4, 2), far=((3, ()), None), mat=teeth, dens=1.4)
# ---- the skull-ring: five broken plates of the Titan's jaw round the cup, a tusk rising from each seam
def petal(a0, w, ln, sd, paint):
    def P_(s, t):
        x = 2 * t - 1; a = np.radians(a0 + w * x * (1 - .30 * smooth(.55, 1, s) - .22 * smooth(.35, 0, s))); tt = .10 + (.98 - .06 * np.abs(x) ** 2 - .05 * np.sin(5 * x + sd) * s ** 3 - .10) * s * ln; C, D, S, U = [np.asarray(z) for z in hp.at(tt)]
        r = np.interp(tt, [x_[0] for x_ in cup[1:8]], [x_[1] for x_ in cup[1:8]]) * hx(a, tt) + .035 + .03 * np.exp(-(x / .35) ** 2) + .025 * np.sin(s * 9 + sd) * np.exp(-(x / .5) ** 2); return C + S * (r * np.cos(a))[..., None] + U * (r * np.sin(a))[..., None]
    def Q(s, t): n = plate_normal(P_, s, t); p = P_(s, t); o = p - np.asarray(hp.at(.10 + .85 * s * ln)[0]); return p, n * np.sign((n * o).sum(-1, keepdims=True))
    f = slab(Q, .065, share=.72, edge=.06, edge_s=.06); ft = lambda u, v: (lambda t: dict(t=v, len=.9, broke=.8 * (np.minimum(np.minimum(t, 1 - t) * 1.0, np.minimum(v, 1 - v)) < .035), x=2 * t - 1, s=v, inner=(u > .72) * 1.0))(np.where(u <= .72, u / .72, 1 - (u - .72) / .28)); return f, ft
tk = []
for i, (a0, w, ln) in enumerate(((90, 34, 1.0), (22, 27, .95), (158, 27, .95), (-42, 27, .86), (222, 27, .86))):
    f, ft = petal(a0, w, ln, i * 1.9, 0); tm = (lambda c: smooth(.42, .46, c.get('s') + .03 * noise(c.P, 6, 2, 3)) * smooth(.74, .70, c.get('s') + .03 * noise(c.P, 6, 1, 3)) * (1 - c.get('inner'))) if i < 3 else None
    cr.add(f'Skull{i}', f, [(slab_us(14, .72, .06, 5), slab_vs(11, .06)), (slab_us(10, .72, .06, 3), [0, .06, .35, .65, .94, 1]), ([0, .24, .48, .72, .8133, .9067, 1], [.03, .5, .97]), ([0, .36, .72, .86, 1], [.05, .95])], bone(tone=('#6a5638', '#cdbb90'), moss=0, crack=1.6, stain=1.6, team=tm), W, feat=ft, dens=1.1)
hp_ = lambda t, a, o: (lambda C: np.asarray(C[0]) + np.asarray(C[2]) * np.cos(np.radians(a)) * o + np.asarray(C[3]) * np.sin(np.radians(a)) * o)(hp.at(np.array(t)))
for a, l in ((56, .26), (124, .26), (-10, .34), (190, .34), (-90, .22)):
    tk.append(spike(None, None, .070, up=(0, 1, 0), sink=.05, flare=.03, tip_r=.006, n=10, pts=[hp_(.60, a, .47), hp_(.74, a, .60), hp_(.95, a, .70), hp_(1.0, a, .66) + hd * l * .75]))
horns(cr, 'Tusks', tk, 'Head', r=11, lods=(9, 4), far=((4, (.35, .7)), None), mat=horn_mat('#6b5230', '#cdb283', '#3a2614', rings=14, base_at=.25), dens=1.2)
# ---- stone and moss it has carried since it was buried
for i, (t, a, s) in enumerate(((.30, 55, .17), (.40, 128, .22), (.50, 48, .24), (.58, 135, .18), (.70, 62, .16), (.20, 120, .12), (.80, 122, .13))):
    C, D, S, U = [np.asarray(x) for x in bp.at(np.array(t))]; o = unit(S * np.cos(np.radians(a)) + U * np.sin(np.radians(a))); M = np.stack([o, D, np.cross(o, D)], 1); p = frame(np.array(t), a, -.02)
    cr.add(f'Crust{i}', rock(p, (s * .50, s, s * .8), 60 + i, M, rough=.28, facets=14), [(16, 10), (10, 6), (6, 4), None], stone(size=.09, moss=.7), at_bone(C), dens=.8)
loosen(cr, ['F1', 'F2', 'F3', 'F4', 'Head'], float(os.environ.get('CURL', .6)))          # the old fall folded its face under its own neck
if __name__ == '__main__': main(cr, die=dict(roll=180, rest=('Body',)))
