"""Butterfly, moth, dragonfly on today's rig. Wings are thin closed plates; veins and scales are painted."""
import sys
import numpy as np
from kit import *
from mats import *

V3 = lambda *a: np.array(a, float)


def wing(out, piv, tilt, side, bone, mat, thick=.0022, camber=.05, nv=9, nu=9):
    """out(u) -> (lead z, trail z) as arrays over span u 0..1 with length L; laid flat, cambered, then tilted about the body line"""
    L, l0, t0 = out; nu += 3; u = np.sin(np.linspace(0, 1, nu) * np.pi / 2) ** .85; rd = lambda a: np.sqrt(max(0, 1 - (max(0, a - .72) / .285) ** 2)); lead = lambda a: (l0(a) + t0(a)) / 2 + (l0(a) - t0(a)) / 2 * rd(a); trail = lambda a: (l0(a) + t0(a)) / 2 - (l0(a) - t0(a)) / 2 * rd(a); G = np.array([[(piv[0] * side + side * L * a, piv[1] + camber * L * np.sin(np.pi * b) * .5 * (1 - a * .4), lead(a) + (trail(a) - lead(a)) * b) for b in np.linspace(0, 1, nv)] for a in u]); R = rot((0, 0, 1), tilt * side); p = V3(piv[0] * side, piv[1], 0); G = (G - p) @ R.T + p
    s = sheet(G, np.maximum(thick * (1 - .75 * u[:, None] ** 2), .0008), mat, bone=bone, crease=60); s.prism = sheet(G[[0, nu // 2, -2]][:, [0, nv // 2, -1]], .0035, mat, bone=bone); return s


def curve(*k): k = np.array(k, float); return lambda a: np.interp(a, k[:, 0], k[:, 1]) if len(k) < 4 else float(np.interp(a, np.linspace(0, 1, 60), spline_y(k)))
def spline_y(k):
    from scipy.interpolate import PchipInterpolator
    return PchipInterpolator(k[:, 0], k[:, 1])(np.linspace(0, 1, 60))


def veins(a, b, n, bow):
    """dark lines fanning from the wing root"""
    f = (b - .5) * (1 - .55 * (1 - a) ** 1.6) * n + bow * (a - .5) ** 2; d = np.abs(f - np.round(f)); return ss(.09, .03, d) * ss(.12, .3, a)


def monarch(hind):
    def f(c):
        a, b = c.attr[:, 0], c.attr[:, 1]; P = c.P.astype(float); n = noise(P, 40, 4, 3); fi = noise(P, 700, 2, 5); col = mix(hx('#b9521a'), hx('#e79a35'), .3 + .6 * a * (1 - a) * 2 + (n - .5) * .8); v = veins(a, b, 6, 1.2); col = mix(col, hx('#1a110d'), v); e = np.maximum(ss(.80, .88, a + (n - .5) * .08), np.maximum(ss(.10, .04, b), ss(.90, .97, b) * ss(.1, .3, a))); col = mix(col, hx('#17100d'), e)
        if not hind: t = ss(.58, .64, a - b * .25) * (1 - e) * ss(.62, .5, b); col = mix(col, hx('#17100d'), t * .9)
        dt = ss(.022, .014, np.hypot((a - .915) * .8, (np.mod(b * 9, 1) - .5) / 9)); col = mix(col, hx('#f3ecdd'), dt * ss(.05, .1, b)); return dict(c=col * (.86 + .25 * fi)[:, None], h=v * .0004, r=.72 + 0 * a)
    return f


def dusky(hind):
    def f(c):
        a, b = c.attr[:, 0], c.attr[:, 1]; P = c.P.astype(float); n = noise(P, 34, 4, 3); fi = noise(P, 600, 2, 5); col = mix(hx('#a08d68'), hx('#dccfae'), n * 1.1 - .05 + (.15 if hind else 0)); w = a * 9 + np.sin(b * 11) * .35 + (n - .5) * 1.2; band = ss(.82, .97, np.abs(np.sin(w * np.pi / 2.4))); col = mix(col, hx('#5d4c33'), band * (.7 if not hind else .35)); ey = np.hypot((a - .52), (b - .45) * .7); col = mix(col, hx('#4a3a28'), ss(.085, .075, ey)); col = mix(col, hx('#e9dcb9'), ss(.055, .045, ey)); col = mix(col, hx('#2a2018'), ss(.028, .02, ey)); col = mix(col, hx('#4f4029'), ss(.90, .97, a + .04 * np.sin(b * 40)) * .7); v = veins(a, b, 7, .8); return dict(c=mix(col, col * .7, v * .6) * (.84 + .3 * fi)[:, None], h=v * .0003 + fi * .0002, r=.9 + 0 * a)
    return f


def glassy(c):
    a, b = c.attr[:, 0], c.attr[:, 1]; P = c.P.astype(float); k = cells(np.stack([a * 26, b * 7, 0 * a], 1).astype(float), 1, 4); e = ss(.10, .03, k[:, 1]); lead = ss(.10, .04, b); n = noise(P, 30, 3, 3); col = mix(hx('#93aeb8'), hx('#cfdfe2'), n); col = mix(col, hx('#a9c4a0'), ss(.5, .8, noise(P, 14, 2, 9)) * .4); ln = np.maximum(np.maximum(e * .8, lead), veins(a, b, 5, .3)); col = mix(col, hx('#2a2f33'), ln * .85); st = ss(.05, .04, np.hypot((a - .88) * 1.0, (b - .07) * .25)); return dict(c=mix(col, hx('#14100d'), st), h=ln * .0004, r=.12 + .3 * ln)


def fuzz(a, b): return fur(lambda P, N, n: mix(hx(a), hx(b), n), 900, .010, shag=.5)


def lep(kind):
    m = kind == 'moth'; y0 = .05; k = 1.45 if m else 1; body = fuzz('#4c3d28', '#a08b63') if m else fuzz('#120d0a', '#3a2a1c'); P = []
    v = [[(r * np.cos(t), y0 + .006 + r * np.sin(t) * .95, z) for t in np.linspace(0, 2 * np.pi, 11)[:-1]] for r, z in ((.002, -.125), (.008 * k, -.115), (.012 * k, -.085), (.013 * k, -.05), (.009 * k, -.018), (.015 * k, .005), (.0175 * k, .030), (.013 * k, .058), (.006, .068))]; q = loft(v, body, bone='Body', crease=180); q.prism = loft(np.array(v)[[0, 3, 6, 8]][:, ::3], body, bone='Body'); q.flow = np.tile([0, 0, -1.], (len(q.V), 1)); P.append(q)
    P.append(ball((0, y0 + .012, .078), (.0145 * (1.15 if m else 1),) * 3, body, bone='Body', keep=2, res=2)); [P.append(ball((s * .012 * (1.15 if m else 1), y0 + .014, .084), (.0085, .010, .010), eye_('#2a1a12', .12), res=2, bone='Body', keep=1)) for s in (1, -1)]
    for s in (1, -1):
        A = [(.006 * s, y0 + .024, .088), (.026 * s, y0 + .047, .118), (.045 * s, y0 + .062, .150)] if not m else [(.008 * s, y0 + .024, .088), (.045 * s, y0 + .045, .125), (.090 * s, y0 + .044, .140)]; P.append(tube(A, [.0016, .0013, .0013], 'black' if not m else body, sides=5, n=8, bone='Body', keep=1, prism=False)); 
        if not m: P.append(ball(A[-1], (.0032, .0032, .006), 'black', res=1, bone='Body', keep=0))
        else:
            for i in range(9): p = spline(A, 11)[i + 1]; P.append(tube([p + V3(0, -.009, .004) * (1 - i / 11), p, p + V3(0, .009, .004) * (1 - i / 11)], .0009, body, sides=3, n=3, prism=False, bone='Body', keep=0))
        for i, z in enumerate((.040, .022, .002)): P.append(tube([(.006 * s, y0 - .004, z), (.030 * s, y0 - .012, z + .018 - i * .014), (.042 * s, .002, z + .024 - i * .022)], [.0018, .0015, .0009], 'black' if not m else body, sides=4, n=5, bone='Body', keep=0, prism=False))
        S = 'L' if s > 0 else 'R'
        if m: F = (.205, curve((0, .052), (.4, .078), (.8, .085), (1, .068)), curve((0, -.018), (.4, -.060), (.8, -.082), (1, -.020))); H = (.150, curve((0, .0), (.4, .0), (.8, -.015), (1, -.055)), curve((0, -.055), (.4, -.120), (.8, -.130), (1, -.085)))
        else: F = (.210, curve((0, .048), (.4, .090), (.8, .108), (1, .088)), curve((0, .005), (.4, -.020), (.8, .0), (1, .050))); H = (.155, curve((0, .012), (.4, .006), (.8, -.015), (1, -.065)), curve((0, -.045), (.35, -.125), (.75, -.148), (1, -.105)))
        w = monarch if not m else dusky; P.append(wing(F, (.010, y0 + .002), 62 if not m else 58, s, 'Wing.F' + S, w(False))); P.append(wing(H, (.010, y0), 56 if not m else 54, s, 'Wing.H' + S, w(True)))
    return P


def dragon():
    y0 = .062; P = []; th = lambda c: (lambda n, X: dict(c=mix(mix(hx('#143d63'), hx('#2f86b8'), n), hx('#1f8f7c'), ss(.0, .8, c.N[:, 1]) * .7) * (.75 + .5 * noise(X, 300, 2, 3))[:, None], h=n * .0006, r=.28))(noise(c.P.astype(float), 60, 3, 4), c.P.astype(float))
    def ab(c): z = c.P[:, 2].astype(float); s = np.mod(-z * 21, 1); j = np.maximum(ss(.10, .04, s), ss(.92, .98, s)); n = noise(c.P.astype(float), 80, 3, 3); st = ss(.35, .15, np.abs(c.N[:, 0])) * ss(0, .4, c.N[:, 1]); col = mix(hx('#1e6ba6'), hx('#4bb0d8'), n); col = mix(col, hx('#0f2233'), np.maximum(j * .9, st * .5)); return dict(c=mix(col, hx('#10212f'), ss(-.36, -.44, z) * .6), h=-j * .0008, r=.3 + 0 * n)
    b = Body(); b.ell((0, y0 + .004, .030), (.026, .029, .050), k=.02).ell((0, y0 + .012, -.005), (.022, .022, .035), k=.02).cone((0, y0, .07), (0, y0, .10), .012, .012, k=.01); v, f = b.mesh(.0028, 900); P.append(Part(v, f, th, bone='Body', crease=180, flow=np.tile([0, 0, -1.], (len(v), 1))))
    P.append(ball((0, y0 + .002, .113), (.030, .022, .020), th, bone='Body', keep=2)); [P.append(ball((s * .019, y0 + .012, .116), (.021, .022, .022), lambda c: dict(c=mix(hx('#0f2a2e'), hx('#2d7f78'), ss(-.2, .9, c.N[:, 1])), h=cells(c.P.astype(float), 900, 3)[:, 0] * .0002, r=.1), bone='Body', keep=2)) for s in (1, -1)]
    P.append(tube([(0, y0 + .008, -.02), (0, y0 + .007, -.10), (0, y0 + .006, -.28), (0, y0 - .002, -.44), (0, y0 - .004, -.465)], [.019, .0125, .0105, .0125, .004], ab, sides=10, n=22, bone=['Abdomen'], keep=3)); [P.append(tube([(s * .004, y0 - .003, -.455), (s * .008, y0 - .004, -.485)], [.0025, .001], 'black', sides=4, n=2, prism=False, bone='Abdomen', keep=0)) for s in (1, -1)]
    for s in (1, -1):
        S = 'L' if s > 0 else 'R'
        for i, z in enumerate((.075, .058, .040)): P.append(tube([(.012 * s, y0 - .018, z), (.040 * s, y0 - .022, z + .025 - i * .02), (.050 * s, .003, z + .040 - i * .035)], [.0026, .002, .001], 'black', sides=4, n=5, bone='Body', keep=0, prism=False))
        F = (.275, curve((0, .058), (.45, .066), (.85, .064), (1, .048)), curve((0, .030), (.4, .004), (.8, .010), (1, .036))); H = (.265, curve((0, -.006), (.45, .000), (.85, -.006), (1, -.022)), curve((0, -.040), (.3, -.080), (.75, -.066), (1, -.036)))
        P.append(wing(F, (.012, .078), 14, s, 'Wing.F' + S, glassy, nu=12, thick=.0018, camber=.02)); P.append(wing(H, (.012, .078), 14, s, 'Wing.H' + S, glassy, nu=12, thick=.0018, camber=.02))
    return P


if __name__ == '__main__':
    for n in sys.argv[1:] or ('butterfly', 'moth', 'dragonfly'):
        rig = Rig(OLD + f'/creatures/{n}/{n}.glb'); TA = {'Body': ((0, .06, .06), (0, .06, -.02)), 'Abdomen': ((0, .068, -.02), (0, .06, -.45))} if n == 'dragonfly' else {'Body': ((0, .05, -.1), (0, .05, .07))}; TA.update({b: (rig.head[rig.i[b]], rig.head[rig.i[b]] + V3(.1 if b.endswith('L') else -.1, .1, 0)) for b in rig.names if b.startswith('Wing')})
        build(n, dragon() if n == 'dragonfly' else lep(n), (2200, 800, 260, 90), 1024, rig, rig.weights(TA, soft=.003), sub='creatures', ao_dist=.06, ao_rays=24)
