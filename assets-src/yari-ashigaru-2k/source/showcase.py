"""Showcase renders of the exported Yari Ashigaru: reads the .glb and PNG maps back (what the game gets).
    bvenv/bin/python showcase.py -- --glb G --tex T --out O --shots name1,name2 [--samples N] [--team red|blue]
"""
import bpy, os, sys, math
import numpy as np
from mathutils import Vector
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
sys.dont_write_bytecode = True
import stage as st
argv = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
def arg(n, d): return argv[argv.index(n) + 1] if n in argv else d
GLB = os.path.abspath(arg('--glb', '')); TEX = os.path.abspath(arg('--tex', os.path.dirname(GLB))); OUT = os.path.abspath(arg('--out', '.'))
SAMPLES = int(arg('--samples', 96)); SHOTS = arg('--shots', 'bust,upper,full,walk').split(',')
TEAM_BLUE = (0.012, 0.06, 0.75); TEAM_RED = (0.75, 0.04, 0.02)
TEAM = TEAM_RED if arg('--team', 'blue') == 'red' else TEAM_BLUE
def load_lowpoly(team=TEAM_BLUE):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=GLB)
    arm = next(o for o in bpy.data.objects if o.type == 'ARMATURE')
    for o in [o for o in bpy.data.objects if o.type == 'MESH' and o.name.startswith('Icosphere')]:
        bpy.data.objects.remove(o)       # the importer's bone-display shape, not part of the asset
    mesh = next(o for o in bpy.data.objects if o.type == 'MESH')
    m = bpy.data.materials.new('Preview'); m.use_nodes = True
    nt = m.node_tree; N = nt.nodes; L = nt.links
    b = N['Principled BSDF']
    def tex(name, color=True):
        n = N.new('ShaderNodeTexImage'); n.image = bpy.data.images.load(os.path.join(TEX, name))
        n.image.colorspace_settings.name = 'sRGB' if color else 'Non-Color'
        n.interpolation = 'Linear'
        return n
    alb, team_m, nrm, orm, emi = tex('albedo.png'), tex('team.png', False), tex('normal.png', False), tex('orm.png', False), tex('emissive.png')
    # game-style team tint: albedo * lerp(1, team / 0.8, mask) (0.8 is the grey baked under the team areas)
    tint = N.new('ShaderNodeMix'); tint.data_type = 'RGBA'
    # ShaderNodeMix has float/vector/colour variants of A, B and Result: use the colour ones (6, 7 / 2)
    tint.inputs[6].default_value = (1, 1, 1, 1); tint.inputs[7].default_value = (*[c / 0.8 for c in team], 1)
    L.new(team_m.outputs['Color'], tint.inputs[0])
    mul = N.new('ShaderNodeMix'); mul.data_type = 'RGBA'; mul.blend_type = 'MULTIPLY'; mul.inputs[0].default_value = 1
    L.new(alb.outputs['Color'], mul.inputs[6]); L.new(tint.outputs[2], mul.inputs[7])
    sep = N.new('ShaderNodeSeparateColor'); L.new(orm.outputs['Color'], sep.inputs['Color'])
    ao = N.new('ShaderNodeMix'); ao.data_type = 'RGBA'; ao.blend_type = 'MULTIPLY'; ao.inputs[0].default_value = 0.6
    aoc = N.new('ShaderNodeCombineColor')
    for k in range(3): L.new(sep.outputs['Red'], aoc.inputs[k])
    L.new(mul.outputs[2], ao.inputs[6]); L.new(aoc.outputs['Color'], ao.inputs[7])
    L.new(ao.outputs[2], b.inputs['Base Color'])
    L.new(sep.outputs['Green'], b.inputs['Roughness']); L.new(sep.outputs['Blue'], b.inputs['Metallic'])
    nm = N.new('ShaderNodeNormalMap'); nm.space = 'TANGENT'; nm.uv_map = mesh.data.uv_layers[0].name
    L.new(nrm.outputs['Color'], nm.inputs['Color']); L.new(nm.outputs['Normal'], b.inputs['Normal'])
    L.new(emi.outputs['Color'], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 2.2
    m.use_backface_culling = os.environ.get('CULL') == '1'
    mesh.data.materials.clear(); mesh.data.materials.append(m)
    # the importer leaves NLA strips: clear them so only the chosen action plays
    if arm.animation_data:
        for tr in list(arm.animation_data.nla_tracks): arm.animation_data.nla_tracks.remove(tr)
    return arm, mesh



def pose(arm, action, frame):
    act = bpy.data.actions.get(action) or next(a for a in bpy.data.actions if a.name.startswith(action + '_'))
    arm.animation_data_create(); arm.animation_data.action = act
    try: arm.animation_data.action_slot = act.slots[0]
    except Exception: pass
    bpy.context.scene.frame_set(frame)

# name: (action, frame, target, dist, az, el, lens, res)
CAMS = {
 'bust':  ('Idle_Sword', 10, (0.0, -0.05, 1.50), 1.15, -28, 6, 85, (1000, 1200)),
 'face':  ('Idle_Sword', 10, (0.0, -0.08, 1.50), 0.62, -22, 4, 85, (1000, 1000)),
 'upper': ('Idle_Sword', 10, (0.0, 0.0, 1.22), 2.3, -35, 8, 70, (1000, 1200)),
 'torso_side': ('Idle_Sword', 10, (0.0, 0.0, 1.15), 1.6, -80, 8, 85, (1000, 1200)),
 'full':  ('Idle_Sword', 10, (0.0, 0.0, 1.05), 5.4, -35, 10, 55, (800, 1100)),
 'handA': ('Walk', 8, (0.0, -0.1, 1.05), 1.8, -60, 10, 70, (900, 800)),
 'handB': ('Walk', 8, (0.0, -0.1, 1.05), 1.8, 60, 10, 70, (900, 800)),
 'handC': ('Walk', 8, (0.0, -0.1, 1.05), 1.8, -120, 10, 70, (900, 800)),
 'walk':  ('Walk', 8, (0.0, 0.0, 1.0), 5.0, -60, 10, 55, (800, 1000)),
 'attack':('Sword_Slash', 12, (0.0, 0.0, 1.0), 5.0, -35, 10, 55, (800, 1000)),
 'back':  ('Idle_Sword', 10, (0.0, 0.0, 1.1), 3.0, 150, 10, 60, (900, 1100)),
  'banner_front': ('Idle_Sword', 10, (0.0, 0.0, 1.55), 4.2, 0, 10, 50, (500, 800)),
 'banner_back': ('Idle_Sword', 10, (0.0, 0.0, 1.55), 4.2, 180, 10, 50, (500, 800)),
 'hat_under': ('Idle_Sword', 10, (0.0, 0.0, 1.7), 3.0, -20, -22, 60, (800, 600)),
 'play':  ('Idle_Sword', 10, (0.0, 0.0, 1.0), 9.0, -35, 38, 50, (480, 480)),
 'play2': ('Walk', 8, (0.0, 0.0, 1.0), 9.0, -60, 38, 50, (480, 480)),
 'closeup': ('Idle_Sword', 10, (0.0, -0.05, 1.45), 1.9, -32, 8, 85, (1000, 1200)),
}
os.makedirs(OUT, exist_ok=True)
for name in SHOTS:
    action, frame, target, dist, az, el, lens, res = CAMS[name]
    arm, mesh = load_lowpoly(TEAM)
    pose(arm, action, frame)
    st.stage(target=target, dist=dist, az=az, el=el, lens=lens, res=res, samples=SAMPLES)
    bpy.context.scene.render.image_settings.compression = 100
    st.render(os.path.join(OUT, name + '.png'))
print('[showcase] done', SHOTS)
