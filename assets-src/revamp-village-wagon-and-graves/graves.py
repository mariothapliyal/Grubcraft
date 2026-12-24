"""The graves of the fallen: heaps of bones over turned earth, small, medium and large."""
from ground import *
def heap(K, T, R, h, seed, sk, lb, rb, hel, spears):
    j = np.random.default_rng(seed); z = mound(K, T + 'm', R, R * .92, lambda r, a: h * (1 - r ** 1.7) * (.9 + .1 * np.sin(3 * a)), seed, 25 if R > 1 else 17); C = R * .8
    def spot(i, n, r1=.86): r = np.sqrt((i + .5) / n) * r1; a = i * 2.39996 + seed; return R * r * np.cos(a), R * .92 * r * np.sin(a)
    def nrm(x, y): e = .06; return nz(V3(-(float(z(x + e, y)) - float(z(x - e, y))) / 2 / e, -(float(z(x, y + e)) - float(z(x, y - e))) / 2 / e, 1))
    ws, tot = [('femur', .46, .0175), ('tibia', .39, .015), ('humerus', .33, .0145), ('femur', .44, .017)], lb
    for i in range(lb):
        kind, L, r = ws[i % 4]; x, y = spot(i, lb); n = nrm(x, y); a = j.uniform(0, 6.283); t = nz(np.cross(n, (np.cos(a), np.sin(a), 0))); t = nz(t + n * j.normal(0, .16)); s = j.uniform(1.0, 1.18); c = V3(x, y, float(z(x, y))) + n * (.012 + .035 * (i % 3)); p, q = c - t * L * s / 2, c + t * L * s / 2
        p[2], q[2] = max(p[2], .02), max(q[2], .02); cc.femur(K, f'{T}f{i}', p, q, r * s * 1.1, b_, kind=kind, n=8, roll=j.uniform(0, 6), uvkey=f'{kind}{i % 2}', lods=(0, 1, 2, 3) if i % 4 == 0 else (0, 1, 2) if i % 2 == 0 else (0, 1), rows=(None, 5, 3, 2))
    # the crossed pair that marks a grave from afar
    L = R * .92; top = h + .10
    for s in (-1, 1): cc.femur(K, f'{T}x{s}', V3(-s * L * .62, .04 * s - .06, h * .36 + .05), V3(s * L * .62, .04 * s - .02, h * .36 + L * .78), .030 + .016 * R, b_, n=10, uvkey='big', roll=s, rows=(None, 7, 4, 3))
    for i in range(sk):
        if i == 0: x, y, ro = 0, -.10, 0
        else: x, y = spot(i * 1.0 + .3, sk, .92); ro = 1
        n = nrm(x, y); a = np.arctan2(y, x) + j.uniform(-.9, .9) if ro else -1.57; s = .105 * j.uniform(.92, 1.08) * (1.12 if i == 0 else 1); f = nz(V3(np.cos(a), np.sin(a), j.uniform(-.1, .35))); u = nz(n + V3(*j.normal(0, .35, 2), 0)) if ro else UP; c = V3(x, y, float(z(x, y))) + n * s * (.72 if i else 1.0); c[2] = max(c[2], s * .85); cc.skull(K, f'{T}s{i}', c, s, f, u, b_, eyes=False, n=(20, 14), uvkey=f'sk{i % 3}', lods=(0, 1, 2) if i % 2 == 0 else (0, 1)); 
        if i % 2 == 0: K.lathe(f'{T}so{i}', [(.001, -s * .8), (s * .9, -s * .1), (s * .8, s * .55), (.001, s * .95)], c, UP, 'bone', b_, n=4, secs=(None, None, None, 4), lods=(3,), uvkey='big')
    for i in range(rb):
        x, y = spot(i + .5, rb, .9); n = nrm(x, y); a = j.uniform(0, 6.283); e = nz(np.cross(n, (np.cos(a), np.sin(a), 0))); m = np.cross(n, e); M = np.stack([e, n * .75 + m * .66, np.cross(e, n * .75 + m * .66)], 1); rib(K, f'{T}r{i}', V3(x, y, float(z(x, y)) + .02), M, j.uniform(.13, .17), lods=(0, 1) if i % 2 == 0 else (0,), key='rib')
    for i in range(hel):
        x, y = spot(i + .7, hel + 1, 1.0); n = nrm(x, y); n = nz(n + V3(*j.normal(0, .35, 2), 0)); c = V3(x, y, max(.02, float(z(x, y)))) + n * .02
        prof = [(.001, .16), (.075, .143), (.118, .09), (.128, .04)] + [(.215, 0), (.212, .008), (.140, .045), (.128, .10), (.085, .155), (.001, .175)] if i % 2 else [(.001, .215), (.055, .175), (.105, .09), (.118, .01), (.125, 0), (.130, .03), (.115, .10), (.065, .19), (.001, .235)]; K.lathe(f'{T}h{i}', prof, c, n, 'iron', b_, n=14, secs=(None, 8, 6, 5), rows=(None, 7, 6, 5), lods=(0, 1, 2), uvkey=f'helm{i % 2}', dens=1.2)
    for i in range(spears):
        a = i * 2.1 + seed + .6; x, y = R * .62 * np.cos(a), R * .56 * np.sin(a); d = nz(V3(np.cos(a) * .35, np.sin(a) * .35, 1) + j.normal(0, .12, 3)); g = V3(x, y, float(z(x, y))); L = j.uniform(.45, .75) * (.75 + .3 * R); K.pole(f'{T}p{i}', g, g + d * L, .017, .015, 'haft', b_, n=6, nseg=2, secs=(None, 4, 3, 3), rows=(None, 2, 2, 2), uvkey='haft', capmat='endgrain')
        if i % 2 == 0: u = nz(np.cross(d, UP)); K.sheet(f'{T}g{i}', [[g + d * L * (.92 - .30 * v) + u * .22 * q + V3(0, 0, -.10 * q - .03 * np.sin(q * 6 + v * 2)) for q in np.linspace(0, 1, 6)] for v in np.linspace(0, 1, 3)][::-1], 'rag', b_, th=.004, hang=False, cols=(None, 4, 2, 2), rows=(None, 2, 2, 2), uvkey='rag')
    clods(K, T + 'c', z, R, R * .92, int(10 + 14 * R), .05, seed + 2, r0=.8, r1=1.12)
def main(emit, REF, root):
    K = wm.Kit('grave')
    for i, a in enumerate((('med_', .86, .34, 12, 7, 30, 12, 3, 2), ('sma_', .50, .17, 11, 3, 13, 6, 1, 1), ('lar_', 1.55, .72, 15, 15, 74, 26, 6, 5))): K.xf = (np.eye(3), V3(STEP * i, 0, 0)); heap(K, *a)
    emit_looks(K, 'grave', 'Grave', root + '/grave', [('', 'med'), ('_small', 'sma'), ('_large', 'lar')])
