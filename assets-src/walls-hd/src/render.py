"""Review renders of the finished glb files with their maps (Blender renders, not the game).

    python3 render.py OUT.png W H SAMPLES CAM TARGET LENS ITEM...
CAM and TARGET are x,y,z in Blender axes; ITEM is dir/slug@lod:x,y,z,turn(deg)  (GREY=1 leaves the maps out,
TEAM=r,g,b sets the side's colour)."""
import math
import os
import sys
import bpy
from mathutils import Vector

TEAM = tuple(float(c) for c in os.environ.get('TEAM', '0.06,0.13,0.42').split(','))


def material(d):
    m = bpy.data.materials.get(d) or bpy.data.materials.new(d)
    m.use_nodes = True
    t = m.node_tree
    t.nodes.clear()
    out = t.nodes.new('ShaderNodeOutputMaterial')
    b = t.nodes.new('ShaderNodeBsdfPrincipled')
    t.links.new(b.outputs[0], out.inputs[0])
    # as in the game, the back of a face is not drawn
    g, tr, mx = t.nodes.new('ShaderNodeNewGeometry'), t.nodes.new('ShaderNodeBsdfTransparent'), t.nodes.new('ShaderNodeMixShader')
    t.links.new(g.outputs['Backfacing'], mx.inputs[0])
    t.links.new(b.outputs[0], mx.inputs[1])
    t.links.new(tr.outputs[0], mx.inputs[2])
    t.links.new(mx.outputs[0], out.inputs[0])
    if os.environ.get('GREY'):
        b.inputs['Base Color'].default_value = (0.45, 0.45, 0.45, 1)
        return m

    def tex(n, srgb=False):
        i = t.nodes.new('ShaderNodeTexImage')
        i.image = bpy.data.images.load(f'{d}/{n}.png', check_existing=True)
        i.image.colorspace_settings.name = 'sRGB' if srgb else 'Non-Color'
        return i.outputs[0]
    a, team = tex('albedo', True), tex('team')
    mul = t.nodes.new('ShaderNodeMix')
    mul.data_type, mul.blend_type = 'RGBA', 'MULTIPLY'
    t.links.new(team, mul.inputs[0])
    t.links.new(a, mul.inputs[6])
    mul.inputs[7].default_value = (*(c * 2 for c in TEAM), 1)
    s = t.nodes.new('ShaderNodeSeparateColor')
    t.links.new(tex('orm'), s.inputs[0])
    ao = t.nodes.new('ShaderNodeMix')
    ao.data_type, ao.blend_type = 'RGBA', 'MULTIPLY'
    ao.inputs[0].default_value = 0.5
    t.links.new(mul.outputs[2], ao.inputs[6])
    t.links.new(s.outputs[0], ao.inputs[7])
    t.links.new(ao.outputs[2], b.inputs['Base Color'])
    t.links.new(s.outputs[1], b.inputs['Roughness'])
    t.links.new(s.outputs[2], b.inputs['Metallic'])
    if os.path.exists(f'{d}/emissive.png'):
        t.links.new(tex('emissive', True), b.inputs['Emission Color'])
        b.inputs['Emission Strength'].default_value = 2.0
    n = t.nodes.new('ShaderNodeNormalMap')
    t.links.new(tex('normal'), n.inputs['Color'])
    t.links.new(n.outputs[0], b.inputs['Normal'])
    return m


def load(path, lod):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=f'{path}_lod{lod}.glb')
    o = [q for q in bpy.data.objects if q not in before and q.type == 'MESH'][0]
    o.data.materials.clear()
    o.data.materials.append(material(os.path.dirname(path)))
    return o


def scene(items, ground=True):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    cache = {}
    for it in items:
        path, rest = it.rsplit('@', 1)
        lod, at = rest.split(':')
        x, y, z, r = [float(v) for v in at.split(',')]
        k = (path, lod)
        if k not in cache:
            cache[k] = load(path, lod)
            o = cache[k]
            o.rotation_mode = 'XYZ'
            bpy.context.view_layer.objects.active = o
            o['base'] = 1
            M = o.matrix_world.copy()
            o.data.transform(M)
            o.matrix_world.identity()
            inst = o
        else:
            inst = bpy.data.objects.new(path, cache[k].data)
            sc.collection.objects.link(inst)
        inst.location = (x, y, z)
        inst.rotation_euler = (0, 0, math.radians(r))
    if ground and not os.environ.get('NOGROUND'):
        steps = os.environ.get('STEPS')          # "y0,y1,z;..." terraces for slope shots
        g = bpy.data.materials.new('ground')
        g.use_nodes = True
        b = g.node_tree.nodes['Principled BSDF']
        n = g.node_tree.nodes.new('ShaderNodeTexNoise')
        n.inputs['Scale'].default_value = 3
        n.inputs['Detail'].default_value = 12
        r = g.node_tree.nodes.new('ShaderNodeValToRGB')
        r.color_ramp.elements[0].color, r.color_ramp.elements[1].color = (0.05, 0.05, 0.02, 1), (0.16, 0.13, 0.075, 1)
        r.color_ramp.elements[0].position, r.color_ramp.elements[1].position = 0.35, 0.65
        c = g.node_tree.nodes.new('ShaderNodeNewGeometry')
        g.node_tree.links.new(c.outputs[0], n.inputs[0])
        g.node_tree.links.new(n.outputs[0], r.inputs[0])
        g.node_tree.links.new(r.outputs[0], b.inputs['Base Color'])
        b.inputs['Roughness'].default_value = 1
        for s in (steps.split(';') if steps else ['-60,60,0']):
            y0, y1, z = [float(v) for v in s.split(',')]
            me = bpy.data.meshes.new('g')
            me.from_pydata([(-60, y0, z), (60, y0, z), (60, y1, z), (-60, y1, z), (-60, y0, z - 3), (60, y0, z - 3), (60, y1, z - 3), (-60, y1, z - 3)], [],
                           [(0, 1, 2, 3), (0, 4, 5, 1), (3, 2, 6, 7)])
            o = bpy.data.objects.new('g', me)
            me.materials.append(g)
            sc.collection.objects.link(o)
    w = bpy.data.worlds.new('w')
    sc.world = w
    w.use_nodes = True
    bg = w.node_tree.nodes['Background']
    bg.inputs[0].default_value = (0.55, 0.66, 0.85, 1)
    bg.inputs[1].default_value = 0.75
    sun = bpy.data.lights.new('sun', 'SUN')
    sun.energy, sun.angle, sun.color = 4.2, 0.02, (1, 0.90, 0.76)
    o = bpy.data.objects.new('sun', sun)
    o.rotation_euler = [math.radians(float(v)) for v in os.environ.get('SUN', '52,0,55').split(',')]
    sc.collection.objects.link(o)
    return sc


def shoot(sc, out, w, h, spp, cam, tgt, lens):
    c = bpy.data.cameras.new('c')
    c.lens = lens
    c.clip_start = 0.01
    o = bpy.data.objects.new('c', c)
    o.location = cam
    o.rotation_euler = (Vector(tgt) - Vector(cam)).to_track_quat('-Z', 'Y').to_euler()
    sc.collection.objects.link(o)
    sc.camera = o
    sc.render.engine = 'CYCLES'
    sc.cycles.samples = spp
    sc.cycles.use_denoising = True
    sc.view_settings.view_transform = 'AgX'
    sc.view_settings.look = 'AgX - Medium High Contrast'
    sc.view_settings.exposure = 0.35
    sc.render.resolution_x, sc.render.resolution_y = w, h
    sc.render.filepath = out
    bpy.ops.render.render(write_still=True)


if __name__ == '__main__':
    out, w, h, spp, cam, tgt, lens = sys.argv[1:8]
    f = lambda s: [float(v) for v in s.split(',')]
    shoot(scene(sys.argv[8:]), out, int(w), int(h), int(spp), f(cam), f(tgt), float(lens))
