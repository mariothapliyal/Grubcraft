"""Blender (bpy) render of glbs: front / back / above / side. Usage:
   python render_views.py out.png res glb1 [glb2 ...]
Workbench engine, texture colour, backface culling ON (like the demo renderer)."""
import sys, math
import bpy
from mathutils import Vector

out, res = sys.argv[1], int(sys.argv[2])
glbs = sys.argv[3:]
import os
views = [('front', 0, 6), ('q3', 38, 10), ('side', 90, 6), ('back', 180, 6), ('above', 20, 50)]
views = [v for v in views if v[0] in os.environ.get('VIEWS', 'front,q3,side,back,above').split(',')]
if len(glbs) > 1 and glbs[0].startswith('--views='):
    pass


def render_one(glb, tag, azim, elev, path, fit=1.0, ortho_h=None):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=glb)
    sc = bpy.context.scene
    sc.render.engine = 'BLENDER_WORKBENCH'
    sc.display.shading.light = 'STUDIO'
    sc.display.shading.color_type = 'TEXTURE'
    sc.display.shading.show_backface_culling = True
    sc.display.shading.show_cavity = False
    sc.display.shading.studio_light = 'studio.sl'
    sc.render.resolution_x = res
    sc.render.resolution_y = res
    sc.render.film_transparent = False
    sc.view_settings.view_transform = 'Standard'
    w = bpy.data.worlds.new('w'); w.color = (0.42, 0.45, 0.48); sc.world = w
    cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam)
    sc.collection.objects.link(co); sc.camera = co
    cam.type = 'ORTHO'
    objs = [o for o in bpy.context.scene.objects if o.type == 'MESH']
    zs = []
    for o in objs:
        for v in o.bound_box:
            zs.append(o.matrix_world @ Vector(v))
    lo = Vector((min(p.x for p in zs), min(p.y for p in zs), min(p.z for p in zs)))
    hi = Vector((max(p.x for p in zs), max(p.y for p in zs), max(p.z for p in zs)))
    ctr = (lo + hi) / 2
    size = max(hi.x - lo.x, hi.y - lo.y, hi.z - lo.z)
    cam.ortho_scale = (ortho_h or size * 1.08)
    fo = os.environ.get('FOCUS')
    if fo:
        cx, cy, cz, sz = [float(v) for v in fo.split(',')]
        ctr = Vector((cx, -cz, cy)); cam.ortho_scale = sz
    a, e = math.radians(azim), math.radians(elev)
    # blender gltf import: glTF +Y up -> Blender +Z up; glTF +Z fwd -> Blender -Y
    # character faces Blender -Y; camera at azim 0 looks from -Y toward +Y
    d = Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)))
    co.location = ctr + d * 6
    direction = ctr - co.location
    co.rotation_euler = direction.to_track_quat('-Z', 'Y').to_euler()
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)


if __name__ == '__main__':
    import os
    base, ext = os.path.splitext(out)
    for gi, glb in enumerate(glbs):
        for tag, az, el in views:
            render_one(glb, tag, az, el, f'{base}_{gi}_{tag}.png')
