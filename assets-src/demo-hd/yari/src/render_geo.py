"""Flat-colour geometry check renders with backface culling made visible (magenta). Blender render, not the game."""
import sys, numpy as np, bpy, math
sys.path.insert(0, '.')
import yari, assemble as A
from PIL import Image
PAL = {'skin': (.75, .5, .35), 'hair': (.05, .04, .03), 'cloth': (.2, .3, .6), 'plate': (.15, .12, .1), 'lamellae': (.35, .1, .08), 'iron': (.5, .52, .56), 'wood': (.45, .3, .15),
       'hat': (.08, .08, .08), 'cord': (.8, .7, .3), 'kote': (.3, .25, .15), 'straw': (.7, .6, .3)}
def render(v, pose, lod, out, views=('front', 'back', 'top'), res=480, samples=24):
    parts, J = yari.build(yari.VARIANTS[v], pose)
    rects, d = A.pack(parts)
    meshes, h = A.build_lod(parts, lod)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    vs, fs, cs = [], [], []; off = 0
    for p, V, uv, T in meshes:
        vs.append(V); fs.append(T + off); off += len(V)
        c = PAL.get(p.mat.split(':')[0], (.5, .5, .5))
        if p.mat.startswith('cloth'): c = {'cloth:kimono': (.15, .25, .55), 'cloth:sleeve': (.1, .45, .35), 'cloth:legs': (.55, .45, .2), 'cloth:obi': (.7, .6, .3), 'cloth:tabi': (.85, .85, .8), 'cloth:hband': (.9, .9, .9)}.get(p.mat, c)
        cs.append(np.tile(c, (len(V), 1)))
    V = np.concatenate(vs); F = np.concatenate(fs); C = np.concatenate(cs)
    me = bpy.data.meshes.new('m'); me.from_pydata(V[:, [0, 2, 1]] * np.array([1, -1, 1]), [], F.tolist())  # y-up -> z-up, mirror fix handled by flipping winding
    me.update()
    att = me.color_attributes.new('col', 'FLOAT_COLOR', 'POINT')
    att.data.foreach_set('color', np.concatenate([C, np.ones((len(C), 1))], 1).ravel())
    ob = bpy.data.objects.new('o', me); sc.collection.objects.link(ob)
    for pl in me.polygons: pl.use_smooth = True
    mat = bpy.data.materials.new('mat'); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial'); mix = nt.nodes.new('ShaderNodeMixShader')
    geo = nt.nodes.new('ShaderNodeNewGeometry'); bsdf = nt.nodes.new('ShaderNodeBsdfPrincipled'); emi = nt.nodes.new('ShaderNodeEmission')
    vc = nt.nodes.new('ShaderNodeVertexColor'); vc.layer_name = 'col'
    emi.inputs['Color'].default_value = (1, 0, 1, 1); emi.inputs['Strength'].default_value = 3
    nt.links.new(vc.outputs['Color'], bsdf.inputs['Base Color']); bsdf.inputs['Roughness'].default_value = .6
    nt.links.new(geo.outputs['Backfacing'], mix.inputs['Fac']); nt.links.new(bsdf.outputs['BSDF'], mix.inputs[1]); nt.links.new(emi.outputs['Emission'], mix.inputs[2])
    nt.links.new(mix.outputs['Shader'], out_n.inputs['Surface']); me.materials.append(mat)
    sun = bpy.data.lights.new('s', 'SUN'); sun.energy = 3.5; so = bpy.data.objects.new('s', sun); sc.collection.objects.link(so); so.rotation_euler = (math.radians(50), 0, math.radians(-35))
    w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.55, .6, .65, 1); w.node_tree.nodes['Background'].inputs[1].default_value = 1.1
    sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.device = 'CPU'; sc.render.resolution_x = res; sc.render.resolution_y = int(res * 1.3); sc.cycles.use_denoising = False
    cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam); sc.collection.objects.link(co); sc.camera = co
    cam.lens = 50
    ims = []
    ctr = np.array([0, 0, 1.2]); ctr_top = np.array([0, 0, 1.4])
    import mathutils
    CAMS = {'front': ((0, -4.2, 1.0), (0, 0, .85), 50), 'back': ((0, 4.2, 1.0), (0, 0, .85), 50), 'side': ((4.2, 0, 1.0), (0, 0, .85), 50),
            'top': ((0, -2.4, 4.0), (0, 0, .75), 50), 'sidel': ((-4.2, 0, 1.0), (0, 0, .85), 50),
            'wide': ((0, -9, 2.2), (0, .3, 1.2), 50), 'frontc': ((0, -3.2, 1.2), (0, 0, 1.0), 85)}
    for vw in views:
        pos, tgt, lens = CAMS[vw]; cam.lens = lens
        co.location = pos
        co.rotation_euler = (mathutils.Vector(tgt) - mathutils.Vector(pos)).to_track_quat('-Z', 'Y').to_euler()
        fn = f'/tmp/claude-0/work/_r_{vw}.png'; sc.render.filepath = fn; bpy.ops.render.render(write_still=True); ims.append(Image.open(fn).convert('RGB'))
    W = sum(i.width for i in ims); M = Image.new('RGB', (W, ims[0].height)); x = 0
    for i in ims: M.paste(i, (x, 0)); x += i.width
    M.save(out); print('saved', out)
if __name__ == '__main__':
    v, pose, lod, out = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
    render(v, pose, lod, out, views=tuple(sys.argv[5].split(',')) if len(sys.argv) > 5 else ('front', 'back', 'top'))
