"""Prop kit: still things (arrows, flags, traps, ladders...) on the creature kit's surfaces. No skeleton.

One folder holds a family of looks sharing one set of maps: `pr.look('fire-arrow')` starts a look, and what is added
after it belongs to it. The first look carries the folder's name, the others are <folder>_<look>_lod0..3.glb.
Modelling: metres (tiles), Z up, facing -Y; the glb comes out Y up, facing +Z."""
from titan_parts import *
STATION = 12.0      # looks are modelled this far apart, so none shades another

def moved(fn, R=None, t=(0, 0, 0), look=None):
    R = np.eye(3) if R is None else np.asarray(R, float); t = np.array(t, float); g = lambda u, v: fn(u, v) @ R.T + t; g.__dict__.update(fn.__dict__); g.look = getattr(fn, 'look', 0) if look is None else look; return g
class Props(Creature):
    def __init__(s, name): s.name = name; s.parts = []; s.rig = None; s.joints = ['Root']; s.looks = []; s.only = None
    def look(s, name=None): s.looks.append(name); s.k = len(s.looks) - 1; return s
    def off(s): return V(STATION * s.k, 0, 0)
    def add(s, name, fn, lods, mat, weight='Root', inst=None, **kw):
        lods = [e if e is None or len(e) < 3 else (e[0], e[1], moved(e[2], t=s.off(), look=s.k)) for e in lods]
        inst = [(moved(f[0] if isinstance(f, tuple) else f, t=s.off(), look=s.k), 'Root') for f in (inst or [fn])]
        return super().add(name, inst[0][0], lods, mat, 'Root', inst=inst, **kw)
    def again(s, p, R=None, t=(0, 0, 0), which=(0,)):
        """The same piece (and its patch of texture) once more in this look, turned and moved."""
        o = V(STATION * p.inst[0][0].look, 0, 0)
        for i in which: p.inst.append((moved(moved(p.inst[i][0], t=-o), R, np.array(t, float) + s.off(), look=s.k), 'Root'))
    def mesh(s, l):
        out = []; n = 0
        for p in s.parts:
            for fn, w in p.inst:
                if s.only is not None and fn.look != s.only: continue
                m = s.mesh_part(p, l, fn, w)
                if m is None: continue
                m['F'] = m['F'] + n; n += len(m['P']); m['name'] = p.name; m['look'] = fn.look; out.append(m)
        return out
    def build(s, out, size=1024, ss=1, rays=48, textures=True, holes=True):
        from PIL import Image
        os.makedirs(out, exist_ok=True); t0 = time.time(); s.layout(size); facts = {}
        for k, n in enumerate(s.looks):
            s.only = k; tri = []; fl = s.name if n is None else f'{s.name}_{n}'
            for l in range(4):
                ms = s.mesh(l); tri.append(sum(len(m['F']) for m in ms)); P = np.concatenate([m['P'][np.unique(m['F'] - m['F'].min() + 0)] if 0 else m['P'] for m in ms]) - V(STATION * k, 0, 0)
                if l == 0: lo, hi = P.min(0), P.max(0)
                write_still(s, ms, f'{out}/{fl}_lod{l}.glb', V(STATION * k, 0, 0))
            facts[fl] = dict(triangles=tri, size=[round(float(x), 3) for x in (hi[0] - lo[0], hi[2] - lo[2], hi[1] - lo[1])], low=round(float(lo[2]), 3)); print(fl, tri, 'wide/high/deep', facts[fl]['size'], 'low', facts[fl]['low'])
            if holes:
                flat = {p.name for p in s.parts if getattr(p.fn, 'share', None) == .5}      # a sheet's two faces lie on each other far off: harmless
                for l in range(4):
                    b = {a: x for a, x in s.back_faces(l, 60000).items() if x > 2e-4 and a not in flat}
                    if b: print('   inside showing', l, b)
        s.only = None; json.dump(facts, open(f'{out}/facts.json', 'w'), indent=1)
        if textures:
            m = s.bake(ss, rays); im = lambda a: Image.fromarray((clamp(a) * 255 + .5).astype(np.uint8))
            im(to_srgb(m['albedo'])).save(f'{out}/albedo.png'); im(m['normal']).save(f'{out}/normal.png'); im(m['orm']).save(f'{out}/orm.png'); im(m['team']).save(f'{out}/team.png'); im(to_srgb(m['emissive'])).save(f'{out}/emissive.png')
        print('built in %.0f s' % (time.time() - t0))
def write_still(s, ms, path, o):
    acc, views, blob = [], [], bytearray()
    def add(a, typ, ct, target, mm=False):
        while len(blob) % 4: blob.append(0)
        b = a.tobytes(); views.append({'buffer': 0, 'byteOffset': len(blob), 'byteLength': len(b), 'target': target}); blob.extend(b)
        d = {'bufferView': len(views) - 1, 'componentType': ct, 'count': len(a) if typ != 'SCALAR' else a.size, 'type': typ}
        if mm: d['min'] = a.min(0).tolist(); d['max'] = a.max(0).tolist()
        acc.append(d); return len(acc) - 1
    c = lambda k: np.concatenate([m[k] for m in ms]); F = c('F'); used = np.unique(F); rm = np.zeros(F.max() + 1, int); rm[used] = np.arange(len(used)); F = rm[F]; T = c('T')[used]
    at = {'POSITION': add(yup(c('P')[used] - o).astype('<f4'), 'VEC3', 5126, 34962, True), 'NORMAL': add(yup(unit(c('N')[used])).astype('<f4'), 'VEC3', 5126, 34962),
          'TANGENT': add(np.c_[yup(unit(T[:, :3])), T[:, 3]].astype('<f4'), 'VEC4', 5126, 34962), 'TEXCOORD_0': add(c('uv')[used].astype('<f4'), 'VEC2', 5126, 34962)}
    big = len(used) >= 65536; ix = add(F.reshape(-1).astype('<u4' if big else '<u2'), 'SCALAR', 5125 if big else 5123, 34963)
    j = {'asset': {'version': '2.0'}, 'scene': 0, 'scenes': [{'nodes': [0]}], 'nodes': [{'name': s.name, 'mesh': 0}], 'meshes': [{'name': s.name, 'primitives': [{'attributes': at, 'indices': ix, 'material': 0}]}],
         'images': [{'uri': f'{k}.png'} for k in ('albedo', 'normal', 'orm', 'emissive')], 'samplers': [{}], 'textures': [{'source': i, 'sampler': 0} for i in range(4)],
         'materials': [{'name': s.name, 'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}}, 'normalTexture': {'index': 1}, 'occlusionTexture': {'index': 2}, 'emissiveTexture': {'index': 3}, 'emissiveFactor': [1, 1, 1]}],
         'accessors': acc, 'bufferViews': views}
    while len(blob) % 4: blob.append(0)
    j['buffers'] = [{'byteLength': len(blob)}]; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4)
    with open(path, 'wb') as f: f.write(struct.pack('<III', 0x46546C67, 2, 28 + len(js) + len(blob)) + struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(blob), 0x004E4942) + bytes(blob))
def run(pr, size=1024):
    import argparse
    a = argparse.ArgumentParser(); a.add_argument('out'); a.add_argument('--size', type=int, default=size); a.add_argument('--ss', type=int, default=1); a.add_argument('--rays', type=int, default=48); a.add_argument('--no-tex', action='store_true'); a = a.parse_args(); pr.build(a.out, a.size, a.ss, a.rays, not a.no_tex)

# --------------------------------------------------------------------------------------------- shapes
def lathe(a, b, pr, xs=None, up=(0, 0, 1), rx=1.0, ry=1.0):
    """A turned shape from a to b. pr: [(t, r)...]; closed at both ends."""
    pr = [(pr[0][0], 0)] + list(pr) + [(pr[-1][0], 0)]; d = unit(np.array(b, float) - np.array(a, float)); up = (1, 0, 0) if abs(d.dot(np.array(up, float))) > .95 else up
    return sweep(Path([a, b], up=up), pr, xs=xs, rx=rx, ry=ry)
def rod(a, b, r, r1=None, wob=0.0, bend=None, n=5, seed=0, up=(0, 0, 1), chop=.25):
    """A pole, a little uneven, with bevelled ends."""
    a, b = np.array(a, float), np.array(b, float); r1 = r1 or r; L = np.linalg.norm(b - a); e = r * chop / L; d = unit(b - a); up = (1, 0, 0) if abs(d.dot(np.array(up, float))) > .95 else up; t = np.linspace(0, 1, n)
    p = [a, b] if bend is None else [a + (b - a) * x + np.array(bend, float) * L * np.sin(np.pi * x) for x in np.linspace(0, 1, 7)]
    return sweep(Path(p, up=up), [(0, 0), (0, r * (1 - chop))] + [(min(max(x, e), 1 - e), r + (r1 - r) * x) for x in t] + [(1, r1 * (1 - chop)), (1, 0)], xs=(lambda q, x: 1 + wob * (np.sin(2 * q + 9 * x + seed) + .6 * np.sin(3 * q - 17 * x + 2 * seed))) if wob else None)
def rod_lods(f, a=10, b=6, c=4, d=3): k = f.kv; m = len(k); return [(a, k), (b, k[[0, 1, 2, m // 2, m - 3, m - 2, m - 1]]), (c, k[[0, 1, m - 2, m - 1]]), None if d is None else (d, k[[0, 1, m - 2, m - 1]])]
SQ = [0, .108, .142, .358, .392, .608, .642, .858, .892, 1]; SQ2 = [0, .125, .375, .625, .875, 1]
def square(p=14): return lambda a, t: (np.abs(np.cos(a)) ** p + np.abs(np.sin(a)) ** p) ** (-1 / p)
def beam(a, b, w, h, up=(0, 0, 1), n=3, bev=None, bend=None, taper=1.0, wob=0.0, seed=0):
    """A squared timber or slab from a to b: w across, h up."""
    a, b = np.array(a, float), np.array(b, float); L = np.linalg.norm(b - a); e = (bev or min(w, h) * .12); q = square(); p = [a, b] if bend is None else [a + (b - a) * x + np.array(bend, float) * L * np.sin(np.pi * x) for x in np.linspace(0, 1, 7)]
    ts = np.linspace(0, 1, n); r = lambda t: 1 + (taper - 1) * t
    return sweep(Path(p, up=up), [(0, 0), (0, 1 - 2 * e / max(w, h))] + [(min(max(t, e / L), 1 - e / L), r(t)) for t in ts] + [(1, taper * (1 - 2 * e / max(w, h))), (1, 0)], rx=w / 2, ry=h / 2, xs=lambda x, t: q(x, t) * (1 + wob * np.sin(5 * t * L + seed + 2 * x)))
def beam_lods(f, far=True): k = f.kv; m = len(k); return [(SQ, k), (SQ2, k), (SQ2, k[[0, 1, m - 2, m - 1]]), (4, k[[0, 1, m - 2, m - 1]]) if far else None]
def coil(c, axis, r, w, turns=4, th=.3, sq=1.0, up=None):
    """A lashing: `turns` turns of cord side by side round axis, w wide."""
    ax = unit(np.array(axis, float)); c = np.array(c, float); n = turns * 4 + 1; t = np.linspace(0, 1, n); pr = [(0, r * .7)] + [(x, r * (1 + th * np.abs(np.sin(np.pi * x * turns)) ** .5)) for x in t] + [(1, r * .7)]
    f = lathe(c - ax * w / 2, c + ax * w / 2, pr, up=up or ((0, 0, 1) if abs(ax[2]) < .9 else (1, 0, 0)), xs=None if sq == 1 else (lambda a, x: square(6)(a, x))); f.turns = turns; return f
def coil_lods(f, a=12, b=8, c=5, d=None): k = f.kv; n = f.turns; m = np.arange(2, len(k) - 2); return [(a, k), (b, k[np.r_[0, 1, m[::2], -2, -1]]), (c, k[[0, 2, len(k) // 2, -3, -1]]), None if d is None else (d, k[[0, 2, -3, -1]])]
def cloth(Q, th=.012, share=.5):
    """A sheet: Q(s, t) -> points, s along the pole-to-fly way, t down it. Two faces, thin rounded edges."""
    f = slab(lambda s, t: (Q(s, t), plate_normal(Q, s, t)), th, share=share, edge=.03, edge_s=.03); return f
def sheet_lods(a, b, a1=None, b1=None):
    """Level-0 sheet of a across and b along, halved each level."""
    q = lambda n: np.r_[np.linspace(0, .5, n + 1), np.linspace(.5, 1, n + 1)[1:]]; return [(q(a), np.linspace(0, 1, b + 1)), (q(max(2, a // 2)), np.linspace(0, 1, max(3, b // 2) + 1)), (q(max(1, a // 5)), np.linspace(0, 1, max(2, b // 4) + 1)), (q(1), np.linspace(0, 1, 3))]
def face_st(u, share=.5): o = u <= share; return np.where(o, u / share, 1 - (u - share) / (1 - share))
def crystal(a, b, r, sides=6, tip=.3, tail=.2, tw=0.0, flat=1.0):
    """A cut glass shard with flat faces."""
    a, b = np.array(a, float), np.array(b, float); d = unit(b - a); up = (1, 0, 0) if abs(d[2]) > .9 else (0, 0, 1); q = lambda x, t: np.cos(np.pi / sides) / np.cos(np.mod(x + tw, 2 * np.pi / sides) - np.pi / sides)
    f = sweep(Path([a, b], up=up), [(0, 0), (tail * .5, r * .62), (tail, r), (1 - tip, r * .82), (1 - tip * .4, r * .36), (1, 0)], xs=q, ry=flat); f.sides = sides; return f
def crystal_lods(f, d=True): s = f.sides; k = f.kv; us = np.unique(np.r_[0, [(i + e) / s for i in range(s) for e in (.03, .97)], 1]); return [(us, k), (s, k), (s, k[[0, 2, 3, 5]]), (3, k[[0, 2, 5]]) if d else None]

# ------------------------------------------------------------------------------------------ surfaces
def wood(tone=('#3d2a1a', '#8a6540'), grain=1.0, wear=.4, char=None, knots=True, wet=0.0, bark=False):
    """Timber, the grain along v: fibres, drying cracks, knots, dark end grain, greying where worn. Feature char 0..1."""
    def m(c):
        P, N = c.P, c.N; L = c.get('len', 1.0); a = 2 * np.pi * c.u; q = np.stack([np.cos(a), np.sin(a), c.v * L * 1.1], -1) + P * .02; n1 = noise(P, 5, 1, 4); n2 = noise(P, 30, 2, 3); n3 = noise(P, 120, 3, 2); f1 = noise(q, 2.2, 4, 4, stretch=(3, 3, .8)); f2 = noise(q, 7, 2, 3, stretch=(4, 4, .9))
        ck = np.maximum(1 - np.abs(noise(q, 1.7, 5, 3, stretch=(3, 3, .5))) / .05, 0) * smooth(0, .5, n1 + .25); h = (f1 * .0022 + f2 * .0010 - ck * .0050) * grain + n2 * .0005; col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.5 + .26 * f1 + .2 * f2 + .18 * n1))
        if knots:
            d, i = cells(P, .22, 9); r = np.random.default_rng(3).random(i.max() + 1)[i[..., 0]]; k = (r > .55) * smooth(.028, .012, d[..., 0]); col = mix(col, srgb('#1d120a'), k * .7); h = h + k * .002
        if bark: d, i = cells(q * np.array([.09, .09, .04]), .03, 3); e = smooth(.0, .012, d[..., 1] - d[..., 0]); h = h + .008 * e; col = mix(srgb('#17110b'), srgb('#54463a'), clamp(.25 + .55 * e + .2 * n2))
        w = smooth(.1, .8, n1 + .5 * f2 + wear - .4) * wear; col = mix(col, srgb('#a39684') * (.8 + .15 * f2)[..., None], w * .6); col = mix(col, srgb('#140d08'), clamp(ck * .8)); en = smooth(.96, .985, np.abs(2 * c.v - 1)) * c.get('ends', 0); col = mix(col, srgb('#33241a'), en * .5)
        rough = .72 + .08 * n2 - .1 * wet; b = clamp(c.get('char') * (1 + .5 * n1)); d, i = cells(P, .02, 2); e = smooth(0, .006, d[..., 1] - d[..., 0]); col = mix(col, mix(srgb('#050403'), srgb('#241f1c'), e * .7), b); h = h - b * .003 * (1 - e); g = clamp(c.get('dirt') * (1 + .5 * n2)); col = mix(col, srgb('#4a3827'), g * .8); return out(c, h, col, mix(rough, .92, g))
    return m
def bamboo(tone=('#7d6a34', '#c9b26a'), nodes=6):
    def m(c):
        P = c.P; n1 = noise(P, 6, 1, 3); n2 = noise(P, 40, 2, 3); a = 2 * np.pi * c.u; f = noise(np.stack([np.cos(a), np.sin(a), c.v * .4], -1), 6, 3, 3, stretch=(3, 3, .5)); x = np.abs(np.mod(c.v * nodes, 1) - .5) * 2; nd = smooth(.94, .985, x); dk = smooth(.80, .97, x)
        h = nd * .006 + f * .0006; col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.55 + .25 * n1 + .2 * f)); col = mix(col, srgb('#4a3a1c'), clamp(dk * .4 + nd * .5)); col = mix(col, srgb('#6d7a3a'), smooth(.3, .9, noise(P, 3, 5, 2)) * .3); g = clamp(c.get('dirt')); return out(c, h, mix(col, srgb('#4a3827'), g * .7), .42 + .1 * n2 + .3 * g)
    return m
def metal(tone='#6b6a68', rust=.35, rough=.38, dent=1.0, edge=.5):
    """Hammered metal: dents, scratches, dark patina in hollows, rust."""
    def m(c):
        P, N = c.P, c.N; n1 = noise(P, 9, 1, 4); n2 = noise(P, 45, 2, 3); n3 = noise(P, 160, 3, 2); d, i = cells(P, .022, 5); ham = clamp(d[..., 0] / .014) ** 2; s = np.maximum(1 - np.abs(noise(P, 24, 4, 2, stretch=(.4, 2, 2))) / .03, 0) * smooth(.1, .6, n1)
        r = smooth(.55 - rust, 1.05 - rust, .55 * n1 + .35 * n2 + .3); col = srgb(tone) * (.85 + .18 * n1 + .10 * n2)[..., None]; col = mix(col, srgb(tone) * .28, clamp(.55 * (1 - ham) * .6 + .3 * smooth(.2, -.6, n1))); col = mix(col, clamp(srgb(tone) * 1.8 + .06), s * .4)
        ru = mix(srgb('#2b140a'), srgb('#7d3e1a'), clamp(.5 + .4 * n2 + .2 * n3)); col = mix(col, ru, r * .85); h = (-(1 - ham) * .0006 + n2 * .0004) * dent - s * .0002 + r * n3 * .0006; g = clamp(c.get('dirt')); return out(c, h, mix(col, srgb('#4a3827'), g * .8), mix(mix(rough + .07 * n2, .82, r), .9, g), (1 - .85 * r) * (1 - g))
    return m
def weave(tone='#b9ab8c', freq=170, pat=None, team=None, dirt=.35, rough=.86):
    """Woven cloth. pat(c) -> (mask, colour) paints on it; team(c) -> 0..1 takes the side's colour (grey underneath)."""
    def m(c):
        P = c.P; n1 = noise(P, 3, 1, 4); n2 = noise(P, 16, 2, 3); S = c.get('sx', c.u) * freq * np.pi; T = c.get('ty', c.v) * freq * np.pi; w = np.abs(np.sin(S)) * .5 + np.abs(np.sin(T)) * .5; th = noise(np.stack([S * .15, T * .012, 0 * S], -1), 1, 4, 2) + noise(np.stack([S * .012, T * .15, 0 * S], -1), 1, 5, 2)
        h = w * .0006 + th * .0003 + n1 * .001; base = srgb(tone); col = base * (.88 + .10 * w + .06 * th + .10 * n1)[..., None]; t = 0.0
        if team is not None: t = clamp(team(c)); g = clamp(.62 + .08 * w + .06 * th + .10 * n1); col = mix(col, g[..., None] * np.ones(3), t)
        if pat is not None: a, pc = pat(c); a = a * clamp(1.05 - .5 * smooth(.35, .9, n2 * .6 + .35 * th)); col = mix(col, srgb(pc) * (.9 + .1 * w + .05 * n1)[..., None], a); t = t * (1 - a)
        d = smooth(.2, .9, dirt * (.9 + n1 + .5 * n2) + c.get('dirt')); col = mix(col, srgb('#4d3b28'), d * .6); b = clamp(c.get('burn')); col = mix(col, srgb('#0c0806'), b); return out(c, h, col, rough, 0.0, t * (1 - .3 * d) * (1 - b))
    return m
def cord(tone=('#4d3c24', '#a98f62'), lay=26):
    def m(c):
        P = c.P; n = noise(P, 30, 2, 3); a = np.abs(np.sin(np.pi * (c.u * lay + c.v * c.get('len', 1.0) * 22))) ** .6; col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.2 + .6 * a + .2 * n)); g = clamp(c.get('dirt')); return out(c, a * .002 + n * .0006, mix(col, srgb('#4a3827'), g * .7), .85)
    return m
def plume(tone=('#2b241d', '#8d7f6a'), bars=5):
    def m(c):
        t = face_st(c.u); b = np.abs(np.sin(np.pi * (c.v * 24 + np.abs(t - .5) * 10))); n = noise(c.P, 40, 2, 3); k = smooth(-.2, .2, np.sin(c.v * bars * 2 * np.pi + n)); return out(c, b * .0006, mix(srgb(tone[0]), srgb(tone[1]), clamp(k * .8 + .15 * b + .1 * n)), .7)
    return m
def glassy(tone=('#2c5a78', '#bfe6f2'), glow='#8fe0ff', lit=.35, team=None):
    """Cut crystal: clear blue depths, bright edges, flaws inside, light within."""
    def m(c):
        P = c.P; n1 = noise(P, 5, 1, 3); n2 = noise(P, 18, 2, 3); f = np.maximum(1 - np.abs(noise(P, 9, 4, 3)) / .05, 0); e = 1 - np.abs(np.sin(np.pi * np.mod(c.u * c.get('sides', 6), 1))) ** .25; col = mix(srgb(tone[0]), srgb(tone[1]), clamp(.30 + .3 * n1 + .5 * e + .35 * f + .15 * n2)); t = 0.0
        if team is not None: t = clamp(team(c)); col = mix(col, clamp(.6 + .2 * n1 + .3 * e)[..., None] * np.ones(3), t)
        b = clamp(c.get('broke')); col = mix(col, srgb('#dfeff3'), b * .5); return out(c, f * .0005 + n2 * .0002, col, .07 + .12 * b + .05 * np.abs(n2), 0.0, t, (lit * clamp(.35 + .6 * n1 + .5 * f) * (1 - .6 * t))[..., None] * srgb(glow))
    return m
def ember(glow='#ff8a2a', core='#ffd27a', lit=1.0):
    def m(c): n = noise(c.P, 14, 2, 4); k = clamp(.55 + .55 * n); return out(c, n * .004, mix(srgb('#120906'), srgb('#5a2410'), k), .8, emis=(lit * k ** 1.5)[..., None] * mix(srgb(glow), srgb(core), k ** 3))
    return m
def lacquer(tone='#1a1411', rough=.22):
    def m(c): n1 = noise(c.P, 6, 1, 3); n2 = noise(c.P, 50, 2, 3); w = smooth(.55, .9, .5 * n1 + .5 * n2 + .35); col = mix(srgb(tone) * (1 + .15 * n1)[..., None], srgb('#6b4a2c'), w * .7); return out(c, -w * .0006 + n2 * .0002, col, mix(rough, .7, w))
    return m
def ln(x): return lambda u, v: dict(len=x, ends=1.0)
