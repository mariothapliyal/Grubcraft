"""Grave Hands, the Concord's trap: a low grave with fingertips showing (hidden), the pit being dug, and the hands sprung."""
from ground import *
def hidden(K):
    T = 'hid_'; z = mound(K, T + 'm', .66, .56, lambda r, a: .15 * (1 - r ** 2) ** 1.0, 3, 33); clods(K, T + 'c', z, .62, .52, 16, .045, 5)
    # one hand almost through, one bent finger alone, a skull's brow
    arm(K, T + 'a', (.10, -.04, .02), (.10, -.15, 1), (-.3, -1, .1), 1.35, (30, 42, 30), 9, fore=.07, key='hb'); arm(K, T + 'b', (-.27, .14, -.055), (-.35, -.2, 1), (.6, -1, .2), 1.35, (22, 35, 30), 7, fore=.03, key='hb')
    cc.skull(K, T + 's', (-.12, -.24, .075), .085, (0, -.55, .85), (0, .8, .6), b_, eyes=False, n=(20, 14), uvkey='sk'); cc.femur(K, T + 'f', (.30, .22, .07), (.52, .02, .035), .017, b_, n=8, uvkey='fe', lods=(0, 1, 2))
def digging(K):
    T = 'dig_'; z = mound(K, T + 'm', .74, .70, lambda r, a: np.interp(r, [0, .46, .60, .74, 1], [.012, .015, .11, .125, 0]) * (1 + .25 * np.sin(a * 3 + 1)), 8); mound(K, T + 'p', .37, .35, lambda r, a: .042 - .0 * r, 9, 9, 'pit', rough=.5); zs = mound(K, T + 'h', .42, .36, lambda r, a: .30 * (1 - r) ** .9, 10, 17, c=(.58, .42)); clods(K, T + 'c', z, .70, .66, 16, .05, 6); clods(K, T + 'd', zs, .40, .34, 12, .05, 7, (.58, .42), .2, 1.1)
    # spade left standing in the heap
    a, b = V3(.50, .36, .12), V3(.36, .20, 1.12); d = nz(b - a); K.pole(T + 'sp', a, b, .017, .015, 'haft', b_, n=6, nseg=3, secs=(None, 4, 3, 3), rows=(None, 2, 2, 2)); K.beam(T + 'gr', b - V3(.07, -.05, 0), b + V3(.07, -.05, 0), .028, .028, 'haft', b_, lods=(0, 1, 2)); s = nz(np.cross(d, (0, 1, 0))); q = [(-.02, .05), (.03, .085), (.14, .085), (.24, .045)]
    K.sheet(T + 'bl', [[a + d * (.16 - y) - s * w, a + d * (.16 - y) + np.cross(d, s) * .012, a + d * (.16 - y) + s * w] for y, w in q][::-1], 'iron', b_, th=.008, rim=False, hang=False, cols=(None, 2, 2, 2), rows=(None, 3, 2, 2)); K.sheet(T + 'rg', [[b * (1 - t) + a * t + V3(.02 + .16 * u, -.02, -.05 * u - .02 * np.sin(u * 5)) for u in np.linspace(0, 1, 5)] for t in (.16, .05)], 'teamc', b_, th=.004, hang=False, cols=(None, 3, 2, 2), rows=(None, 2, 2, 2))
    # hands laid ready in the pit, a hook lantern and a sack of bones
    arm(K, T + 'a', (-.24, -.08, .075), (1, .25, .06), (0, 0, 1), 1.1, (14, 20, 14), 8, fore=.8, key='hb'); arm(K, T + 'b', (.22, .12, .085), (-1, .1, .10), (0, -.1, 1), 1.1, (20, 30, 20), 8, fore=.8, key='hb')
    for i, (p, e) in enumerate((((-.60, .22, .09), (-.30, .52, .10)), ((-.62, .38, .05), (-.24, .40, .13)), ((-.50, .52, .05), (-.40, .20, .13)))): cc.femur(K, f'{T}f{i}', p, e, .018, b_, n=8, uvkey='fe', lods=(0, 1, 2) if i < 2 else (0, 1))
    cc.skull(K, T + 's', (-.44, .34, .165), .095, (.6, -.8, .1), (0, .1, 1), b_, eyes=False, n=(20, 14), uvkey='sk')
def sprung(K):
    T = 'spr_'; z = mound(K, T + 'm', .92, .86, lambda r, a: np.interp(r, [0, .3, .62, 1], [.10, .13, .16, 0]) * (1 + .35 * np.sin(a * 4) * np.sin(a * 7 + 1)), 21); j = np.random.default_rng(4)
    A = [((.02, .05), 1.95, (.05, -.05), (-.2, -1), (18, 30, 25), 1.0), ((-.42, -.22), 1.7, (-.35, -.30), (.9, -.5), (40, 45, 35), .95), ((.45, -.18), 1.75, (.40, -.35), (-1, -.5), (32, 40, 30), .9), ((-.38, .34), 1.8, (-.30, .30), (.6, -.9), (25, 38, 30), .9), ((.42, .38), 1.65, (.35, .35), (-.9, -.4), (45, 50, 35), 1.0), ((.05, -.52), 1.55, (.05, -.70), (.1, 1), (30, 45, 35), .75), ((-.70, .05), 1.35, (-.8, .05), (1, .2), (48, 50, 40), .6), ((.70, .10), 1.35, (.7, .15), (-1, .3), (30, 45, 35), .55)]
    for i, ((x, y), s, (lx, ly), p, cu, fo) in enumerate(A):
        w, sc = arm(K, f'{T}a{i}', (x, y, max(.02, float(z(x, y)) - .06)), (lx, ly, 1), (*p, .1), s, cu, 10, thumb=20, fore=fo, bend=float(j.uniform(-25, 5)), key='hb', lods=(0, 1, 2, 3) if i < 6 else (0, 1, 2))
        for k in range(5): t = k * 1.257 + i; r = .10 * s / 1.6 * j.uniform(.9, 1.4); q = j.uniform(.03, .075); clod(K, f'{T}k{i}{k}', (x + r * np.cos(t), y + r * np.sin(t), float(z(x, y)) + .02), q, i * 9 + k, flat=.8, lods=(0, 1, 2) if k < 2 else (0, 1) if k < 4 else (0,), key=f'cl{k}earth')
        if i in (0, 3): u = nz((lx, ly, 1)); K.lash(f'{T}w{i}', w - u * .05 * sc, u, .034 * sc, 2, .007 * sc, b_, lods=(0, 1), k=3, uvkey='wl', mat='teamc') if 'mat' in K.lash.__code__.co_varnames else None; o = w - u * .06 * sc + V3(0, -.012 * sc, 0); K.sheet(f'{T}rg{i}', [[o + V3(.10 * q + .05 * v * q, -.02 * np.sin(q * 6), -.03 - .16 * q + .06 * v) for q in np.linspace(0, 1, 5)] for v in (0, 1)], 'teamc', b_, th=.004, hang=False, cols=(None, 3, 2, 2), rows=(None, 2, 2, 2), uvkey='rgw')
    clods(K, T + 'c', z, .88, .82, 20, .06, 15); cc.skull(K, T + 's', (-.10, -.24, .20), .11, (.1, -1, .25), (0, .2, 1), b_, eyes=True, n=(24, 16), uvkey='ske'); arm(K, T + 'x', (.34, -.62, .04), (.5, -.9, .28), (0, .2, -1), 1.3, (20, 25, 15), 10, fore=.5, key='hb', lods=(0, 1))
def main(emit, REF, root):
    K = wm.Kit('grave-hands')
    for i, f in enumerate((hidden, digging, sprung)): K.xf = (np.eye(3), V3(STEP * i, 0, 0)); f(K)
    emit_looks(K, 'grave-hands', 'Grave Hands', root + '/grave-hands', [('', 'hid'), ('_digging', 'dig'), ('_sprung', 'spr')])
