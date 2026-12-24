"""Preview a model: python view.py <model folder> <out.png> [clip:frame|rest] [lod] [az] [W H] [zoom] [tx ty tz]
The glass here is what a live game can draw: the scene behind is seen once, bent at the front face, and the
model's own far side is NOT traced (rays that have entered the glass skip the model). Blender render, not the game."""
import bpy, sys, os, math
from mathutils import Vector, Matrix
A = dict(a.split('=') for a in sys.argv[1:] if '=' in a); D = A['dir'].rstrip('/'); name = A.get('look', os.path.basename(D))
bpy.ops.wm.read_factory_settings(use_empty=True); S = bpy.context.scene
views = A.get('views', 'rest@20').split(',')               # clip:frac@azimuth
def tx(nt, f, nc=False):
    n = nt.nodes.new('ShaderNodeTexImage'); n.image = bpy.data.images.load(f'{D}/{f}.png', check_existing=True)
    if nc: n.image.colorspace_settings.name = 'Non-Color'
    return n
def material(team=(.02, .09, .42)):
    m = bpy.data.materials.new('live'); m.use_nodes = True; nt = m.node_tree; N, L = nt.nodes, nt.links; b = N['Principled BSDF']
    def mth(op, a, c): n = N.new('ShaderNodeMath'); n.operation = op; [L.new(v, n.inputs[i]) if hasattr(v, 'links') or not isinstance(v, (int, float)) else setattr(n.inputs[i], 'default_value', v) for i, v in enumerate((a, c))]; return n.outputs[0]
    al, nr, orm, em, tm, gl = tx(nt, 'albedo'), tx(nt, 'normal', 1), tx(nt, 'orm', 1), tx(nt, 'emissive'), tx(nt, 'team', 1), tx(nt, 'glass', 1)
    so = N.new('ShaderNodeSeparateColor'); L.new(orm.outputs[0], so.inputs[0]); sg = N.new('ShaderNodeSeparateColor'); L.new(gl.outputs[0], sg.inputs[0])
    mx = N.new('ShaderNodeMix'); mx.data_type = 'RGBA'; mx.blend_type = 'MIX'; L.new(tm.outputs[0], mx.inputs[0]); L.new(al.outputs[0], mx.inputs[6])
    mu = N.new('ShaderNodeMix'); mu.data_type = 'RGBA'; mu.blend_type = 'MULTIPLY'; mu.inputs[0].default_value = 1; L.new(al.outputs[0], mu.inputs[6]); mu.inputs[7].default_value = (*[c * 1.4 for c in team], 1); L.new(mu.outputs[2], mx.inputs[7])
    L.new(mx.outputs[2], b.inputs['Base Color']); L.new(so.outputs[1], b.inputs['Roughness']); L.new(so.outputs[2], b.inputs['Metallic'])
    nm = N.new('ShaderNodeNormalMap'); L.new(nr.outputs[0], nm.inputs[1]); L.new(nm.outputs[0], b.inputs['Normal'])
    L.new(sg.outputs[0], b.inputs['Transmission Weight']); b.inputs['IOR'].default_value = 1.5
    L.new(em.outputs[0], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = float(A.get('emit', 2.2))
    lp = N.new('ShaderNodeLightPath'); tr = N.new('ShaderNodeBsdfTransparent'); ms = N.new('ShaderNodeMixShader')
    L.new(lp.outputs['Is Transmission Ray'], ms.inputs[0]); L.new(b.outputs[0], ms.inputs[1]); L.new(tr.outputs[0], ms.inputs[2]); L.new(ms.outputs[0], N['Material Output'].inputs[0]); return m
mat = None; W, H = int(A.get('w', 700)), int(A.get('h', 1000)); zoom = float(A.get('zoom', 1)); lod = A.get('lod', '0'); step = float(A.get('step', 2.2)); objs = []
def load(lodn):
    bpy.ops.import_scene.gltf(filepath=f'{D}/{name}_lod{lodn}.glb'); o = [x for x in bpy.context.selected_objects]; arm = next((x for x in o if x.type == 'ARMATURE'), None) or o[0]; me = [x for x in o if x.type == 'MESH' and (arm.type != 'ARMATURE' or x.find_armature())]
    for x in o:
        if x.type == 'MESH' and x not in me: bpy.data.objects.remove(x)
    for x in me: x.data.materials.clear(); x.data.materials.append(mat)
    return arm, me
mat = material(); lo = [9, 9, 9]; hi = [-9, -9, -9]
lods = lod.split('+'); n = len(views) * len(lods)
for i in range(n):
    v = views[i % len(views)]; ld = lods[i // len(views)]; arm, me = load(ld); act = None
    for t in list(arm.animation_data.nla_tracks) if arm.animation_data else []: arm.animation_data.nla_tracks.remove(t)
    c, az = v.split('@'); arm.rotation_mode = 'XYZ'
    p = bpy.data.objects.new('P', None); S.collection.objects.link(p); arm.parent = p; p.rotation_euler[2] = math.radians(float(az)); p.location[0] = (i - (n - 1) / 2) * step
    if arm.animation_data: arm.animation_data.action = None
    if c != 'rest':
        cn, fr = c.split(':'); act = next((a for a in bpy.data.actions if a.name.split('.')[0].startswith(cn)), None); assert act, [a.name for a in bpy.data.actions]
        if not arm.animation_data: arm.animation_data_create()
        arm.animation_data.action = act
        if hasattr(act, 'slots') and act.slots: arm.animation_data.action_slot = act.slots[0]
        f = act.frame_range[0] + float(fr) * (act.frame_range[1] - act.frame_range[0]); S.frame_set(int(f)); bpy.context.view_layer.update()
        M = {b.name: b.matrix.copy() for b in arm.pose.bones}; arm.animation_data.action = None
        for b in arm.pose.bones: b.matrix = M[b.name]; bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    for x in me:
        e = x.evaluated_get(dg)
        for q in e.bound_box:
            w = e.matrix_world @ Vector(q)
            for k in range(3): lo[k] = min(lo[k], w[k]); hi[k] = max(hi[k], w[k])
# world: storm light, a band of warm horizon under heavy cloud
w = bpy.data.worlds.new('w'); S.world = w; w.use_nodes = True; nt = w.node_tree; N, L = nt.nodes, nt.links; bg = N['Background']
tc = N.new('ShaderNodeTexCoord'); sp = N.new('ShaderNodeSeparateXYZ'); L.new(tc.outputs['Generated'], sp.inputs[0]); cr = N.new('ShaderNodeValToRGB'); ad = N.new('ShaderNodeMath'); ad.operation = 'MULTIPLY_ADD'; ad.inputs[1].default_value = .5; ad.inputs[2].default_value = .5
ns = N.new('ShaderNodeTexNoise'); ns.inputs['Scale'].default_value = 3.; ns.inputs['Detail'].default_value = 7; mp = N.new('ShaderNodeMapping'); mp.inputs['Scale'].default_value = (1, 1, 2.6); L.new(tc.outputs['Generated'], mp.inputs[0]); L.new(mp.outputs[0], ns.inputs[0])
m2 = N.new('ShaderNodeMath'); m2.operation = 'MULTIPLY_ADD'; m2.inputs[1].default_value = .30; L.new(ns.outputs[0], m2.inputs[0]); a2 = N.new('ShaderNodeMath'); a2.operation = 'SUBTRACT'; a2.inputs[1].default_value = .15; L.new(sp.outputs[2], a2.inputs[0]); L.new(a2.outputs[0], m2.inputs[2]); L.new(m2.outputs[0], ad.inputs[0]); L.new(ad.outputs[0], cr.inputs[0])
e = cr.color_ramp.elements; e[0].position = .47; e[0].color = (.05, .045, .04, 1); e[1].position = .95; e[1].color = (.30, .36, .46, 1)
for p, c in ((.505, (1.5, .95, .52, 1)), (.55, (.55, .47, .46, 1)), (.64, (.13, .155, .20, 1)), (.76, (.42, .48, .58, 1))): q = e.new(p); q.color = c
L.new(cr.outputs[0], bg.inputs[0]); bg.inputs[1].default_value = float(A.get('sky', .8))
def sun(rot, st, col, ang=.03): l = bpy.data.lights.new('s', 'SUN'); l.energy = st; l.color = col; l.angle = ang; o = bpy.data.objects.new('s', l); o.rotation_euler = rot; S.collection.objects.link(o)
sun((math.radians(48), 0, math.radians(38)), 3.2, (1, .86, .70)); sun((math.radians(70), 0, math.radians(200)), 1.4, (.55, .72, 1.))
bpy.ops.mesh.primitive_grid_add(size=80, x_subdivisions=2, y_subdivisions=2); g = bpy.context.object; gm = bpy.data.materials.new('g'); gm.use_nodes = True; N, L = gm.node_tree.nodes, gm.node_tree.links; b = N['Principled BSDF']; b.inputs['Roughness'].default_value = .8
n1 = N.new('ShaderNodeTexNoise'); n1.inputs['Scale'].default_value = 11; n1.inputs['Detail'].default_value = 12; tc = N.new('ShaderNodeTexCoord'); L.new(tc.outputs['Object'], n1.inputs[0]); r = N.new('ShaderNodeValToRGB'); r.color_ramp.elements[0].color = (.022, .020, .014, 1); r.color_ramp.elements[1].color = (.13, .115, .075, 1); r.color_ramp.elements[0].position = .35; r.color_ramp.elements[1].position = .7; L.new(n1.outputs[0], r.inputs[0]); L.new(r.outputs[0], b.inputs['Base Color'])
bp = N.new('ShaderNodeBump'); bp.inputs['Distance'].default_value = .02; L.new(n1.outputs[0], bp.inputs['Height']); L.new(bp.outputs[0], b.inputs['Normal']); g.data.materials.append(gm); g.location[2] = float(A.get('gy', -.795 if 'striders' in name else 0)) if A.get('ground', '1') == '1' else -50
cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam); S.collection.objects.link(co); S.camera = co; cam.lens = float(A.get('lens', 70)); cam.sensor_width = 36; cam.sensor_fit = 'HORIZONTAL'
C = Vector([(lo[k] + hi[k]) / 2 for k in range(3)]);
if 'at' in A: q = [float(x) for x in A['at'].split('/')]; C = Vector((q[0], -q[2], q[1]))
el = math.radians(float(A.get('el', 6))); sz = max(hi[2] - lo[2], (hi[0] - lo[0]) * H / W) * 1.08; dist = sz / (36 * H / W) * cam.lens / zoom
co.location = C + Vector((0, -math.cos(el), math.sin(el))) * dist; co.rotation_euler = (C - co.location).to_track_quat('-Z', 'Y').to_euler(); co.location[2] = max(co.location[2], g.location[2] + .08)
cam.dof.use_dof = True; cam.dof.focus_distance = dist; cam.dof.aperture_fstop = float(A.get('f', 1.2)); S.render.engine = 'CYCLES'; S.cycles.device = 'CPU'; S.cycles.samples = int(A.get('spp', 48)); S.cycles.use_denoising = True; S.cycles.max_bounces = 6; S.cycles.transparent_max_bounces = 24; S.render.threads_mode = 'FIXED'; S.render.threads = int(A.get('threads', 4))
S.cycles.caustics_refractive = False; S.cycles.caustics_reflective = False
S.view_settings.view_transform = 'AgX'; S.view_settings.look = 'AgX - Medium High Contrast'; S.view_settings.exposure = float(A.get('ev', .35)); S.render.resolution_x, S.render.resolution_y = W, H; S.render.filepath = os.path.abspath(A['out']); S.render.image_settings.file_format = 'PNG'
bpy.ops.render.render(write_still=True); print('size', [round(hi[k] - lo[k], 2) for k in range(3)])
