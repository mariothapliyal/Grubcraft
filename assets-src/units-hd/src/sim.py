"""Real cloth folds: runs Blender's cloth solver on a tube or sheet grid over the body and returns the settled grid.
The cloth is made a little too big (negative shrink) with its ends pinned, so it buckles into natural folds."""
import bpy
import numpy as np


def cloth(G, body, pins, wrap=True, grow=0.12, gravity=1.0, frames=45, stiff=8.0, bend=0.15, wind=None, mass=0.3, gap=0.006, scale=5.0, pressure=0.0):
    """G (NU,NV,3) grid; body (V,F) collider or None; pins (NU,NV) weights 0..1"""
    bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
    b2 = lambda P: np.stack([P[..., 0], -P[..., 2], P[..., 1]], -1) * scale      # scaled up: the solver likes metre-size cloth
    nu, nv = G.shape[:2]; idx = np.arange(nu * nv).reshape(nu, nv); I = np.arange(nu if wrap else nu - 1); I1 = (I + 1) % nu
    F = [(int(idx[i, j]), int(idx[k, j]), int(idx[k, j + 1]), int(idx[i, j + 1])) for i, k in zip(I, I1) for j in range(nv - 1)]
    me = bpy.data.meshes.new('c'); me.from_pydata(b2(G).reshape(-1, 3).tolist(), [], F); ob = bpy.data.objects.new('c', me); sc.collection.objects.link(ob)
    vg = ob.vertex_groups.new(name='pin')
    for k, w in enumerate(np.asarray(pins).ravel()):
        if w > 0: vg.add([k], float(w), 'REPLACE')
    if body is not None:
        bm = bpy.data.meshes.new('b'); bm.from_pydata(b2(body[0]).tolist(), [], [tuple(int(x) for x in f) for f in body[1]]); bo = bpy.data.objects.new('b', bm); sc.collection.objects.link(bo)
        bo.modifiers.new('col', 'COLLISION'); bo.collision.thickness_outer = gap * scale; bo.collision.cloth_friction = 12
    m = ob.modifiers.new('cl', 'CLOTH'); s = m.settings; s.quality = 7; s.mass = mass; s.vertex_group_mass = 'pin'; s.pin_stiffness = 2
    s.tension_stiffness = s.compression_stiffness = stiff; s.shear_stiffness = stiff * .5; s.bending_stiffness = bend; s.shrink_min = -grow; s.shrink_max = -grow
    s.effector_weights.gravity = gravity; s.air_damping = 3
    if pressure: s.use_pressure = True; s.uniform_pressure_force = pressure
    c = m.collision_settings; c.use_collision = body is not None; c.distance_min = 0.004 * scale; c.collision_quality = 3; c.use_self_collision = False
    m.point_cache.frame_end = frames + 1; sc.frame_end = frames + 1
    if wind:
        bpy.ops.object.effector_add(type='WIND'); w = bpy.context.object; w.field.strength = wind[0]; w.field.noise = wind[2]; w.rotation_euler = wind[1]; w.field.seed = 3
    for f in range(1, frames + 1): sc.frame_set(f)
    e = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); q = np.empty(len(e.vertices) * 3); e.vertices.foreach_get('co', q); q = q.reshape(nu, nv, 3) / scale
    return np.stack([q[..., 0], q[..., 2], -q[..., 1]], -1)
