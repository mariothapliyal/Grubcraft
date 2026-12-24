"""Quick Blender flat-colour renders of numpy meshes (backfaces magenta). Blender render, not the game."""
import sys, numpy as np, bpy, math, mathutils
from PIL import Image
CAMS = {'front': ((0, -4.2, 1.0), (0, 0, .85), 50), 'back': ((0, 4.2, 1.0), (0, 0, .85), 50), 'side': ((4.2, 0, 1.0), (0, 0, .85), 50),
        'top': ((0, -2.4, 4.0), (0, 0, .75), 50), 'frontc': ((0, -2.4, 1.3), (0, 0, 1.1), 85), 'wide': ((0, -9, 2.2), (0, .3, 1.2), 50),
        'hand': ((0.2, -1.2, 1.05), (0.0, 0, 1.0), 85), 'fh': ((.0, -1.6, 1.25), (0, 0, 1.12), 85)}
def render(meshes, views, out, res=480, samples=16, cams=None):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    allv, allf, allc = [], [], []; off = 0
    for V, F, col in meshes:
        allv.append(V); allf.append(F + off); allc.append(np.tile(col, (len(V), 1))); off += len(V)
    V = np.concatenate(allv); F = np.concatenate(allf); C = np.concatenate(allc)
    me = bpy.data.meshes.new('m'); me.from_pydata(V[:, [0, 2, 1]] * np.array([1, -1, 1]), [], F.tolist()); me.update()
    att = me.color_attributes.new('col', 'FLOAT_COLOR', 'POINT'); att.data.foreach_set('color', np.concatenate([C, np.ones((len(C), 1))], 1).ravel())
    ob = bpy.data.objects.new('o', me); sc.collection.objects.link(ob)
    for pl in me.polygons: pl.use_smooth = True
    mat = bpy.data.materials.new('mat'); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    o = nt.nodes.new('ShaderNodeOutputMaterial'); mix = nt.nodes.new('ShaderNodeMixShader'); geo = nt.nodes.new('ShaderNodeNewGeometry')
    bs = nt.nodes.new('ShaderNodeBsdfPrincipled'); em = nt.nodes.new('ShaderNodeEmission'); vc = nt.nodes.new('ShaderNodeVertexColor'); vc.layer_name = 'col'
    em.inputs['Color'].default_value = (1, 0, 1, 1); em.inputs['Strength'].default_value = 3
    nt.links.new(vc.outputs['Color'], bs.inputs['Base Color']); bs.inputs['Roughness'].default_value = .6
    nt.links.new(geo.outputs['Backfacing'], mix.inputs[0]); nt.links.new(bs.outputs[0], mix.inputs[1]); nt.links.new(em.outputs[0], mix.inputs[2]); nt.links.new(mix.outputs[0], o.inputs['Surface']); me.materials.append(mat)
    s = bpy.data.lights.new('s', 'SUN'); s.energy = 3.5; so = bpy.data.objects.new('s', s); sc.collection.objects.link(so); so.rotation_euler = (math.radians(50), 0, math.radians(-35))
    w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.55, .6, .65, 1); w.node_tree.nodes['Background'].inputs[1].default_value = 1.1
    sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.device = 'CPU'; sc.cycles.use_denoising = False
    sc.render.resolution_x = res; sc.render.resolution_y = int(res * 1.3)
    cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam); sc.collection.objects.link(co); sc.camera = co
    ims = []; cm = dict(CAMS); cm.update(cams or {})
    for vw in views:
        pos, tgt, lens = cm[vw]; cam.lens = lens; co.location = pos
        co.rotation_euler = (mathutils.Vector(tgt) - mathutils.Vector(pos)).to_track_quat('-Z', 'Y').to_euler()
        fn = f'/tmp/claude-0/work/_m_{vw}.png'; sc.render.filepath = fn; bpy.ops.render.render(write_still=True); ims.append(Image.open(fn).convert('RGB'))
    W = sum(i.width for i in ims); M = Image.new('RGB', (W, ims[0].height)); x = 0
    for i in ims: M.paste(i, (x, 0)); x += i.width
    M.save(out)
