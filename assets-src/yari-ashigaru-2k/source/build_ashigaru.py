"""Yari Ashigaru test model: Quaternius Farmer body (CC0) + armour, hat, banner and spear built here.

Run: bvenv/bin/python build_ashigaru.py -- <out_dir>
Writes ashigaru.blend. Gear is modelled around the rest (T) pose; cloth and armour take
their bone weights from the body, rigid parts are parented to bones.
"""
import bpy, bmesh, math, os, sys
from mathutils import Vector, Matrix
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import stage as st

OUT = sys.argv[sys.argv.index('--') + 1] if '--' in sys.argv else os.path.dirname(os.path.abspath(__file__))
SRC = "/mnt/project-files/assets-src/quaternius/ultimate-modular-men/Individual Characters/glTF/Farmer.gltf"
TEAM = (0.012, 0.06, 0.75)
HEAD_S = 0.80
def head_xf(p):   # MakeHuman metres (Z up, feet at 0) -> rig space
    return Vector((0.92 * HEAD_S * p[0], -0.043 + HEAD_S * (p[1] + 0.0161), 1.60 + HEAD_S * (p[2] - 1.545)))
EYE_C = head_xf((0.0308, -0.1245, 1.5452))     # left eye centre (+X); the right eye mirrors it
EYE_R = 0.0099


bpy.ops.wm.read_factory_settings(use_empty=True)
arm = st.import_char(SRC)
arm.name = 'Ashigaru_Rig'
arm.data.pose_position = 'REST'
body = bpy.data.objects['Farmer_Body']; head = bpy.data.objects['Farmer_Head']
pants = bpy.data.objects['Farmer_Pants']; feet = bpy.data.objects['Farmer_Feet']
col = bpy.context.scene.collection

# ---------------------------------------------------------------- materials
# Real surfaces: Poly Haven CC0 photoscans (2K), box-projected in rest-pose world metres, so the bake onto the
# atlas needs no UVs on the high-poly parts. Fetch them with fetch_textures.py (see README).
TEXDIR = os.environ.get('GC_TEXDIR', '/home/user/tex')
_IMG = {}
def timg(name, color=False):
    key = (name, color)
    if key not in _IMG:
        im = bpy.data.images.load(os.path.join(TEXDIR, name)); im.colorspace_settings.name = 'sRGB' if color else 'Non-Color'
        _IMG[key] = im
    return _IMG[key]

def _val(nt, v, x=0, y=0):
    n = nt.nodes.new('ShaderNodeValue'); n.outputs[0].default_value = v; return n.outputs[0]

def tex_node(nt, tex, kind, mapping_out, color=False):
    n = nt.nodes.new('ShaderNodeTexImage'); n.image = timg(f'{tex}_{kind}.jpg', color)
    n.projection = 'BOX'; n.projection_blend = 0.3; n.interpolation = 'Cubic'
    nt.links.new(mapping_out, n.inputs['Vector'])
    return n

def coords(nt, tile, rot=0.0):
    tc = nt.nodes.new('ShaderNodeTexCoord'); mp = nt.nodes.new('ShaderNodeMapping')
    mp.inputs['Scale'].default_value = (1 / tile,) * 3
    mp.inputs['Rotation'].default_value = (0, 0, rot)
    nt.links.new(tc.outputs['Object'], mp.inputs['Vector'])
    return mp.outputs['Vector']

def mix_rgb(nt, a, b, fac, blend='MIX'):
    n = nt.nodes.new('ShaderNodeMix'); n.data_type = 'RGBA'; n.blend_type = blend
    if isinstance(fac, (int, float)): n.inputs[0].default_value = fac
    else: nt.links.new(fac, n.inputs[0])
    for idx, v in ((6, a), (7, b)):
        if isinstance(v, tuple): n.inputs[idx].default_value = (*v[:3], 1)
        else: nt.links.new(v, n.inputs[idx])
    return n.outputs[2]

def mix_f(nt, a, b, fac):
    n = nt.nodes.new('ShaderNodeMix'); n.data_type = 'FLOAT'
    if isinstance(fac, (int, float)): n.inputs[0].default_value = fac
    else: nt.links.new(fac, n.inputs[0])
    for idx, v in ((2, a), (3, b)):
        if isinstance(v, (int, float)): n.inputs[idx].default_value = v
        else: nt.links.new(v, n.inputs[idx])
    return n.outputs[0]

def maprange(nt, x, fmin, fmax, tmin=0.0, tmax=1.0, clamp=True):
    n = nt.nodes.new('ShaderNodeMapRange'); n.clamp = clamp
    nt.links.new(x, n.inputs['Value'])
    for k, v in (('From Min', fmin), ('From Max', fmax), ('To Min', tmin), ('To Max', tmax)): n.inputs[k].default_value = v
    return n.outputs['Result']

def math_(nt, op, a, b=None, clamp=False):
    n = nt.nodes.new('ShaderNodeMath'); n.operation = op; n.use_clamp = clamp
    for i, v in enumerate((a, b)):
        if v is None: continue
        if isinstance(v, (int, float)): n.inputs[i].default_value = v
        else: nt.links.new(v, n.inputs[i])
    return n.outputs[0]

def bump(nt, height, strength, dist, normal=None):
    bp = nt.nodes.new('ShaderNodeBump'); bp.inputs['Strength'].default_value = strength; bp.inputs['Distance'].default_value = dist
    nt.links.new(height, bp.inputs['Height'])
    if normal is not None: nt.links.new(normal, bp.inputs['Normal'])
    return bp.outputs['Normal']

def nmap(nt, mapping, tex, strength):
    t = tex_node(nt, tex, 'nor_gl', mapping)
    nm = nt.nodes.new('ShaderNodeNormalMap'); nm.inputs['Strength'].default_value = strength
    nt.links.new(t.outputs['Color'], nm.inputs['Color'])
    return nm.outputs['Normal']

def noise(nt, scale, detail=6, rough=0.55, vec=None):
    tc = nt.nodes.new('ShaderNodeTexCoord'); n = nt.nodes.new('ShaderNodeTexNoise')
    n.inputs['Scale'].default_value = scale; n.inputs['Detail'].default_value = detail; n.inputs['Roughness'].default_value = rough
    nt.links.new(vec or tc.outputs['Object'], n.inputs['Vector'])
    return n.outputs['Fac']


def grime_col(nt, col, k):
    """Mid-scale variation that survives at game distance: patchy fading, dirt toward the ground, dark creases and gaps."""
    tc = nt.nodes.new('ShaderNodeTexCoord'); sp = nt.nodes.new('ShaderNodeSeparateXYZ'); nt.links.new(tc.outputs['Object'], sp.inputs[0])
    patch = maprange(nt, noise(nt, 7, 4, 0.6), 0.3, 0.7, 1.0 + 0.45 * k, 1.0 - 0.45 * k)
    col = mix_rgb(nt, col, (patch,) * 3 if False else col, 0.0)
    v = nt.nodes.new('ShaderNodeMix'); v.data_type = 'RGBA'; v.blend_type = 'MULTIPLY'; v.inputs[0].default_value = 1.0
    nt.links.new(col, v.inputs[6])
    comb = nt.nodes.new('ShaderNodeCombineColor')
    for i in range(3): nt.links.new(patch, comb.inputs[i])
    nt.links.new(comb.outputs[0], v.inputs[7]); col = v.outputs[2]
    dirt = maprange(nt, sp.outputs[2], 0.9, 0.0, 0.0, 0.55 * k)
    col = mix_rgb(nt, col, (0.10, 0.07, 0.05), math_(nt, 'MULTIPLY', dirt, maprange(nt, noise(nt, 20, 3, 0.5), 0.3, 0.7, 0.4, 1.0)))
    ao = nt.nodes.new('ShaderNodeAmbientOcclusion'); ao.inputs['Distance'].default_value = 0.04; ao.samples = 8
    nt.links.new(col, ao.inputs['Color'])
    return mix_rgb(nt, col, ao.outputs['Color'], 0.8 * k)

def pbr(name, tex, tile, tint=(1, 1, 1), tint_amt=1.0, rough=(0.0, 1.0), nstrength=1.0, metal=0.0, coat=0.0, sheen=0.0,
        sheen_rough=0.5, ao_amt=0.6, aniso=0.0, extra_bump=None, albedo_gain=1.0, grime=0.0):
    """A material driven by a Poly Haven set: Diffuse (x tint), Rough remapped to `rough`, nor_gl, AO folded into the colour."""
    m = bpy.data.materials.new(name); m.use_nodes = True
    nt = m.node_tree; b = nt.nodes['Principled BSDF']
    mp = coords(nt, tile)
    d = tex_node(nt, tex, 'Diffuse', mp, color=True)
    col = d.outputs['Color']
    if tint != (1, 1, 1) and tint is not None:
        col = mix_rgb(nt, col, tint, tint_amt, 'MULTIPLY')
    if albedo_gain != 1.0:
        col = mix_rgb(nt, col, (albedo_gain,) * 3, 1.0, 'MULTIPLY')
    if ao_amt > 0 and os.path.exists(os.path.join(TEXDIR, f'{tex}_AO.jpg')):
        ao = tex_node(nt, tex, 'AO', mp)
        col = mix_rgb(nt, col, ao.outputs['Color'], ao_amt, 'MULTIPLY')
    if grime > 0:
        col = grime_col(nt, col, grime)
    nt.links.new(col, b.inputs['Base Color'])
    r = tex_node(nt, tex, 'Rough', mp)
    nt.links.new(maprange(nt, _sep_r(nt, r), 0.0, 1.0, rough[0], rough[1]), b.inputs['Roughness'])
    nrm = nmap(nt, mp, tex, nstrength)
    if extra_bump is not None:
        nrm = bump(nt, extra_bump[0], extra_bump[1], extra_bump[2], nrm)
    nt.links.new(nrm, b.inputs['Normal'])
    b.inputs['Metallic'].default_value = metal; b.inputs['Coat Weight'].default_value = coat
    b.inputs['Sheen Weight'].default_value = sheen; b.inputs['Sheen Roughness'].default_value = sheen_rough
    return m

def _sep_r(nt, tex_node_):
    s = nt.nodes.new('ShaderNodeSeparateColor'); nt.links.new(tex_node_.outputs['Color'], s.inputs['Color']); return s.outputs['Red']

def wear_mask(nt, radius=0.0022, amount=7.0, breakup=0.5):
    """0 on flat lacquer, 1 on bevelled edges and in scuffs: the Bevel node's normal against the true normal."""
    bv = nt.nodes.new('ShaderNodeBevel'); bv.samples = 8; bv.inputs['Radius'].default_value = radius
    gn = nt.nodes.new('ShaderNodeNewGeometry')
    dt = nt.nodes.new('ShaderNodeVectorMath'); dt.operation = 'DOT_PRODUCT'
    nt.links.new(bv.outputs['Normal'], dt.inputs[0]); nt.links.new(gn.outputs['Normal'], dt.inputs[1])
    edge = math_(nt, 'MULTIPLY', math_(nt, 'SUBTRACT', 1.0, dt.outputs['Value']), amount * 8)
    nz = noise(nt, 140, 5, 0.6)
    scuff = maprange(nt, noise(nt, 18, 3, 0.5), 0.55, 0.66)
    w = math_(nt, 'ADD', math_(nt, 'MULTIPLY', edge, maprange(nt, nz, 0.25, 0.65, 0.35, 1.2)), math_(nt, 'MULTIPLY', scuff, 0.55))
    return maprange(nt, w, 0.55, 0.85)

def lacquer(name, base, kozane=None, rough=0.2, worn=True, grain=0.12, gloss_var=0.5):
    """Urushi lacquer over a cherry grain, edge-worn to bare iron (rusty_metal_02). kozane = columns round the figure."""
    m = bpy.data.materials.new(name); m.use_nodes = True
    nt = m.node_tree; b = nt.nodes['Principled BSDF']
    mp = coords(nt, 0.35)
    mp_r = coords(nt, 0.30)
    wood_r = _sep_r(nt, tex_node(nt, 'lacquered_cherry_wood', 'Rough', mp))
    # lacquer colour: nearly black with a faint warm depth and gentle blotching
    blot = noise(nt, 6, 3, 0.5)
    lac_col = mix_rgb(nt, base, tuple(min(1, c * 1.9 + 0.004) for c in base), maprange(nt, blot, 0.4, 0.7, 0, 0.5))
    lac_rough = mix_f(nt, rough * 0.8, rough * 1.5, maprange(nt, wood_r, 0.1, 0.9))
    nrm_l = nmap(nt, mp, 'lacquered_cherry_wood', grain)
    if kozane:
        # vertical grooves between the small plates (kozane): columns by angle about the body axis
        tc = nt.nodes.new('ShaderNodeTexCoord'); sp = nt.nodes.new('ShaderNodeSeparateXYZ')
        nt.links.new(tc.outputs['Object'], sp.inputs[0])
        ang = math_(nt, 'ARCTAN2', sp.outputs['X'], math_(nt, 'ADD', sp.outputs['Y'], 0.065))
        col_ridge = math_(nt, 'POWER', math_(nt, 'ABSOLUTE', math_(nt, 'SINE', math_(nt, 'MULTIPLY', ang, kozane / 2.0))), 0.3)
        # lacing holes: two dots per plate
        h = bump(nt, col_ridge, 0.9, 0.0035, nrm_l)
        nrm_l = h
        groove = math_(nt, 'SUBTRACT', 1.0, col_ridge)
    ao_ = nt.nodes.new('ShaderNodeAmbientOcclusion'); ao_.inputs['Distance'].default_value = 0.03; ao_.samples = 8
    lac_col = mix_rgb(nt, lac_col, (0.0, 0.0, 0.0), math_(nt, 'MULTIPLY', math_(nt, 'SUBTRACT', 1.0, ao_.outputs['AO']), 0.45))
    lac_col = mix_rgb(nt, lac_col, tuple(min(1, c * 1.6 + 0.004) for c in base), maprange(nt, noise(nt, 3.5, 3, 0.5), 0.45, 0.65, 0.0, 0.5))
    if worn:
        w = wear_mask(nt)
        rust_mp = coords(nt, 0.18)
        rd = tex_node(nt, 'rusty_metal_02', 'Diffuse', rust_mp, color=True).outputs['Color']
        rr = _sep_r(nt, tex_node(nt, 'rusty_metal_02', 'Rough', rust_mp))
        col = mix_rgb(nt, lac_col, rd, w)
        nt.links.new(col, b.inputs['Base Color'])
        nt.links.new(mix_f(nt, lac_rough, rr, w), b.inputs['Roughness'])
        nt.links.new(math_(nt, 'MULTIPLY', w, 0.85), b.inputs['Metallic'])
        nt.links.new(math_(nt, 'MULTIPLY', math_(nt, 'SUBTRACT', 1.0, w), 0.2), b.inputs['Coat Weight'])
        nt.links.new(nrm_l, b.inputs['Normal'])
    else:
        nt.links.new(lac_col, b.inputs['Base Color'])
        nt.links.new(lac_rough, b.inputs['Roughness'])
        b.inputs['Coat Weight'].default_value = 0.2
        nt.links.new(nrm_l, b.inputs['Normal'])
    b.inputs['Coat Roughness'].default_value = 0.5
    return m

def metal_mat(name, tint, rough_gain=1.0, nstrength=0.6, rust=0.0):
    m = pbr(name, 'rusty_metal_02', 0.2, tint=tint, nstrength=nstrength, rough=(0.25 * rough_gain, 0.75 * rough_gain), metal=1.0, ao_amt=0.4)
    return m

def mat(name, base, rough=0.5, metal=0.0, coat=0.0, sheen=0.0, emit=None, emit_strength=0.0, bump_=None):
    m = bpy.data.materials.new(name); m.use_nodes = True
    nt = m.node_tree; b = nt.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value = (*base, 1)
    b.inputs['Roughness'].default_value = rough
    b.inputs['Metallic'].default_value = metal
    b.inputs['Coat Weight'].default_value = coat
    b.inputs['Sheen Weight'].default_value = sheen
    if emit:
        b.inputs['Emission Color'].default_value = (*emit, 1)
        b.inputs['Emission Strength'].default_value = emit_strength
    return m

M = {
    'lacquer': lacquer('BlackLacquer', (0.022, 0.024, 0.034), kozane=None, rough=0.7),
    'lacquer_do': lacquer('BlackLacquerDo', (0.024, 0.026, 0.037), kozane=46, rough=0.7),
    'lacquer_kusa': lacquer('BlackLacquerKusa', (0.024, 0.026, 0.037), kozane=60, rough=0.7),
    'gold': pbr('GoldLeaf', 'rusty_metal_02', 0.12, tint=(1.0, 0.62, 0.2), tint_amt=1.0, rough=(0.2, 0.5), nstrength=0.35, metal=1.0, ao_amt=0.0, albedo_gain=1.9),
    'iron': pbr('Iron', 'rusty_metal_02', 0.2, tint=(0.75, 0.72, 0.7), nstrength=0.9, rough=(0.3, 0.5), metal=1.0, ao_amt=0.5),
    'steel': mat('Blade', (0.72, 0.74, 0.78), 0.2, metal=1.0),
    'indigo': pbr('IndigoCotton', 'denim_fabric', 0.16, tint=(0.66, 0.56, 0.66), nstrength=1.0, rough=(0.82, 0.95), sheen=0.3, ao_amt=0.4, albedo_gain=1.0, grime=0.6),
    'indigo_dark': pbr('IndigoDark', 'denim_fabric', 0.16, tint=(0.55, 0.5, 0.6), nstrength=1.0, rough=(0.82, 0.95), sheen=0.25, ao_amt=0.4, albedo_gain=1.0, grime=0.6),
    'cream': pbr('RiceCream', 'rough_linen', 0.2, tint=(1.35, 0.82, 0.40), nstrength=1.0, rough=(0.82, 0.95), sheen=0.3, ao_amt=0.3, albedo_gain=1.0, grime=0.5),
    'team': pbr('TeamSilk', 'rough_linen', 0.14, tint=(1, 1, 1), nstrength=0.9, rough=(0.6, 0.85), sheen=0.4, ao_amt=0.3),
    'straw': pbr('Straw', 'hessian_230', 0.14, tint=(0.9, 0.8, 0.6), nstrength=1.0, rough=(0.85, 0.95), ao_amt=0.4, albedo_gain=1.0, grime=0.5),
    'wood': pbr('ShaftLacquer', 'lacquered_cherry_wood', 0.45, tint=(3.0, 3.0, 3.4), nstrength=0.7, rough=(0.25, 0.4), coat=0.5, ao_amt=0.0, albedo_gain=1.0),
    'leather': pbr('Leather', 'brown_leather', 0.12, tint=(1.7, 2.4, 6.0), nstrength=1.0, rough=(0.55, 0.7), ao_amt=0.4, albedo_gain=1.0, grime=0.5),
    'thatch': lacquer('HatLining', (0.05, 0.008, 0.006), kozane=None, rough=0.3, worn=False),
    'trim': lacquer('RedTrim', (0.085, 0.012, 0.010), kozane=None, rough=0.35, worn=False),
    'ember': mat('MarrowEmber', (0.9, 0.4, 0.1), 0.4, emit=(1.0, 0.36, 0.08), emit_strength=2.2),
    'cord': pbr('DarkCord', 'hessian_230', 0.05, tint=(0.5, 0.35, 0.25), nstrength=1.0, rough=(0.85, 1.0), ao_amt=0.3, albedo_gain=1.0),
    'lace': pbr('Lacing', 'hessian_230', 0.04, tint=(1.4, 1.1, 0.8), nstrength=1.0, rough=(0.8, 0.95), ao_amt=0.2, albedo_gain=1.0),
}


def skin_mat():
    m = bpy.data.materials.new('Skin'); m.use_nodes = True
    nt = m.node_tree; b = nt.nodes['Principled BSDF']
    tc = nt.nodes.new('ShaderNodeTexCoord'); sp = nt.nodes.new('ShaderNodeSeparateXYZ'); nt.links.new(tc.outputs['Object'], sp.inputs[0])
    X, Y, Z = sp.outputs[0], sp.outputs[1], sp.outputs[2]
    ax = math_(nt, 'ABSOLUTE', X)
    # base tone with slow blotches, redder over cheeks/nose and ears, paler on the forehead
    tone = mix_rgb(nt, (0.60, 0.33, 0.21), (0.52, 0.27, 0.17), maprange(nt, noise(nt, 9, 3, 0.5), 0.35, 0.65))
    flush = maprange(nt, noise(nt, 14, 2, 0.5), 0.4, 0.7, 0, 0.35)
    col = mix_rgb(nt, tone, (0.55, 0.20, 0.13), flush)
    # fine skin grain
    grain = noise(nt, 420, 4, 0.6)
    col = mix_rgb(nt, col, (0.8, 0.72, 0.7), maprange(nt, grain, 0.3, 0.7, 0.0, 0.25), 'MULTIPLY')
    def ell(cx, cz, rx, rz, yfront=-0.105):
        dx = math_(nt, 'DIVIDE', math_(nt, 'SUBTRACT', ax, cx), rx); dz = math_(nt, 'DIVIDE', math_(nt, 'SUBTRACT', Z, cz), rz)
        d2 = math_(nt, 'ADD', math_(nt, 'MULTIPLY', dx, dx), math_(nt, 'MULTIPLY', dz, dz))
        front = maprange(nt, Y, yfront, yfront - 0.02, 0, 1)
        return math_(nt, 'MULTIPLY', maprange(nt, d2, 1.0, 0.35, 0, 1), front)
    # eyebrows, built of short hairs; lips; moustache and chin stubble
    hair_n = maprange(nt, noise(nt, 700, 2, 0.5), 0.35, 0.6, 0.55, 1.0)
    brow = math_(nt, 'MULTIPLY', math_(nt, 'MAXIMUM', ell(0.029, 1.6205, 0.020, 0.0032), ell(0.016, 1.6185, 0.010, 0.0030)), hair_n)
    col = mix_rgb(nt, col, (0.02, 0.014, 0.012), math_(nt, 'MULTIPLY', brow, 0.85))
    lips = ell(0.0, 1.5335, 0.0165, 0.0055, -0.12)
    col = mix_rgb(nt, col, (0.36, 0.12, 0.10), math_(nt, 'MULTIPLY', lips, 0.8))
    stub_zone = math_(nt, 'MAXIMUM', math_(nt, 'MAXIMUM', ell(0.0, 1.512, 0.040, 0.013, -0.10), ell(0.0, 1.5445, 0.026, 0.0055, -0.12)), ell(0.036, 1.522, 0.014, 0.014, -0.10))
    dots = maprange(nt, noise(nt, 1400, 1, 0.5), 0.5, 0.6)
    col = mix_rgb(nt, col, (0.05, 0.035, 0.03), math_(nt, 'MULTIPLY', math_(nt, 'MULTIPLY', stub_zone, dots), 0.4))
    nt.links.new(col, b.inputs['Base Color'])
    b.inputs['Roughness'].default_value = 0.55
    b.inputs['Subsurface Weight'].default_value = 0.0
    pores = bump(nt, noise(nt, 520, 3, 0.55), 0.25, 0.0006)
    nt.links.new(bump(nt, noise(nt, 90, 4, 0.5), 0.35, 0.0015, pores), b.inputs['Normal'])
    return m

def eye_mat():
    m = bpy.data.materials.new('Eye'); m.use_nodes = True
    nt = m.node_tree; b = nt.nodes['Principled BSDF']
    tc = nt.nodes.new('ShaderNodeTexCoord'); sp = nt.nodes.new('ShaderNodeSeparateXYZ'); nt.links.new(tc.outputs['Object'], sp.inputs[0])
    cx = math_(nt, 'SUBTRACT', math_(nt, 'ABSOLUTE', sp.outputs[0]), EYE_C.x)
    cy = math_(nt, 'SUBTRACT', sp.outputs[1], EYE_C.y); cz = math_(nt, 'SUBTRACT', sp.outputs[2], EYE_C.z)
    ln = math_(nt, 'SQRT', math_(nt, 'ADD', math_(nt, 'ADD', math_(nt, 'MULTIPLY', cx, cx), math_(nt, 'MULTIPLY', cy, cy)), math_(nt, 'MULTIPLY', cz, cz)))
    cos_t = math_(nt, 'DIVIDE', math_(nt, 'MULTIPLY', cy, -1.0), math_(nt, 'MAXIMUM', ln, 1e-5))
    iris = maprange(nt, cos_t, 0.86, 0.88)
    pupil = maprange(nt, cos_t, 0.965, 0.972)
    ring = maprange(nt, cos_t, 0.86, 0.93, 0.35, 1.0)                     # dark limbal ring, lighter toward the pupil
    fib = maprange(nt, noise(nt, 160, 3, 0.5), 0.3, 0.7, 0.7, 1.25)
    iris_col = mix_rgb(nt, (0.030, 0.012, 0.006), (0.12, 0.05, 0.02), maprange(nt, cos_t, 0.88, 0.97))
    iris_col = mix_rgb(nt, iris_col, (0.5, 0.5, 0.5), math_(nt, 'SUBTRACT', 1.0, math_(nt, 'MULTIPLY', ring, fib, True)), 'MULTIPLY')
    sclera = mix_rgb(nt, (0.62, 0.56, 0.50), (0.70, 0.62, 0.55), maprange(nt, noise(nt, 40, 2, 0.5), 0.3, 0.7))
    col = mix_rgb(nt, sclera, iris_col, iris)
    col = mix_rgb(nt, col, (0.0, 0.0, 0.0), pupil)
    nt.links.new(col, b.inputs['Base Color'])
    b.inputs['Roughness'].default_value = 0.5
    return m

def hair_mat():
    m = bpy.data.materials.new('Hair'); m.use_nodes = True
    nt = m.node_tree; b = nt.nodes['Principled BSDF']
    tc = nt.nodes.new('ShaderNodeTexCoord'); sp = nt.nodes.new('ShaderNodeSeparateXYZ'); nt.links.new(tc.outputs['Object'], sp.inputs[0])
    ang = math_(nt, 'ARCTAN2', sp.outputs[0], math_(nt, 'SUBTRACT', sp.outputs[1], -0.043))
    strand = math_(nt, 'ABSOLUTE', math_(nt, 'SINE', math_(nt, 'MULTIPLY', ang, 90.0)))
    fine = noise(nt, 500, 2, 0.5)
    h = math_(nt, 'ADD', math_(nt, 'MULTIPLY', strand, 0.6), math_(nt, 'MULTIPLY', fine, 0.5))
    nt.links.new(mix_rgb(nt, (0.006, 0.005, 0.005), (0.028, 0.022, 0.018), maprange(nt, h, 0.3, 1.0)), b.inputs['Base Color'])
    b.inputs['Roughness'].default_value = 0.35; b.inputs['Coat Weight'].default_value = 0.0
    nt.links.new(bump(nt, h, 0.8, 0.0012), b.inputs['Normal'])
    return m

M['skin'] = skin_mat(); M['eye'] = eye_mat(); M['hair'] = hair_mat()

# Restyle the body: indigo jacket and trousers, cream gaiters, straw sandals.
def remap(obj, table):
    for slot in obj.material_slots:
        if slot.material and slot.material.name in table:
            slot.material = M[table[slot.material.name]]
remap(body, {'LightBlue': 'indigo', 'Brown': 'indigo_dark', 'Beige': 'indigo_dark'})
remap(pants, {'LightBlue': 'indigo'})
remap(body, {'Skin': 'skin'})
remap(feet, {'Brown': 'straw', 'Brown2': 'cream'})
for o in (body, head, pants, feet):
    bm_ = bmesh.new(); bm_.from_mesh(o.data)
    bmesh.ops.remove_doubles(bm_, verts=bm_.verts, dist=0.0005)
    bm_.to_mesh(o.data); bm_.free()
    for p in o.data.polygons: p.use_smooth = True
    sd = o.modifiers.new('Smooth', 'SUBSURF'); sd.levels = 0; sd.render_levels = 2 if o in (body, pants) else 1
    if o in (body, pants):
        tx = bpy.data.textures.new('Folds_' + o.name, 'CLOUDS'); tx.noise_scale = 0.10; tx.noise_depth = 3
        dm = o.modifiers.new('Folds', 'DISPLACE'); dm.texture = tx; dm.texture_coords = 'OBJECT'; dm.texture_coords_object = None
        dm.strength = 0.016; dm.mid_level = 0.5

# Weight source: a static copy of body + trousers in the rest pose.
src = bpy.data.objects.new('WeightSource', None)
def make_weight_source():
    objs = []
    for o in (body, pants):
        c = o.copy(); c.data = o.data.copy(); col.objects.link(c)
        c.modifiers.clear(); c.parent = None; c.matrix_world = o.matrix_world.copy(); objs.append(c)
    bpy.ops.object.select_all(action='DESELECT')
    for c in objs: c.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.object.join()
    ws = bpy.context.object; ws.name = 'WeightSource'; ws.hide_render = True; ws.hide_viewport = True
    return ws
WS = make_weight_source()

# Hidden skin and cloth under the sleeves and gaiters would poke through: remove it.
def cull(obj, test):
    bm_ = bmesh.new(); bm_.from_mesh(obj.data)
    bmesh.ops.delete(bm_, geom=[f for f in bm_.faces if test(f)], context='FACES')
    bm_.to_mesh(obj.data); bm_.free()
# The jacket is closed up to the collar and the arms are all cloth: skin is the face and neck only (the new head
# carries its own neck), so no jagged skin/cloth seams show at the neckline, wrists or elbows.
_skin = [i for i, s_ in enumerate(body.material_slots) if s_.material is M['skin']]
_cloth = [i for i, s_ in enumerate(body.material_slots) if s_.material and s_.material.name == 'IndigoDark'][0]
for p in body.data.polygons:
    if p.material_index in _skin: p.material_index = _cloth
cull(pants, lambda f: f.calc_center_median().z < 0.40)


def skin(obj, only=None):
    """Give obj the body's bone weights and let the rig deform it."""
    for g in WS.vertex_groups:
        if only and g.name not in only: continue
        obj.vertex_groups.new(name=g.name)
    dt = obj.modifiers.new('Weights', 'DATA_TRANSFER')
    dt.object = WS; dt.use_vert_data = True; dt.data_types_verts = {'VGROUP_WEIGHTS'}
    dt.vert_mapping = 'POLYINTERP_NEAREST'; dt.use_object_transform = False; dt.layers_vgroup_select_src = 'ALL'; dt.layers_vgroup_select_dst = 'NAME'
    am = obj.modifiers.new('Rig', 'ARMATURE'); am.object = arm
    obj.parent = arm

def rigid(obj, bone):
    """Parent obj to a bone, keeping its rest-pose placement."""
    b = arm.data.bones[bone]
    obj.parent = arm; obj.parent_type = 'BONE'; obj.parent_bone = bone
    # bone parenting puts the child at the bone tail; compensate in rest pose
    tail = arm.matrix_world @ (b.matrix_local @ Matrix.Translation((0, b.length, 0)))
    obj.matrix_parent_inverse = tail.inverted()

def new_obj(name, bm, material, smooth=True, mods=()):
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new(name, me); col.objects.link(o)
    if isinstance(material, (list, tuple)):
        for m_ in material: me.materials.append(m_)
    else:
        me.materials.append(material)
    for p in me.polygons: p.use_smooth = smooth
    for kind, kw in mods:
        md = o.modifiers.new(kind, kind)
        for k, v in kw.items(): setattr(md, k, v)
    return o

def ellipse_band(bm, z0, z1, rx0, ry0, rx1, ry1, cy=-0.065, segs=56, front_z=None, arc=None, open_back=False):
    """A band between two ellipses (a lacquered lame). front_z lifts the front edge of the top ring."""
    rings = []
    a0, a1 = (arc if arc else (0, 2 * math.pi))
    n = segs if not arc else segs + 1
    for (z, rx, ry, lift) in ((z0, rx0, ry0, 0), (z1, rx1, ry1, front_z or 0)):
        ring = []
        for i in range(n):
            a = a0 + (a1 - a0) * i / segs
            x, y = math.sin(a) * rx, -math.cos(a) * ry  # a=0 is the front (-Y)
            front = max(0.0, -math.cos(a))
            ring.append(bm.verts.new((x, cy + y, z + lift * front ** 2)))
        rings.append(ring)
    closed = arc is None
    for i in range(n if closed else n - 1):
        j = (i + 1) % n
        bm.faces.new((rings[0][i], rings[0][j], rings[1][j], rings[1][i]))
    return rings

LAME = [('SOLIDIFY', {'thickness': 0.007, 'offset': 1.0}), ('BEVEL', {'width': 0.0025, 'segments': 2}),
        ('SUBSURF', {'levels': 1, 'render_levels': 1})]

# ---------------------------------------------------------------- head: MakeHuman CC0 base mesh
# The farmer's blocky head is replaced by a real human head and neck (MakeHuman 1.x base mesh, CC0 1.0),
# scaled to the rig's head and weighted to Neck/Head. Eyes and a hair shell are built here.
def load_head():
    V = []; VT = []; Fs = []
    for l in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'mh_head.obj')):
        if l.startswith('v '): V.append(tuple(map(float, l.split()[1:4])))
        elif l.startswith('vt '): VT.append(tuple(map(float, l.split()[1:3])))
        elif l.startswith('f '): Fs.append([tuple(int(i) for i in p.split('/')) for p in l.split()[1:]])
    me = bpy.data.meshes.new('Farmer_Head')
    me.from_pydata([tuple(head_xf(v)) for v in V], [], [[p[0] - 1 for p in f] for f in Fs]); me.update()
    uv = me.uv_layers.new(name='UVMap'); k = 0
    for f in Fs:
        for p in f: uv.data[k].uv = VT[p[1] - 1]; k += 1
    o = bpy.data.objects.new('Farmer_Head', me); col.objects.link(o)
    for p in me.polygons: p.use_smooth = True
    return o

for o_ in [o for o in bpy.data.objects if o.name.startswith('Farmer_Head')]: bpy.data.objects.remove(o_)
head = load_head()
head.parent = arm
for n_ in ('Chest', 'Neck', 'Head'): head.vertex_groups.new(name=n_)
def sstep(t): t = max(0.0, min(1.0, t)); return t * t * (3 - 2 * t)
for v in head.data.vertices:
    z = v.co.z
    wh = sstep((z - 1.47) / 0.10)
    wc = sstep((1.46 - z) / 0.05)
    head.vertex_groups['Head'].add([v.index], wh, 'REPLACE')
    head.vertex_groups['Neck'].add([v.index], (1 - wh) * (1 - wc), 'REPLACE')
    if wc > 0: head.vertex_groups['Chest'].add([v.index], (1 - wh) * wc, 'REPLACE')
hm_ = head.modifiers.new('Rig', 'ARMATURE'); hm_.object = arm
hs_ = head.modifiers.new('Smooth', 'SUBSURF'); hs_.levels = 0; hs_.render_levels = 1
head.data.materials.append(M['skin'])

# eyes: a sphere per eye, set into the lids
for sx in (-1, 1):
    bm = bmesh.new(); bmesh.ops.create_uvsphere(bm, u_segments=24, v_segments=16, radius=EYE_R)
    bmesh.ops.translate(bm, verts=bm.verts, vec=(sx * EYE_C.x, EYE_C.y, EYE_C.z))
    eye = new_obj(f'Eye{"L" if sx > 0 else "R"}', bm, M['eye']); rigid(eye, 'Head')

# hair shell: black hair swept up over the crown and down the back (the front of the scalp is shaved, sakayaki)
def hair_region(c):
    if c.z > 1.672: return True
    if c.y < -0.10: return c.z > 1.655
    if c.y < -0.03 and abs(c.x) > 0.055 and 1.55 < c.z < 1.64: return False     # ears
    if c.y < -0.05: return c.z > 1.625
    return c.z > 1.565
bm = bmesh.new(); bm.from_mesh(head.data)
bm.faces.ensure_lookup_table()
bmesh.ops.delete(bm, geom=[f for f in bm.faces if not hair_region(f.calc_center_median())], context='FACES')
bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context='VERTS')
for v in bm.verts: v.co += v.normal * 0.0035
hair = new_obj('Hair', bm, M['hair'], mods=[('SUBSURF', {'levels': 0, 'render_levels': 1})]); rigid(hair, 'Head')
# topknot (chonmage): a short tied bundle at the back of the crown, folded forward
bm = bmesh.new(); prev = None
for k in range(9):
    t = k / 8.0
    p = Vector((0, 0.045 - 0.03 * t * 0.0 + 0.04 * math.sin(t * 1.3), 1.70 + 0.075 * math.sin(t * 2.3)))
    ring = [bm.verts.new(p + Vector((math.cos(2 * math.pi * i / 8) * (0.012 - 0.004 * t), math.sin(2 * math.pi * i / 8) * (0.012 - 0.004 * t), 0))) for i in range(8)]
    if prev:
        for i in range(8): bm.faces.new((prev[i], prev[(i + 1) % 8], ring[(i + 1) % 8], ring[i]))
    prev = ring
knot = new_obj('HairKnot', bm, M['hair'], mods=[('SUBSURF', {'levels': 1, 'render_levels': 1})]); rigid(knot, 'Head')

# ---------------------------------------------------------------- dō (cuirass)
# Okegawa-dō: horizontal lacquered lames, flaring a little toward the waist.
do_lames = [  # z0, z1, rx, ry  (bottom ring wider)
    (1.000, 1.075, 0.195, 0.150), (1.065, 1.140, 0.180, 0.142), (1.130, 1.205, 0.172, 0.138),
    (1.195, 1.270, 0.170, 0.138), (1.260, 1.335, 0.176, 0.142), (1.325, 1.400, 0.184, 0.148),
]
for i, (z0, z1, rx, ry) in enumerate(do_lames):
    bm = bmesh.new()
    nxt = do_lames[i + 1] if i + 1 < len(do_lames) else (0, 0, rx + 0.004, ry + 0.004)
    ellipse_band(bm, z0, z1, rx + 0.014, ry + 0.014, rx - 0.003, ry - 0.003)
    o = new_obj(f'Do_Lame{i}', bm, M['lacquer_do'], mods=LAME); skin(o)
    # a thin marrow seam glowing along each lame's lower edge
    bm = bmesh.new(); ellipse_band(bm, z0 + 0.001, z0 + 0.0035, rx + 0.0075, ry + 0.0075, rx + 0.0075, ry + 0.0075)
    o = new_obj(f'Do_Seam{i}', bm, M['ember'], mods=[('SOLIDIFY', {'thickness': 0.002})]); skin(o)
# munaita: the raised chest plate, gold-edged
bm = bmesh.new(); ellipse_band(bm, 1.39, 1.47, 0.188, 0.15, 0.16, 0.13, arc=(-1.15, 1.15), segs=30, front_z=0.03)
o = new_obj('Do_Munaita', bm, M['lacquer_do'], mods=LAME); skin(o)
bm = bmesh.new(); ellipse_band(bm, 1.465, 1.475, 0.165, 0.135, 0.165, 0.135, arc=(-1.15, 1.15), segs=30, front_z=0.03)
o = new_obj('Do_MunaitaTrim', bm, M['gold'], mods=[('SOLIDIFY', {'thickness': 0.012})]); skin(o)
# back plate up to the shoulders
bm = bmesh.new(); ellipse_band(bm, 1.39, 1.50, 0.188, 0.15, 0.15, 0.12, arc=(math.pi - 1.0, math.pi + 1.0), segs=24)
o = new_obj('Do_Back', bm, M['lacquer_do'], mods=LAME); skin(o)
# shoulder straps (watagami) and the team-colour lacing down the front (sugake odoshi)
for sx in (-1, 1):
    bm = bmesh.new()
    pts = [(sx * 0.105, -0.205, 1.44), (sx * 0.125, -0.12, 1.53), (sx * 0.125, -0.02, 1.54), (sx * 0.11, 0.07, 1.47)]
    prev = None
    for p in pts:
        a = bm.verts.new((p[0] - 0.035, p[1], p[2])); b = bm.verts.new((p[0] + 0.035, p[1], p[2]))
        if prev: bm.faces.new((prev[0], prev[1], b, a))
        prev = (a, b)
    o = new_obj(f'Watagami{sx}', bm, M['lacquer'], mods=LAME); skin(o)
    for k in (0.045, 0.085):  # two vertical cords on each side of the chest
        bm = bmesh.new()
        x = sx * k
        prev = None
        for (z0, z1, rx, ry) in do_lames:
            for z in (z0 + 0.01, z1 - 0.01):
                ry_here = ry + 0.022
                y = -0.065 - ry_here * math.sqrt(max(0, 1 - (x / rx) ** 2))
                a = bm.verts.new((x - 0.007, y, z)); b = bm.verts.new((x + 0.007, y, z))
                if prev: bm.faces.new((prev[0], prev[1], b, a))
                prev = (a, b)
        o = new_obj(f'Odoshi{sx}_{k}', bm, M['team'], mods=[('SOLIDIFY', {'thickness': 0.004, 'offset': 1})]); skin(o)

# ---------------------------------------------------------------- kusazuri (tassets)
N_TASSETS = 7
for t in range(N_TASSETS):
    a_mid = (t + 0.5) / N_TASSETS * 2 * math.pi
    if abs(math.cos(a_mid) + 1) < 0.15:  # leave the very back open where the sashimono holder sits? keep all
        pass
    width = 2 * math.pi / N_TASSETS * 0.90
    for r in range(5):
        z1 = 0.995 - r * 0.058; z0 = z1 - 0.062
        grow = 1 + r * 0.095
        bm = bmesh.new()
        ellipse_band(bm, z0, z1, 0.215 * grow, 0.175 * grow, 0.188 * grow, 0.150 * grow,
                     arc=(a_mid - width / 2, a_mid + width / 2), segs=8)
        o = new_obj(f'Kusazuri{t}_{r}', bm, M['lacquer_kusa'], mods=LAME); skin(o)
    # vertical lacing down each tasset
    for side in (-0.28, 0.28):
        a = a_mid + side * width
        bm = bmesh.new(); prev = None
        for r in range(6):
            z = 1.0 - r * 0.058; grow = 1 + min(r, 4) * 0.095
            x, y = math.sin(a) * 0.222 * grow, -0.065 - math.cos(a) * 0.183 * grow
            tx, ty = math.cos(a) * 0.007, math.sin(a) * 0.007
            va = bm.verts.new((x - tx, y - ty, z)); vb = bm.verts.new((x + tx, y + ty, z))
            if prev: bm.faces.new((prev[0], prev[1], vb, va))
            prev = (va, vb)
        o = new_obj(f'KusaCord{t}{side}', bm, M['lace'], mods=[('SOLIDIFY', {'thickness': 0.004, 'offset': 1})]); skin(o)
# obi sash at the waist
bm = bmesh.new(); ellipse_band(bm, 0.955, 1.04, 0.222, 0.180, 0.222, 0.180)
o = new_obj('Obi', bm, M['team'], mods=[('SOLIDIFY', {'thickness': 0.012})]); skin(o)

# ---------------------------------------------------------------- kote (sleeves) and forearm splints
for sx in (-1, 1):
    bm = bmesh.new()
    segs = 16; rings = []
    stations = [(0.13, 0.085), (0.2, 0.08), (0.33, 0.072), (0.45, 0.062), (0.56, 0.052)]
    for (xx, r) in stations:
        ring = []
        for i in range(segs):
            a = 2 * math.pi * i / segs
            ring.append(bm.verts.new((sx * xx, -0.055 + math.cos(a) * r, 1.432 + math.sin(a) * r)))
        rings.append(ring)
    for k in range(len(rings) - 1):
        for i in range(segs):
            j = (i + 1) % segs
            bm.faces.new((rings[k][i], rings[k][j], rings[k + 1][j], rings[k + 1][i]))
    o = new_obj(f'Kote{sx}', bm, M['indigo'], mods=[('SUBSURF', {'levels': 1, 'render_levels': 2})]); skin(o)
    # three lacquered splints on top of the forearm
    for s in (-0.35, 0.0, 0.35):
        bm = bmesh.new(); prev = None
        for xx, r in ((0.35, 0.074), (0.55, 0.058)):
            ang = math.pi / 2 + s
            c = Vector((sx * xx, -0.055 + math.cos(ang) * r, 1.432 + math.sin(ang) * r))
            t_ = Vector((0, -math.sin(ang), math.cos(ang))) * 0.011
            a, b = bm.verts.new(c - t_), bm.verts.new(c + t_)
            if prev: bm.faces.new((prev[0], prev[1], b, a))
            prev = (a, b)
        o = new_obj(f'KoteSplint{sx}{s}', bm, M['lacquer'], mods=LAME); skin(o)

# ---------------------------------------------------------------- suneate (shin guards) and gaiters
for sx in (-1, 1):
    bm = bmesh.new(); segs = 14; rings = []
    for (z, r) in ((0.11, 0.07), (0.3, 0.085), (0.45, 0.085)):
        ring = [bm.verts.new((sx * 0.121 + math.sin(2 * math.pi * i / segs) * r,
                              -0.07 - math.cos(2 * math.pi * i / segs) * r * 0.95, z)) for i in range(segs)]
        rings.append(ring)
    for k in range(2):
        for i in range(segs):
            j = (i + 1) % segs
            bm.faces.new((rings[k][i], rings[k][j], rings[k + 1][j], rings[k + 1][i]))
    o = new_obj(f'Kyahan{sx}', bm, M['cream'], mods=[('SUBSURF', {'levels': 1, 'render_levels': 2})]); skin(o)
    for s in (-0.5, 0.0, 0.5):
        bm = bmesh.new(); prev = None
        for (z, r) in ((0.13, 0.076), (0.3, 0.091), (0.43, 0.091)):
            ang = s
            c = Vector((sx * 0.121 + math.sin(ang) * r, -0.07 - math.cos(ang) * r, z))
            t_ = Vector((math.cos(ang), math.sin(ang), 0)) * 0.016
            a, b = bm.verts.new(c - t_), bm.verts.new(c + t_)
            if prev: bm.faces.new((prev[0], prev[1], b, a))
            prev = (a, b)
        o = new_obj(f'Suneate{sx}{s}', bm, M['lacquer'], mods=LAME); skin(o)

# ---------------------------------------------------------------- jingasa (conical hat)
bm = bmesh.new()
segs = 64; prof = [(0.0, 0.135), (0.07, 0.122), (0.16, 0.088), (0.24, 0.048), (0.285, 0.022), (0.30, 0.012)]
rings = []
for (r, h) in prof:
    if r == 0:
        rings.append([bm.verts.new((0, 0, h))]); continue
    rings.append([bm.verts.new((math.cos(2 * math.pi * i / segs) * r, math.sin(2 * math.pi * i / segs) * r, h)) for i in range(segs)])
for i in range(segs):
    bm.faces.new((rings[0][0], rings[1][(i + 1) % segs], rings[1][i]))
for k in range(1, len(rings) - 1):
    for i in range(segs):
        j = (i + 1) % segs
        bm.faces.new((rings[k][i], rings[k][j], rings[k + 1][j], rings[k + 1][i]))
hat_base = Vector((0, -0.05, 1.655))
bmesh.ops.translate(bm, verts=bm.verts, vec=hat_base)
hat = new_obj('Jingasa', bm, [M['thatch'], M['lacquer']], mods=[('SOLIDIFY', {'thickness': 0.012, 'material_offset': 1}), ('BEVEL', {'width': 0.002, 'segments': 2}),
                                                ('SUBSURF', {'levels': 1, 'render_levels': 1})])
rigid(hat, 'Head')
# gold mon on the front of the hat, and the gold brim ring
bm = bmesh.new()
bmesh.ops.create_circle(bm, cap_ends=True, segments=32, radius=0.032)
mon = new_obj('JingasaMon', bm, M['gold'], mods=[('SOLIDIFY', {'thickness': 0.004})])
mon.location = hat_base + Vector((0, -0.165, 0.072)); mon.rotation_euler = (math.radians(-64), 0, 0)
rigid(mon, 'Head')
bm = bmesh.new(); ellipse_band(bm, -0.012, 0.012, 0.304, 0.304, 0.304, 0.304, cy=0, segs=64)
bmesh.ops.translate(bm, verts=bm.verts, vec=hat_base + Vector((0, 0, 0.008)))
rim = new_obj('JingasaRim', bm, M['trim'], mods=[('SOLIDIFY', {'thickness': 0.016})]); rigid(rim, 'Head')
# chin cord: a round tube under the chin, team colour
bm = bmesh.new(); prev = None; K = 14
for k in range(K + 1):
    a_ = math.pi * k / K
    p = Vector((math.cos(a_) * 0.082, -0.066 - math.sin(a_) * 0.05, 1.655 - math.sin(a_) * 0.17))
    ring = [bm.verts.new(p + Vector((math.cos(2 * math.pi * i / 6) * 0.006, 0, math.sin(2 * math.pi * i / 6) * 0.006))) for i in range(6)]
    if prev:
        for i in range(6): bm.faces.new((prev[i], prev[(i + 1) % 6], ring[(i + 1) % 6], ring[i]))
    prev = ring
cordo = new_obj('ChinCord', bm, M['team']); rigid(cordo, 'Head')

# ---------------------------------------------------------------- sashimono (back banner)
pole_base = Vector((0, 0.075, 1.02))
bm = bmesh.new()
bmesh.ops.create_cone(bm, cap_ends=True, segments=10, radius1=0.0135, radius2=0.011, depth=1.62)
bmesh.ops.translate(bm, verts=bm.verts, vec=pole_base + Vector((0, 0, 0.81)))
pole = new_obj('SashiPole', bm, M['wood']); rigid(pole, 'Chest')
bm = bmesh.new()
bmesh.ops.create_cone(bm, cap_ends=True, segments=8, radius1=0.008, radius2=0.008, depth=0.40)
bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=Matrix.Rotation(math.pi / 2, 3, 'Y'))
bmesh.ops.translate(bm, verts=bm.verts, vec=pole_base + Vector((0.17, 0, 1.59)))
bar = new_obj('SashiBar', bm, M['wood']); rigid(bar, 'Chest')
# banner cloth hanging from the cross bar along the pole, gently waving
bm = bmesh.new()
res_x, res_z = 12, 20; W_, H_ = 0.32, 0.72
grid = [[bm.verts.new((pole_base.x + 0.012 + W_ * i / res_x, pole_base.y + 0.006, pole_base.z + 1.585 - H_ * k / res_z))
         for i in range(res_x + 1)] for k in range(res_z + 1)]
for k in range(res_z):
    for i in range(res_x):
        bm.faces.new((grid[k][i], grid[k][i + 1], grid[k + 1][i + 1], grid[k + 1][i]))
for k in range(res_z + 1):
    for i in range(res_x + 1):
        v = grid[k][i]; u = i / res_x; w = k / res_z
        v.co.y += math.sin(w * 7.0 + u * 2.0) * 0.022 * u + u * u * 0.03
uv = bm.loops.layers.uv.new()
for f in bm.faces:
    for l in f.loops:
        l[uv].uv = ((l.vert.co.x - pole_base.x) / W_, (l.vert.co.z - pole_base.z - 1.585 + H_) / H_)
banner = new_obj('SashiBanner', bm, M['team'], mods=[('SOLIDIFY', {'thickness': 0.003}), ('SUBSURF', {'levels': 1, 'render_levels': 2})])
rigid(banner, 'Chest')
# the cream mon (a ring with a dot, the clan crest) on the banner
for (r0, r1) in ((0.062, 0.088), (0.0, 0.03)):
    bm = bmesh.new()
    segs = 40
    c = pole_base + Vector((0.012 + W_ / 2, -0.005, 1.585 - 0.24))
    if r0 == 0:
        bmesh.ops.create_circle(bm, cap_ends=True, segments=segs, radius=r1)
        bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=Matrix.Rotation(math.pi / 2, 3, 'X'))
    else:
        inner = [bm.verts.new((math.cos(2 * math.pi * i / segs) * r0, 0, math.sin(2 * math.pi * i / segs) * r0)) for i in range(segs)]
        outer = [bm.verts.new((math.cos(2 * math.pi * i / segs) * r1, 0, math.sin(2 * math.pi * i / segs) * r1)) for i in range(segs)]
        for i in range(segs):
            j = (i + 1) % segs
            bm.faces.new((inner[i], inner[j], outer[j], outer[i]))
    for v in bm.verts:
        u = (v.co.x + W_ / 2) / W_; w = 0.24 / H_
        v.co.y += math.sin(w * 7.0 + u * 2.0) * 0.022 * u + u * u * 0.03
    bmesh.ops.translate(bm, verts=bm.verts, vec=c)
    m_ = new_obj(f'BannerMon{r0}', bm, M['cream'], mods=[('SOLIDIFY', {'thickness': 0.002})]); rigid(m_, 'Chest')
# holder on the back of the dō
bm = bmesh.new(); bmesh.ops.create_cube(bm, size=1.0)
bmesh.ops.scale(bm, vec=(0.05, 0.03, 0.05), verts=bm.verts); bmesh.ops.translate(bm, verts=bm.verts, vec=pole_base + Vector((0, -0.01, 0.38)))
holder = new_obj('SashiHolder', bm, M['lacquer'], mods=[('BEVEL', {'width': 0.006, 'segments': 2})]); rigid(holder, 'Chest')

# ---------------------------------------------------------------- yari (4.5 m spear), built along +Y from the grip
def build_yari():
    parts = []
    L = 4.5
    bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=True, segments=12, radius1=0.018, radius2=0.0156, depth=L - 0.32)
    bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=Matrix.Rotation(-math.pi / 2, 3, 'X'))
    bmesh.ops.translate(bm, verts=bm.verts, vec=(0, (L - 0.32) / 2 - 1.2, 0))
    parts.append(new_obj('YariShaft', bm, M['wood']))
    tip_y = L - 0.32 - 1.2
    for (y, r, d) in ((tip_y - 0.06, 0.018, 0.12), (-1.2, 0.017, 0.05)):  # collar and butt cap
        bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=True, segments=12, radius1=r, radius2=r, depth=d)
        bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=Matrix.Rotation(-math.pi / 2, 3, 'X'))
        bmesh.ops.translate(bm, verts=bm.verts, vec=(0, y, 0))
        parts.append(new_obj('YariFerrule', bm, M['iron']))
    # straight su-yari blade, diamond section
    bm = bmesh.new()
    base = [bm.verts.new(p) for p in ((0.016, tip_y, 0), (0, tip_y, 0.006), (-0.016, tip_y, 0), (0, tip_y, -0.006))]
    mid = [bm.verts.new(p) for p in ((0.019, tip_y + 0.07, 0), (0, tip_y + 0.07, 0.007), (-0.019, tip_y + 0.07, 0), (0, tip_y + 0.07, -0.007))]
    tip = bm.verts.new((0, tip_y + 0.32, 0))
    for i in range(4):
        j = (i + 1) % 4
        bm.faces.new((base[i], base[j], mid[j], mid[i])); bm.faces.new((mid[i], mid[j], tip))
    bm.faces.new(list(reversed(base)))
    parts.append(new_obj('YariBlade', bm, M['steel'], smooth=False))
    # team-colour tassel ring under the collar
    bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=True, segments=12, radius1=0.03, radius2=0.017, depth=0.06)
    bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=Matrix.Rotation(math.pi / 2, 3, 'X'))
    bmesh.ops.translate(bm, verts=bm.verts, vec=(0, tip_y - 0.15, 0))
    parts.append(new_obj('YariTassel', bm, M['team']))
    bpy.ops.object.select_all(action='DESELECT')
    for p in parts: p.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    bpy.ops.object.join()
    y = bpy.context.object; y.name = 'Yari'
    return y
yari = build_yari()

# ---------------------------------------------------------------- wakizashi at the left hip
def stick(name, p0, p1, r, material, segs=10):
    p0, p1 = Vector(p0), Vector(p1)
    bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=True, segments=segs, radius1=r, radius2=r, depth=(p1 - p0).length)
    q = (p1 - p0).normalized().to_track_quat('Z', 'Y').to_matrix()
    bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=q)
    bmesh.ops.translate(bm, verts=bm.verts, vec=(p0 + p1) / 2)
    return new_obj(name, bm, material, mods=[('BEVEL', {'width': 0.003, 'segments': 2})])
saya = stick('Saya', (0.17, -0.14, 0.99), (0.30, 0.38, 0.86), 0.017, M['lacquer'])
tsuka = stick('Tsuka', (0.17, -0.14, 0.99), (0.10, -0.36, 1.04), 0.015, M['cord'])
tsuba = stick('Tsuba', (0.172, -0.15, 0.988), (0.168, -0.135, 0.991), 0.035, M['iron'], segs=16)
for o in (saya, tsuka, tsuba): rigid(o, 'Hips')



# eri: white under-collar standing round the neck, hiding the jacket/skin seam
bm = bmesh.new(); ellipse_band(bm, 1.455, 1.518, 0.118, 0.100, 0.072, 0.064, cy=-0.048, arc=(0.22, 2 * math.pi - 0.22), segs=32)
o = new_obj('Eri', bm, M['cream'], mods=[('SOLIDIFY', {'thickness': 0.007, 'offset': 1}), ('SUBSURF', {'levels': 1, 'render_levels': 1})]); skin(o)
# ---------------------------------------------------------------- field kit: belt cord, pouch, bamboo water tube, hand guards
M['bamboo'] = pbr('Bamboo', 'lacquered_cherry_wood', 0.3, tint=(1.0, 0.82, 0.32), nstrength=0.6, rough=(0.35, 0.7), ao_amt=0.0, albedo_gain=1.4)
# leather belt over the sash with an iron ring, skinned to the body
bm = bmesh.new(); ellipse_band(bm, 0.955, 0.99, 0.207, 0.165, 0.207, 0.165)
o = new_obj('Belt', bm, M['leather'], mods=[('SOLIDIFY', {'thickness': 0.006})]); skin(o)
bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=False, segments=14, radius1=0.02, radius2=0.02, depth=0.006)
bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=Matrix.Rotation(math.pi / 2, 3, 'X'))
bmesh.ops.translate(bm, verts=bm.verts, vec=(0.0, -0.065 - 0.176, 0.972))
o = new_obj('BeltRing', bm, M['iron'], mods=[('SOLIDIFY', {'thickness': 0.004}), ('BEVEL', {'width': 0.001, 'segments': 1})]); rigid(o, 'Hips')
# leather pouch on the right hip
bm = bmesh.new(); bmesh.ops.create_cube(bm, size=1.0)
bmesh.ops.scale(bm, vec=(0.05, 0.085, 0.095), verts=bm.verts); bmesh.ops.translate(bm, verts=bm.verts, vec=(-0.215, -0.02, 0.905))
o = new_obj('PouchBody', bm, M['leather'], mods=[('BEVEL', {'width': 0.01, 'segments': 3}), ('SUBSURF', {'levels': 1, 'render_levels': 2})]); rigid(o, 'Hips')
bm = bmesh.new(); bmesh.ops.create_cube(bm, size=1.0)
bmesh.ops.scale(bm, vec=(0.056, 0.092, 0.04), verts=bm.verts); bmesh.ops.translate(bm, verts=bm.verts, vec=(-0.217, -0.02, 0.945))
o = new_obj('PouchFlap', bm, M['leather'], mods=[('BEVEL', {'width': 0.008, 'segments': 3}), ('SUBSURF', {'levels': 1, 'render_levels': 2})]); rigid(o, 'Hips')
bm = bmesh.new(); bmesh.ops.create_uvsphere(bm, u_segments=12, v_segments=8, radius=0.009)
bmesh.ops.translate(bm, verts=bm.verts, vec=(-0.248, -0.02, 0.935))
o = new_obj('PouchStud', bm, M['gold']); rigid(o, 'Hips')
# bamboo water tube hanging on the back right, bound with cord
bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=True, segments=14, radius1=0.03, radius2=0.03, depth=0.22)
bmesh.ops.translate(bm, verts=bm.verts, vec=(-0.17, 0.12, 0.80))
o = new_obj('FlaskTube', bm, M['bamboo'], mods=[('BEVEL', {'width': 0.003, 'segments': 2})]); rigid(o, 'Hips')
for z_ in (0.745, 0.865):
    bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=False, segments=14, radius1=0.0315, radius2=0.0315, depth=0.012)
    bmesh.ops.translate(bm, verts=bm.verts, vec=(-0.17, 0.12, z_))
    o = new_obj('FlaskBind', bm, M['cord'], mods=[('SOLIDIFY', {'thickness': 0.003})]); rigid(o, 'Hips')
bm = bmesh.new(); bmesh.ops.create_cone(bm, cap_ends=True, segments=10, radius1=0.016, radius2=0.013, depth=0.035)
bmesh.ops.translate(bm, verts=bm.verts, vec=(-0.17, 0.12, 0.93))
o = new_obj('FlaskPlug', bm, M['wood']); rigid(o, 'Hips')
# tekko: lacquered back-of-hand plates on indigo wraps
def arch_plate(name, sx, bone, x0, x1, zc, yc, half_w, rise, mat_):
    bm = bmesh.new(); nu, nv = 7, 4; g = []
    for i in range(nu):
        u = -1 + 2 * i / (nu - 1)
        row = []
        for j in range(nv):
            x = x0 + (x1 - x0) * j / (nv - 1)
            row.append(bm.verts.new((sx * x, yc + u * half_w, zc + rise * (1 - u * u))))
        g.append(row)
    for i in range(nu - 1):
        for j in range(nv - 1):
            bm.faces.new((g[i][j], g[i + 1][j], g[i + 1][j + 1], g[i][j + 1]))
    o = new_obj(name, bm, mat_, mods=[('SOLIDIFY', {'thickness': 0.004, 'offset': 1}), ('BEVEL', {'width': 0.0015, 'segments': 1})])
    rigid(o, bone); return o
for sx, bone in ((1, 'Wrist.L'), (-1, 'Wrist.R')):
    arch_plate(f'Tekko{sx}', sx, bone, 0.585, 0.665, 1.452, -0.095, 0.034, 0.014, M['lacquer'])
    arch_plate(f'TekkoTrim{sx}', sx, bone, 0.662, 0.672, 1.452, -0.095, 0.034, 0.014, M['gold'])


# sode: three stacked shoulder plates standing off the arm, with gaps between them
def sode(sx):
    for i in range(3):
        bm = bmesh.new(); nu, nv = 9, 4; g = []
        x0, x1 = 0.13 + 0.058 * i, 0.215 + 0.058 * i
        for a_ in range(nu):
            u = -1 + 2 * a_ / (nu - 1); th = u * 1.05
            row = []
            for j in range(nv):
                x = x0 + (x1 - x0) * j / (nv - 1)
                droop = -0.012 * i - 0.025 * (j / (nv - 1))
                row.append(bm.verts.new((sx * x, -0.058 + math.sin(th) * 0.115, 1.44 + 0.052 * math.cos(th) + 0.035 * (1 - i * 0.2) + droop)))
            g.append(row)
        for a_ in range(nu - 1):
            for j in range(nv - 1):
                bm.faces.new((g[a_][j], g[a_ + 1][j], g[a_ + 1][j + 1], g[a_][j + 1]))
        o = new_obj(f'Sode{sx}_{i}', bm, M['lacquer_do'], mods=[('SOLIDIFY', {'thickness': 0.01, 'offset': 1}), ('BEVEL', {'width': 0.003, 'segments': 2}), ('SUBSURF', {'levels': 1, 'render_levels': 1})]); skin(o)
for sx in (-1, 1): sode(sx)
# sash knot (team colour): two loops and two hanging tails at the front
for sx in (-1, 1):
    bm = bmesh.new(); bmesh.ops.create_uvsphere(bm, u_segments=12, v_segments=8, radius=1.0)
    bmesh.ops.scale(bm, vec=(0.042, 0.022, 0.028), verts=bm.verts)
    bmesh.ops.translate(bm, verts=bm.verts, vec=(sx * 0.048, -0.246, 1.0))
    o = new_obj(f'KnotLoop{sx}', bm, M['team'], mods=[('SUBSURF', {'levels': 1, 'render_levels': 1})]); rigid(o, 'Hips')
    bm = bmesh.new(); gr = []
    for k in range(8):
        t = k / 7.0
        y = -0.24 - 0.07 * t + math.sin(t * 5) * 0.006; z = 0.99 - 0.30 * t
        w = 0.03 * (1 - 0.15 * t)
        gr.append((bm.verts.new((sx * (0.012 + 0.025 * t) - w, y, z)), bm.verts.new((sx * (0.012 + 0.025 * t) + w, y, z))))
    for k in range(7): bm.faces.new((gr[k][0], gr[k][1], gr[k + 1][1], gr[k + 1][0]))
    o = new_obj(f'KnotTail{sx}', bm, M['team'], mods=[('SOLIDIFY', {'thickness': 0.005})]); rigid(o, 'Hips')
bm = bmesh.new(); bmesh.ops.create_uvsphere(bm, u_segments=10, v_segments=8, radius=0.02)
bmesh.ops.translate(bm, verts=bm.verts, vec=(0.0, -0.248, 1.0))
o = new_obj('KnotCentre', bm, M['team']); rigid(o, 'Hips')
# katana beside the wakizashi
ksaya = stick('KatanaSaya', (0.20, -0.17, 1.06), (0.46, 0.60, 1.16), 0.02, M['lacquer'])
ktsuka = stick('KatanaTsuka', (0.20, -0.17, 1.06), (0.14, -0.40, 1.11), 0.017, M['lace'])
ktsuba = stick('KatanaTsuba', (0.202, -0.18, 1.058), (0.198, -0.165, 1.061), 0.04, M['iron'], segs=16)
for o in (ksaya, ktsuka, ktsuba): rigid(o, 'Hips')


# ---------------------------------------------------------------- closed fists (fingers curled round the shaft / grip)
def curl_hands():
    body = bpy.data.objects['Farmer_Body']; me = body.data
    ang = {2: 72.0, 3: 88.0, 4: 58.0}
    for side, sgn in (('R', -1.0), ('L', 1.0)):
        chains = {}
        for f in ('Index', 'Middle', 'Ring', 'Pinky'):
            heads = {k: arm.data.bones[f'{f}{k}.{side}'].head_local.copy() for k in (1, 2, 3, 4)}
            chains[f] = heads
        gi = {g.index: g.name for g in body.vertex_groups}
        new = {}
        for v in me.vertices:
            acc = Vector((0, 0, 0)); tot = 0.0; cur = 0.0
            for ge in v.groups:
                n = gi[ge.group]
                if not n.endswith('.' + side): continue
                for f in chains:
                    if n.startswith(f) and n[len(f)].isdigit():
                        k = int(n[len(f)]); p = v.co.copy()
                        for j in range(k, 1, -1):          # deepest joint first, about its own head
                            c = chains[f][j]; th = math.radians(ang[j]) * sgn
                            p = c + Matrix.Rotation(th, 3, 'Y') @ (p - c)
                        acc += p * ge.weight; tot += ge.weight; cur += ge.weight
            if tot > 0:
                w_ = min(1.0, tot); new[v.index] = v.co * (1 - w_) + (acc / tot) * w_
        for i, p in new.items(): me.vertices[i].co = p
    me.update()
curl_hands()

# ---------------------------------------------------------------- finish
arm.data.pose_position = 'POSE'
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, 'ashigaru.blend'))
print('SAVED')
