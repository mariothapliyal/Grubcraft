"""Real folds: hang a sheet of cloth over the figure with Blender's cloth solver, then tear its hem."""
import numpy as np, bpy
from build import mkmesh, link, g2, b2
from geo import *


def drape(V, F, pin, colliders, frames=45, stiff=8, mass=.25, gap=.006, wind=None, shrink=0.0, selfc=False):
    """V, F: sheet (quads best); pin: weight 0..1 per vertex; colliders: list of (V, F). Returns the settled V."""
    S = bpy.context.scene; S.frame_start = 1; S.frame_end = frames; cs = []
    for v, f in colliders:
        c = link(mkmesh(v, f, sharp=0), 'col'); c.modifiers.new('c', 'COLLISION'); c.collision.thickness_outer = gap; c.collision.cloth_friction = 12; cs.append(c)
    o = link(mkmesh(V, F, sharp=0), 'cloth'); g = o.vertex_groups.new(name='pin')
    for i, w in enumerate(pin):
        if w > 0: g.add([i], float(w), 'REPLACE')
    m = o.modifiers.new('cl', 'CLOTH'); s = m.settings; s.vertex_group_mass = 'pin'; s.quality = 6; s.mass = mass; s.tension_stiffness = s.compression_stiffness = stiff * 2; s.shear_stiffness = stiff; s.bending_stiffness = .15; s.air_damping = 2; s.shrink_min = shrink
    k = m.collision_settings; k.use_collision = bool(cs); k.distance_min = gap; k.collision_quality = 3; k.use_self_collision = selfc; k.self_distance_min = gap; m.point_cache.frame_end = frames
    if wind is not None: w = bpy.data.objects.new('w', None); S.collection.objects.link(w); bpy.context.view_layer.objects.active = w; w.select_set(True); bpy.ops.object.forcefield_toggle(); w.field.type = 'WIND'; w.field.strength = float(np.linalg.norm(wind)); from mathutils import Vector; w.rotation_euler = Vector((wind[0], -wind[2], wind[1])).to_track_quat('Z', 'Y').to_euler()
    for f in range(1, frames + 1): S.frame_set(f)
    e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); q = np.empty(len(e.vertices) * 3); e.vertices.foreach_get('co', q); o.to_mesh_clear()
    [bpy.data.objects.remove(x) for x in [o] + cs + ([w] if wind is not None else [])]; S.frame_set(1); q = g2(q.reshape(-1, 3)); assert np.abs(q - np.asarray(V)).max() < 1.2, ('cloth blew up', np.abs(q - np.asarray(V)).max()); return q


def fine(V, F, n=1):
    from build import modded
    return modded(V, F, [('SUBSURF', dict(levels=n))])[:2]


def tear(V, F, t, seed=0, depth=.16, freq=14, holes=.0, along=None):
    """cut a ragged hem: t = 0 at the top, 1 at the bottom, per vertex; along = coordinate across the cloth"""
    F = [tuple(f) for f in F]; t = np.asarray(t); rng = np.random.default_rng(seed); x = V[:, 0] if along is None else np.asarray(along)
    P = np.stack([x * freq, np.zeros(len(x)), np.full(len(x), seed * 3.7)], 1); n = fbm(P, 1, 3, seed); lim = 1 - depth * np.clip(.5 + 1.3 * n, 0, 1.6); h = fbm(np.stack([x * freq * .9, t * freq * .35, np.full(len(x), seed + .5)], 1), 1, 2, seed + 3)
    keep = [f for f in F if t[list(f)].mean() < np.mean(lim[list(f)]) and not (h[list(f)].mean() > .52 - holes * t[list(f)].mean() and t[list(f)].mean() > .35)]
    u, i = np.unique(np.concatenate([np.array(f) for f in keep]), return_inverse=True); o, k = [], 0
    for f in keep: o.append(tuple(int(q) for q in i[k:k + len(f)])); k += len(f)
    V = V[u].copy(); e = {(f[a], f[(a + 1) % len(f)]) for f in o for a in range(len(f))}; b = np.array([(a, c) for a, c in e if (c, a) not in e])      # round the stair steps of the cut
    for _ in range(4): S_ = np.zeros_like(V); n = np.zeros(len(V)); [(np.add.at(S_, b[:, a], V[b[:, 1 - a]]), np.add.at(n, b[:, a], 1)) for a in (0, 1)]; m = n > 0; V[m] = .45 * V[m] + .55 * S_[m] / n[m][:, None]
    return V, o, u


def puff(V, amp=.004, sc=18, seed=0): return V + nz(np.stack([fbm(V, sc, 2, seed), fbm(V, sc, 2, seed + 9), fbm(V, sc, 2, seed + 5)], 1)) * amp * fbm(V, sc, 3, seed + 2)[:, None]


def refine(V, ny, nx, k=3, close=False):
    """a k times finer smooth grid of a draped (ny, nx) sheet, with its 0..1 coordinates down and across"""
    from scipy.interpolate import RectBivariateSpline
    P = V.reshape(ny, nx, 3); x = np.arange(nx)
    if close: P = np.concatenate([P[:, -4:], P, P[:, :4]], 1); x = np.arange(-4, nx + 4)
    y2 = np.linspace(0, ny - 1, (ny - 1) * k + 1); x2 = np.linspace(0, nx, nx * k, endpoint=False) if close else np.linspace(0, nx - 1, (nx - 1) * k + 1)
    Q = np.stack([RectBivariateSpline(np.arange(ny), x, P[..., c])(y2, x2) for c in range(3)], -1); A, F = grid(Q, close); return A, F, np.repeat(y2 / (ny - 1), len(x2)), np.tile(x2 / x2.max(), len(y2))
