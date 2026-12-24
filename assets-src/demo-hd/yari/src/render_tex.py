"""Render glb files (Blender Cycles, NOT the game). Backfaces show magenta."""
import sys, math, os, bpy, mathutils
from PIL import Image
CAMS = {'front': ((0, -4.2, 1.0), (0, 0, .85), 50), 'back': ((0, 4.2, 1.0), (0, 0, .85), 50), 'side': ((4.2, 0, 1.0), (0, 0, .85), 50),
        'top': ((0, -2.4, 4.0), (0, 0, .75), 50), 'frontc': ((0, -2.2, 1.45), (0, 0, 1.35), 85), 'torso': ((0.0, -1.6, 1.3), (0, 0, 1.15), 85),
        'head': ((0.0, -1.1, 1.58), (0, 0, 1.52), 85), 'wide': ((0, -7, 3), (0, .3, 1.0), 50), 'hand': ((-0.7, -0.9, 1.2), (-0.2, 0.0, 1.05), 85),
        'closeup250': ((0, -4.8, 1.0), (0, 0, .9), 50)}
def render_glb(path, views, out, res=480, samples=32, rotz=0.0, keep_bf=True, bg=(.55, .6, .65)):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=path)
    sc = bpy.context.scene
    for ob in sc.objects:
        if ob.type == 'MESH':
            ob.rotation_euler[2] += rotz
            for m in ob.data.materials:
                nt = m.node_tree; outn = [n for n in nt.nodes if n.type == 'OUTPUT_MATERIAL'][0]
                src = outn.inputs['Surface'].links[0].from_node
                if keep_bf:
                    mix = nt.nodes.new('ShaderNodeMixShader'); geo = nt.nodes.new('ShaderNodeNewGeometry'); em = nt.nodes.new('ShaderNodeEmission')
                    em.inputs['Color'].default_value = (1, 0, 1, 1); em.inputs['Strength'].default_value = 3
                    nt.links.new(geo.outputs['Backfacing'], mix.inputs[0]); nt.links.new(src.outputs[0], mix.inputs[1]); nt.links.new(em.outputs[0], mix.inputs[2])
                    nt.links.new(mix.outputs[0], outn.inputs['Surface'])
    sun = bpy.data.lights.new('s', 'SUN'); sun.energy = 3.2; sun.angle = .08; so = bpy.data.objects.new('s', sun); sc.collection.objects.link(so); so.rotation_euler = (math.radians(52), 0, math.radians(-38))
    fill = bpy.data.lights.new('f', 'SUN'); fill.energy = .6; fo = bpy.data.objects.new('f', fill); sc.collection.objects.link(fo); fo.rotation_euler = (math.radians(70), 0, math.radians(140))
    w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (*bg, 1); w.node_tree.nodes['Background'].inputs[1].default_value = 1.0
    sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.device = 'CPU'; sc.cycles.use_denoising = False
    sc.render.resolution_x = res; sc.render.resolution_y = int(res * 1.3)
    sc.view_settings.view_transform = 'Standard'
    cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam); sc.collection.objects.link(co); sc.camera = co
    ims = []
    for vw in views:
        pos, tgt, lens = CAMS[vw]; cam.lens = lens; co.location = pos
        co.rotation_euler = (mathutils.Vector(tgt) - mathutils.Vector(pos)).to_track_quat('-Z', 'Y').to_euler()
        fn = f'/tmp/claude-0/work/_t_{vw}.png'; sc.render.filepath = fn; bpy.ops.render.render(write_still=True); ims.append(Image.open(fn).convert('RGB'))
    W = sum(i.width for i in ims); M = Image.new('RGB', (W, ims[0].height)); x = 0
    for i in ims: M.paste(i, (x, 0)); x += i.width
    M.save(out); print('saved', out)
if __name__ == '__main__':
    render_glb(sys.argv[1], sys.argv[3].split(','), sys.argv[2], res=int(sys.argv[4]) if len(sys.argv) > 4 else 480)
