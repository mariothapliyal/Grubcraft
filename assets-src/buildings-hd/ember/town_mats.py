"""Extra materials for the Ember town buildings, added to the shared kit's table (kit/materials.py)."""
import numpy as np
from kit import materials as M
from kit.materials import lin, mix, noise, step, soot, tint, samp, scan, edge, wood, boards, crest


def thatch(p, U, V, P, N):
    """Deep miscanthus thatch, combed downhill, cut in courses, dark and mossy with age."""
    s = p.seed % 100
    a = noise(U, V * .05, 95, 2, s); b = noise(U + 3, V * .10, 42, 3, s + 1)
    f = (V / .34 + .10 * noise(U, V * .2, 5, 2, s)) % 1
    big = noise(U, V * .4, 2.2, 4, s + 5)
    c = lin((.62, .50, .32)) * (.30 + 1.35 * a * b * 2)[..., None] * (.55 + .85 * big)[..., None]
    c = mix(c, lin((.36, .33, .29)) * (.4 + a)[..., None], step(.42, .72, noise(U, V * .5, 3, 4, s + 9)) * .65)
    lip = step(.10, .0, f)
    c = mix(c, c * .30, lip * .8)
    m = step(.60, .74, noise(U, V, 3.5, 5, s + 2))
    c = mix(c, tint('Moss002', U, V, .3, (.27, .30, .14), contrast=1.3), m * .75)
    return soot(p, P, dict(rgb=c, h=.016 * a + .012 * b + .02 * f + .006 * m, rough=.95, cav=(.45 + .55 * a) * (1 - .4 * lip)))


def black_lacquer(p, U, V, P, N):
    s = p.seed % 1000
    b = boards(p, U, V, P, N, w=.105, colour=(.12, .10, .095), wear=(.30, .24, .20))
    n = noise(U + s, V * .5, 7, 4, s)
    chip = step(.60, .72, noise(U + s, V * .35, 14, 4, s + 2))
    b['rgb'] = mix(b['rgb'] * .35 + lin((.075, .07, .075)) * (.6 + .8 * n)[..., None], b['rgb'], chip)
    b['rough'] = mix(.30 + .2 * n, .75, chip)
    return b


def coals(p, U, V, P, N):
    n = noise(U, V, 26, 3, p.seed % 99); g = step(.12, 0, np.abs(n - .5))
    heat = np.clip(g + step(.55, .8, noise(U, V, 9, 3, 5)) * .7, 0, 1)
    if p.par.get('cold'):
        heat = heat * 0
    c = lin((.16, .13, .12)) * (.4 + n)[..., None]
    r = dict(rgb=mix(c, lin((.9, .35, .1)) * np.ones(3, 'f4'), heat * .7), h=.02 * n, rough=.95)
    r['emis'] = lin((1., .42, .12)) * (heat * .95)[..., None]
    return r


def water(p, U, V, P, N):
    return dict(rgb=lin((.09, .12, .12)) * np.ones(U.shape + (3,), 'f4'), h=.002 * noise(U, V, 12), rough=.08)


def burlap(p, U, V, P, N):
    s = p.seed % 100
    w = samp(scan('Fabric030', 'Color'), U + s, V, .2).mean(-1); w = w / scan('Fabric030', 'Color').mean()
    n = noise(U + s, V, 7, 4, s)
    c = lin((.60, .49, .34)) * (w * (.55 + .7 * n))[..., None]
    c = mix(c, c * .5, step(.35, 0, V / p.H) * .6)
    return soot(p, P, dict(rgb=c, h=.003 * w + .02 * n, rough=.95))


def staves(p, U, V, P, N):
    """Barrel and tub sides: staves with plaited bamboo hoops."""
    r = boards(p, U, V, P, N, w=max(.05, p.W / 18), colour=(.50, .37, .24), wear=(.66, .53, .37))
    k = V / p.H
    hoop = step(.035, .025, np.minimum(np.abs(k - .24), np.abs(k - .76)))
    t = np.sin((U * 60 + V * 90))
    r['rgb'] = mix(r['rgb'], lin((.40, .33, .17)) * (.7 + .4 * t)[..., None], hoop)
    r['h'] = r['h'] + hoop * (.010 + .003 * t)
    return r


def paper_white(p, U, V, P, N):
    return dict(rgb=lin((.90, .88, .82)) * (.85 + .2 * noise(U, V, 9))[..., None], h=0 * U, rough=.9)


def edict(p, U, V, P, N):
    """Notice board: three sheets of brushed writing on dark boards."""
    r = wood(p, U, V, P, N)
    x = U / p.W * 3; i = np.floor(x); f = x - i; y = V / p.H
    sheet = step(.10, .12, f) * step(.90, .88, f) * step(.08, .10, y) * step(.92, .90, y)
    col = (f * 5) % 1
    ink = step(.25, .35, col) * step(.75, .65, col) * step(.46, .54, noise(U * 1.5 + i, V, 48, 2, 7)) * step(.2, .22, f) * step(.8, .78, f) * step(.16, .2, y) * step(.84, .8, y)
    r['rgb'] = mix(r['rgb'], mix(lin((.86, .81, .68)) * np.ones(U.shape + (3,), 'f4'), lin((.10, .09, .09)) * np.ones(3, 'f4'), ink), sheet)
    return r


def gate_wood(p, U, V, P, N):
    """Heavy storehouse door leaf: black boards, iron straps and gilded bosses."""
    r = black_lacquer(p, U, V, P, N)
    y = V / p.H
    strap = step(.035, .03, np.minimum.reduce([np.abs(y - .16), np.abs(y - .5), np.abs(y - .84)]) * p.H)
    n = noise(U, V, 18, 4)
    r['rgb'] = mix(r['rgb'], lin((.20, .185, .175)) * (.6 + .8 * n)[..., None], strap)
    fx = np.abs(((U / p.W * 4) % 1) - .5) * p.W / 4; fy = np.minimum.reduce([np.abs(y - .16), np.abs(y - .5), np.abs(y - .84)]) * p.H
    d = np.hypot(fx, fy); b = step(.026, .021, d)
    r['rgb'] = mix(r['rgb'], lin((.74, .52, .22)) * (.7 + .5 * n)[..., None], b)
    r['h'] = r['h'] + strap * .008 + np.sqrt(np.maximum(.026 ** 2 - d ** 2, 0)) * 1.1
    r['metal'] = np.maximum(strap * .7, b); r['rough'] = mix(r['rough'], .45, np.maximum(strap, b))
    return soot(p, P, r)


for _k in ('thatch', 'black_lacquer', 'coals', 'water', 'burlap', 'staves', 'paper_white', 'edict', 'gate_wood'):
    M.MATS[_k] = globals()[_k]
