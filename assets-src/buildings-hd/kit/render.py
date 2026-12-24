"""Look at finished files the way a loader does: python render.py DIR OUT.png glb view [w h] ...
Views: play front back left right top close-*. Uses Blender (bpy) and the glb with its PNGs."""
import sys, math, os
import bpy
from mathutils import Vector
VIEWS = dict(play=((3.6, -6.2, 6.6), (0, -.15, 1.0), 45), front=((0.5, -8.2, 2.4), (0, 0, 1.35), 50), back=((-3.6, 6.4, 4.2), (0, 0, 1.2), 45),
             left=((-7.5, -2.4, 3.2), (0, 0, 1.3), 45), right=((7.2, -2.8, 3.4), (0, 0, 1.3), 45), top=((0, -.01, 10.5), (0, 0, 0), 50),
             close=((1.9, -4.3, 1.75), (.35, -1.2, 1.35), 40), roof=((2.6, -3.6, 4.2), (.3, -.5, 2.3), 45), base=((-3.6, -3.4, 1.1), (-1.5, -1.3, .7), 42),
             east=((4.2, -2.4, 2.3), (1.5, -.5, 1.4), 40), far=((14, -24, 26), (0, 0, 1), 45), mid=((7.5, -13, 14), (0, 0, 1), 45))


def scene(w, h, samples):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.use_denoising = True
    sc.render.resolution_x, sc.render.resolution_y = w, h
    sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'
    wo = bpy.data.worlds.new('w'); sc.world = wo; wo.use_nodes = True
    wo.node_tree.nodes['Background'].inputs[0].default_value = (.55, .68, .9, 1); wo.node_tree.nodes['Background'].inputs[1].default_value = .55
    l = bpy.data.lights.new('sun', 'SUN'); l.energy = 4.2; l.angle = .02; l.color = (1, .90, .76)
    o = bpy.data.objects.new('sun', l); o.rotation_euler = (math.radians(50), 0, math.radians(-38 + 0)); sc.collection.objects.link(o)
    bpy.ops.mesh.primitive_plane_add(size=80)
    m = bpy.data.materials.new('g'); m.use_nodes = True
    m.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value = (.115, .105, .07, 1); m.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value = 1
    bpy.context.object.data.materials.append(m)
    c = bpy.data.objects.new('cam', bpy.data.cameras.new('cam')); sc.collection.objects.link(c); sc.camera = c
    return sc


def load(d, glb, team=(.42, .035, .03), at=(0, 0, 0)):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=f'{d}/{glb}.glb', import_shading='NORMALS')
    new = [o for o in bpy.data.objects if o not in before]
    for o in new:
        if o.parent is None:
            o.location = o.location + Vector(at)
    for m in {s.material for o in new if o.type == 'MESH' for s in o.material_slots}:
        nt = m.node_tree; b = next(n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED')
        m.use_backface_culling = True
        img = nt.nodes.new('ShaderNodeTexImage'); img.image = bpy.data.images.load(f'{d}/team.png', check_existing=True); img.image.colorspace_settings.name = 'Non-Color'
        mix = nt.nodes.new('ShaderNodeMix'); mix.data_type = 'RGBA'; mix.blend_type = 'MULTIPLY'
        src = b.inputs['Base Color'].links[0].from_socket
        nt.links.new(img.outputs[0], mix.inputs['Factor']); nt.links.new(src, mix.inputs[6]); mix.inputs[7].default_value = (*team, 1)
        nt.links.new(mix.outputs[2], b.inputs['Base Color'])
        b.inputs['Emission Strength'].default_value = 1.6
        # faces seen from behind are invisible, as in the game
        out = next(n for n in nt.nodes if n.type == 'OUTPUT_MATERIAL')
        g, tr, ms = nt.nodes.new('ShaderNodeNewGeometry'), nt.nodes.new('ShaderNodeBsdfTransparent'), nt.nodes.new('ShaderNodeMixShader')
        nt.links.new(g.outputs['Backfacing'], ms.inputs[0]); nt.links.new(b.outputs[0], ms.inputs[1]); nt.links.new(tr.outputs[0], ms.inputs[2]); nt.links.new(ms.outputs[0], out.inputs[0])
    return new


def shoot(sc, view, path):
    e, t, lens = VIEWS[view]
    c = sc.camera; c.location = e; c.data.lens = lens
    c.rotation_euler = (Vector(t) - Vector(e)).to_track_quat('-Z', 'Y').to_euler()
    sc.render.filepath = path; bpy.ops.render.render(write_still=True)


if __name__ == '__main__':
    d, out, glb, views = sys.argv[1:5]
    w, h, n = (int(x) for x in (sys.argv[5:8] + ['1100', '850', '24'][len(sys.argv) - 5:]))
    sc = scene(w, h, n)
    load(d, glb)
    for v in views.split(','):
        shoot(sc, v, f'{out}_{v}.png')
