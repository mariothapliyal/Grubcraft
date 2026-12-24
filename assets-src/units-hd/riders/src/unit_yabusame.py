"""Yabusame rider: mounted archer in a wide boss-topped hat, black cuirass, indigo cloth and deerskin leg aprons, on a chestnut."""
from unit_mounted import *
from unit_mounted import body_parts
import archery as A
MODEL = 'yabusame'; OLD = '/mnt/project-files/assets-src/grubcraft/ember/yabusame/yabusame.glb'; COAT = 'chestnut'; HORSE_SHARE = 1088; TACK = dict(flap=(.40, .25, .14), deer=True)
FIX = ['cheer:Ride_Cheer:Ride_Idle']
CFG = dict(plate=(.055, .048, .048), helm=(.050, .045, .046), cloth=(.050, .080, .190), trous=(.050, .072, .150), wrap=(.060, .058, .066), sock=(.74, .70, .60))


def parts():
    v = CFG; m = Man('A', skin_image(VAR['A']['skin'])); out = body_parts(m, v, mask=False); lam = lambda n, **k: p_lames(n, v['plate'], LACE, trim=True, **k); out += cuirass(m, lam(7, pair=.058)); out += straps(m, p_lac(v['plate'], .5, ()))
    out.append(m.shell('obi', (1.040, .972), (1.9 - 2 * np.pi, 1.9), lambda u, w: .031 + .004 * np.sin(np.pi * w), blend('Hips', 'Abdomen', .93, 1.0), p_plain(lambda c: obi(c, v)), [29, 17, 9, None], [4, 3, 2, None], back=0, wrap=True, dens=.8, blur=(5, 4)))
    out += A.mukabaki(m); out += kote(m, v['plate'], LACE, trim=True); out += feet(m, v['sock'])
    from armour import headcloth
    out += headcloth(m, p_plain(lambda c: M.cloth(c, (.10, .095, .10), weave='Fabric045', size=.09), dust=.2)); out += A.ayaigasa(m); ey = m.eye[0][1]
    out.append(ribbon_cord('chincord', [(-.098, 1.668, .058), (-.086, 1.600, .070), (-.058, ey - .108, .105), (0, ey - .126, .140), (.058, ey - .108, .105), (.086, 1.600, .070), (.098, 1.668, .058)], .0042, rigid('Head')))
    out += katana((.267, .855, -.225), (.170, -.10, -.98), (0, 1, 0), 'Hips', blade=False, scab=True, length=.62, pre='s', grip=(-.30, -.02)); return out + A.ebira(rigid('Abdomen'), c=(-.175, 1.02, -.110))


def gear(H): return A.yumi((.553, 1.496, .116), (.814, -.581, .027), (.013, .057, .998), H.rigid('Wrist.L'), H.rigid('BowString'))
