"""Blender materials for the bake source, from CC0 scans. Each gives colour, roughness, metal, a team mask and
a bump, with dirt in the hollows, worn edges, splash-back and moss near the ground, and per-part variation.

Vertex colour `part`: r value jitter, g hue jitter, b damage (plaster gone, daub showing), a char."""
import os
import bpy

SCAN = os.environ.get('SCAN', '/tmp/scan')
# scan, tint (multiplies), brightness/contrast-ish gamma, saturation, tiles per scan, bump m, rough (lo, hi), metal,
# edge colour + strength, value jitter, moss 0..1, grime 0..1
SPEC = {
    'stone':  dict(scan='Rock030', tint=(1.45, 1.46, 1.46), sat=0.42, size=1.1, bump=0.020, rough=(0.72, 0.95), edge=((0.42, 0.41, 0.39), 0.55), jit=0.30, moss=0.7, grime=0.6),
    'dstone': dict(scan='Rock030', tint=(1.15, 1.13, 1.10), sat=0.5, size=1.1, bump=0.018, rough=(0.72, 0.95), edge=((0.36, 0.34, 0.31), 0.5), jit=0.25, moss=0.5, grime=0.6),
    'soot':   dict(scan='Plaster007', tint=(0.085, 0.078, 0.075), sat=0.6, size=1.7, bump=0.010, rough=(0.75, 0.95), edge=((0.13, 0.12, 0.11), 0.2), jit=0.15, moss=0.05, grime=0.4),
    'spoil':  dict(scan='Ground048', tint=(1.15, 1.10, 1.0), sat=0.45, size=0.8, bump=0.030, rough=(0.9, 1.0), jit=0.1, moss=0.25, grime=0.2),
    'plaster': dict(scan='Plaster007', tint=(1.0, 0.95, 0.86), sat=0.75, size=1.7, bump=0.010, rough=(0.8, 0.95), edge=((0.62, 0.58, 0.5), 0.2), jit=0.08, moss=0.12, grime=0.75),
    'tile':   dict(scan='Concrete034', tint=(0.205, 0.245, 0.30), sat=0.7, size=0.7, bump=0.006, rough=(0.42, 0.72), edge=((0.27, 0.28, 0.30), 0.5), jit=0.42, moss=0.55, grime=0.3),
    'timber': dict(scan='Wood060', tint=(0.62, 0.62, 0.60), sat=0.42, size=1.35, bump=0.010, rough=(0.6, 0.85), edge=((0.30, 0.22, 0.15), 0.5), jit=0.25, moss=0.2, grime=0.5),
    'log':    dict(scan='Wood060', tint=(1.30, 1.36, 1.36), sat=0.24, size=1.3, bump=0.016, rough=(0.75, 0.95), edge=((0.46, 0.39, 0.30), 0.4), jit=0.38, moss=0.55, grime=0.75),
    'raw':    dict(scan='Wood060', tint=(1.75, 1.85, 1.80), sat=0.36, size=1.2, bump=0.009, rough=(0.75, 0.95), edge=((0.60, 0.50, 0.36), 0.4), jit=0.30, moss=0.1, grime=0.5),
    'black':  dict(scan='Wood051', tint=(0.62, 0.64, 0.68), sat=0.6, size=1.2, bump=0.010, rough=(0.45, 0.8), edge=((0.17, 0.14, 0.12), 0.6), jit=0.30, moss=0.12, grime=0.4),
    'lacquer': dict(scan='Wood051', flat=(0.27, 0.020, 0.012), sat=1.0, size=0.8, bump=0.004, rough=(0.28, 0.55), edge=((0.20, 0.11, 0.06), 0.9), jit=0.22, moss=0.0, grime=0.5),
    'iron':   dict(scan='Metal046B', tint=(0.75, 0.70, 0.66), sat=1.0, size=0.5, bump=0.004, rough=(0.42, 0.75), metal=0.85, edge=((0.32, 0.31, 0.30), 0.8), jit=0.25, moss=0.0, grime=0.3, rust=0.5),
    'bronze': dict(scan='Metal038', flat=(0.46, 0.24, 0.055), sat=1.0, size=0.5, bump=0.003, rough=(0.28, 0.5), metal=1.0, edge=((0.75, 0.52, 0.22), 0.8), jit=0.15, moss=0.0, grime=0.35),
    'rope':   dict(scan='Rope001', tint=(0.62, 0.60, 0.58), sat=0.8, size=0.16, bump=0.006, rough=(0.9, 1.0), jit=0.25, moss=0.0, grime=0.3),
    'team':   dict(scan='Fabric030', flat=(0.52, 0.52, 0.52), sat=0.0, size=0.35, bump=0.002, rough=(0.85, 0.95), team=1.0, jit=0.05, moss=0.0, grime=0.35),
    'crest':  dict(scan='Fabric030', flat=(0.72, 0.64, 0.50), sat=1.0, size=0.35, bump=0.002, rough=(0.85, 0.95), jit=0.05, moss=0.0, grime=0.3),
    'paper':  dict(scan='Fabric030', flat=(0.78, 0.60, 0.36), sat=1.0, size=0.35, bump=0.001, rough=(0.7, 0.8), jit=0.05, moss=0.0, grime=0.2, glow=(0.85, 0.42, 0.13)),
    'clay':   dict(scan='Concrete034', tint=(0.36, 0.15, 0.08), sat=1.0, size=0.6, bump=0.005, rough=(0.6, 0.85), edge=((0.45, 0.25, 0.15), 0.5), jit=0.25, moss=0.1, grime=0.4),
    'ember':  dict(scan='Ground048', tint=(1.6, 0.5, 0.15), sat=1.0, size=0.3, bump=0.02, rough=(0.9, 1.0), jit=0.1, moss=0.0, grime=0.0, glow=(1.0, 0.30, 0.05)),
    'gravel': dict(scan='Rock030', tint=(1.3, 1.25, 1.15), sat=0.5, size=0.45, bump=0.03, rough=(0.85, 1.0), jit=0.1, moss=0.35, grime=0.3),
}


def img(scan, kind, colour=False):
    p = f'{SCAN}/{scan}/{scan}_1K-JPG_{kind}.jpg'
    if not os.path.exists(p):
        return None
    i = bpy.data.images.load(p, check_existing=True)
    i.colorspace_settings.name = 'sRGB' if colour else 'Non-Color'
    return i


class N:
    """Terse node building."""

    def __init__(self, tree):
        self.t = tree

    def new(self, kind, ins=(), **props):
        n = self.t.nodes.new(kind)
        for k, v in props.items():
            setattr(n, k, v)
        for k, v in dict(ins).items():
            self.put(n.inputs[k], v)
        return n

    def put(self, sock, v):
        if hasattr(v, 'is_output'):
            self.t.links.new(v, sock)
        else:
            sock.default_value = v

    def m(self, op, a, b=0.0, c=None, clamp=False):
        n = self.new('ShaderNodeMath', operation=op, use_clamp=clamp)
        self.put(n.inputs[0], a)
        self.put(n.inputs[1], b)
        if c is not None:
            self.put(n.inputs[2], c)
        return n.outputs[0]

    def mix(self, f, a, b, blend='MIX'):
        n = self.new('ShaderNodeMix', data_type='RGBA', blend_type=blend, clamp_factor=True)
        self.put(n.inputs[0], f)
        self.put(n.inputs[6], a if hasattr(a, 'is_output') else (*a, 1))
        self.put(n.inputs[7], b if hasattr(b, 'is_output') else (*b, 1))
        return n.outputs[2]

    def step(self, v, lo, hi):
        n = self.new('ShaderNodeMapRange', interpolation_type='SMOOTHSTEP')
        self.put(n.inputs[0], v)
        n.inputs[1].default_value, n.inputs[2].default_value = lo, hi
        return n.outputs[0]

    def noise(self, scale, detail=5, seed=0.0, co=None):
        n = self.new('ShaderNodeTexNoise', noise_dimensions='4D')
        n.inputs['Scale'].default_value, n.inputs['Detail'].default_value, n.inputs['W'].default_value = scale, detail, seed
        if co is not None:
            self.put(n.inputs['Vector'], co)
        return n.outputs['Fac'] if 'Fac' in n.outputs else n.outputs[0]


def build(key):
    s = SPEC[key]
    m = bpy.data.materials.new('SRC_' + key)
    m.use_nodes = True
    t = m.node_tree
    t.nodes.clear()
    n = N(t)
    uv = n.new('ShaderNodeUVMap', uv_map='src').outputs[0]
    geo = n.new('ShaderNodeNewGeometry')
    pos = geo.outputs['Position']
    part = n.new('ShaderNodeVertexColor', layer_name='part')
    sep = n.new('ShaderNodeSeparateColor', {0: part.outputs['Color']}).outputs
    char = part.outputs['Alpha']
    z = n.new('ShaderNodeSeparateXYZ', {0: pos}).outputs[2]
    up = n.new('ShaderNodeSeparateXYZ', {0: geo.outputs['Normal']}).outputs[2]
    tex = lambda i: n.new('ShaderNodeTexImage', {0: uv}, image=i, interpolation='Cubic')
    col = tex(img(s['scan'], 'Color', True)).outputs[0]
    if 'flat' in s:
        bw = n.new('ShaderNodeRGBToBW', {0: col}).outputs[0]
        g = n.m('ADD', n.m('MULTIPLY', n.m('SUBTRACT', bw, 0.1), 0.9), 0.95)
        col = n.mix(1.0, s['flat'], n.new('ShaderNodeCombineColor', {0: g, 1: g, 2: g}).outputs[0], 'MULTIPLY')
    else:
        col = n.new('ShaderNodeHueSaturation', {'Saturation': s['sat'], 'Color': col}).outputs[0]
        col = n.mix(1.0, col, s['tint'], 'MULTIPLY')
        t.nodes[-1].clamp_result = False
    # per part and large-scale variation
    jit = n.m('ADD', n.m('MULTIPLY', n.m('SUBTRACT', sep[0], 0.5), 2 * s['jit']), 1.0)
    big = n.m('ADD', n.m('MULTIPLY', n.m('SUBTRACT', n.noise(2.3, 6, 1.7, pos), 0.5), 0.55), 1.0)
    v = n.m('MULTIPLY', jit, big)
    hue = n.m('MULTIPLY', n.m('SUBTRACT', sep[1], 0.5), 0.14)
    col = n.mix(1.0, col, n.new('ShaderNodeCombineColor', {0: n.m('MULTIPLY', v, n.m('ADD', 1.0, hue)), 1: v, 2: n.m('MULTIPLY', v, n.m('SUBTRACT', 1.0, hue))}).outputs[0], 'MULTIPLY')
    rgh = tex(img(s['scan'], 'Roughness')).outputs[0]
    rgh = n.new('ShaderNodeMapRange', {0: rgh, 1: 0.2, 2: 0.9, 3: s['rough'][0], 4: s['rough'][1]}).outputs[0]
    metal = s.get('metal', 0.0)
    hgt = tex(img(s['scan'], 'Displacement')).outputs[0]
    fine = n.noise(26, 6, 0.3, pos)
    # plaster gone: brown daub with straw
    if key == 'plaster':
        d = tex(img('Ground048', 'Color', True)).outputs[0]
        d = n.new('ShaderNodeHueSaturation', {'Saturation': 0.75, 'Color': d}).outputs[0]
        d = n.mix(1.0, d, (1.75, 1.45, 1.05), 'MULTIPLY')
        dm = n.step(sep[2], 0.3, 0.7)
        col = n.mix(dm, col, d)
        dh = tex(img('Ground048', 'Displacement')).outputs[0]
        hgt = n.new('ShaderNodeMix', {0: dm, 2: hgt, 3: n.m('MULTIPLY', dh, 2.0)}).outputs[0]
        # rain streaks from the top and splash at the foot
        st = n.new('ShaderNodeVectorMath', {0: pos, 1: (9, 9, 0.7)}, operation='MULTIPLY').outputs[0]
        streak = n.m('MULTIPLY', n.step(n.noise(1.0, 4, 4.2, st), 0.52, 0.75), 0.5)
        col = n.mix(streak, col, (0.42, 0.37, 0.29), 'MULTIPLY')
    if s.get('rust'):
        f = n.m('MULTIPLY', n.step(n.noise(14, 8, 2.0, pos), 0.5, 0.68), s['rust'])
        col = n.mix(f, col, (0.16, 0.06, 0.025))
        metal = n.m('SUBTRACT', metal, n.m('MULTIPLY', f, 0.8), clamp=True)
        rgh = n.m('ADD', rgh, n.m('MULTIPLY', f, 0.25), clamp=True)
    # worn edges
    if 'edge' in s:
        bev = n.new('ShaderNodeBevel', samples=2)
        bev.inputs[0].default_value = 0.012
        dot = n.new('ShaderNodeVectorMath', {0: bev.outputs[0], 1: geo.outputs['Normal']}, operation='DOT_PRODUCT').outputs[1]
        e = n.step(n.m('MULTIPLY', n.m('SUBTRACT', 1.0, dot), n.m('ADD', 0.1, n.m('MULTIPLY', fine, 1.5))), 0.025, 0.12)
        col = n.mix(n.m('MULTIPLY', e, s['edge'][1]), col, s['edge'][0])
    # dirt in the hollows
    ao = n.new('ShaderNodeAmbientOcclusion', samples=14)
    ao.inputs['Distance'].default_value = 0.10
    hol = n.m('MULTIPLY', n.m('SUBTRACT', 1.0, n.step(ao.outputs['AO'], 0.25, 0.85)), 0.62)
    col = n.mix(hol, col, (0.30, 0.25, 0.19), 'MULTIPLY')
    # mud and wet at the foot, moss where it sits
    wob = n.m('MULTIPLY', n.m('SUBTRACT', n.noise(4.0, 6, 7.0, pos), 0.5), 0.9)
    low = n.m('MULTIPLY', n.m('SUBTRACT', 1.0, n.step(n.m('ADD', z, wob), -0.05, 0.55)), s['grime'])
    col = n.mix(low, col, (0.42, 0.34, 0.24), 'MULTIPLY')
    if s['moss']:
        ms = tex(img('Moss002', 'Color', True)).outputs[0]
        ms = n.mix(1.0, n.new('ShaderNodeHueSaturation', {'Saturation': 0.62, 'Color': ms}).outputs[0], (0.55, 0.50, 0.45), 'MULTIPLY')
        a = n.m('ADD', n.m('MULTIPLY', n.step(up, 0.0, 0.8), 0.35), n.m('MULTIPLY', n.m('SUBTRACT', 1.0, n.step(z, 0.1, 1.3)), 0.32))
        mk = n.step(n.m('ADD', a, n.m('MULTIPLY', n.m('SUBTRACT', n.noise(6, 8, 9.0, pos), 0.5), 1.5)), 0.52, 0.78)
        col = n.mix(n.m('MULTIPLY', mk, s['moss']), col, ms)
        rgh = n.m('ADD', rgh, n.m('MULTIPLY', mk, 0.2 * s['moss']), clamp=True)
    # burnt
    cf = n.m('MULTIPLY', char, n.m('ADD', 0.75, n.m('MULTIPLY', fine, 0.4)), clamp=True)
    col = n.mix(cf, col, (0.018, 0.016, 0.015))
    rgh = n.new('ShaderNodeMix', {0: cf, 2: rgh, 3: 0.92}).outputs[0]
    bump = n.new('ShaderNodeBump', {'Strength': 1.0, 'Distance': s['bump'], 'Height': n.m('ADD', hgt, n.m('MULTIPLY', fine, 0.25))})
    # outputs the bake switches between
    ao2 = n.new('ShaderNodeAmbientOcclusion', samples=16)
    ao2.inputs['Distance'].default_value = 0.6
    aov = n.m('ADD', 0.12, n.m('MULTIPLY', ao2.outputs['AO'], 0.95), clamp=True)
    orm = n.new('ShaderNodeCombineColor', {0: aov, 1: rgh, 2: metal}).outputs[0]
    # cloth's albedo stays near white where the side's colour goes, so the game's tint is clean
    tm = s.get('team', 0.0)
    team = n.new('ShaderNodeCombineColor', {0: tm, 1: tm, 2: tm}).outputs[0]
    emi = n.new('ShaderNodeRGB').outputs[0]
    emi.default_value = (*s.get('glow', (0, 0, 0)), 1)
    emit = n.new('ShaderNodeEmission')
    bsdf = n.new('ShaderNodeBsdfDiffuse', {'Normal': bump.outputs[0]})
    out = n.new('ShaderNodeOutputMaterial')

    def switch(what):
        for l in list(out.inputs[0].links) + list(emit.inputs[0].links):
            t.links.remove(l)
        if what == 'normal':
            t.links.new(bsdf.outputs[0], out.inputs[0])
        else:
            t.links.new({'albedo': col, 'orm': orm, 'team': team, 'emissive': emi}[what], emit.inputs[0])
            t.links.new(emit.outputs[0], out.inputs[0])
    return m, switch
