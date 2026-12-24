"""The Choir's three wall levels. Kit rules (assets-src/buildings/wall-kits.ron): one tile is one unit; a run lies along the model's z
(here y -0.5 .. 0.5) with its front to +x; posts stand on a joint; every piece keeps its place. Looks in each folder:
  <wall>, _run_b, _run_c   whole runs            _half_run        half a tile, for diagonals
  _post, _end_post         a joint, an end       _dropped         the wall without power (or let down for its own troops)
  _cracked, _battlements_lost, _partial_gap, _breach   the four states of a struck run"""
from cparts import *
ST = (('A', ''), ('B', '_run_b'), ('C', '_run_c'), ('H', '_half_run'), ('P', '_post'), ('E', '_end_post'), ('D', '_dropped'),
      ('k', '_cracked'), ('l', '_battlements_lost'), ('g', '_partial_gap'), ('b', '_breach'))
Y = V(0, 1, 0)


def kit(name, H, T, atlas=2048, px=0.0):
    B = Building(name, 'wall', atlas); B.states = ST
    # struck: hits by state (centre, radius), on run A
    B.derived = {'k': ('A', []),
                 'l': ('A', [(V(px, y, H + 0.12), 0.27 - .06 * (px > .2)) for y in (-0.42, -0.14, 0.14, 0.42)]),
                 # the game's Gap: a slot half a tile wide that men on foot squeeze through, between tall broken shoulders
                 'g': ('A', [(V(0, 0.0, z), 0.31) for z in (0.52, 0.80, 1.1, 1.4, 1.7, 2.0, 2.25) if z < H + .3]),
                 'b': ('A', [(V(0, 0.0, H * f), 0.52) for f in (1.0, 0.7, 0.42, 0.18)])}
    return B


def debris(B, T, seed=0):
    """What lies at the foot of a struck run: more for each worse state, kept low so men can cross a breach."""
    g = np.random.RandomState(seed)
    for look, n, spr in (('k', 4, .5), ('l', 9, .5), ('g', 12, .45), ('b', 16, .5)):
        for i in range(n):
            s = g.choice([-1, 1]); x = s * (T * 0.6 + 0.10 + abs(g.normal(0, 0.13))) if look != 'b' or i % 3 else g.uniform(-T, T); y = g.uniform(-spr, spr) * 0.86; a = g.uniform(0, TAU); L = g.uniform(0.10, 0.26); r = L * g.uniform(0.18, 0.30)
            ax = V(math.cos(a), math.sin(a) * 0.6, g.uniform(-0.06, 0.16)); B.add(shard((x, y, r * 0.72), ax, L, r, 900 + i + seed + ord(look) * 20, 'frost' if i % 3 else 'smoke', sides=5, chips=1), look, keep=1 if i < 3 else 0)


def cracks(B, x, H, look='k', seed=0, side=1):
    """Splits running up the face: thin dark-lit wedges of broken glass standing a hair proud."""
    g = np.random.RandomState(seed)
    for s in (1, -1):
        for k in range(3):
            p = V(s * x, g.uniform(-0.35, 0.35), H * g.uniform(0.15, 0.35)); 
            for j in range(5):
                q = p + V(0, g.uniform(-0.13, 0.13), H * g.uniform(0.09, 0.15))
                if abs(q[1]) > 0.46 or q[2] > H * 0.96: break
                B.add(bar(p, q, 0.022 * (1 - j * 0.13), 0.016, 'break_glass', up=(s, 0, 0), bev=0, brk='break_glass', seed=k * 7 + j), look, keep=1 if j < 2 and k < 2 else 0); p = q


def sill(B, looks, y0, y1, T, h, seed, blocks=2, lit=True, team=True):
    """The footing: dark stones, a pewter channel on them, and in it the line the light rises from."""
    L = y1 - y0
    for i in range(blocks):
        a, b = y0 + L * i / blocks + (0.004 if i else 0), y0 + L * (i + 1) / blocks - (0.004 if i < blocks - 1 else 0); w = T * (1 + 0.05 * ((i + seed) % 2))
        B.add(block([(-w, a), (w, a), (w, b), (-w, b)], -0.10, h, 'stone', bev=0.022, chips=1, seed=seed + i), looks, keep=3 if blocks < 3 else 2, hard=True)
    for s in (-1, 1):
        B.add(bar((s * T * 0.52, y0, h + 0.018), (s * T * 0.52, y1, h + 0.018), 0.05, 0.05, 'pewter', bev=0.008, seed=seed), looks, keep=1, hard=True)
        if team: B.add(bar((s * (T * 1.05 + 0.004), y0 + 0.06, h * 0.55), (s * (T * 1.05 + 0.004), y1 - 0.06, h * 0.55), 0.035, 0.014, 'team', up=(s, 0, 0), bev=0), looks, keep=1, hard=True)
    if lit: B.add(bar((0, y0, h + 0.004), (0, y1, h + 0.004), T * 0.86, 0.02, 'core', bev=0, brk='break_glass'), looks, keep=1, hard=True)


def run_light(B, lk, y0, y1, seed, n=4):
    g = np.random.RandomState(seed); L = (y1 - y0) / n
    for i in range(n):      # panes of light, each a little out of line with the next, their tops climbing to points
        a, b = y0 + L * i, y0 + L * (i + 1); h0, h1 = 1.38 + g.uniform(-.06, .06), 1.38 + g.uniform(-.06, .06); pk = 1.60 + g.uniform(-.05, .09); m = (a + b) / 2 + g.uniform(-.05, .05); x = 0.014 * (1 if i % 2 else -1)
        R = np.stack([Y, V(0, 0, 1), V(1, 0, 0)], 1); B.add(block([(a + .004, 0.10), (b - .004, 0.10), (b - .004, h1), (m, pk), (a + .004, h0)], x - 0.035, x + 0.035, 'light', bev=0.010, R=R, seed=seed + i, brk='break_glass'), lk, keep=3)
        for s in (-1, 1): B.add(crystal((s * 0.06, a + L * g.uniform(.2, .8), 0.12), (0, 0, 1), g.uniform(0.22, 0.60), 0.032, seed + 40 + i * 2 + s, 'frost', chips=0), lk, keep=1 if i == 1 else 0)
        if i: B.add(bar((0, a, 0.12), (0, a, 1.30 + g.uniform(0, .1)), 0.035, 0.105, 'pewter', up=(1, 0, 0), bev=0.006, seed=i), lk, keep=1)
    for z in (0.62, 1.12): B.add(bar((0, y0, z), (0, y1, z + g.uniform(-.02, .02) * 0), 0.115, 0.028, 'pewter_dark', bev=0.005, seed=int(z * 9)), lk, keep=1 if z < 1 else 0)
    for i in range(3 if y1 - y0 > .8 else 1): B.add(shard((0, y0 + (y1 - y0) * (i + .5) / 3 + g.uniform(-.05, .05), 1.76 + 0.05 * (i % 2)), (g.uniform(-.1, .1), g.uniform(-.1, .1), 1), 0.17, 0.035, seed + 70 + i, 'core'), lk + 'x' if lk == 'A' else lk)


def light_curtain():
    B = kit('light-curtain', 1.5, 0.15, 2048)
    for k, l in enumerate('ABC'): sill(B, l, -0.5, 0.5, 0.15, 0.10, 3 + k, blocks=2 + k % 2); run_light(B, l, -0.5, 0.5, 20 + 100 * k)
    sill(B, 'H', -0.25, 0.25, 0.15, 0.10, 9, blocks=1); run_light(B, 'H', -0.25, 0.25, 320, n=2)
    sill(B, 'D', -0.5, 0.5, 0.15, 0.10 - 0.055, 12, blocks=2, lit=False, team=False); B.add(bar((0, -0.5, 0.05), (0, 0.5, 0.05), 0.10, 0.02, 'pool', bev=0, brk='break_glass'), 'D', keep=2)
    for lk, h, sc in (('P', 1.42, 1.0), ('E', 1.75, 1.2)):
        B.add(block(octo(0.19 * sc, 0.07), -0.10, 0.18, 'stone', bev=0.025, chips=1, seed=30), lk, keep=3); B.add(block(octo(0.155 * sc, 0.055), 0.17, 0.26, 'pewter', bev=0.015, brk='break_metal'), lk, keep=2); B.add(ring_bars(octo(0.165 * sc, 0.055), 0.215, 0.016, 0.035, 'team', bev=0), lk, keep=1)
        B.add(fork((0, 0, 0.24), h, 0.17 * sc, 0.055, 0.09, 'pewter', yaw=math.pi / 2, stem=0.10, n=7, wave=0.12, step=(1, 2, 3))[0], lk, keep=3); B.add(shard((0, 0, 0.24 + h * 0.80), (0, 0, 1), 0.44 * sc, 0.062 * sc, 31, 'core'), lk, keep=2)
        for z in (0.6, 1.0): B.add(ring_bars(rect(0.12, 0.27 * sc), z, 0.02, 0.045, 'pewter_dark', bev=0.004), lk)
        for i in range(4): a = i * TAU / 4 + .7; B.add(crystal((0.16 * sc * math.cos(a), 0.16 * sc * math.sin(a), 0.1), (math.cos(a) * .2, math.sin(a) * .2, 1), 0.28 + .07 * (i % 2), 0.045, 40 + i, 'frost', chips=1), lk, keep=1 if i < 2 else 0)
    R = np.stack([Y, V(0, 0, 1), V(1, 0, 0)], 1)
    for s in (-1, 1): B.add(block([(-.09, .30), (.09, .22), (.09, .72), (-.09, .72)], 0, 0.02, 'team', bev=0.004, R=np.stack([V(0, s, 0), V(0, 0, 1), V(s, 0, 0)], 1), t=(s * 0.075, 0, 0.85), seed=5), 'E', keep=2)
    cracks(B, 0.047, 1.4, seed=4); debris(B, 0.12, 1); return B


DECK = 0.31      # width of the clear walk along the inside (-x) of the two higher walls


def walk(B, lk, y0, y1, z, x1, seed):
    """The flat strip troops stand on: glass slabs in a pewter tray, bracketed out on the inside face. Nothing stands above it."""
    lk += 'y' if lk == 'A' else ''; x0 = x1 - DECK; n = max(1, int(round((y1 - y0) * 3)))
    B.add(block([(x0, y0), (x1 + .02, y0), (x1 + .02, y1), (x0, y1)], z - .10, z - .008, 'pewter_dark', bev=0, seed=seed, brk='break_metal'), lk, keep=3)
    for i in range(n):
        a, b = y0 + (y1 - y0) * i / n + (.006 if i else 0), y0 + (y1 - y0) * (i + 1) / n - (.006 if i < n - 1 else 0)
        B.add(block([(x0 + .03, a), (x1 + .01, a), (x1 + .01, b), (x0 + .03, b)], z - .05, z, 'frost' if (i + seed) % 3 else 'smoke', bev=.007, seed=seed + i, brk='break_glass'), lk, keep=2)
    B.add(bar((x0 + .008, y0, z - .055), (x0 + .008, y1, z - .055), .05, .11, 'pewter', bev=.01, seed=seed), lk, keep=2); B.add(bar((x0 - .02, y0 + .04, z - .055), (x0 - .02, y1 - .04, z - .055), .012, .035, 'team', up=(-1, 0, 0), bev=0), lk, keep=1)


def glass_run(B, lk, y0, y1, seed, H, T, r, l3=False, deck=None):
    """Quartz columns fused in two staggered ranks round a dark core, bound with pewter; tops uneven at level 2, merloned at level 3."""
    g = np.random.RandomState(seed); L = y1 - y0; zf = 0.24
    sill(B, lk, y0, y1, T, zf, seed, blocks=max(1, int(round(L * 2.5))), lit=False)
    B.add(block([(-T * .55, y0), (T * .55, y0), (T * .55, y1), (-T * .55, y1)], zf - 0.03, deck - .06, 'smoke', bev=0, seed=seed, brk='break_glass'), lk, keep=3)
    if deck < H - .1: B.add(block([(.02, y0), (T * .55, y0), (T * .55, y1), (.02, y1)], deck - .08, H - 0.06, 'smoke', bev=0, seed=seed + 1, brk='break_glass'), lk, keep=3)
    n = max(2, int(round(L / (r * 1.62))))
    for s in (1, -1):
        for i in range(n):
            y = y0 + L * (i + 0.5) / n + (0.02 if s > 0 else -0.02) * (0 < i < n - 1); rr = L / n * 0.60 * g.uniform(.94, 1.06); h = H * (1 + (g.uniform(-.05, .09) if not l3 else 0)); ph = g.uniform(0, 1)
            c = crystal((s * T * 0.50, y, zf - 0.02), (0, g.normal(0, .010), 1), h - zf + (.02 if not l3 else 1), rr, seed + 10 + i + 50 * (s > 0), 'smoke' if (i * 2 + (s > 0)) % 5 == 0 else 'frost', chips=1, taper=0.006, roll=ph)
            pl = [(V(*q[0]), q[1], q[2]) for q in c.planes] + [(Y, y1, 0), (-Y, -y0, 0)] + ([(V(0, 0, 1), deck - .03 if s < 0 else H, 3)] if l3 or s < 0 else []) + ([(V(-1, 0, 0), -.005, 3)] if s > 0 else []); B.add(Convex(pl, c.mat, axis=c.axis, seed=c.seed, foot=zf, brk='break_glass'), lk, keep=2 if i % 2 == 0 else 1)
    X = T * 0.50 + r * 0.92; ry = 'y' if lk == 'A' else ''
    for z in ((0.62, 1.22) if not l3 else (0.60, H - 0.24)):
        for s in (-1, 1):
            B.add(bar((s * X, y0, z), (s * X, y1, z), 0.05, 0.085, 'pewter', bev=0.012, seed=seed + int(z * 9)), lk + ry, keep=2)
            if s > 0 or l3: B.add(bar((s * (X + 0.029), y0 + .03, z), (s * (X + 0.029), y1 - .03, z), 0.012, 0.035, 'team', bev=0), lk + ry, keep=1)
            if ry and not (l3 and z > .9):      # snapped rails in a gap or breach, so nothing bars the way through
                for e in (-1, 1): q = V(s * (X + .05), e * (.29 + .05 * (s > 0)), z - .05); B.add(bar((s * X, e * .5, z), q, 0.05, 0.085, 'pewter', bev=0.012, seed=seed + 3), 'g', keep=2)
            for k in range(int(round(L * 4))): B.add(block(ngon(0.022, 6), 0, 0.022, 'pewter', bev=0.004, R=align((s, 0, 0)), t=(s * (X + 0.02), y0 + L * (k + .5) / round(L * 4), z + 0.0)), lk if not (s > 0 or l3) else '')
    return X


def spikes(B, lk, y0, y1, H, T, seed, r=0.06):
    g = np.random.RandomState(seed); n = int(round((y1 - y0) * 5))
    for i in range(n): B.add(crystal((g.uniform(.09, .13), y0 + (y1 - y0) * (i + .5) / n, H - 0.12), (g.normal(0, .06), g.normal(0, .05), 1), g.uniform(.26, .42), r * g.uniform(.7, .95), seed + i, 'frost' if i % 3 else 'core', chips=0), lk + 'x', keep=1 if i % 2 else 2)


def post(B, lk, H, w, seed, l3=False, end=False, deck=1.5, x1=0.0):
    """A joint: a full-width shaft up to the walk, then a slim turret on the outer half only."""
    B.add(block(octo(w * 1.18, w * .4), -0.10, 0.30, 'stone', bev=0.03, chips=2, seed=seed), lk, keep=3); B.add(block(octo(w * 1.0, w * .34), 0.29, 0.40, 'pewter', bev=0.02, brk='break_metal', seed=seed), lk, keep=2); B.add(ring_bars(octo(w * 1.02, w * .34), 0.345, 0.018, 0.045, 'team', bev=0), lk, keep=1)
    B.add(body(0.38, 0.38, deck - .09, deck - .09, w * 0.86, seed + 1, 'frost', r1=w * 0.78, chips=0), lk, keep=3); B.add(ribs(0.40, deck - .09, w * 0.87, w * 0.79, w=0.032), lk, keep=0)
    tw = .125 if not l3 else .15; tx = x1 + .02 + tw; walk(B, lk, -w * .8, w * .8, deck + .012, x1 + .004, seed + 60); B.add(block(rect(tw * 2 + .02, w * 1.6, tx, 0), deck - .10, deck + .02, 'pewter', bev=.015, brk='break_metal'), lk, keep=3)
    B.add(body(deck, deck, H, H + (0.36 if not end else 0.52), tw, seed + 2, 'frost', r1=tw * .92, chips=2, c=(tx, 0)), lk, keep=3); a, b = girdle(H - .05, tw * .92, w=.035, h=.07, c=(tx, 0)); B.add(a, lk, keep=1); B.add(b, lk, keep=0)
    for z in ((H * 0.45,)): a, b = girdle(z, w * (0.88 - 0.13 * z / H), w=0.05, h=0.09); B.add(a, lk, keep=2); B.add(b, lk, keep=1)
    for i in range(6): a = i * TAU / 6 + .5; B.add(crystal((w * .95 * math.cos(a), w * .95 * math.sin(a), 0.28), (math.cos(a) * .05, math.sin(a) * .05, 1), H * (.30 + .11 * ((i * 2) % 4)), 0.055, seed + 5 + i, 'smoke' if i % 2 else 'frost', chips=1), lk, keep=1 if i % 3 == 0 else 0)
    if end:
        B.add(fork((tx, 0, deck), H - deck + 0.62, w * 1.7, 0.055, 0.09, 'pewter', yaw=math.pi / 2, stem=0.0, n=7, step=(1, 2, 3))[0], lk, keep=1); B.add(shard((tx, 0, H + 0.82), (0, 0, 1), 0.46, 0.10, seed + 20, 'violet' if l3 else 'core'), lk, keep=2); B.add(hoop((tx, 0, H + 0.80), 0.17, 0.022, 0.035, 'pewter', axis=(.2, .1, 1), n=16, step=(1, 2, 2)), lk)
        for s in (-1, 1): B.add(block([(-.11, -.62), (0, -.74), (.11, -.62), (.11, 0), (-.11, 0)], 0, 0.022, 'team', bev=0.004, R=np.stack([V(0, s, 0), V(0, 0, 1), V(s, 0, 0)], 1), t=(s * (w * .80 + .03), 0, deck - 0.12), seed=5), lk, keep=2)
    elif l3: B.add(shard((tx, 0, H + 0.58), (0, 0, 1), 0.32, 0.075, seed + 20, 'violet'), lk, keep=1)


def dropped(B, T, zf):
    """Sunk into its footing: the stones, the channel, a faint seam and the tips still showing."""
    sill(B, 'D', -0.5, 0.5, T, 0.045, 77, blocks=2, lit=False, team=False); B.add(bar((0, -0.5, 0.045), (0, 0.5, 0.045), T * 0.9, 0.02, 'pool', bev=0, brk='break_glass'), 'D', keep=2)


def glass_wall():
    H, T = 1.86, 0.20; B = kit('glass-wall', H, T, 4096, px=.14)
    for k, l in enumerate('ABC'): glass_run(B, l, -0.5, 0.5, 20 + 200 * k, H, T, 0.105, deck=1.5); walk(B, l, -.5, .5, 1.5, 0.0, 60 + k); spikes(B, l, -0.5, 0.5, H, T, 90 + 200 * k)
    glass_run(B, 'H', -0.25, 0.25, 700, H, T, 0.105, deck=1.5); walk(B, 'H', -.25, .25, 1.5, 0.0, 65); spikes(B, 'H', -0.25, 0.25, H, T, 790)
    post(B, 'P', 1.98, 0.27, 800); post(B, 'E', 2.08, 0.30, 850, end=True); dropped(B, T, 0.2); cracks(B, 0.215, H, seed=5); debris(B, 0.22, 2); return B


def singing_wall():
    H, T = 1.95, 0.27; B = kit('singing-wall', H, T, 4096, px=.22); X = 0
    for k, l in enumerate('ABCH'):
        y0, y1 = (-0.5, 0.5) if l != 'H' else (-0.25, 0.25); X = glass_run(B, l, y0, y1, 1000 + 200 * k, H, T, 0.12, l3=True, deck=H); walk(B, l, y0, y1, H + .075, 0.03, 80 + k)
        B.add(bar((.18, y0, H + 0.035), (.18, y1, H + 0.035), .30, 0.085, 'pewter_dark', bev=0.012, seed=k), l + 'x', keep=3); B.add(bar((.075, y0, H + 0.08), (.075, y1, H + 0.08), 0.03, 0.02, 'core', bev=0, brk='break_glass'), l + 'x')
        for i in range(2 if l != 'H' else 1):       # merlons on the outer half only: capped blocks of quartz with a point of their own
            y = y0 + (y1 - y0) * (i + .5) / (2 if l != 'H' else 1); B.add(block(rect(0.20, 0.27, .21, y), H + 0.07, H + 0.36, 'frost' if (i + k) % 2 else 'smoke', bev=0.018, chips=2, seed=1100 + 10 * k + i, brk='break_glass'), l + 'x', keep=3); B.add(ring_bars(rect(0.21, 0.28, .21, y), H + 0.33, 0.03, 0.055, 'pewter', bev=0.008), l + 'x', keep=1)
            for j, (x, hh) in enumerate(((.24, .30), (.18, .22), (.21, .38))): B.add(crystal((x, y + .075 * (j - 1), H + 0.32), ((x - .21) * .5, 0, 1), hh, 0.055, 1150 + 10 * k + 3 * i + j, 'violet' if j == 2 else 'frost', chips=0), l + 'x', keep=2 if j == 2 else 0)
        for i in range(1 if l != 'C' else 2):       # the voice: a violet lancet, or a pair of small bells, front and back
            y = 0 if l != 'C' else (-.22 + .44 * i)
            for s in (1, -1): lancet(B, (s * (X + 0.006), y, 0.76), (s, 0, 0), 0.24 if l != 'H' else .18, 0.76, looks=l, unlit='', seed=1200 + k + i, frame=0.035, bars=l in 'AB')
        for s in (1, -1):
            for y in ((-0.34, -0.27, 0.27, 0.34) if l in 'AB' else ()): B.add(bar((s * (X + .004), y, 0.72), (s * (X + .004), y, 1.58 - .3 * (abs(y) > .3)), 0.022, 0.02, 'core', up=(s, 0, 0), bev=0, brk='break_glass'), l + 'y', keep=1 if abs(y) < .3 else 0)
    post(B, 'P', 2.35, 0.36, 1300, l3=True, deck=H + .075, x1=.03); post(B, 'E', 2.45, 0.40, 1350, l3=True, end=True, deck=H + .075, x1=.03); dropped(B, T, 0.2); cracks(B, X, H, seed=6); debris(B, 0.30, 3); return B
