"""Shared dress for the hamlets' own people (Village Guard, Town Watch, Bazaar Guard, Grubfolk Slingers): the Militia's body, rig and
weapon hold with other clothes. Each unit file calls start(), then the pieces it wears."""
from folk import *
mats.SPEC['mail'] = dict(mats.SPEC['iron'], base='#6d6e70', dark='#2c2c2e', var=90, vmix=.9, edge='#b9babb', edged=.6, bump=.9, fine=1.0, finesc=170, rough=.45)
mats.SPEC['quilt'] = dict(mats.SPEC['linen'], base='#a99a76', dark='#73653f', grime=('#4a3a22', .6), streak=.6)
mats.SPEC['wicker'] = dict(mats.SPEC['straw'], base='#8f6d3c', dark='#573d1c')
SD = nz(np.array([.118, .583, .804])); SP, SH = np.array([-.22, 1.097, .19]), np.array([.16, 1.035, .225]); SC = np.array([.16, 1.15, .275])   # as the Militia
HC = np.array([0, 1.728, .052]); T_ = np.linspace(0, 2 * np.pi, 72, endpoint=False)
SKIN = {'mid': 'middleage_caucasian_male/middleage_lightskinned_male_diffuse.png', 'young': 'young_caucasian_male/young_lightskinned_male_diffuse.png', 'old': 'old_caucasian_male/old_lightskinned_male_diffuse.png'}


def start(title, slug, age, muscle, weight, mods, tan, skin='mid', militia=True):
    U = U2(title, 'concord/grubfolk-militia/grubfolk-militia.glb' if militia else 'concord/crossbow-auditors/crossbow-auditors.glb', slug); M = Folk(U, 'm', dict(asian=.0, age=age, muscle=muscle, weight=weight, mods=mods), SKIN[skin], tan)
    if militia: M.grip('R', 'Weapon', SP, SD, 'Militia_Idle'); M.grip('L', 'Shield', SH, [-1, 0, 0], 'Militia_Idle')
    return U, M


def legw(U, hi=.97, lo=.76, k=.75): return lambda X: (lambda q, l: U.w(Hips=1 - q, **{'UpperLeg.L': q * l, 'UpperLeg.R': q * (1 - l)}))(smooth(-X[:, 1], -hi, -lo) * k, smooth(X[:, 0], -.08, .08))


def skirt(U, M, mat, low=.80, out=.046, folds=9, amp=.012, wave=.010, name='Skirt', tri=620, y0=1.05, off=.022, **k):
    return M.ring(name, (y0, low, 22), lambda a, t: off + .030 * t * (np.cos(a) < 0) * np.abs(np.cos(a)) + out * t ** .8 + wave * t * np.sin(folds * a + 2 * np.sin(2 * a)), mat, legw(U), tri, sheet=True, g3=(name, 'hull', 18), amp=amp, fold=4, n=140, imp=1.3, **k)


def quilt(U, name, rows=15, deep=.006):
    """stitch a garment into padded upright rolls"""
    p = next(p for p in U.parts if p['name'] == name); V = np.asarray(p['V'], float); a = np.arctan2(V[:, 0], V[:, 2] - .035); w = np.abs(np.sin(a * rows)) ** .6 - .6; p['V'] = V + nz((V - [0, 0, .035]) * [1, 0, 1]) * (deep * w * smooth(V[:, 1] * -1, -1.44, -1.36))[:, None]


def belt(U, M, mat='leather', y=1.045, h=.047, off=.024, metal='brass'):
    M.ring('Belt', (y, y - h, 5), lambda a, t: off + .020 * np.sin(np.pi * np.clip(t, .0, 1)) ** .35, mat, 'Hips', 260, mods=[('SOLIDIFY', dict(thickness=.006, offset=-1))], g3=('drop',))
    zf = float(M.m.trunkR(np.array([0.]), np.array([y - h / 2]))[0]) + .035 + off + .022; buckle(U, 'Buckle', (0, y - h / 2, zf), rx(0), 'Hips', (.062, h + .007), mat=metal)


def pouch(U, c, turn, s=1.0, mat='leather', name='Pouch'):
    t_ = np.linspace(0, 2 * np.pi, 20, endpoint=False); pc = loft([np.stack([np.sin(t_) * .052 * k * s, np.full(20, yy * s), np.cos(t_) * .028 * k * s + (.03 if yy > 0 else .034)], 1) for yy, k in ((-.065, .75), (-.055, 1.0), (0, 1.08), (.045, .95), (.06, .7))]); U.add(name, tf(pc, ry(turn), c), mat, 'Hips', 150, dens=.9, g2=(name, 'hull', 12), g3=('drop',))


def cape(U, M, mat, low=1.33, wide=.262, deep=.185, seed=1, notch=.05, name='Cape', tri=900, clear=.046):
    """a short hood's cape round the neck and shoulders"""
    n = 96; a = np.linspace(0, 2 * np.pi, n, endpoint=False); rows = []
    if not hasattr(M.m, 'trunkR'): M.m.shell('x', (1.4, 1.0), (-3, 3), lambda u, v: 0 * u, None, None, 3, 3)
    for t in np.linspace(0, 1, 16):
        s = np.sin(t * np.pi / 2); y = 1.515 + (low - 1.515) * (1 - np.cos(t * np.pi / 2)) ** .75; rw, rd = .088 + (wide - .088) * s, .090 + (deep - .090) * s; f = t * t * (.010 * np.sin(7 * a + seed) + .006 * np.sin(12 * a)); yy = y + .030 * t * np.abs(np.sin(a)) - notch * t ** 3 * (np.cos(a) > 0) * np.abs(np.cos(a)) ** 3; x, z = np.sin(a) * (rw + f), np.cos(a) * (rd + f); r, b = np.hypot(x, z), np.arctan2(x, z); need = M.m.trunkR(b, np.clip(yy, .9, 1.40)) + clear; k = np.maximum(1, need / r) * smooth(-yy, -1.44, -1.39) + 1 - smooth(-yy, -1.44, -1.39); rows.append(np.stack([x * k, yy, .034 + z * k], 1))
    V, F = grid(np.array(rows), True); V, F = outward(V, F, (0, 1.30, .034)); V = cloth.puff(V, .006, 12, seed); w = M.wt(); cw = U.w(Chest=np.ones(1))
    U.add(name, (V, F), mat, lambda X: (lambda W, k: W * k + cw * (1 - k))(w(np.asarray(X) * [.93, 1, 1]), .55), tri, sheet=True, th=.007, imp=1.5, g3=(name, 'hull', 18))


def collar(U, mat, r=.095, name='Scarf', y=1.490, k=1.0, tri=420):
    t = np.linspace(0, 2 * np.pi, 60, endpoint=False); rows = [np.stack([np.sin(t) * (r + .022 * k * np.cos(q)), y - .022 * np.cos(t) + .026 * k * np.sin(q) - .006 * np.cos(q), .030 + np.cos(t) * (r + .022 * k * np.cos(q))], 1) for q in np.linspace(0, 2 * np.pi, 13)[:-1]]
    V, F = grid(np.array(rows + rows[:1]), True); V = cloth.puff(V, .006, 18, 2); V, F = fix(V, F); U.add(name, (V, F), mat, 'Chest', tri, dens=1.1, imp=1.5, g3=(name, 'hull', 14))


def spun(prof, sx=.93, sz=1.06, wob=0, n=72):
    """a hat or helmet from (radius, height above HC) pairs, crown first"""
    a = T_ if n == 72 else np.linspace(0, 2 * np.pi, n, endpoint=False); rows = [np.stack([np.sin(a) * r * sx, np.full(n, y) + wob * smooth(r, .1, .26) * np.sin(2 * a + .6), np.cos(a) * r * sz], 1) for r, y in prof]; V, F = grid(np.array(rows), True); V, F = V + HC, F; f = F[len(F) // 2 // n * n]; c = np.cross(V[f[1]] - V[f[0]], V[f[2]] - V[f[0]]); return (V, F) if c @ (V[f[0]] - HC + [0, .05, 0]) > 0 else (V, [q[::-1] for q in F])


def on_spear(m): return tf(m, along(SD), SP + SD * .275)


def shaft(U, top=1.38, mat='wood', wrap='leather', butt='iron'):
    s = np.linspace(-.98, top, 30); U.add('Shaft', on_spear(tube(np.stack([.004 * np.sin(s * 3.1), s, .003 * np.sin(s * 4.3 + 1)], 1), np.interp(s, [-.98, top], [.0180, .0158]), 12)), mat, 'Weapon', 300, dens=.6, imp=1.5, g2=('shaft', 'prism', 5), g3=('shaft', 'prism', 4))
    U.add('Grip', on_spear(tube([(0, y, 0) for y in np.linspace(-.41, -.13, 26)], .0190 + .0012 * (np.arange(26) % 2), 12)), wrap, 'Weapon', 180, dens=.8, g2=('drop',), g3=('drop',))
    U.add('Butt', on_spear(lathe([(.0, -1.06), (.006, -1.05), (.019, -.99), (.0195, -.94), (.018, -.94)], 12)), butt, 'Weapon', 50, g2=('drop',), g3=('drop',))


def tassel(U, y, ln=.17, mat='team', r=.045, name='Tassel'):
    V, F = lathe([(.017, .02), (.026, .012), (.030, 0), (.034, -.02), (r * .95, -.4 * ln), (r, -.8 * ln), (r * .8, -ln), (.004, -ln * .97)], 40); a = np.arctan2(V[:, 0], V[:, 2]); V = V * (1 + .10 * np.sin(a * 13) * smooth(-V[:, 1], .01, .06))[:, None] ** np.array([1, 0, 1]); U.add(name, on_spear(fix(V + [0, y, 0], F)), mat, 'Weapon', 160, imp=1.8, g3=(name, 'hull', 10))


def handle(U, h=.33):
    U.add('Handle', join(tube([(SH[0] - .085, SH[1], SH[2] + .036), (SH[0] - .055, SH[1], SH[2]), (SH[0] + .055, SH[1], SH[2]), (SH[0] + .085, SH[1], SH[2] + .036)], .013, 10), box((SC[0], SC[1] + .02, SC[2] - .018), (.03, h, .014))), 'wood_dark', 'Shield', 130, g2=('drop',), g3=('drop',))


def dish(R, h, th=.012, n=64, ridges=0, rows=22):
    """a round shield, bellied by h: closed front and back"""
    r = np.linspace(.0, 1, rows); a = np.linspace(0, 2 * np.pi, n, endpoint=False); z = h * (1 - r ** 2); fr = [np.stack([np.sin(a) * max(q, .002) * R, np.cos(a) * max(q, .002) * R, zz + (.004 * np.abs(np.sin(q * np.pi * ridges)) if ridges else 0) * (1 + .5 * np.sin(a * 24 + i * np.pi)) ], 1) for i, (q, zz) in enumerate(zip(r, z))]; bk = [p - [0, 0, th] for p in fr[::-1]]; V, F = grid(np.array(fr + bk), True); return fix(V, F)
