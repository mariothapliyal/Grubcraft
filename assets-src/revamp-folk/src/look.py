"""quick grey/colour look at raw meshes: look(out, [(V, F, colour)], views)"""
import numpy as np
def look(out, items, az=(0, 90, 180), el=5, cy=.55, span=1.25, w=700, h=900, spp=16, smooth=True, cx=0, cz=0):
    import bpy, math
    from mathutils import Vector
    from PIL import Image
    bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
    for k, (V, F, c) in enumerate(items):
        m = bpy.data.meshes.new('m'); m.from_pydata(np.stack([V[:, 0], -V[:, 2], V[:, 1]], 1).tolist(), [], np.asarray(F).tolist()); o = bpy.data.objects.new('m', m); sc.collection.objects.link(o); t = bpy.data.materials.new('t'); t.use_nodes = True; b = t.node_tree.nodes['Principled BSDF']; b.inputs[0].default_value = (*c, 1); b.inputs['Roughness'].default_value = .8; m.materials.append(t)
        if smooth: m.polygons.foreach_set('use_smooth', [True] * len(m.polygons))
    w_ = bpy.data.worlds.new('w'); sc.world = w_; w_.use_nodes = True; w_.node_tree.nodes['Background'].inputs[0].default_value = (.6, .7, .9, 1); w_.node_tree.nodes['Background'].inputs[1].default_value = .6
    s = bpy.data.objects.new('s', bpy.data.lights.new('s', 'SUN')); s.data.energy = 3.5; s.data.angle = .1; sc.collection.objects.link(s); c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(c); sc.camera = c; c.data.type = 'ORTHO'; c.data.ortho_scale = span
    sc.render.engine = 'CYCLES'; sc.cycles.samples = spp; sc.cycles.use_denoising = True; sc.cycles.max_bounces = 2; sc.render.resolution_x, sc.render.resolution_y = w, h; I = Image.new('RGB', (w * len(az), h))
    for i, a in enumerate(az):
        e = math.radians(el); a = math.radians(a); v = Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e))); c.location = Vector((cx, -cz, cy)) + v * 5; c.rotation_euler = (-v).to_track_quat('-Z', 'Y').to_euler(); s.rotation_euler = (math.radians(50), 0, a + math.radians(35)); sc.render.filepath = '/tmp/folk/_l.png'; bpy.ops.render.render(write_still=True); I.paste(Image.open('/tmp/folk/_l.png').convert('RGB'), (i * w, 0))
    I.save(out)
