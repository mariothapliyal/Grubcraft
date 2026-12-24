"""Smoke, dust and fire sheets: python effects.py name [name ...]. 64 frames, 8 by 8. See README.md."""
import sys
from gas import *
from sheets import *
A3 = lambda *a: np.array(a, F)
def run(name, kind, size, res, emit, px=128, warm=0, extra=0, fps=30, sub=2, view=(1., 0., 1.), tilt=15., sigma=40., hot=30., tint=(.6, .55, .5), start=None, thin=None, foot=0., **p):
    g = Gas(*size, res); fr = []
    if start: start(g)
    for i in range(warm + 64 + extra):
        for _ in range(sub): g.step(1 / fps / sub, emit, **p)
        if i >= warm:
            r = render(g, px, view, tilt, sigma, hot); q = (i - warm) / 64
            if foot: u = np.clip((1 - (np.arange(px) + .5) / px) / foot, 0, 1)[:, None]; r['fire'] = r['fire'] * u * u * (3 - 2 * u)      # flames thicken above their foot, so no hard edge shows
            if thin: r['alpha'] = r['alpha'] * thin(q)
            if not extra: r['fire'] = r['fire'] * np.clip((1 - q) * 8, 0, 1); r['alpha'] = r['alpha'] * np.clip((1 - q) * 5, 0, 1)      # one-shots end empty
            fr.append(r)
    if extra: fr = loop(fr, extra)
    preview(name, fr, tint, kind); write(name, fr, kind); print(name, 'done', flush=True)
def nz(g, f, up, t, seed, lo=.45, gain=4., o=3): return np.clip((noise(g.P * F(f) - A3(0, up * t, 0) * F(1), seed, o) - lo) * gain, 0, 1)
# --- fires: loops. The foot of the fire stands on the lower edge
def fire_small():
    def e(g, t, dt): d = np.sqrt((g.x / .24) ** 2 + (g.z / .17) ** 2); g.add(np.clip((1 - d) * 2, 0, 1) * (g.y < .10 - .06 * d) * nz(g, 13, 14, t, 3, .5, 5), 0, 1, .85, dt=dt)
    run('fire-small', 'fire', (1, 1.25, .8), 112, e, warm=60, extra=16, buoy=7, burn=2.4, cool=2.2, fade=3., curl=7, soot=.12, sigma=20, hot=32, tilt=10, foot=.17, view=(.74, -.03, 1.))
def fire_building():
    def e(g, t, dt): d = np.sqrt((g.x / .38) ** 2 + (g.z / .15) ** 2); g.add(np.clip((1 - d) * 2.5, 0, 1) * (g.y < .09 - .05 * d) * nz(g, 10, 10, t, 5, .47, 5), 0, 1, 1, dt=dt)
    run('fire-building', 'fire', (1.05, 1.25, .6), 176, e, px=256, warm=70, extra=16, buoy=6, burn=1.9, cool=1.9, fade=2., curl=8, soot=.35, sigma=26, hot=28, tilt=10, foot=.14, view=(1., -.03, 1.))
# --- smoke
def smoke_column():
    def e(g, t, dt): m = ball(g, (0, .06, 0), .17, .5); g.add(m * nz(g, 8, 8, t, 9, .35), 1, .8, 0, dt=dt)
    run('smoke-column', 'smoke', (1.1, 1.3, .9), 128, e, px=256, warm=100, extra=20, fps=24, buoy=2.6, cool=.7, fade=.55, curl=5, sigma=26, tint=(.20, .19, .19), tilt=10)
def puff(name, r, c, flat, seed, vel, tint, sigma, kind='smoke', out=0., size=(1, 1, 1), res=112, tilt=15., view=(1., 0., 1.), thin=None, grow=4., **p):
    def e(g, t, dt):                                        # the cloud swells and churns for its first half second
        if t < .5: m = np.clip(g.S[..., 0] * 1.5, 0, 1); g.src = grow * (1 - t / .5) * m * (.2 + 1.6 * nz(g, 7, 1, t, seed + 7, .3, 2.5)); g.S[..., 0] *= 1 + dt * grow * .8 * (1 - t / .5)
    def st(g):
        q = np.sqrt(((g.x - c[0]) / r) ** 2 + ((g.y - c[1]) / (r * flat)) ** 2 + ((g.z - c[2]) / r) ** 2) + (noise(g.P * F(3.2 / r / 2), seed) - .5) * 1.5; m = np.clip((1 - q) * 2.5, 0, 1) * (.35 + .65 * noise(g.P * F(9 / r / 2), seed + 1)); g.S[..., 0] = m; g.S[..., 1] = m
        d = np.sqrt(g.x ** 2 + g.z ** 2) + .02; k = np.exp(-(q * .8) ** 2)[..., None]; g.V[:] = (np.stack(np.broadcast_arrays(g.x / d * out, g.y * 0, g.z / d * out), -1) + A3(*vel) + (np.stack([noise(g.P * F(7), seed + i) for i in (2, 3, 4)], -1) - .5) * F(1.6)) * k
    run(name, kind, size, res, e, start=st, tint=tint, sigma=sigma, tilt=tilt, view=view, thin=thin, **p)
def smoke_puff(): puff('smoke-puff', .17, (0, .38, 0), 1, 21, (0, .45, 0), (.24, .23, .23), 40, thin=lambda q: 1 - q ** 2, grow=5, buoy=1.6, cool=.9, fade=.35, curl=14, drag=.5, tilt=0)
DUST = (.60, .50, .36)
def dust_march(): puff('dust-march', .15, (0, .10, 0), .55, 31, (0, .35, 0), DUST, 18, out=.5, thin=lambda q: (1 - q) ** 1.1, grow=4, buoy=.7, cool=1.2, fade=.6, curl=10, drag=.8)
def dust_charge(): puff('dust-charge', .18, (0, .14, 0), .8, 41, (0, .75, 0), DUST, 26, out=.9, thin=lambda q: 1 - q ** 1.8, grow=5, buoy=1.3, cool=1., fade=.45, curl=13, drag=.8)
def dust_collapse():
    def e(g, t, dt):                                        # the building comes down for a third of a second and pushes the dust out along the ground
        if t > .5: return
        d = np.sqrt((g.x / .24) ** 2 + (g.z / .20) ** 2) + (noise(g.P * F(9) - A3(0, 3 * t, 0), 52) - .5) * 1.3; m = np.clip((1 - d) * 2, 0, 1) * (g.y < .10 + .14 * noise(g.P * A3(7, 0, 7), 53)); m = m * nz(g, 11, 6, t, 51, .38); g.add(m, 1, .5, 0, dt=dt); g.src = 26. * m * (1 - t / .5) * (.2 + 1.6 * noise(g.P * F(6), 54))
    run('dust-collapse', 'smoke', (1.15, .9, 1.15), 128, e, tint=DUST, fps=20, sigma=34, tilt=20, view=(1.12, -.17, 1.), thin=lambda q: 1 - np.clip((q - .35) / .65, 0, 1) ** 1.3, buoy=1.8, cool=.8, fade=.35, curl=14, drag=.5)
# --- bursts
def burst_rocket():                                         # in the air: a flash, a rolling ball of fire, then dark smoke
    def e(g, t, dt):
        if t > .10: return
        m = ball(g, (0, .46, 0), .16, .7) * nz(g, 15, 0, t, 61, .38, 5); g.add(m, .5, 1, 1, dt=dt); g.src = 420. * m * (1 - t / .10) * np.clip(noise(g.P * F(12), 62) * 2.4 - .8, 0, 2) ** 2
    run('burst-rocket', 'burst', (1, 1, 1), 112, e, fps=30, sigma=30, hot=16, tilt=0, tint=(.26, .24, .23), thin=lambda q: 1 - q ** 1.7, buoy=2.2, burn=1.7, cool=1.3, fade=.45, curl=16, drag=1.2, soot=.8)
def burst_firepot():                                        # on the ground: burning oil thrown outward, then a low fire that dies
    def e(g, t, dt):
        d = np.sqrt(g.x ** 2 + g.z ** 2)
        if t < .10: m = ball(g, (0, .03, 0), .17, .7) * nz(g, 15, 0, t, 71, .4, 5); g.add(m, .1, 1, 1, dt=dt); g.src = 330. * m * (1 - t / .10) * np.clip(noise(g.P * F(12), 73) * 2.4 - .8, 0, 2) ** 2
        elif t < 1.5: m = np.clip((.33 - d) * 6, 0, 1) * (g.y < .06) * nz(g, 12, 10, t, 72, .42 + .16 * t, 5); g.add(m, 0, .9, .9 * (1 - t / 1.7), dt=dt)
    run('burst-firepot', 'burst', (1, 1, 1), 112, e, fps=30, sigma=24, hot=26, tilt=20, tint=(.24, .22, .21), view=(.95, -.15, 1.), thin=lambda q: 1 - q ** 2, buoy=3.8, burn=2., cool=1.9, fade=1., curl=7, drag=1.5, soot=.45)
if __name__ == '__main__':
    for n in sys.argv[1:]: globals()[n.replace('-', '_')]()
