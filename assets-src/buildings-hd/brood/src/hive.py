"""Hive, Great Hive and Throne Hive, 5 x 5. One beetle-backed hall that grows a second storey and then a crown.
    hive.py OUT [size] [hive|great-hive|throne-hive]"""
import sys
from brood_parts import *
TEAM = S.shell(k=2.8, team=lambda c: S.band(.30, .74, .03)(c)); PLAIN = S.shell(k=2.8); DARK = S.shell(k=2.8, tone=('#2a1210', '#5e2c1a'))
B1 = dome(2.12, 3.75, 2.22, y0=.12, z0=-.15, k=3.0)
B2 = dome(1.42, 3.1, 1.45, y0=.62, z0=2.15, k=2.6)

def hall(s, tier):
    late = tier > 1; f34 = '34D'; f4 = '34D' if late else '4D'; o4 = '34' if late else '4'
    pad(s, 2.36, .24, seed=4, looks='34D' if late else '1234D', dens=.4)
    core(s, B1)
    ps = [.10, .30, .46, .62, .78, .955]; F = bands(B1, ps, q=[1.50, 1.56, 1.6, 1.58, 1.5], thick=.11, lift=.07, curl=.13, seed=1, wave=.008)
    s.add('face', plate(B1, .055, .17, -1.35, 1.35, thick=.11, lift=.05, curl=.05, seed=41, wave=.01, edge=.03, keel=0), S.shell(k=2.8, team=S.band(.50, .82, .03)), '34' if late else '4', insts=[(F[0], f34)], dens=.55, split=2)
    fc = s.parts[-1]; hb = F[0]; s.add('face_hurt', fc.fn, S.crack(fc.mat, 6, size=.7, wide=.018), 'D', dens=.45, cut=(None, None))
    fc.insts[1].looks = '34'; s.add('front_hurt', F[0], S.crack(TEAM, 8, size=.7, wide=.018), 'D', dens=.45, cut=(None, jag(4, .72, .16)))
    s.add('band1', F[1], TEAM, f34, insts=[(F[3], f4)], dens=.55, split=3); s.add('band2', F[2], PLAIN, o4, insts=[(F[4], f4)], dens=.55, split=3)
    s.add('band_hurt', F[2], S.crack(PLAIN, 2, size=.7, wide=.018), 'D', cut=(None, None), dens=.4)
    # the face: an arched hood of two plates over the doorway, the throat inside it
    Hd = body(lambda p, q: np.stack(np.broadcast_arrays((1.02 + .72 * sgp(p, .8)) * sgp(np.sin(q), .9), -2.16 + .50 * np.asarray(p) + .10 * np.cos(q), -.05 + (1.42 + 1.12 * sgp(p, .8)) * sgp(np.cos(q), .9)), -1), (0, .6, .5))
    hood = plate(Hd, .02, 1.0, -1.52, 1.52, thick=.13, lift=.02, wave=.006, seed=8, edge=.03, keel=0, curl=-.05); brow = plate(grown(Hd, (.93, 1.0, .93)), -.18, .42, -1.45, 1.45, thick=.12, lift=.10, wave=.008, seed=9, edge=.03, keel=0)
    s.add('hood', hood, S.shell(k=2.8, team=S.band(.34, .72, .03)), '34', insts=[(hood, 'D', (None, jag(9, .62, .16)))], dens=.6, split=2); s.add('brow', brow, DARK, f34, dens=.6, split=2)
    mouth(s, -2.02, .80, 1.12, .0, depth=1.3, teeth=11, tooth=.34, lip=.14)
    horns(s, [(V(x * 1.02, -2.06, .10), V(x * .42, -2.62, .62), .17, (x * .45, -.30, -.05)) for x in (-1, 1)], f34, 'tusk', split=1)
    # ridge thorns, flank thorns, breathing holes
    rg = [(B1(np.array(p), np.array(q)) , B1(np.array(p), np.array(q)) + V(np.sin(q) * h * .8, .25 * h, np.cos(q) * h), .11 * h ** .5, (0, -.1, .08), l) for p, q, h, l in ((.32, .30, .55, f34), (.32, -.30, .55, f34), (.47, .85, .6, o4), (.47, -.85, .6, f4), (.63, .4, .5, f4), (.63, -.4, .5, o4), (.80, .9, .5, f4), (.80, -.9, .5, f4))]
    horns(s, rg, f34, 'thorn', split=0)
    sp = []
    for p, l in ((.25, f34), (.42, f34), (.58, f4), (.74, f4)):
        for q in (-1.12, 1.12): x = grown(B1, (1.075, 1.03, 1.06))(np.array(p), np.array(q)); sp.append((x, (np.sign(q), 0, .5), l))
    spiracles(s, sp, r=.12)
    # egg nests either side of the door
    for i, x in enumerate((-1, 1)):
        nest = lathe([(0, .30), (.18, .31), (.30, .40), (.40, .50), (.46, .47), (.45, .3), (.34, .08), (.38, -.1), (0, -.12)], c=(x * 1.78, -2.06), n=2, rm=lobes(i, .05)); 
        s.parts[-1] if i else None
        if i == 0: N = s.add('nest', nest, S.resin_mat(.06), f34, dens=.8, split=1)
        else: N.insts.append(S.Inst(nest, f34))
    eggs(s, clutch((-1.78, -2.06, .40), .10, 8, 3) + clutch((1.78, -2.06, .40), .10, 8, 4), f34, 'nestegg')
    leg(s, [(x * 2.68, y, 90 - x * 90 + x * d) for x in (-1, 1) for y, d in ((-1.1, -14), (.2, 0), (1.45, 14))], f34, 1.5)
    roots(s, [(*polar(2.45, a, 0, 3.4)[:2], a + d) for a, d in ((-62, -8), (-118, 10), (-32, 16), (-148, -12), (28, 12), (62, -14), (90, 6), (118, 10), (152, -12))], f34 if late else '1234D', r=.085, reach=.40)
    return F, hood

def stacks(s, tier):
    tm = S.shell(k=1.8)
    if tier == 1: ring_stack(s, [(0, .30, 3.1), (0, .32, 3.9), (0, .28, 4.6), (0, .18, 5.32)], .46, .30, 6, '4D', cutlook='4', dens=.7)
    z = 3.0 if tier == 1 else 2.75
    for i, (x, y, h) in enumerate(((-.95, .75, 1.35), (1.0, 1.0, 1.65))):
        if tier > 1: x *= 1.45; y = .15 + .2 * i; h *= .75
        ring_stack(s, [(x * .9, y, z - .5), (x, y, z + .2), (x * 1.12, y - .03, z + h * .55), (x * 1.3, y - .10, z + h)], .25, .17, 5, '4D' if i else '4', f'side{i}', dens=.7)

def build(kind='hive'):
    tier = {'hive': 1, 'great-hive': 2, 'throne-hive': 3}[kind]; s = S.Structure(kind, 'main', far=2.0); F, hood = hall(s, tier); g = np.random.default_rng(1)
    if tier < 3: stacks(s, tier)
    if tier >= 2:
        core(s, B2, name='core2', dens=.4); u = '34D' if tier == 3 else '4D'
        G = bands(B2, [.10, .34, .56, .78, .95], q=1.62, thick=.09, lift=.06, curl=.11, seed=11, wave=.008)
        s.add('upper1', G[0], TEAM, '34D', insts=[(G[2], u)], dens=.55, split=2); s.add('upper2', G[1], PLAIN, '34' if tier == 3 else '4', insts=[(G[3], u)], dens=.55, split=2); s.add('upper_hurt', G[1], S.crack(PLAIN, 5, size=.6, wide=.016), 'D', dens=.45)
        if tier == 2: cocoon(s, B2, [.34, .56, .78, .96], looks='3', name='cocoon2'); cage(s, B2, [.35, .57, .79], r=.08, looks='3', name='cage2')
        # great horns standing up from the flanks
        horns(s, [(V(x * 1.75, y, 1.9), V(x * (2.45 if y < .8 else 2.2), y + (.1 if y < .8 else .5), h), .24, (x * .22, 0, -.05), l) for x in (-1, 1) for y, h, l in ((-.55, 4.7, '34D'), (1.55, 5.2, u))], '34D', 'greathorn', split=3, dens=.7)
        if tier == 2: ring_stack(s, [(0, .75, 4.7), (0, .80, 5.4), (0, .74, 6.1), (0, .62, 6.75)], .40, .27, 6, '4D', cutlook='4', dens=.7)
        sp = [(grown(B2, (1.09, 1.04, 1.07))(np.array(p), np.array(q)), (np.sign(q), 0, .5), u) for p in (.3, .55) for q in (-1.0, 1.0)]; spiracles(s, sp, r=.10, name='spir2')
    if tier == 3:
        # the lantern: a great egg of Grub in a crown of horns
        c = V(0, .62, 5.45); s.add('collar', lathe([(0, 5.30), (.5, 5.30), (.86, 5.22), (1.02, 5.02), (.98, 4.80), (.8, 4.7), (0, 4.7)], c=(0, .62), n=2.2, rm=lobes(5, .03)), S.shell(k=2.2, team=lambda c: smooth(.40, .46, c.v) * (1 - smooth(.60, .66, c.v))), '4D', dens=.7)
        s.add('lantern', ovoid(c + V(0, 0, .30), .62, 1.55, fat=.45), S.film_mat(tone=('#6a7a24', '#d3ee7c'), light=.75, cell=.3), '4D', dens=1.0, split=1)
        cr = [(c + V(np.cos(a) * .82, np.sin(a) * .82, -.25), c + V(np.cos(a) * (.55 if i % 2 else .98), np.sin(a) * (.55 if i % 2 else .98), 1.35 if i % 2 else 1.75), .115, (np.cos(a) * .35, np.sin(a) * .35, 0), '4' if i in (2, 7) else '4D') for i, a in enumerate(np.linspace(0, 2 * np.pi, 11)[:10] - .95)]
        cr += [(*cr[i][:4], 'D', (None, jag(i, .42, .05))) for i in (2, 7)]; horns(s, cr, '4D', 'crown', split=1)
        horns(s, [(c + V(0, .55, -.1), c + V(0, .75, 1.97), .13, (0, .2, 0), '4D')], '4D', 'spire', split=2); s.add('lantern_bud', lumpy(ovoid(c + V(0, 0, .0), .55, 1.1), .03, 4, 2), S.film_mat(), '3', dens=.5)
        horns(s, [(V(x * .95, -.55, 3.75), V(x * 1.35, -1.1, 4.95), .15, (x * .3, -.1, 0)) for x in (-1, 1)], '4D', 'browhorn', split=1)
    if tier == 1:
        ps = [.12, .30, .46, .62, .78, .92]; cage(s, B1, ps, r=.10, looks=['2', '23', '23', '23', '23', '23']); cocoon(s, B1, ps, looks=['2', '2', '23', '23', '23'])
        cage(s, body(lambda p, q: np.stack(np.broadcast_arrays(1.05 * sgp(np.sin(q), .9), -1.98 + np.asarray(p) * 0, 1.5 * sgp(np.cos(q), .9)), -1), (0, 0, 0)), [.5], q=1.55, r=.11, looks='2', name='doorrib')
        resin_heap(s, (0, .1), 1.6, 1.15, '1', dens=.5); eggs(s, [(polar(q, a, 1.12 * (1 - (q / 1.65) ** 2) + .1, 2.2, (0, .1)), .16, (np.cos(rad(a)) * q * .6, np.sin(rad(a)) * q * .6, .8)) for q, a in zip(np.sqrt(np.linspace(.02, 1.9, 22)), np.arange(22) * 137.5)], '1', 'seedegg', dens=.7)
        horns(s, [(polar(2.05, a, .1, 3.4), polar(2.15, a + 3, .1 + g.uniform(.5, 1.0), 3.4), .08, (0, 0, 0)) for a in np.linspace(-80, 250, 14)], '1', 'peg', split=0)
    wreck(s, B1, TEAM, seed=2 + tier, n=10, height=.30, dens=.35)
    if tier > 1: P = s.parts[[p.name for p in s.parts].index('greathorn')]; q = P.fn; P.insts += [S.Inst(lay(q, 3, (-1.0, -1.3), 88), 'R', (None, jag(1, .7, .04))), S.Inst(lay(q, 5, (1.2, .9), 84), 'R', (jag(3, .25, .04), None))]
    return s

if __name__ == '__main__':
    for k in sys.argv[3:] or ['hive', 'great-hive', 'throne-hive']: build(k).build(sys.argv[1], size=int(sys.argv[2]) if len(sys.argv) > 2 else 4096)
