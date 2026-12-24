"""Carrion Concord Corpse Flinger: a bone-legged throwing engine; a coffin of rubble swings down and a shrouded corpse goes over the wall."""
import numpy as np
from concord import *
Y0 = -.6
def V(x, y, z): return V3(x, y + Y0, z)
AX = V(0, 0, 3.05); T = np.radians(40); AD = V3(0, np.cos(T), -np.sin(T)); AN = V3(0, np.sin(T), np.cos(T)); TIP = AX + AD * 2.8; SE = AX - AD * 1.2; h = 'Hull'
WH = {'FL': (1, -1.35), 'FR': (-1, -1.35), 'BL': (1, .85), 'BR': (-1, .85)}
def build(K):
    bm = lambda n, p, q, w, t, mat='coat', bone=h, **kw: K.beam(n, p, q, w, t, mat, bone, **{'rough': .35, 'dens': .8, 'capmat': mat, **kw})
    for s, x in (('L', 1.04), ('R', -1.04)):
        bm(f'skid{s}', V(x, -1.72, .70), V(x, 1.42, .70), .22, .24); bm(f'prow{s}', V(x, -1.66, .72), V(x, -2.02, 1.04), .20, .22, nseg=3, taper=.8, capmat='gilt')
        for z in (.755, .645): bm(f'gl{s}{z}', V(x + np.sign(x) * .112, -1.62, z), V(x + np.sign(x) * .112, 1.36, z), .010, .016, 'gilt', lods=(0,), nseg=2, dens=.5, bev=.002)
        K.beam(f'tal{s}', V(x + np.sign(x) * .118, -.45, .70), V(x + np.sign(x) * .118, .30, .70), .012, .085, 'ledger', h, nseg=2, lods=(0, 1), bev=.002, dens=1.2)
        bm(f'rim{s}', V(np.sign(x) * .95, -1.62, .875), V(np.sign(x) * .95, 1.34, .875), .08, .05, 'gilt', nseg=2, lods=(0, 1, 2), bev=.008, dens=.6)
    for i, y in enumerate((-1.5, -.5, .4, 1.2)): bm(f'cb{i}', V(-1.0, y, .70), V(1.0, y, .70), .16, .17, 'dark', lods=(0, 1, 2) if i in (0, 3) else (0, 1), nseg=3)
    for y in (-1.35, .85): K.pole(f'axle{y}', V(-1.2, y, .50), V(1.2, y, .50), .05, mat='iron', bone=h, n=8, nseg=2, lods=(0, 1), rough=.2, dens=.5); [bm(f'hang{y}{x}', V(x, y - .11, .57), V(x, y + .11, .57), .14, .10, 'iron', lods=(0,), nseg=2) for x in (-1.04, 1.04)]
    n = 9
    for i in range(n): x = -.90 + 1.80 * (i + .5) / n; j = rngof(f'd{i}'); bm(f'dk{i}', V(x, -1.62 + j.normal(0, .02), .825), V(x, 1.34 + j.normal(0, .02), .825), 1.80 / n - .010, .045, 'plank', lods=(0, 1), nseg=3, rough=.8, capmat='endgrain', bev=.006, uvkey=f'dk{i % 5}')
    P = np.array([[V(x, y, .845) for x in (-.9, .9)] for y in (-1.62, 1.34)]); K.grid('dkfar', P, [0, 1], [0, 1], 'plank', h, [np.arange(2)] * 4, [np.arange(2)] * 4, lods=(2, 3), dens=.5, occ=False); K.grid('dkund', P[::-1] - V3(0, 0, .05), [0, 1], [0, 1], 'dark', h, [np.arange(2)] * 4, [np.arange(2)] * 4, lods=(0, 1, 2, 3), dens=.2, occ=False)
    g = np.array([[V(x, y, .856 + .004 * np.sin(x * 9 + y * 5)) for x in np.linspace(-.62, .62, 8)] for y in np.linspace(-.12, 1.28, 8)]); K.sheet('deckcloth', g, 'teamc', h, th=.006, hem=.045, hemside='a', cols=(None, 3, 2, 2), rows=(None, 3, 2, 2), dirt=.15, hang=False)
    for k, (s, _, y) in WHI(): cwheel(K, f"W{k}", V(s * 1.24, y, .5), s, .5, .13, f'Wheel.{k}')
    # bone legs
    for s, sx in (('L', 1), ('R', -1)):
        ap = V3(sx * .90, AX[1], AX[2] - .20)
        for e, y in (('F', -1.55), ('B', 1.10)):
            ft = V(sx * .90, y, .86); d = nz(ap - ft); q = nz(np.cross(d, [1., 0, 0]))
            for m in (-1, 1): femur(K, f'leg{s}{e}{m}', ft + V3(m * .062, 0, 0) + q * .02 * m, ap + V3(m * .062, 0, 0) - q * .02 * m, .052, h, roll=m * 1.5 + (e == 'F') * 3, ends=.36, uvkey=f'leg{(m > 0) * 2 + (e == "F")}')
            for i, t in enumerate((.09, .30, .62)): c = ft + (ap - ft) * t; K.lash(f'lb{s}{e}{i}', c, d, 0, 4, .012, h, sq=(.125, .068, (1, 0, 0)), lods=(0, 1)) if i != 1 else bm(f'ib{s}{e}{i}', c - d * .05, c + d * .05, .28, .215, 'iron', up=q, nseg=2, bev=.02, lods=(0, 1))
            bm(f'shoe{s}{e}', ft - V3(0, .15, .02), ft + V3(0, .15, -.02), .30, .10, 'iron', nseg=2, lods=(0, 1, 2)); 
        femur(K, f'br{s}', V(sx * .90, -1.20, 1.50), V(sx * .90, .86, 1.50), .046, h, 'humerus', ends=.5, uvkey='brh'); bm(f'dg{s}', V(sx * .84, -1.25, .95), V(sx * .84, .35, 2.2), .045, .045, 'iron', lods=(0, 1), nseg=2)
        bm(f'bk{s}', AX + V3(sx * .90, -.24, -.02), AX + V3(sx * .90, .24, -.02), .30, .34, 'verd', bev=.05, lods=(0, 1, 2, 3)); bm(f'bkt{s}', AX + V3(sx * .90, -.17, .18), AX + V3(sx * .90, .17, .18), .22, .08, 'verd', bev=.02, lods=(0, 1))
        K.lathe(f'hub{s}', [(.15, 0), (.15, .05), (.10, .06), (.10, .12), (.05, .14), (.001, .14)], AX + V3(sx * 1.04, 0, 0), (sx, 0, 0), 'verd', h, n=14, secs=(None, 8, 6, 4), rows=(None, 4, 3, 2), lods=(0, 1, 2))
        lantern(K, f'lb{s}', AX + V3(sx * 1.28, 0, -.24), h, 1.15); bm(f'la{s}', AX + V3(sx * 1.02, 0, -.12), AX + V3(sx * 1.30, 0, -.22), .03, .03, 'iron', nseg=2, lods=(0, 1))
        lantern(K, f'lp{s}', V(sx * 1.04, -2.10, 1.52), h, 1.15); K.tube(f'lpa{s}', [V(sx * 1.04, -1.86, 1.0), V(sx * 1.04, -1.90, 1.45), V(sx * 1.04, -1.98, 1.60), V(sx * 1.04, -2.10, 1.60), V(sx * 1.04, -2.10, 1.50)], .016, 'iron', h, n=5, lods=(0, 1, 2), rows=(None, 4, 3, 2))
    femur(K, 'cbF', V(-.86, -1.0, 1.32), V(.86, -1.0, 1.32), .05, h, 'humerus', ends=.5, uvkey='brh'); femur(K, 'cbB', V(-.86, .80, 1.32), V(.86, .80, 1.32), .05, h, 'humerus', ends=.5, uvkey='brh')
    # the counting board and its valance
    bm('ledg', V(-.80, -1.27, 1.31), V(.80, -1.27, 1.31), .05, .22, 'ledger', up=(0, 0, 1), lods=(0, 1, 2, 3), dens=1.2, capmat='endgrain'); bm('ledr', V(-.84, -1.27, 1.435), V(.84, -1.27, 1.435), .085, .035, 'gilt', nseg=2, lods=(0, 1), bev=.008)
    hang(K, 'val', V(-.80, -1.31, 1.20), V(.80, -1.31, 1.20), .42, h, tabs=7, waves=7, hem=.05, seed=2); chain(K, 'vc', [V(-.72, -1.35, 1.34), V(.72, -1.35, 1.34)], h, .10, .009, sag=.16, up=(0, 1, 0)); padlock(K, 'vp', V(0, -1.40, 1.10), (0, -1, 0), .15, h); skull(K, 'fsk', V(0, -1.36, 1.53), .155, (0, -1, .12), (0, 0, 1), h)
    # throwing arm
    a = 'Arm'; at = lambda t: AX + AD * t
    K.loft('arm', [at(t) + r * (V3(1, 0, 0) * np.cos(q)[:, None] + AN * np.sin(q)[:, None]) for q in [np.arange(12) * np.pi / 6] for t, r in ((-1.24, .085), (-.9, .115), (-.35, .175), (.3, .185), (.9, .150), (1.6, .115), (2.3, .088), (2.80, .066))], 'coat', a, secs=(None, 8, 6, 4), rows=(None, 5, 3, 2), dens=1.0)
    for i, (t, r) in enumerate(((-.62, .152), (.62, .172), (1.12, .143), (1.62, .118), (2.12, .098), (2.6, .078))): band(K, f'ab{i}', at(t), AD, r - .004, .06, a, lods=(0, 1, 2) if i % 2 else (0, 1)); 
    for i, t in enumerate((.86, 1.38, 1.88)): K.lash(f'al{i}', at(t), AD, .152 - .030 * i, 3, .010, a, lods=(0,), k=3)
    K.lathe('sleeve', [(.19, -.26), (.235, -.25), (.24, -.12), (.21, -.10), (.21, .10), (.24, .12), (.235, .25), (.19, .26)], AX, AD, 'verd', a, n=14, secs=(None, 8, 6, 4), rows=(None, 4, 2, 2)); K.lathe('trun', [(.10, -.78), (.10, -.27), (.15, -.25), (.15, .25), (.10, .27), (.10, .78)], AX, (1, 0, 0), 'verd', a, n=12, secs=(None, 7, 5, 4), rows=(None, 4, 2, 2))
    K.lathe('pin', [(.001, -.56), (.07, -.55), (.075, -.48), (.048, -.46), (.048, .46), (.075, .48), (.07, .55), (.001, .56)], SE, (1, 0, 0), 'verd', a, n=10, secs=(None, 6, 5, 4), rows=(None, 6, 4, 2)); K.lathe('pinb', [(.09, -.08), (.13, -.06), (.13, .06), (.09, .08)], SE, AD, 'verd', a, n=12, secs=(None, 7, 5, 4), lods=(0, 1, 2))
    K.lathe('tipp', [(.001, -.14), (.028, -.14), (.028, .14), (.001, .14)], TIP, (1, 0, 0), 'iron', a, n=6, lods=(0, 1), secs=(None, 4)); K.lathe('tipb', [(.066, -.06), (.085, -.05), (.085, .05), (.05, .06), (.001, .065)], TIP, AD, 'verd', a, n=10, secs=(None, 6, 4, 3), rows=(None, 3, 3, 2), lods=(0, 1, 2))
    skull(K, 'ask', AX + AN * .27 - AD * .02, .15, (0, -1, .1), (0, 0, 1), a, lods=(0, 1))
    pb = SE + V3(0, 0, .02); K.pole('fpole', pb, pb + V3(0, 0, 1.12), .020, .014, 'coat', a, n=6, nseg=3, secs=(None, 4, 3, 3), rough=.3); K.lathe('fbl', [(.001, -.03), (.032, 0), (.001, .06)], pb + V3(0, 0, 1.13), (0, 0, 1), 'gilt', a, n=6, lods=(0, 1), secs=(None, 4)); flag(K, 'pen', pb + V3(.012, 0, 1.06), .50, 1.0, (1, .25, 0), a)
    # coffin of rubble
    c = 'Counter'; cc = SE - V3(0, 0, .92); X, Y = V3(1, 0, 0), V3(0, -1, 0); U = V3(-1, 0, 0)
    q = hexa(1.55, .86, .3); q6 = lambda k, z: cc + V3(0, 0, z) + U * (q[:, :1] * k) + Y * (q[:, 1:] * (1 - (1 - k) * .55))
    K.loft('cof', [q6(.97, -.29), q6(1, -.27), q6(1, .25), q6(.985, .262)], 'coffin', c, secs=(None, 6, 6, 4), rows=(None, 4, 2, 2), caps=(1, 0), capmat='coat', corners=[0, 1, 2, 3, 4, 5], dens=1.15, paint=coffinp(.05, True, .008)); K.loft('cofi', [q6(.90, .262), q6(.90, .10)], 'void', c, secs=(None, 6, 6, 4), rows=(None, 2, 2, 2), caps=(0, 0), lods=(), dens=.2)
    R = [q6(1.012, .235), q6(1.03, .245), q6(1.03, .275), q6(.90, .280), q6(.88, .18)]; g = np.array(R); g = np.concatenate([g, g[:, :1]], 1); nn = np.cross(g[1, 1] - g[1, 0], g[2, 0] - g[1, 0]) @ (g[1, 0] + g[1, 1] - 2 * cc); g = g if nn > 0 else g[:, ::-1]; K.grid('cofrim', g, np.linspace(0, 1, 7), np.linspace(0, 1, 5), 'gilt', c, [np.arange(7)] * 4, [np.arange(5), np.array([0, 2, 4]), np.array([1, 3]), np.array([1, 3])], True, lods=(0, 1, 2, 3))
    r = rngof('rub'); heap = lambda x, y: .20 + .20 * np.exp(-(x / .30) ** 2 - ((y + .05) / .52) ** 2)
    g = np.array([[cc + V3(x * (.40 - .12 * abs(y) ** 2), y * .70, heap(x * .4, y * .7) - .02) for x in np.linspace(-1, 1, 7)] for y in np.linspace(-1, 1, 9)]); K.grid('heap', g, np.linspace(0, 1, 7), np.linspace(0, 1, 9), 'rubble', c, [np.arange(7), np.array([0, 3, 6]), np.array([0, 3, 6]), np.array([0, 3, 6])], [np.arange(9), np.array([0, 2, 4, 6, 8]), np.array([0, 4, 8]), np.array([0, 4, 8])], paint=lambda x: tuple([B.stone(x)[0] * .55] + list(B.stone(x)[1:])))
    for i in range(20):
        y = r.uniform(-.56, .56); x = r.uniform(-1, 1) * (.30 - .10 * abs(y)); s = r.uniform(.07, .135); rock(K, f'rk{i}', cc + V3(x, y, heap(x, y) + s * .25), s, c, r, lods=(0, 1, 2) if i % 3 == 0 else (0, 1), uvkey=f'rk{i % 7}')
    skull(K, 'csk', cc + V3(.10, -.22, .46), .125, (.25, -1, .1), (.1, 0, 1), c, eyes=False, lods=(0, 1)); femur(K, 'cfe', cc + V3(-.3, .30, .36), cc + V3(.30, .06, .44), .021, c, lods=(0, 1), ends=.8, uvkey='sbone')
    vv = nz(V3(.24, -1, .0)); uu = nz(np.cross(vv, nz(V3(-.55, 0, 1)))); coffin(K, 'lid', cc + V3(-.34, .16, .36), uu, nz(np.cross(np.cross(uu, vv), uu)), 1.45, .74, .05, c, lods=(0, 1, 2))
    for i, y in enumerate((-.42, .42)):
        w = .43 * (1 if y < 0 else .82) + .005; K.beam(f'stb{i}', cc + V3(-w, y, -.30), cc + V3(w, y, -.30), .055, .018, 'iron', c, nseg=2, lods=(0, 1), rough=.3)
        for sx in (-1, 1):
            K.beam(f'st{i}{sx}', cc + V3(sx * w, y, -.31), cc + V3(sx * w, y, .29), .055, .018, 'iron', c, up=(1, 0, 0), nseg=2, lods=(0, 1), rough=.3); p, q_ = SE + V3(sx * .47, 0, -.05), cc + V3(sx * w, y, .29); chain(K, f'ch{i}{sx}', [q_, p], c, .10, .0095, lods=(0, 1, 2)); K.lathe(f'cr{i}{sx}', [(.02, -.02), (.035, -.012), (.035, .012), (.02, .02)], q_, (1, 0, 0), 'iron', c, n=6, lods=(0,), uvkey='cring')
    padlock(K, 'cpl', cc + V3(0, -.80, .10), (0, -1, 0), .16, c); lantern(K, 'cla', cc + V3(0, .86, .18), c, 1.0, lods=(0, 1)); K.beam('claa', cc + V3(0, .76, .20), cc + V3(0, .88, .20), .025, .025, 'iron', c, nseg=2, lods=(0, 1)); seal(K, 'cs1', cc + V3(.20, -.79, .12), (0, -1, 0), c); seal(K, 'cs2', cc + V3(-.19, -.79, .06), (0, -1, 0), c, h=.18)
    # sling and its load
    s = 'Sling'; sc = TIP - V3(0, 0, 1.05); cx, cy = .27, .74
    g = np.array([[sc + V3(np.sin(a) * .30, y, -.17 * np.cos(a) - .02 + .10 * (y / .8) ** 2) for a in np.linspace(1.25, -1.25, 9)] for y in np.linspace(.80, -.80, 9)]); nn = np.cross(g[4, 5] - g[4, 4], g[5, 4] - g[4, 4]); g = g if nn[2] < 0 else g[:, ::-1]; K.sheet('pouch', g, 'leather', s, th=.014, cols=(None, 5, 3, 3), rows=(None, 5, 3, 3), hang=False)
    for i, y in enumerate(np.linspace(-.60, .60, 5)): K.tube(f'rib{i}', [sc + V3(np.sin(a) * .325, y, -.195 * np.cos(a) - .02 + .10 * (y / .8) ** 2) for a in np.linspace(1.45, -1.45, 9)], [.012, .016, .018, .02, .021, .02, .018, .016, .012], 'bone', s, n=6, secs=(None, 4, 3, 3), rows=(None, 5, 3, 3), lods=(0, 1, 2) if i % 2 == 0 else (0, 1), uvkey='rib')
    for sx in (-1, 1):
        K.tube(f'rail{sx}', [sc + V3(sx * .315, y, -.06 + .10 * (y / .8) ** 2) for y in np.linspace(-.82, .82, 6)], .014, 'iron', s, n=5, lods=(0, 1), rows=(None, 3, 2, 2)); [K.rope(f'cd{sx}{sy}', [TIP + V3(sx * .05, 0, -.02), TIP + V3(sx * .20, sy * .40, -.52), sc + V3(sx * .315, sy * .74, .03)], .013, s, n=5, lods=(0, 1, 2, 3), rows=(None, 2, 2, 2)) for sy in (-1, 1)]
    b = 'Corpse'; prof = [(-.84, .05, .05, 0), (-.80, .085, .10, .03), (-.68, .10, .095, .01), (-.45, .115, .085, 0), (-.20, .150, .105, 0), (0, .185, .125, .005), (.14, .165, .125, .01), (.32, .195, .14, .015), (.46, .205, .125, .015), (.56, .13, .095, .015), (.61, .095, .085, .02), (.70, .112, .115, .03), (.80, .105, .115, .03), (.88, .06, .07, .025), (.905, .02, .02, .02)]
    a_ = np.arange(16) * np.pi / 8; r = rngof('shr'); rings = [sc + V3(0, -y, zz - .10) + V3(1, 0, 0) * (rx * (1 + .035 * np.sin(5 * a_ + y * 9)) * np.cos(a_))[:, None] + V3(0, 0, 1) * (rz * (1 + .04 * np.sin(4 * a_ + y * 13)) * np.sin(a_))[:, None] for y, rx, rz, zz in prof]; K.loft('body', rings, 'shroud', b, secs=(None, 8, 6, 4), rows=(None, 9, 5, 4), dens=1.2, paint=lambda x: shroud(x))
    for i, (y, rx, rz) in enumerate(((-.70, .100, .095), (-.45, .115, .087), (-.18, .152, .106), (.28, .19, .138), (.60, .098, .088))): K.loft(f'bl{i}', [sc + V3(0, -y + dy, -.09) + V3(1, 0, 0) * ((rx + g) * np.cos(a_))[:, None] + V3(0, 0, 1) * ((rz + g) * np.sin(a_))[:, None] for dy, g in ((-.034, -.012), (-.024, .012), (.024, .012), (.034, -.012))], 'lashing', b, secs=(None, 8, 6, 4), rows=(None, 4, 2, 2), caps=(0, 0), lods=(0, 1), turns=3)
    th = np.linspace(0, 2 * np.pi, 17); g = np.array([[sc + V3(np.cos(t) * .198, y, np.sin(t) * .143 - .09) for t in th] for y in np.linspace(.17, -.10, 4)]); nn = np.cross(g[1, 1] - g[1, 0], g[2, 0] - g[1, 0]); g = g if nn[0] > 0 else g[::-1]; K.grid('sash', g, np.linspace(0, 1, 17), np.linspace(0, 1, 4), 'teamc', b, [np.arange(17), np.arange(0, 17, 2), np.arange(0, 17, 4), np.arange(0, 17, 4)], [np.arange(4), np.array([0, 3]), np.array([0, 3]), np.array([0, 3])], True, hem=.04, hemside='a', hang=False, dirt=.2)
    skull(K, 'bsk', sc + V3(0, -.80, -.02), .118, (0, .22, 1), (0, -1, .22), b, lods=(0, 1, 2)); padlock(K, 'bpl', sc + V3(0, .02, .075), (0, 0, 1), .09, b) if 0 else None; seal(K, 'bse', sc + V3(0, -.30, .062), (0, -.1, 1), b, .09, .2) if 0 else None
    # capstan
    w = 'Winch'; wc = V(0, .95, 0); K.lathe('cap', [(.16, .85), (.17, .88), (.12, .93), (.095, 1.02), (.095, 1.14), (.13, 1.20), (.15, 1.22)], wc, (0, 0, 1), 'dark', w, n=12, secs=(None, 7, 5, 4), rows=(None, 5, 3, 2)); K.lathe('caph', [(.15, 1.22), (.17, 1.23), (.17, 1.31), (.12, 1.35), (.04, 1.37), (.001, 1.375)], wc, (0, 0, 1), 'verd', w, n=12, secs=(None, 7, 5, 4), rows=(None, 4, 3, 2)); K.lash('capr', wc + V3(0, 0, 1.06), (0, 0, 1), .095, 5, .012, w, lods=(0, 1))
    for i in range(2): d = V3(np.cos(.5 + i * np.pi / 2), np.sin(.5 + i * np.pi / 2), 0) * .52; femur(K, f'cbar{i}', wc - d + V3(0, 0, 1.27), wc + d + V3(0, 0, 1.27), .022, w, 'humerus', ends=.6, uvkey='sbone2')
    K.rope('wr', [wc + V3(.09, 0, 1.06), wc + V3(.05, .28, .96), V(0, 1.30, .90)], .012, h, lods=(0,))
def WHI(): return [(k, (s, 0, y)) for k, (s, y) in WH.items()]
def rock(K, name, c, s, bone, r, lods=(0, 1), uvkey=None):
    j = rngof(uvkey or name); n, m = 7, 5; f = j.uniform(.75, 1.15, (m, n)); ax = nz(j.normal(size=3)); P = np.zeros((m, n + 1, 3)); q = np.linspace(.0, np.pi, m); k = j.uniform(.65, 1.1, 3); ro = r.random() * 6
    for i in range(m):
        for l in range(n + 1): t = l % n * 2 * np.pi / n; rr = s * (f[i, l % n] if 0 < i < m - 1 else .85); v = V3(np.sin(q[i]) * np.cos(t), np.sin(q[i]) * np.sin(t), -np.cos(q[i])) * k * rr; P[i, l] = c + V3(v[0] * np.cos(ro) - v[1] * np.sin(ro), v[0] * np.sin(ro) + v[1] * np.cos(ro), v[2])
    K.grid(name, P, np.linspace(0, 1, n + 1), np.linspace(0, 1, m), 'rubble', bone, [np.arange(n + 1), np.array([0, 2, 5, 7]), np.array([0, 2, 5, 7]), np.array([0, 2, 5, 7])], [np.arange(m), np.array([0, 2, 4]), np.array([0, 2, 4]), np.array([0, 2, 4])], True, lods=lods, uvkey=uvkey)
def main(emit, REF, root):
    K = wm.Kit('corpse-flinger'); build(K); emit(K, 'corpse-flinger', 'Corpse Flinger', root + '/corpse-flinger', f'{REF}/corpse-flinger/corpse-flinger.glb', 'all', 2048, painters=PAINT)
