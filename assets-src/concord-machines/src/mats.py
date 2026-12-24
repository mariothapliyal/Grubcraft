"""Carrion Concord materials as Blender shader nodes: old bone, brass, green bronze, iron, cloth, leather, wood, paper...
Scans: ambientCG (CC0), fetched by fetch_scans.py into SCAN_DIR (/tmp/scan).
make(name) -> bpy material (Principled, ready to render). Coordinates come from the mesh attribute 'rco' (a VECTOR
point attribute holding the un-moved position) when use_rco=True, else object coordinates.
material['..'] sockets for baking are kept in SOCK[material.name]: color rough metal team emit cav normal."""
import bpy, glob, os
SCAN = os.environ.get('SCAN_DIR', '/tmp/scan')
SOCK = {}
IMG = {}      # 'skin': painted skin texture, read through the point attribute 'skuv'; 'tint': its colour factor


def lin(h):
    h = h.lstrip('#'); f = lambda c: c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4
    return tuple(f(int(h[i:i + 2], 16) / 255) for i in (0, 2, 4))


# base/dark: two tones mixed by large noise.  crev: colour in the cracks, crevd its strength.  edge: worn edge colour, edged strength.
# scan: set, tiles per metre, how much its light/dark shows, bump depth.  grime: (colour, amount)
D = dict(dark=None, var=6.0, vmix=.6, crev='#1a120a', crevd=.7, cdist=.012, edge=None, edged=0, scan=None, sc=4, slum=.6, bump=.4, rough=.6, rvar=.12, metal=0, team=0, emit=None, es=1.0,
         grain=False, tone=0, grime=None, streak=0, fine=0, finesc=250, aniso=None)
SPEC = {
    'bone': dict(base='#cbb98f', dark='#8f7647', var=9, vmix=.75, crev='#2c1c0d', crevd=.95, cdist=.016, edge='#e6dcbd', edged=.55, scan='Ivory002A', sc=7, slum=.8, bump=.25, rough=.62, grime=('#4b3a20', .5), fine=.35, finesc=160),
    'bone_dark': dict(base='#a28c60', dark='#5e4a2a', var=8, vmix=.8, crev='#1d120a', crevd=1, cdist=.02, edge='#cfc09a', edged=.5, scan='Ivory002A', sc=7, slum=.8, bump=.3, rough=.7, grime=('#33280f', .6), fine=.45, finesc=140),
    'teeth': dict(base='#cdb98a', dark='#8e713e', var=60, vmix=.7, crev='#2a1809', crevd=1, cdist=.006, scan=None, rough=.35, bump=.1),
    'brass': dict(base='#a5803d', dark='#5f4a22', var=9, vmix=.7, crev='#1f1a10', crevd=.9, cdist=.012, edge='#e0bf74', edged=.75, scan='Metal007', sc=3, slum=1.2, bump=.15, rough=.38, rvar=.28, metal=1, grime=('#2f3a2a', .35), fine=.12),
    'verdigris': dict(base='#4a8f7c', dark='#2c5a4a', var=11, vmix=.8, crev='#0f1c17', crevd=.85, cdist=.014, edge='#b08a4a', edged=.95, scan='Metal017', sc=3, slum=1.3, bump=.5, rough=.55, rvar=.25, metal=.5, grime=('#6b5526', .38), fine=.2),
    'iron': dict(base='#5b5a58', dark='#33302d', var=12, vmix=.7, crev='#1a100a', crevd=.9, edge='#a5a5a2', edged=.8, scan='Metal032', sc=3, slum=.8, bump=.2, rough=.45, rvar=.25, metal=1, grime=('#55301a', .5), fine=.15),
    'blackiron': dict(base='#2b2b2d', dark='#17171a', var=10, vmix=.7, crev='#0b0806', crevd=.9, edge='#7c7b78', edged=.75, scan='Metal032', sc=3, slum=.8, bump=.2, rough=.42, rvar=.25, metal=.95, grime=('#3a2416', .4), fine=.2),
    'steel': dict(base='#a3a5a6', dark='#6a6a68', var=14, vmix=.6, crev='#2a1f16', crevd=.8, edge='#dcdedf', edged=.6, scan='Metal032', sc=4, slum=.7, bump=.12, rough=.3, rvar=.25, metal=1, grime=('#5b3c22', .3)),
    'rust': dict(base='#6a3f24', dark='#2f1b10', var=16, vmix=.8, crev='#120a06', crevd=.9, edge='#8b7a6a', edged=.4, scan='Rust004', sc=4, slum=1.2, bump=.7, rough=.8, metal=.35),
    'team': dict(base='#d6d6d6', dark='#a9a9a9', var=7, vmix=.7, crev='#3c3a38', crevd=.75, cdist=.03, edge='#f2f2f2', edged=.35, scan='Fabric045', sc=5, slum=1.0, bump=.7, rough=.86, team=1, grime=('#5a4d3a', .75), streak=.7),
    'wool': dict(base='#232228', dark='#131216', var=6, vmix=.8, crev='#050506', crevd=.8, cdist=.03, edge='#4a474a', edged=.45, scan='Fabric030', sc=5, slum=1.2, bump=.7, rough=.92, grime=('#3f362a', .35), streak=.4),
    'wool_grey': dict(base='#5a5650', dark='#36332f', var=6, vmix=.8, crev='#0e0c0b', crevd=.8, cdist=.03, edge='#8a857b', edged=.4, scan='Fabric045', sc=5, slum=1.2, bump=.8, rough=.92, grime=('#2f2619', .5), streak=.5),
    'wool_brown': dict(base='#5d452d', dark='#35261a', var=6, vmix=.8, crev='#0e0906', crevd=.8, cdist=.03, edge='#8a7050', edged=.4, scan='Fabric045', sc=5, slum=1.2, bump=.8, rough=.92, grime=('#241a10', .5), streak=.5),
    'red': dict(base='#7d1d1b', dark='#430d0d', var=8, vmix=.8, crev='#120303', crevd=.8, cdist=.02, edge='#b2463a', edged=.4, scan='Fabric030', sc=6, slum=1.0, bump=.4, rough=.8, grime=('#2b1a10', .3)),
    'velvet': dict(base='#17151a', dark='#0a090c', var=8, vmix=.8, crev='#020202', crevd=.7, cdist=.03, edge='#3d383f', edged=.55, scan='Fabric030', sc=8, slum=.8, bump=.3, rough=.8),
    'linen': dict(base='#cfc4a8', dark='#9b8c6a', var=7, vmix=.8, crev='#3f321f', crevd=.75, cdist=.02, edge='#e7dfc9', edged=.4, scan='Fabric045', sc=7, slum=1.1, bump=.6, rough=.9, grime=('#6b5837', .5), streak=.3),
    'fur': dict(base='#7b6a55', dark='#3f3327', var=40, vmix=.9, crev='#120d08', crevd=.9, cdist=.02, edge='#b9a88d', edged=.6, scan=None, bump=1.0, rough=.95, fine=1.0, finesc=120),
    'leather': dict(base='#4b2f1d', dark='#2a180e', var=12, vmix=.8, crev='#0b0603', crevd=.85, edge='#8a6442', edged=.7, scan='Leather030', sc=5, slum=1.3, bump=.6, rough=.55, rvar=.2, grime=('#2f2416', .4)),
    'leather_dark': dict(base='#241912', dark='#120c08', var=12, vmix=.8, crev='#050302', crevd=.85, edge='#5d4734', edged=.7, scan='Leather030', sc=5, slum=1.3, bump=.6, rough=.5, rvar=.2, grime=('#3a2d1c', .4)),
    'wood': dict(base='#6e4f32', dark='#432c19', var=10, vmix=.6, crev='#0d0704', crevd=.85, edge='#93714a', edged=.6, scan='Wood060', sc=3, slum=1.0, bump=.35, rough=.6, grime=('#1f160c', .4)),
    'wood_dark': dict(base='#2e1f15', dark='#190f09', var=10, vmix=.7, crev='#060302', crevd=.85, edge='#6a4c32', edged=.65, scan='Wood060', sc=3, slum=1.3, bump=.7, rough=.55, grime=('#2f2618', .4)),
    'paper': dict(base='#cbb685', dark='#94794a', var=25, vmix=.7, crev='#4a351a', crevd=.7, edge='#7a5c30', edged=.7, scan='Paper001', sc=4, slum=.8, bump=.2, rough=.85, grime=('#6a4c25', .4)),
    'ink': dict(base='#1d1712', rough=.8, crevd=0), 'wax': dict(base='#7a1512', dark='#4e0b0a', var=30, crev='#1c0303', crevd=.7, rough=.32, edge='#b5493d', edged=.4),
    'face': dict(base='#c08f70', img=True, crev='#4c2417', crevd=.35, cdist=.008, scan=None, rough=.55, bump=.2, fine=.25, finesc=350, grime=('#5a4532', .2)),
    'skin': dict(base='#bd8d6d', dark='#96634a', var=14, vmix=.6, crev='#4c2417', crevd=.6, cdist=.012, scan=None, rough=.55, bump=.25, fine=.3, finesc=300, grime=('#5a4532', .25)),
    'skin_pale': dict(base='#c4b19d', dark='#95806f', var=14, vmix=.6, crev='#3f2a24', crevd=.7, cdist=.012, scan=None, rough=.55, bump=.25, fine=.3, finesc=300, grime=('#5f5747', .3)),
    'flesh': dict(base='#84957b', dark='#54614c', var=5, vmix=.9, crev='#231d15', crevd=.85, cdist=.02, edge='#aab69c', edged=.35, scan='Leather030', sc=2.5, slum=1.0, bump=.7, rough=.55, rvar=.2, grime=('#5b3f35', .45), fine=.3, finesc=90),
    'flesh2': dict(base='#93886f', dark='#665a46', var=5, vmix=.9, crev='#231a12', crevd=.85, cdist=.02, edge='#b8ac90', edged=.35, scan='Leather030', sc=2.5, slum=1.0, bump=.7, rough=.55, rvar=.2, grime=('#5b3a30', .5), fine=.3, finesc=90),
    'hair': dict(base='#2a211a', dark='#120d0a', var=60, vmix=.8, crev='#040302', crevd=.8, edge='#5d4c3c', edged=.4, rough=.6, bump=.8, fine=1, finesc=220), 'hair_grey': dict(base='#a9a294', dark='#625b50', var=60, vmix=.8, crev='#1a1612', crevd=.8, edge='#dcd6c8', edged=.4, rough=.6, bump=.8, fine=1, finesc=220),
    'stone': dict(base='#8b877b', dark='#57534a', var=3, vmix=.8, crev='#1b1812', crevd=.9, cdist=.04, edge='#b9b4a5', edged=.55, scan='Rock035', sc=1.0, slum=1.2, bump=.6, rough=.85, grime=('#3a3a28', .6), streak=.6, fine=.4, finesc=60),
    'marble': dict(base='#aaa699', dark='#77736a', var=2.5, vmix=.8, crev='#1d1a14', crevd=.9, cdist=.04, edge='#d3cfc1', edged=.5, scan='Rock035', sc=.8, slum=.6, bump=.25, rough=.6, rvar=.2, grime=('#43432f', .55), streak=.8, fine=.2, finesc=60),
    'slate': dict(base='#3c3f43', dark='#25272a', var=6, vmix=.9, crev='#08090a', crevd=.9, cdist=.03, edge='#6c7074', edged=.6, scan='Rock035', sc=1.5, slum=1.2, bump=.7, rough=.7, grime=('#3f4630', .4), streak=.4),
    'void': dict(base='#050506', rough=1, crevd=0), 'eye': dict(base='#d8d2c4', rough=.15, crevd=.3), 'iris': dict(base='#2a1c12', rough=.1, crevd=0),
    'mint': dict(base='#c8f2dc', rough=.4, crevd=0, emit='#a5f0c8', es=1.0), 'mint_dim': dict(base='#86b9a0', rough=.6, crevd=0, emit='#4f9c78', es=.45), 'amber': dict(base='#ffcf80', rough=.3, crevd=0, emit='#ffb347', es=1.0),
    'ghost': dict(base='#5f7d6d', dark='#2c4037', var=5, vmix=.9, crev='#0a120e', crevd=.85, cdist=.04, edge='#a9d3bb', edged=.6, scan='Fabric045', sc=4, slum=1.3, bump=.8, rough=.95, emit='#2f6b4e', es=.10, streak=.6),
}


def make(name, use_rco=True, **over):
    key = 'CC_' + name + ('_r' if use_rco else '')
    if key in bpy.data.materials and key in SOCK and not over: return bpy.data.materials[key]
    p = dict(D); p.update(SPEC[name]); p.update(over)
    m = bpy.data.materials.new(key); m.use_nodes = True; nt = m.node_tree; N, L = nt.nodes, nt.links; N.clear()
    def n(t, **k):
        x = N.new('ShaderNode' + t)
        for a, b in k.items(): setattr(x, a, b)
        return x
    def val(s, v): s.default_value = (*v, 1) if isinstance(v, tuple) and len(v) == 3 and s.type == 'RGBA' else v
    def con(a, s): L.new(a, s) if hasattr(a, 'links') else val(s, a)
    def mix(f, a, b, mode='MIX'):
        x = n('Mix', data_type='RGBA', blend_type=mode); con(f, x.inputs[0]); con(a, x.inputs[6]); con(b, x.inputs[7]); return x.outputs[2]
    def math(op, a, b=0.0, c=None, clamp=False):
        x = n('Math', operation=op, use_clamp=clamp); con(a, x.inputs[0]); con(b, x.inputs[1])
        if c is not None: con(c, x.inputs[2])
        return x.outputs[0]
    def rng(v, a, b, c=0.0, d=1.0):
        x = n('MapRange'); con(v, x.inputs[0])
        for i, q in enumerate((a, b, c, d)): x.inputs[i + 1].default_value = q
        return x.outputs[0]
    co = n('Attribute', attribute_name='rco').outputs['Vector'] if use_rco else n('TexCoord').outputs['Object']
    def noise(sc, det=4, off=0.0, ro=.55):
        mp = n('Mapping'); L.new(co, mp.inputs[0]); mp.inputs['Location'].default_value = (off, off * .7, off * 1.3)
        x = n('TexNoise'); L.new(mp.outputs[0], x.inputs['Vector']); x.inputs['Scale'].default_value = sc; x.inputs['Detail'].default_value = det; x.inputs['Roughness'].default_value = ro
        return x.outputs[0]
    col = lin(p['base'])
    if p['dark']: col = mix(math('MULTIPLY', rng(noise(p['var'], 5), .38, .66), p['vmix']), lin(p['base']), lin(p['dark']))
    if p.get('img'):
        at = n('Attribute', attribute_name='skuv'); im = n('TexImage'); im.image = bpy.data.images.load(IMG['skin'], check_existing=True); L.new(at.outputs['Vector'], im.inputs[0]); col = im.outputs[0]
        if IMG.get('tint'): col = mix(1.0, col, IMG['tint'], 'MULTIPLY')
    height = None
    if p['scan']:
        d = glob.glob(f"{SCAN}/{p['scan']}/*_Color.jpg")
        mp = n('Mapping'); L.new(n('Attribute', attribute_name='gco').outputs['Vector'] if p['grain'] else co, mp.inputs[0]); mp.inputs['Scale'].default_value = ((p['sc'],) * 3 if not p['grain'] else (p['sc'], p['sc'], 0))
        def img(kind):
            f = glob.glob(f"{SCAN}/{p['scan']}/*_{kind}.jpg")
            x = n('TexImage', projection='FLAT') if p['grain'] else n('TexImage', projection='BOX', projection_blend=.25); x.image = bpy.data.images.load(f[0], check_existing=True)
            if kind != 'Color': x.image.colorspace_settings.name = 'Non-Color'
            L.new(mp.outputs[0], x.inputs[0]); return x.outputs[0]
        if d:
            bw = n('RGBToBW'); L.new(img('Color'), bw.inputs[0])
            im = bpy.data.images.load(d[0], check_existing=True); import numpy as np
            a = np.empty(im.size[0] * im.size[1] * 4, 'f4'); im.pixels.foreach_get(a); a = a.reshape(-1, 4)[::97, :3]; a = np.where(a <= .04045, a / 12.92, ((a + .055) / 1.055) ** 2.4)
            mean = float((a @ [.2126, .7152, .0722]).mean())
            r = math('DIVIDE', bw.outputs[0], max(mean, 1e-3)); k = math('ADD', math('MULTIPLY', math('SUBTRACT', r, 1.0), p['slum']), 1.0); k = math('MINIMUM', math('MAXIMUM', k, .25), 1.7)
            cmb = n('CombineColor'); [L.new(k, cmb.inputs[i]) for i in range(3)]; col = mix(1.0, col, cmb.outputs[0], 'MULTIPLY')
        height = img('Displacement')
    if p['tone']:
        sp = n('SeparateXYZ'); L.new(n('Attribute', attribute_name='gco').outputs['Vector'], sp.inputs[0]); k = rng(sp.outputs[2], 0, 1, 1 - p['tone'], 1 + p['tone']); cmb = n('CombineColor'); [L.new(k, cmb.inputs[i]) for i in range(3)]; col = mix(1.0, col, cmb.outputs[0], 'MULTIPLY')
    gn = None
    if p['grime']:
        gn = rng(noise(3.1, 6, 7.3, .65), .45, .68); col = mix(math('MULTIPLY', gn, p['grime'][1]), col, lin(p['grime'][0]))
    if p['streak']:
        mp = n('Mapping'); L.new(co, mp.inputs[0]); mp.inputs['Scale'].default_value = (22, 22, 1.6)
        x = n('TexNoise'); L.new(mp.outputs[0], x.inputs['Vector']); x.inputs['Scale'].default_value = 1; x.inputs['Detail'].default_value = 4
        col = mix(math('MULTIPLY', rng(x.outputs[0], .5, .72), p['streak'] * .5), col, lin(p['crev']))
    cav = 1.0
    if p['crevd']:
        ao = n('AmbientOcclusion', samples=8, only_local=True); ao.inputs['Distance'].default_value = p['cdist']; cav = ao.outputs[1]
        f = math('MULTIPLY', rng(cav, .92, .45), p['crevd']); col = mix(f, col, lin(p['crev']))
    if p['edge']:
        ao = n('AmbientOcclusion', samples=8, inside=True, only_local=True); ao.inputs['Distance'].default_value = p.get('edist', min(.0022, p['cdist'] * .5) if p['metal'] else p['cdist'] * .5)
        e = math('MULTIPLY', rng(ao.outputs[1], .80, .45), rng(noise(24, 4, 3.3), .36, .58), clamp=True); col = mix(math('MULTIPLY', e, p['edged']), col, lin(p['edge']))
    rough = math('ADD', p['rough'], math('MULTIPLY', math('SUBTRACT', noise(17, 5, 11.0), .5), p['rvar'] * 2.2), clamp=True)
    if p['metal'] and gn: rough = math('ADD', rough, math('MULTIPLY', gn, .2), clamp=True)
    nor = None
    def bump(h, dist, strength, prev):
        b = n('Bump'); b.inputs['Strength'].default_value = strength; b.inputs['Distance'].default_value = dist; L.new(h, b.inputs['Height'])
        if prev: L.new(prev, b.inputs['Normal'])
        return b.outputs[0]
    if height: nor = bump(height, .0035, min(1, p['bump']), None)
    if p['fine']: nor = bump(noise(p['finesc'], 3, 1.7), .002, p['fine'], nor)
    if p['dark']: nor = bump(noise(45, 4, 5.5), .003, .25 * min(1, p['bump'] * 1.5), nor)
    emit = tuple(c * p['es'] for c in lin(p['emit'])) if p['emit'] else (0.0, 0.0, 0.0)
    b = n('BsdfPrincipled'); con(col, b.inputs['Base Color']); con(rough, b.inputs['Roughness']); con(float(p['metal']), b.inputs['Metallic'])
    if nor: L.new(nor, b.inputs['Normal'])
    if p['emit']: con(emit, b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 2.2
    o = n('OutputMaterial'); L.new(b.outputs[0], o.inputs[0])
    cmb = n('CombineColor'); con(rough, cmb.inputs[0]); con(float(p['metal']), cmb.inputs[1]); con(cav, cmb.inputs[2])
    em = n('Emission'); im = n('TexImage'); im.name = 'BAKE'
    SOCK[key] = dict(color=col, rmc=cmb.outputs[0], team=(math('SUBTRACT', 1.0, math('MULTIPLY', gn, .6)) if p['team'] and gn else float(p['team'])), emit=emit, bsdf=b.outputs[0], em=em, out=o, nt=nt)
    return m


def show(kind):
    """switch every material: 'bsdf', or color / rmc / team / emit through an emission shader"""
    for s in SOCK.values():
        L = s['nt'].links
        if kind == 'bsdf': L.new(s['bsdf'], s['out'].inputs[0]); continue
        for l in list(s['em'].inputs[0].links): L.remove(l)
        v = s[kind]
        if hasattr(v, 'links'): L.new(v, s['em'].inputs[0])
        else: s['em'].inputs[0].default_value = (v, v, v, 1) if isinstance(v, float) else (*v, 1)
        L.new(s['em'].outputs[0], s['out'].inputs[0])
