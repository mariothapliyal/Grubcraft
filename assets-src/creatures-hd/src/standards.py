"""Army standards of the four factions, the same torn and splintered where a regiment was wiped out, and the Clans' Banner
of the Ancestors. The flag flies to +x from the pole, the way the game draws it; 7 tall, flag 3.2 by 2.

    python standards.py OUT_DIR"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from prop_kit import *
pr = Props('standard'); FW, FH, TOP = 3.2, 2.0, 6.75
ink = lambda d, w=.012: smooth(w, -w, d)                                       # a painted shape from its distance
def drop(x, y, cx, y0, h, w, lean=0.0): q = clamp((y - y0) / h); return np.where((y > y0 - .02) & (y < y0 + h), np.abs(x - cx - lean * q ** 2) - w * np.sin(np.pi * q ** .62) ** .8 * (1 - .15 * q), .5)
def seg(x, y, a, b): a, b = np.array(a), np.array(b); d = b - a; q = clamp(((x - a[0]) * d[0] + (y - a[1]) * d[1]) / (d @ d)); return np.hypot(x - a[0] - q * d[0], y - a[1] - q * d[1])
def flame(x, y):            # the Clans: three tongues of fire over a wave of ash
    m = np.minimum.reduce([drop(x, y, 0, -.42, 1.15, .23, .05), drop(x, y, -.36, -.42, .78, .16, -.14), drop(x, y, .36, -.42, .78, .16, .14)]); cut = np.minimum(drop(x, y, 0, -.40, .60, .10, .02), .5); return clamp(ink(m) - ink(cut)) + ink(np.abs(y + .58 + .035 * np.sin(x * 9)) - .045) * (np.abs(x) < .62)
def scales(x, y):           # the Concord: a balance weighing a skull against a coin
    m = np.minimum.reduce([seg(x, y, (0, -.55), (0, .52)) - .035, seg(x, y, (-.62, .40), (.62, .40)) - .032, seg(x, y, (-.26, -.60), (.26, -.60)) - .04, np.hypot(x, y - .60) - .085] + [seg(x, y, (s * .58, .40), (s * .58 + q, -.10)) - .012 for s in (-1, 1) for q in (-.22, .22)] + [np.maximum(np.hypot(x - s * .58, y + .06) - .27, y + .10) for s in (-1, 1)])
    coin = np.abs(np.hypot(x - .58, y - .06) - .11) - .03; sk = np.minimum(np.hypot(x + .58, y - .09) - .12, np.maximum(np.abs(x + .58) - .07, np.abs(y + .03) - .06)); eye_ = np.minimum(np.hypot(x + .63, y - .08), np.hypot(x + .53, y - .08)) - .03; return clamp(ink(np.minimum(np.minimum(m, coin), sk)) - ink(eye_))
def paint(fn, colour, border=True):
    def p(c):
        x, y = c.get('fx'), c.get('fy'); a = fn(x, y)
        if border: e = np.minimum(FW / 2 - np.abs(x), FH / 2 - np.abs(y)); a = np.maximum(a, ink(np.abs(e - .13) - .025) + ink(np.abs(e - .20) - .008))
        return clamp(a), colour
    return p
def cfeat(w=FW, h=FH, burn=None): return lambda u, v: dict(fx=(v - .5) * w, fy=(.5 - face_st(u)) * h, sx=v * w / 3, ty=face_st(u) * h / 3, dirt=.45 * smooth(.8, 1, v) + .3 * smooth(.85, 1, face_st(u)), burn=0 if burn is None else burn(v, face_st(u)))
def fly(x0, z0, w=FW, h=FH, amp=.16, droop=.10, tat=None, ph=0.0):
    """A flag in a steady wind: held at the pole, waving more towards the fly end. tat(t): how far each thread still reaches."""
    def Q(s, t):
        r = s if tat is None else s * tat(t); x = r * w; k = smooth(0, .6, s); y = amp * k * np.sin(x * 2.5 - 1.2 * t + ph) + .05 * k * np.sin(x * 5.3 + 3 * t + ph); z = z0 - t * h - droop * r ** 2 * w * .6 + .03 * k * np.sin(x * 3.1 + ph); return np.stack([x0 + x * .985, y, z], -1)
    return Q
CL = lambda pat, colour, dirt=.25, border=True: weave(freq=150, pat=paint(pat, colour, border), team=lambda c: 1.0, dirt=dirt)
tatter = lambda sd, lo=.45: (lambda t: lo + (1 - lo) * (.5 + .5 * np.sin(t * 17 + sd)) * (.45 + .55 * np.sin(t * 41 + 2 * sd) ** 2) * (.55 + .45 * np.sin(t * 5 + sd)))
def flag(name, Q, mat, a=10, b=26, feat=None, dens=.62): f = cloth(Q, .022); return pr.add(name, f, sheet_lods(a, b), mat, feat=feat or cfeat(), dens=dens)
def pole(name, z0, z1, r, mat, n=6, r1=None, wob=.03, bend=None, dens=1.0): f = rod((0, 0, z0), (0, 0, z1), r, r1, wob=wob, n=n, bend=bend); return pr.add(name, f, rod_lods(f, 12, 8, 5, 4), mat, feat=ln((z1 - z0)), dens=dens)
def foot(name, mat, r=.30, h=.16, seed=1): L = [rock((np.cos(q) * r * .55, np.sin(q) * r * .55, .03), (r * .5, r * .42, h), seed + i, rz(i * 77), rough=.3) for i, q in enumerate(np.linspace(0, 6.28, 6)[:5])]; pr.add(name, L[0], [(9, 6), (6, 4), (4, 3), None], mat, inst=L, dens=.8)
def stub(name, z, r, mat, n=5, seed=0):   # splintered end of a snapped pole
    g = np.random.default_rng(seed); L = [spike((np.cos(q) * r * .5, np.sin(q) * r * .5, z - .05), (np.cos(q) * r * .9, np.sin(q) * r * .9, z + g.uniform(.12, .36)), r * .5, tip_r=.004, sink=.05, n=4) for q in np.linspace(0, 6.28, n + 1)[:n]]; pr.add(name, L[0], [(5, skn(L[0], [.5])), (4, skn(L[0], [])), (3, skn(L[0], [])), None], mat, inst=L, feat=lambda u, v: dict(len=.4), dens=1.4)
EAR = scaled(earth(), .6); LQ = lacquer('#7a1a14'); BLK = lacquer('#17120f'); GOLD = metal('#c79a45', rust=-.2, rough=.28); IRON = metal('#5f5f60', rust=.4); ROPE = cord(); DW = wood(('#2a1d14', '#60462f')); BNE = bone(moss=.1)
SLV = metal('#b8c2cc', rust=-.3, rough=.22); CHIT = chitin(mud=.5); HORN = horn_mat(rings=14)
# ---------------------------------------------------------------- Ember Clans
def em_top(z):
    f = lathe((0, 0, z - .05), (0, 0, z + .20), [(0, .10), (.2, .13), (.4, .10), (.6, .06), (1, .05)]); pr.add('Knob', f, [(12, f.kv), (8, f.kv), (5, f.kv[[0, 2, 5, 6]]), None], GOLD, dens=1.3)
    def Q(s, t): a = (s - .5) * 2.5; r = .10 + .50 * t; return np.stack([np.sin(a) * r, .02 * np.sin(s * 9 * 2 * np.pi) * t, z + .16 + np.cos(a) * r], -1)     # a gold war fan
    f = cloth(Q, .02); pr.add('Fan', f, [(np.r_[np.linspace(0, .5, 4), np.linspace(.5, 1, 4)[1:]], np.linspace(0, 1, 37)), ([0, .25, .5, .75, 1], np.linspace(0, 1, 19)), ([0, .5, 1], np.linspace(0, 1, 7)), ([0, .5, 1], np.linspace(0, 1, 4))], GOLD, dens=1.2)
pr.look(); pole('EPole', 0, TOP + .05, .075, LQ); EB = beam((-.10, -.06, TOP), (FW + .10, -.06, TOP), .07, .07, n=4); pb = pr.add('EBar', EB, beam_lods(EB), BLK, dens=.9); em_top(TOP + .05); flag('EFlag', fly(.08, TOP - .06), CL(flame, '#efe2c0'))
L = [coil((0, 0, z), (0, 0, 1), .082, .16, 6, .16) for z in (1.3, 3.4, TOP - .10)]; pr.add('EBind', L[0], coil_lods(L[0], 12, 8, 5), cord(('#6d1a14', '#b8402e')), inst=L); L = [coil((x, -.05, TOP - .02), (1, 0, 0), .052, .05, 2, .3) for x in np.linspace(.3, FW - .2, 6)]; pr.add('ETies', L[0], coil_lods(L[0], 8, 5, None) if 0 else [(8, L[0].kv), (5, L[0].kv[[0, 2, -3, -1]]), None, None], ROPE, inst=L); foot('EFoot', EAR)
f = lathe((0, 0, 0), (0, 0, .5), [(0, .10), (.9, .10), (1, .085)]); pr.add('EShoe', f, [(12, f.kv), (8, f.kv), (5, f.kv[[0, 1, 3, 4]]), None], IRON)
# ---------------------------------------------------------------- Carrion Concord
pr.look('concord'); pole('CPole', 0, TOP + .1, .085, DW, wob=.06); L = [longbone((-.16, -.04, TOP), (FW * .55, -.05, TOP + .02), .06, 1.5), longbone((FW * .46, -.02, TOP + .03), (FW + .14, -.02, TOP - .01), .055, 1.5)]; pr.add('CBar', L[0], bone_lods(L[0], 10, 7, 5, 4), BNE, inst=L, feat=lambda u, v: dict(t=v))
cz = TOP + .36; f = blob((0, -.02, cz), (.21, .25, .24), None, lambda p: 1 - .24 * smooth(.3, -.7, p[..., 2]) * smooth(.4, -.2, p[..., 1]) - .30 * np.exp(-(((np.abs(p[..., 0]) - .36) / .17) ** 2 + ((p[..., 2] + .05) / .17) ** 2)) * (p[..., 1] < 0) - .2 * np.exp(-((p[..., 0] / .10) ** 2 + ((p[..., 2] + .42) / .14) ** 2)) * (p[..., 1] < 0))
def skull(c): r = BNE(c); x = (c.P[..., 0] - STATION * c.part.fn.look) / .21; z = (c.P[..., 2] - cz) / .24; e = (np.exp(-(((np.abs(x) - .36) / .17) ** 2 + ((z + .05) / .17) ** 2) ** 2) + np.exp(-((x / .09) ** 2 + ((z + .42) / .13) ** 2) ** 2)) * (c.N[..., 1] < .2); r['col'] = mix(r['col'], srgb('#120c08'), clamp(e * .95)); return r
pr.add('CSkull', f, [(24, 18), (14, 10), (8, 6), (5, 3)], skull, dens=1.6); L = [spike((s * .12, 0, TOP + .5), (s * .52, 0, TOP + .82), .06, bend=(0, 0, -.18), sink=.04, tip_r=.004) for s in (-1, 1)]; horns(pr, 'CHorn', [(x, 'Root') for x in L], 'Root', mat=HORN)
flag('CFlag', fly(.09, TOP - .08, tat=lambda t: .90 + .10 * tatter(3)(t), ph=.6), CL(scales, '#c9b98c', .2)); L = [coil((0, 0, z), (0, 0, 1), .10, .20, 5, .18) for z in (1.2, 2.9, TOP - .02)]; pr.add('CBind', L[0], coil_lods(L[0], 12, 8, 5), ROPE, inst=L)
L = [lathe((x, -.09, TOP - d), (x, -.05, TOP - d), [(0, .10), (.2, .12), (.8, .12), (1, .10)]) for x, d in ((.35, .30), (1.5, .24), (2.8, .34))]; pr.add('CSeals', L[0], [(12, L[0].kv), (8, L[0].kv), (5, L[0].kv[[0, 1, 4, 5]]), None], metal('#a8803c', rust=.15), inst=L); L = [rod((x, -.07, TOP), (x, -.07, TOP - d + .1), .012) for x, d in ((.35, .30), (1.5, .24), (2.8, .34))]; pr.add('CCords', L[0], [(5, L[0].kv[[0, 1, -2, -1]]), (4, L[0].kv[[0, 1, -2, -1]]), None, None], ROPE, inst=L); foot('CFoot', EAR, seed=9)
# ---------------------------------------------------------------- the Choir: enamelled panes hung in a silver arm
GP = lambda g: glassy(tone=('#24485e', '#a9d9e8'), lit=.30, team=lambda c: c.get('team'))
def pane(x0, x1, z0, h, tip):       # a thick faceted pane with a pointed foot
    def Q(s, t): c = (s - .5) * 2; w = (x1 - x0) / 2; b = z0 - h - tip * (1 - np.abs(c)); return np.stack([(x0 + x1) / 2 + c * w, .05 * (1 - np.abs(c)) * 0 + 0 * s, z0 + (b - z0) * t], -1)
    return slab(lambda s, t: (Q(s, t), np.broadcast_to(V(0, -1, 0), s.shape + (3,))), lambda s, t: .035 + .06 * (1 - np.abs(2 * s - 1)), share=.5, edge=.05, edge_s=.06)
def pfeat(u, v): t = face_st(u); s = np.abs(2 * v - 1); fr = np.maximum(smooth(.80, .84, s), np.maximum(smooth(.06, .04, t), smooth(.88, .91, t + .0 * s))); tr = np.abs(np.abs(t - .45) * 2.2 + s * .9 - .55); tri = np.maximum(smooth(.06, .03, tr), smooth(.05, .02, np.abs(np.abs(t - .45) * 2.2 + s * .9 - .25))); return dict(team=(1 - fr) * (1 - tri), fr=np.maximum(fr, tri), sides=0)
def pmat(c): a = GP(0)(c); b = SLV(c); w = c.get('fr'); return {k: mix(a[k], b[k], w) for k in a}
pr.look('choir'); f = crystal((0, 0, -.05), (0, 0, TOP + .2), .10, 6, .04, .03); pr.add('GPole', f, crystal_lods(f), glassy(lit=.25), feat=lambda u, v: dict(sides=6)); f = crystal((0, 0, TOP + .1), (0, 0, TOP + 1.1), .20, 6, .6, .3); pr.add('GTop', f, crystal_lods(f), glassy(lit=.6), dens=1.5)
L = [crystal((np.cos(q) * .10, np.sin(q) * .10, TOP + .2), (np.cos(q) * .36, np.sin(q) * .36, TOP + .74), .07, 5, .5, .3) for q in (.3, 2.4, 4.5)]; pr.add('GTops', L[0], crystal_lods(L[0], False), glassy(lit=.5), inst=L, dens=1.3)
L = [coil((0, 0, z), (0, 0, 1), .115, .14, 3, .12) for z in (.6, 2.6, TOP - .1)]; pr.add('GRings', L[0], coil_lods(L[0], 12, 8, 6), SLV, inst=L); f = rod((-.2, 0, TOP + .02), (FW + .15, 0, TOP + .10), .05, .03, bend=(0, 0, .05), n=6); pr.add('GArm', f, rod_lods(f, 10, 7, 4, 4), SLV)
for i, (a, b, h, tp) in enumerate(((.16, 1.12, 1.75, .25), (1.20, 2.14, 1.45, .25), (2.22, 3.14, 1.10, .25))):
    f = pane(a, b, TOP - .02, h, tp); pr.add(f'Pane{i}', f, [(np.r_[np.linspace(0, .5, 5), np.linspace(.5, 1, 5)[1:]], [0, .02, .06, .5, .94, .98, 1]), ([0, .03, .47, .5, .53, .97, 1], [0, .06, .5, .94, 1]), ([0, .5, 1], [0, .5, 1]), ([0, .5, 1], [0, .5, 1])], pmat, feat=pfeat, dens=.75)
L = [crystal((np.cos(q) * .16, np.sin(q) * .16, -.06), (np.cos(q) * .34, np.sin(q) * .34, h), .09, 5, .5, .3) for q, h in ((.2, .42), (1.7, .30), (3.1, .50), (4.6, .34))]; pr.add('GFoot', L[0], crystal_lods(L[0], False), glassy(lit=.3), inst=L)
# ---------------------------------------------------------------- the Brood: a moth's wing on a spine
def wing(x0, z0, w, h, tat=None, ph=0.0):
    def Q(s, t): r = s * (1 if tat is None else tat(t)); e = 1 - .22 * np.abs(np.sin(np.pi * (t * 4))) * smooth(.3, 1, s); x = r * w * e * (1 - .25 * t ** 2); return np.stack([x0 + x, .14 * smooth(0, .6, s) * np.sin(2.2 * x + ph), z0 - t * h * (.35 + .65 * smooth(0, .5, s) ** .7) - .10 * s ** 2 * w * .4 + .12 * np.sin(np.pi * s) * (1 - t)], -1)
    return Q
def membrane(c):
    v, t = c.v, c.get('t'); n1 = noise(c.P, 2.4, 1, 4); n2 = noise(c.P, 14, 2, 3); q = np.mod(t * 8, 1); rays = np.exp(-((np.abs(q - .5) * 2 - 1) / .10) ** 2); d, i = cells(np.stack([v * 1.5, t * .9, 0 * v], -1), .085, 3); net = np.exp(-((d[..., 1] - d[..., 0]) / .006) ** 2) * .7; ve = np.maximum(rays, net); x = np.hypot((v - .62) * 3.0, (t - .42) * 1.9); eye_ = ink(np.abs(x - .30) - .05, .02) + ink(x - .13, .02)
    tm = clamp(1 - ve * .9) * (1 - eye_) * smooth(.02, .10, v); col = mix(mix(srgb('#6d3f22'), srgb('#c89a62'), clamp(.5 + .4 * n1)), clamp(.66 + .14 * n1 + .08 * n2)[..., None] * np.ones(3), tm); col = mix(col, srgb('#2a130b'), ve * .75); col = mix(col, srgb('#f0dcae'), eye_ * .8); return out(c, ve * .006 + n2 * .0015, col, .38 + .1 * n2, 0.0, tm * .95)
def bmast(z1, nm): 
    f = sweep(Path([(0, 0, -.05), (.05, .02, z1 * .35), (-.03, 0, z1 * .7), (.03, 0, z1)]), [(0, 0), (0, .17)] + [(x, r) for i in range(9) for x, r in ((.03 + i * .105, .13 - .007 * i), (.095 + i * .105, .095 - .006 * i))] + [(1, .03), (1, 0)], xs=lambda a, t: 1 + .10 * np.cos(3 * a)); k = f.kv; pr.add(nm, f, [(12, k), (8, k[np.r_[0, 1, 2:20:1, 20, 21]]), (5, k[np.r_[0, 1, 5, 11, 20, 21]]), (4, k[np.r_[0, 1, 20, 21]])], CHIT, feat=lambda u, v: dict(edge=.05))
pr.look('brood'); bmast(TOP + .1, 'BMast'); f = cloth(wing(.05, TOP - .05, FW * 1.12, FH * 1.12), .022); WL = sheet_lods(16, 26); pr.add('BWing', f, WL, membrane, feat=lambda u, v: dict(t=face_st(u)), dens=.62)
L = [spike((.0, 0, TOP - .10), (FW * .98, 0, TOP + .05), .085, bend=(0, 0, .10), sink=.05, tip_r=.012, n=8)]; pr.add('BArm', L[0], [(9, L[0].kv), (6, skn(L[0], [.3, .6, .9])), (4, skn(L[0], [.5])), (3, skn(L[0], []))], HORN, feat=lambda u, v: dict(t=v * .7))
L = [(spike((0, 0, TOP), (x, y, TOP + h), .07, bend=(b, 0, .05), sink=.05), 'Root') for x, y, h, b in ((-.40, 0, .80, -.2), (.30, .05, .95, .2), (-.05, -.10, 1.15, 0))] ; horns(pr, 'BTop', L, 'Root', mat=HORN); L = [blob((x, y, z), r) for x, y, z, r in ((-.02, -.12, TOP - .30, .11), (.06, -.10, TOP - .52, .08), (-.06, .11, TOP - .42, .09))]; pr.add('BSacs', L[0], [(12, 8), (8, 5), (5, 3), None], sac_skin(.6), inst=L)
L = [(spike((np.cos(q) * .10, np.sin(q) * .10, .10), (np.cos(q) * .55, np.sin(q) * .55, -.05), .08, bend=(0, 0, .25), sink=.04), 'Root') for q in np.linspace(0, 6.28, 6)[:5]]; horns(pr, 'BRoots', L, 'Root', mat=CHIT, far=((3, ()), None))
# ---------------------------------------------------------------- the fallen: snapped short, leaning, torn, left to rot
LE = rx(9) @ rz(0)
def lean(parts):
    for p in parts:
        k = [i for i, x in enumerate(p.inst) if x[0].look == pr.k]; o = pr.off(); M = np.array([[np.cos(.16), 0, np.sin(.16)], [0, 1, 0], [-np.sin(.16), 0, np.cos(.16)]]) @ LE
        for i in k: p.inst[i] = (moved(moved(p.inst[i][0], t=-o), M, o, look=pr.k), 'Root')
        if p.fn.look == pr.k: p.fn = p.inst[0][0]
def burnt(sd): return lambda s, t: smooth(.55, 1.05, s + .25 * np.sin(t * 13 + sd) + .15 * np.sin(t * 31))
FT = 2.7; n0 = len(pr.parts)
pr.look('fallen'); pole('EP2', -.1, FT, .06, LQ, 4); stub('ES2', FT, .06, DW, seed=1); flag('EF2', fly(.05, FT - .15, 1.7, 1.25, .10, .55, tatter(1), .4), CL(flame, '#d9cba6', .45, False), 8, 22, cfeat(FW, FH, burnt(1)), .8); lean(pr.parts[n0:]); foot('EFt2', EAR, .22, .12, 3)
L = [beam((-.55, -.30, .035), (.55, -.62, .05), .06, .06, n=3)]; pr.add('EBar2', L[0], beam_lods(L[0], False), BLK); n0 = len(pr.parts)
pr.look('concord-fallen'); pole('CP2', -.1, FT, .068, DW, 4, wob=.06); stub('CS2', FT, .068, DW, seed=2); flag('CF2', fly(.05, FT - .12, 1.7, 1.25, .10, .5, tatter(4), 1.4), CL(scales, '#b5a57c', .5, False), 8, 22, cfeat(FW, FH, burnt(4)), .8); lean(pr.parts[n0:]); foot('CFt2', EAR, .22, .12, 5); f = longbone((-.50, -.42, .05), (.42, -.60, .05), .05, 1.5); pr.add('CB2', f, bone_lods(f, 9, 6, 4, None), BNE, feat=lambda u, v: dict(t=v)); q = next(p for p in pr.parts if p.name == 'CSkull'); pr.again(q, rx(-20), (.35, -.35, .19 - cz * np.cos(np.radians(20)))) if 0 else None; n0 = len(pr.parts)
pr.look('choir-fallen'); f = crystal((0, 0, -.1), (0, 0, FT), .08, 6, .12, .03, tw=.4); pr.add('GP2', f, crystal_lods(f), glassy(lit=.06), feat=lambda u, v: dict(sides=6, broke=smooth(.85, 1, v))); f = rod((-.05, 0, FT - .35), (1.3, 0, FT - .55), .035, .02); pr.add('GA2', f, rod_lods(f, 8, 6, 4, None), SLV); f = pane(.12, .80, FT - .42, .85, .10); pr.add('GPane2', f, [([0, .03, .25, .47, .5, .53, .75, .97, 1], [0, .06, .5, .94, 1]), ([0, .03, .47, .5, .53, .97, 1], [0, .06, .5, .94, 1]), ([0, .5, 1], [0, .5, 1]), ([0, .5, 1], [0, .5, 1])], pmat, feat=pfeat, dens=.8); lean(pr.parts[n0:])
g = np.random.default_rng(3); L = [crystal((x, y, .03), (x + g.uniform(-.2, .2), y + g.uniform(-.2, .2), g.uniform(.05, .16)), g.uniform(.04, .09), 5, .4, .3, flat=.5) for x, y in g.uniform(-.6, .6, (11, 2))]; pr.add('GBits', L[0], crystal_lods(L[0], False), glassy(lit=.05), inst=L); n0 = len(pr.parts)
pr.look('brood-fallen'); bmast(FT, 'BM2'); f = cloth(wing(.03, FT - .05, 1.9, 1.4, tatter(2, .4), 1.0), .02); pr.add('BW2', f, sheet_lods(12, 22), membrane, feat=lambda u, v: dict(t=face_st(u)), dens=.8); L = [spike((.0, 0, FT - .08), (1.1, .0, FT - .02), .06, bend=(0, 0, .08), sink=.04, tip_r=.02, n=5)]; pr.add('BA2', L[0], [(8, L[0].kv), (5, skn(L[0], [.5])), (4, skn(L[0], [])), (3, skn(L[0], []))], HORN, feat=lambda u, v: dict(t=v * .7)); lean(pr.parts[n0:]); q = next(p for p in pr.parts if p.name == 'BRoots'); pr.again(q, np.eye(3) * .8, (0, 0, 0), range(5))
# ---------------------------------------------------------------- the Banner of the Ancestors: a tall white banner, bells, tablets of the dead
pr.look('ancestors'); pole('APole', 0, 4.3, .06, BLK, 5); f = beam((-.12, -.02, 4.15), (1.12, -.02, 4.15), .06, .06, n=3); pr.add('ABar', f, beam_lods(f), LQ); f = lathe((0, 0, 4.28), (0, 0, 4.70), [(0, .06), (.15, .10), (.4, .115), (.7, .06), (1, .004)]); pr.add('AFlame', f, [(12, f.kv), (8, f.kv), (5, f.kv[[0, 1, 3, 6]]), (4, f.kv[[0, 1, 3, 6]])], GOLD, dens=1.5)
def anc(c):
    x, y = c.get('fx'), c.get('fy'); a = flame(x * 1.6, (y - .95) * 1.6) + ink(np.abs(np.abs(x) - .40) - .018)
    for k in range(5): yy = y + .05 + k * .33; a = a + ink(np.minimum.reduce([seg(x, yy, (-.17, .09), (.17, .10)), seg(x, yy, (0, .13), (.01 * k, -.12)), seg(x, yy, (-.14, -.02 * (k % 3)), (.15, -.03)), seg(x, yy, (.02, 0), (-.15 + .06 * (k % 2), -.13)), seg(x, yy, (.03, 0), (.16, -.12))]) - .017 - .006 * np.sin(k + x * 20), .008)
    return clamp(a), '#7a1a14'
AW = weave('#e4dcc6', 150, pat=anc, team=lambda c: smooth(1.44, 1.46, np.abs(c.get('fy'))), dirt=.1); flag('ACloth', fly(.07, 4.12, 1.0, 3.2, .06, .02, None, .3), AW, 16, 10, cfeat(1.0, 3.2), 1.1)
L = [coil((0, 0, z), (0, 0, 1), .066, .10, 4, .16) for z in (4.10, 2.5, 1.0)]; pr.add('ABind', L[0], coil_lods(L[0], 10, 7, 4), cord(('#6d1a14', '#b8402e')), inst=L); L = [beam((x, y, -.05), (x, y, h), .16, .035, up=(0, 1, 0), n=3, wob=.0) for x, y, h in ((-.34, -.10, .62), (-.52, .14, .50), (.30, .16, .66), (.50, -.06, .54))]; pr.add('ATabs', L[0], beam_lods(L[0]), wood(('#6b4c2c', '#c2a070'), knots=False), inst=L, dens=1.2); foot('AFoot', scaled(stone(size=.3), .7), .34, .13, 21)
if __name__ == '__main__': run(pr, 4096)
