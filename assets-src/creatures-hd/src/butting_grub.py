"""The Brood Butting Grub (living battering ram), rebuilt for the realistic art set on its first skeleton and clips.

    python butting_grub.py OUT_DIR [--size 2048] [--rays 48] [--no-tex] [--holes]

A fat armoured larva: a roof of overlapping shell plates that shrugs off arrows, soft ringed flanks below, six
stubby legs, and a great blunt horn it drives with its whole body."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brood_parts import *

RIG = os.environ.get('RIG', '/mnt/project-files/assets-src/grubcraft/siege/brood/butting-grub/butting-grub.glb')
cr = Creature('butting-grub', RIG); ZB = 1.15; KS = 1.9; HB = float(os.environ.get('HB', 40))
BW = axis_w(['Thorax', 'Abd', 'Abd2'], [.5, 1.4], .3)
pits_ = dict(pit=.019, pit_h=.0013)

# ---- the soft body
Y0, Y1 = 1.98, -1.25; bc = lambda t: ZB - .18 * (1 - t)
RP = lambda t: np.interp(t, [0, .05, .14, .30, .5, .75, 1.0], [.16, .40, .62, .88, .95, .88, .72])
body = ringed(Path([V(0, Y0, bc(0)), V(0, Y1, bc(1))], straight=True), RP, 9, groove=.12, ry=.84, xs=lambda a, t: 1 - .10 * np.exp(-((np.sin(a) + 1) / .35) ** 2) + .05 * np.exp(-((np.sin(a) + .25) / .22) ** 2))
cr.add('Body', body, [(26, body.k0), (15, body.k1), (8, pick(body.k2, [0, 1, 3, 5, 7, 9, -1])), (5, [0, .12, .5, .9, 1])], larva(), BW, feat=ring_feat(body, Y0 - Y1, flank=(.985, .515)), dens=.8)
# fleshy false feet, each with a crown of tiny hooks
for y in (-.38, .62, 1.52):
    for s, sx in SIDES:
        c = V(sx * .50, y, .62); p = Path([c, V(sx * .62, y, .34), V(sx * .66, y, .0)]); r = [(0, 0), (0, .20), (.3, .19), (.42, .150), (.5, .165), (.66, .150), (.74, .120), (.82, .150), (.93, .165), (.985, .12), (1, 0)]
        f = sweep(p, r); n = f'{s}{int(y * 10)}'
        cr.add('Pad' + n, f, [(14, f.kv), (8, f.kv[[0, 1, 3, 4, 6, 8, 9, -1]]), (5, f.kv[[0, 2, 6, 8, -1]]), None], larva(glow=False), BW, feat=lambda u, v, f=f: dict(k=np.mod(f.t_of(v) * 2.4, 1), dirt=.6 * smooth(.6, 1, f.t_of(v))), dens=.6)

# ---- the roof
YP = [-.80 + .46 * k for k in range(6)]; HZ = [.80, 1.02, 1.17, 1.17, 1.04, .80]; RX = [1.04, 1.15, 1.20, 1.20, 1.12, .96]
def furrow(c):          # shallow grooves running fore and aft, deeper toward the flanks, and a row of warts by the back edge
    x = c.get('x'); r = np.sin(x * 58 + .6 * noise(c.P, 3, 2, 2)); s = c.get('s'); w = np.exp(-((s - .86) / .035) ** 2) * smooth(.2, .9, np.cos(x * 96))
    return (-.0030 * smooth(.35, 1, r) * smooth(.3, .45, s) * smooth(.84, .74, s) * (.35 + np.abs(x)) + .0040 * w) * (1 - c.get('inner'))
def roof_mat(band):
    def team(c):
        s = c.get('s') + .02 * noise(c.P * KS, 5, 2, 3); return smooth(.40, .43, s) * smooth(.76, .73, s) * (1 - c.get('inner')) * band
    return scaled(chitin(rim=.030, team=team, grain=(3, .5, 3), wear=1.25, ribs=furrow, **pits_), KS)
for k, y in enumerate(YP):
    zc = bc((y - Y0) / (Y1 - Y0)) + .10
    f, ft = lame(y - .30, y + .33, RX[k], HZ[k], zc, A=99 - 2 * (k == 5), lift=.055, tuck=.015, front=(RX[k - 1], HZ[k - 1]) if k else (.93, .80), back=.13, bow=.035, thick=.055)
    cr.add(f'Roof{k}', f, lame_lods(), roof_mat(k % 2 == 0), BW, feat=ft, dens=.95)
# the last plate closes the roof over the tail
def Pt(s, t):
    x = 2 * t - 1; a = np.radians(96) * x; q = np.sin(np.radians(96) * (1 - s) + .0) ** .75 if False else np.sqrt(np.maximum(1 - (s * .93) ** 2.2, 0)); w = 1 + .03 * np.sin(7 * x)
    return np.stack([.95 * q * w * np.sin(a), 1.62 + .62 * s + .05 * np.abs(x) ** 2 * (1 - s), 1.08 - .10 * s + .76 * q * w * np.cos(a)], -1)
def Qt(s, t): n = plate_normal(Pt, s, t); return Pt(s, t), n * np.sign((n * (Pt(s, t) - V(0, 1.55, .95))).sum(-1, keepdims=True))
cr.add('TailPlate', slab(Qt, .055, share=.72, edge=.03, edge_s=.06), [(slab_us(18, .72, .03, 5), [0, .1, .32, .56, .74, .87, .97, 1]), (slab_us(12, .72, .03, 4), [0, .06, .35, .65, .88, 1]), (slab_us(8, .72, .03, 2), [0, .4, .8, 1]), ([0, .24, .48, .72, 1], [0, .7, 1])],
       scaled(chitin(rim=.034, **pits_), KS), BW, feat=lambda u, v: dict(edge=np.minimum((1 - v) * .6, np.minimum(np.where(u < .72, u / .72, (1 - u) / .28), 1 - np.where(u < .72, u / .72, (1 - u) / .28)) * 2.4), growth=np.sin(v * 40) * smooth(.3, .9, v) * .7), dens=.85)
st = []
for k, y in enumerate(YP):
    z = bc((y - Y0) / (Y1 - Y0)) + .10 + HZ[k] + .05; h = [.20, .26, .30, .30, .26, .22][k]
    st.append((spike(V(0, y + .12, z - .02), V(0, y + .30, z + h), .085, bend=(0, -.16, 0), up=(0, -1, 0), sink=.06, flare=.07, tip_r=.006), BW))
    if 0 < k < 5:
        for sx in (1, -1):
            a = np.radians(38) * sx; b = V((RX[k] + .05) * np.sin(a), y + .16, z - .05 - HZ[k] + HZ[k] * np.cos(a)); st.append((spike(b, b + V(np.sin(a) * .13, .13, np.cos(a) * .15), .055, bend=(0, -.15, 0), up=(0, -1, 0), sink=.05, flare=.05, tip_r=.005), BW))
horns(cr, 'Studs', st, BW, r=7, ks=KS, lods=(5, 2), far=((3, ()), None), mat=scaled(horn_mat('#35150c', '#9a5a22', '#1a0d08', rings=9), KS))
ce = [spike(V(sx * .12, 1.88, .82), V(sx * .30, 2.30, .92), .085, bend=(sx * .16, 0, .10), sink=.10, tip_r=.006) for sx in (1, -1)]
horns(cr, 'Tailprongs', ce, 'Abd2', r=8, ks=KS, lods=(6, 3))

# ---- the head
hp = Path([V(0, -.95, 1.02), V(0, -1.3, 1.04), V(0, -1.65, 1.02), V(0, -2.0, .94), V(0, -2.34, .82)])
hr = [(0, 0), (0, .55), (.05, .68), (.22, .80), (.42, .82), (.56, .76), (.68, .64), (.715, .665), (.745, .59), (.84, .48), (.92, .35), (.97, .22), (.995, .08), (1, 0)]
def hx(a, t): return 1 + .10 * np.exp(-((np.abs(np.cos(a)) - .80) / .16) ** 2 - ((t - .52) / .16) ** 2) * (np.sin(a) > 0) - .10 * np.exp(-((np.sin(a) - .75) / .3) ** 2) * smooth(.7, 1, t) + .05 * np.exp(-((t - .30) / .02) ** 2)
hf = sweep(hp, hr, ry=.86, xs=hx); hk = np.unique(np.r_[hf.kv, (hf.kv[3:6] + hf.kv[4:7]) / 2])
cr.add('Head', hf, [(26, hk), (15, hf.kv[[0, 1, 2, 3, 4, 5, 7, 9, 11, -1]]), (9, [0, .12, .35, .6, .85, 1]), (5, [0, .2, .6, 1])], scaled(chitin(tone=BLACKENED, rim=.03, pit=.015), KS), 'Head', feat=lambda u, v: dict(edge=np.abs(hf.t_of(v) - .30) * hp.length + .01, dirt=.3 * smooth(.8, 1, v)), dens=.9)
# brow shield: a plate over the head, its front edge raised round the horn's root
def Pb(s, t):
    x = 2 * t - 1; a = np.radians(104) * x; f = 1 - s; l = .05 + .09 * smooth(.45, 1, s) * (1 - .5 * np.exp(-(x / .16) ** 2)) - .05 * smooth(.25, 0, s) + .03 * np.exp(-((np.abs(x) - .36) / .10) ** 2) * s
    y = -1.02 - .88 * s * (1 - .30 * np.abs(x) ** 2.2) + .10 * np.exp(-(x / .18) ** 2) * s ** 3 + .015 * np.sin(17 * x) * s ** 4; nar = 1 - .10 * smooth(.3, 1, s)
    return np.stack([(.84 * nar + l) * np.sin(a), y, 1.02 + (.73 * nar + l) * np.cos(a)], -1)
def Qb(s, t): n = plate_normal(Pb, s, t); return Pb(s, t), n * np.sign((n * (Pb(s, t) - V(0, -1.3, 1.0))).sum(-1, keepdims=True))
ft_b = lambda u, v: (lambda t: dict(edge=np.maximum(np.minimum((1 - v) * .85, np.minimum(t, 1 - t) * 2.9), 0), growth=np.sin(v * 46 + 2 * np.sin(7 * t)) * smooth(.4, .95, v) * .8, s=v, x=2 * t - 1, inner=(u > .72) * 1.0))(np.where(u <= .72, u / .72, 1 - (u - .72) / .28))
bt = lambda c: smooth(.22, .25, c.get('s') + .02 * noise(c.P * KS, 5, 2, 3)) * smooth(.52, .49, c.get('s') + .02 * noise(c.P * KS, 5, 2, 3)) * (1 - c.get('inner'))
cr.add('Brow', slab(Qb, .065, share=.72, edge=.02, edge_s=.06), lame_lods(24, 15, 8, 4, (0, .12, .32, .55, .74, .88, .97, 1)), scaled(chitin(rim=.036, wear=1.4, team=bt, **pits_), KS), 'Head', feat=ft_b, dens=1.05)
for s, sx in SIDES:
    eye(cr, s, V(sx * .665, -1.80, 1.08), V(.12, .17, .14), rz(-28 * sx), 'Head', 2.4, sx, ks=2.2)
    jaw(cr, 'Jaw' + s, V(sx * .27, -2.02, .66), V(sx * .08, -2.62, .48), .150, f'Mand.{s}', sx, ks=2.4)
    feeler(cr, s, sx, V(sx * .50, -1.93, 1.40), V(sx * .68, -2.25, 1.62), V(sx * .92, -2.67, 1.68), 2.2, ks=2.2)
    pp = Path([V(sx * .20, -2.18, .62), V(sx * .30, -2.40, .54), V(sx * .28, -2.52, .40), V(sx * .22, -2.55, .28)])
    pf = sweep(pp, [(0, 0), (0, .045), (.28, .054), (.33, .032), (.38, .048), (.62, .054), (.68, .029), (.73, .045), (.93, .048), (1, 0)]); cr.add('Palp' + s, pf, [(8, pf.kv), (5, 5), None, None], scaled(chitin(rim=0, pit=.008, pit_h=.0004), 2.2), 'Head', dens=.8)
cr.add('Mouth', blob(V(0, -2.16, .72), V(.30, .22, .19)), [(14, 8), (8, 5), None, None], scaled(flesh(fold=30, amp=.002), 2), 'Head', feat=lambda u, v: dict(len=.5), dens=.6)
lab = lambda v, t: np.stack([.31 * (1 - .28 * v ** 2) * np.sin((t - .5) * 2) / .84, -2.06 - .38 * v + .12 * ((t - .5) * 2) ** 2, .98 - .17 * v - .13 * ((t - .5) * 2) ** 2], -1)
def Ql(v, t): n = plate_normal(lab, v, t); return lab(v, t), n * np.sign(n[..., 2:3])
cr.add('Labrum', slab(Ql, .08, share=.7, edge=.1, edge_s=.12), [(slab_us(10, .7, .1, 3), slab_vs(8, .12)), (slab_us(6, .7, .1, 1), 4), None, None], scaled(chitin(rim=.016, pit=.010, pit_h=.0007), 2.2), 'Head', feat=lambda u, v: dict(edge=(1 - v) * .28))
tu = [spike(None, None, .17, up=(0, 0, 1), sink=.12, flare=.08, tip_r=.010, n=12, pts=[V(sx * .52, -1.62, .86), V(sx * .82, -1.95, .74), V(sx * .98, -2.35, .74), V(sx * .90, -2.78, .92)], xs=lambda a, t: 1 + .07 * np.sin(2 * a + 1) * (1 - t)) for sx in (1, -1)]
horns(cr, 'Tusks', tu, 'Head', r=11, ks=2.4, lods=(10, 5), far=((4, (.3, .65)), (3, (.5,))), mat=scaled(horn_mat(base_at=.36, rings=20), 2.4), dens=1.1)

# the ram: a thick horn, ringed by years of growth, ending in a battered three-lobed knob
rp = Path([V(0, -1.42, 1.22), V(0, -1.72, 1.38), V(0, -2.10, 1.47), V(0, -2.52, 1.44), V(0, -3.06, 1.27)])
rr = [(0, 0), (0, .40)]
for t in np.linspace(.10, .74, 7): rr += [(t, np.interp(t, [0, .3, .74], [.46, .375, .270]) * .95), (t + .055, np.interp(t, [0, .3, .74], [.46, .375, .270]) * 1.07), (t + .075, np.interp(t, [0, .3, .74], [.46, .375, .270]) * 1.04)]
rr += [(.845, .265), (.875, .30), (.915, .335), (.955, .315), (.985, .215), (.998, .09), (1, 0)]
def rxs(a, t): n = 1 + .028 * np.sin(3 * a + 9 * t) + .016 * np.sin(7 * a + 4); return n + smooth(.84, .90, t) * (.085 * np.cos(3 * (a - np.pi / 2)) + .03 * np.sin(5 * a)) + .06 * np.exp(-((np.sin(a) - 1) / .25) ** 2) * smooth(.84, .7, t)
rf = sweep(rp, rr, xs=rxs); K0 = rf.kv
def rmat(c):
    r = horn_mat('#4d230c', '#a9682a', '#3a1c0f', ridge=.0010, rings=30, tip_at=1.3, base_at=.22)(c); t = c.get('t'); n = noise(c.P, 9, 2, 3); d, i = cells(c.P, .045, 3)
    # the striking face: crushed, pale, chipped and stained with stone dust
    w = smooth(.86, .97, t + .035 * n); dent = (1 - smooth(.0, .018, d[..., 0])) * w; cr_ = np.maximum(1 - np.abs(noise(c.P, 13, 0, 3)) / .045, 0) * w
    r['h'] = r['h'] - .0035 * dent - .003 * cr_; r['col'] = mix(r['col'], mix(srgb('#50341f'), srgb('#a5825a'), clamp(.4 + .5 * n)), w * .7); r['col'] = mix(r['col'], srgb('#2a160d'), clamp(cr_ * .8 + dent * .35)); r['rough'] = mix(r['rough'], .55, w)
    g = c.get('groove'); r['col'] = mix(r['col'], srgb('#2c140b'), g * .6); r['rough'] = r['rough'] + .15 * g; return r
gt = np.linspace(.10, .74, 7)
cr.add('RamHorn', rf, [(22, K0), (14, K0[np.r_[0, 1, [i for j in range(7) for i in (2 + 3 * j, 3 + 3 * j)], -7, -5, -4, -3, -1]]), (9, K0[[0, 1, 6, 12, 18, -7, -5, -3, -1]]), (6, K0[[0, 1, -7, -4, -1]])], scaled(rmat, 2.2), 'Horn',
       feat=lambda u, v: dict(t=rf.t_of(v), groove=np.max([np.exp(-((rf.t_of(v) - g) / .012) ** 2) for g in gt], axis=0)), dens=1.25)

# ---- legs
LEG = {'1': ((.72, -.85, .74), (.84, -.87, .72), (1.02, -.93, .74), (1.12, -.97, .34), (1.16, -.98, 0)), '2': ((.78, .10, .70), (.90, .10, .68), (1.06, .08, .72), (1.16, .08, .32), (1.20, .08, 0)), '3': ((.74, 1.05, .66), (.86, 1.06, .64), (1.00, 1.08, .68), (1.10, 1.10, .30), (1.14, 1.11, 0))}
for i, p in LEG.items():
    for s, sx in SIDES: leg(cr, s + i, [V(sx * a, b, c) for a, b, c in p], 2.0, ks=1.7, hip=.95, fem=.95, tib=.92, foot=1.0, thorns=2, claw_len=.95, dens=.85)
# the old blow drove the horn half a metre into the soil: keep the head level so that it meets the wall
bend_clip(cr, 'Attack', {'Head': HB, 'Horn': 4}, lambda t: smooth(.33, .48, t) * (1 - smooth(.60, 1.0, t)))
if __name__ == '__main__': main(cr, die=dict(roll=float(os.environ.get('ROLL', 158)), rest=('Roof', 'Brow', 'RamHorn'), bend={}))
