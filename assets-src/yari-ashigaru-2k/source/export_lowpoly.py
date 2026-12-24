"""Yari Ashigaru: high-poly test model -> game-ready low-poly (Grubcraft).

Runs end to end from the source .blend (built by build_ashigaru.py):

    bvenv/bin/python export_lowpoly.py -- [--src ashigaru.blend] [--work WORKDIR (default: system temp)] [--out ASSETDIR]
                                          [--stages build,bake,export]

Stages (each reads/writes WORKDIR/*.blend so they can be re-run one at a time):
  build   rest-pose copies of every part: HIGH (all modifiers, render subdivision) and LOW
          (base topology, no bevel/subsurf, un-subdivided bands/cones; small decals such as the
          ember seams, chest cords, tasset cords and crests are dropped from LOW and baked in);
          weights from the same data-transfer as the source, bone-parented parts weighted 1.0 to
          their bone; the spear is put in the right hand (as the earlier renders hold it);
          faces hidden in every test pose are removed (fewer texels for half-hidden ones); one UV
          atlas (smart-project islands, thin rims hinged onto their plates, ABF unwrap, per-part
          texel density, 3 px pack margin); sharp edges by angle; triangulated; weights normalised, max 4.
  bake    Cycles selected-to-active per part group (each LOW group only sees its own HIGH parts):
          albedo, team mask, normal (tangent, OpenGL +Y), AO, roughness, metallic, emission;
          misses are detected against the UV coverage and filled; 8 px dilation; PNGs written.
  export  one skinned mesh + Ashigaru_Rig, all actions as glTF animations -> yari-ashigaru.glb
Preview renders are made by preview_lowpoly.py.
"""
import bpy, bmesh, math, os, sys, json, time, tempfile
import numpy as np
from mathutils import Vector, Matrix
from mathutils.bvhtree import BVHTree

HERE = os.path.dirname(os.path.abspath(__file__))
argv = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
def arg(name, default):
    return argv[argv.index(name) + 1] if name in argv else default
SRC = os.path.abspath(arg('--src', os.path.join(HERE, 'ashigaru.blend')))
WORK = os.path.abspath(arg('--work', os.path.join(tempfile.gettempdir(), 'yari-ashigaru-lowpoly')))
OUT = os.path.abspath(arg('--out', os.path.join(HERE, 'out')))
STAGES = arg('--stages', 'build,bake,export').split(',')
RES = 2048
LODMODE = os.environ.get('LODMODE', 'B')
os.makedirs(WORK, exist_ok=True); os.makedirs(OUT, exist_ok=True)
LOW_BLEND = os.path.join(WORK, 'lowpoly_work.blend')
BAKED_BLEND = os.path.join(WORK, 'lowpoly_baked.blend')

GROUPS = ['body', 'head', 'pants', 'feet', 'do', 'kusa', 'arms', 'legs', 'hat', 'banner', 'sword', 'yari', 'hair']
# spear placement: the grip and direction the earlier renders use, in Idle_Sword frame 10
YARI_POSE = ('Idle_Sword', 10, Vector((0.15, -1.0, 0.55)))
TEAM_GREY = 0.8          # linear base colour baked where TeamSilk is (the game tints it)


def group_of(name):
    if name.startswith('Farmer_'):
        return {'Farmer_Body': 'body', 'Farmer_Head': 'head', 'Farmer_Pants': 'pants', 'Farmer_Feet': 'feet'}[name]
    for prefix, g in (('Do_', 'do'), ('Odoshi', 'do'), ('Watagami', 'do'), ('Kusazuri', 'kusa'), ('KusaCord', 'kusa'),
                      ('Obi', 'kusa'), ('Kote', 'arms'), ('Kyahan', 'legs'), ('Suneate', 'legs'), ('Jingasa', 'hat'),
                      ('ChinCord', 'hat'), ('Sashi', 'banner'), ('BannerMon', 'banner'), ('Saya', 'sword'),
                      ('Tsuka', 'sword'), ('Tsuba', 'sword'), ('Katana', 'sword'), ('Sode', 'arms'), ('Knot', 'kusa'), ('Eri', 'arms'), ('Belt', 'kusa'), ('Pouch', 'sword'), ('Flask', 'sword'), ('Tekko', 'arms'), ('Yari', 'yari'), ('Eye', 'head'), ('Hair', 'hair')):
        if name.startswith(prefix):
            return g
    return None

def bake_only(name):
    """Small surface details that live only in the textures of the part they sit on."""
    return name.startswith(('Do_Seam', 'Odoshi', 'KusaCord', 'JingasaMon', 'BannerMon'))

LOW_SMOOTH = ('Kote', 'Kyahan', 'Farmer_Pants', 'Farmer_Body', 'Obi', 'Sode', 'KnotLoop')

def unsubdivide(name):
    """Parts whose ring/grid resolution is halved (their curvature detail goes to the normal map)."""
    return name.startswith(('Kusazuri', 'SashiBanner')) or name in ('JingasaRim',)

def set_action(arm, action, frame):
    arm.animation_data_create()
    act = bpy.data.actions[action]
    arm.animation_data.action = act
    try:
        arm.animation_data.action_slot = act.slots[0]
    except Exception:
        pass
    bpy.context.scene.frame_set(frame)
    bpy.context.view_layer.update()

def link_new(name, me, coll):
    o = bpy.data.objects.new(name, me); coll.objects.link(o); return o

def select_only(objs, active=None):
    bpy.ops.object.select_all(action='DESELECT')
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = active or objs[0]


# ===================================================================================== build
def stage_build():
    t0 = time.time()
    bpy.ops.wm.open_mainfile(filepath=SRC)
    sc = bpy.context.scene
    arm = bpy.data.objects['Ashigaru_Rig']
    ws = [o for o in bpy.data.objects if o.name.startswith('WeightSource')]

    # ---- the spear goes in the right hand: rest placement that lands at the render grip in Idle_Sword f10
    arm.data.pose_position = 'POSE'
    set_action(arm, YARI_POSE[0], YARI_POSE[1])
    pb = arm.pose.bones['Wrist.R']
    grip = (arm.matrix_world @ pb.matrix) @ Vector((0, 0.06, 0))
    w_pose = Matrix.Translation(grip) @ YARI_POSE[2].normalized().to_track_quat('Y', 'Z').to_matrix().to_4x4()
    deform = arm.matrix_world @ pb.matrix @ pb.bone.matrix_local.inverted() @ arm.matrix_world.inverted()
    yari = bpy.data.objects['Yari']
    yari.parent = None
    yari.matrix_world = deform.inverted() @ w_pose
    yari['rigid_bone'] = 'Wrist.R'
    arm.animation_data.action = None
    arm.data.pose_position = 'REST'
    for b in arm.pose.bones:
        b.location = (0, 0, 0); b.rotation_quaternion = (1, 0, 0, 0); b.rotation_euler = (0, 0, 0); b.scale = (1, 1, 1)
    bpy.context.view_layer.update()

    high_col = bpy.data.collections.new('HIGH'); sc.collection.children.link(high_col)
    low_col = bpy.data.collections.new('LOW'); sc.collection.children.link(low_col)
    sources = [o for o in bpy.data.objects if o.type == 'MESH' and group_of(o.name) and o not in ws]

    def eval_copy(src, mode):
        o = src.copy(); o.data = src.data.copy(); sc.collection.objects.link(o)
        for m in list(o.modifiers):
            if m.type == 'ARMATURE':
                o.modifiers.remove(m)
            elif m.type == 'SUBSURF':
                if mode == 'high':
                    m.levels = m.render_levels
                elif src.name.startswith(LOW_SMOOTH):
                    m.levels = 1; m.render_levels = 1       # keep one level of smoothing in the low (round limbs, smooth silhouettes)
                else:
                    o.modifiers.remove(m)
            elif m.type == 'BEVEL' and mode == 'low':
                o.modifiers.remove(m)
            elif m.type == 'DISPLACE' and mode == 'low' and not src.name.startswith('Farmer_'):
                o.modifiers.remove(m)
        if mode == 'low' and unsubdivide(src.name):
            d = o.modifiers.new('Unsub', 'DECIMATE'); d.decimate_type = 'UNSUBDIV'; d.iterations = 1
            with bpy.context.temp_override(object=o):
                bpy.ops.object.modifier_move_to_index(modifier='Unsub', index=0)
        dg = bpy.context.evaluated_depsgraph_get()
        e = o.evaluated_get(dg)
        me = bpy.data.meshes.new_from_object(e, preserve_all_data_layers=True, depsgraph=dg)
        me.transform(e.matrix_world)
        if e.matrix_world.determinant() < 0: me.flip_normals()
        if not src.name.startswith('Farmer_'):     # some built parts (mirrored sleeve, spear caps) were wound inward
            bm = bmesh.new(); bm.from_mesh(me)
            bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
            bm.to_mesh(me); bm.free()
        bpy.data.objects.remove(o)
        me.name = f'{src.name}_{mode}'
        return me

    highs, lows = [], []
    for src in sources:
        g = group_of(src.name)
        rigid_bone = src.get('rigid_bone') or (src.parent_bone if src.parent_type == 'BONE' else None)
        hme = eval_copy(src, 'high')
        h = link_new(src.name + '_HI', hme, high_col); h['grp'] = g; highs.append(h)
        if bake_only(src.name):
            continue
        lme = eval_copy(src, 'low')
        lo = link_new(src.name + '_LO', lme, low_col); lo['grp'] = g; lo['src'] = src.name
        if rigid_bone:
            for vg in list(lo.vertex_groups): lo.vertex_groups.remove(vg)
            vg = lo.vertex_groups.new(name=rigid_bone); vg.add(range(len(lme.vertices)), 1.0, 'REPLACE')
        # per-face tags: group id and texel-density factor
        gi = lme.attributes.new('grp', 'INT', 'FACE'); dn = lme.attributes.new('dens', 'FLOAT', 'FACE')
        mats = [m.name if m else '' for m in lme.materials]
        for p in lme.polygons:
            gi.data[p.index].value = GROUPS.index(g)
            mat = mats[p.material_index] if mats else ''
            nz = p.normal.z
            d = {'head': 3.0, 'do': 1.3, 'body': 1.0, 'pants': 0.75, 'legs': 0.8, 'arms': 0.9, 'kusa': 1.0,
                 'banner': 0.9, 'sword': 0.6, 'yari': 0.9, 'feet': 0.8, 'hat': 1.3, 'hair': 0.7}[g]
            if g == 'hat' and nz < 0.2: d = 0.7
            if g == 'feet' and nz < -0.6: d = 0.3            # soles
            if mat == 'ShaftLacquer': d = 0.3                # spear shaft, banner pole
            dn.data[p.index].value = d
        lows.append(lo)
    for o in ws: bpy.data.objects.remove(o)
    keep = set(high_col.objects) | set(low_col.objects)
    for o in [o for o in bpy.data.objects if o.type == 'MESH' and o not in keep]:
        bpy.data.objects.remove(o)
    print(f'[build] parts: {len(highs)} high, {len(lows)} low  ({time.time()-t0:.1f}s)')

    # ---- join the low parts into one mesh
    select_only(lows)
    bpy.ops.object.join()
    low = bpy.context.object; low.name = 'YariAshigaru'; low.data.name = 'YariAshigaru'
    me = low.data
    for p in me.polygons: p.use_smooth = True
    # weld coincident verts within each part only (they were welded in the source already); remove loose
    bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context='VERTS')
    bm.to_mesh(me); bm.free()
    low.parent = arm
    am = low.modifiers.new('Rig', 'ARMATURE'); am.object = arm
    clean_weights(low)

    # ---- closed copy (before hidden-face removal) for the lower detail levels: thin plates stay closed shells
    closed = low.copy(); closed.data = low.data.copy(); closed.name = 'LOD_SRC'; closed.data.name = 'LOD_SRC'
    bpy.context.scene.collection.objects.link(closed)
    cbm = bmesh.new(); cbm.from_mesh(closed.data); bmesh.ops.triangulate(cbm, faces=cbm.faces, quad_method='BEAUTY', ngon_method='BEAUTY')
    cbm.to_mesh(closed.data); cbm.free()
    closed.hide_viewport = True; closed.hide_render = True

    # ---- remove faces nobody can see (inside the armour shells), tested in several poses
    remove_hidden_faces(low, arm)

    # ---- UV atlas
    make_uvs(low)

    # ---- normals: smooth with sharp edges by angle; triangulate so bake and export share tangents
    select_only([low])
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(50), keep_sharp_edges=True)
    bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method='BEAUTY', ngon_method='BEAUTY')
    bm.to_mesh(me); bm.free()
    clean_weights(low)
    stats(low, arm)
    bpy.ops.wm.save_as_mainfile(filepath=LOW_BLEND)
    print(f'[build] saved {LOW_BLEND}  ({time.time()-t0:.1f}s)')


def clean_weights(obj):
    select_only([obj])
    # remove groups that are not bones
    arm = obj.modifiers['Rig'].object
    for vg in list(obj.vertex_groups):
        if vg.name not in arm.data.bones: obj.vertex_groups.remove(vg)
    with bpy.context.temp_override(object=obj, selected_editable_objects=[obj]):
        bpy.ops.object.vertex_group_clean(group_select_mode='ALL', limit=0.01, keep_single=True)
        bpy.ops.object.vertex_group_limit_total(group_select_mode='ALL', limit=4)
        bpy.ops.object.vertex_group_normalize_all(group_select_mode='ALL', lock_active=False)
    unweighted = sum(1 for v in obj.data.vertices if not any(g.weight > 0 for g in v.groups))
    if unweighted: print(f'[weights] WARNING {unweighted} unweighted verts')


def fib_hemisphere(n):
    out = []
    ga = math.pi * (3 - math.sqrt(5))
    for i in range(n):
        z = 0.03 + 0.97 * (1 - (i + 0.5) / n)       # keep away from exactly grazing
        r = math.sqrt(max(0, 1 - z * z)); a = i * ga
        out.append(Vector((math.cos(a) * r, math.sin(a) * r, z)))
    return out

HIDDEN_TEST_POSES = [None, ('Walk', 8), ('Walk', 24), ('Run', 5), ('Sword_Slash', 10), ('Sword_Slash', 16),
                     ('Kick_Right', 10), ('Idle_Sword', 10), ('Death', 25), ('Roll', 12), ('Punch_Right', 10)]

OPEN_RAYS = 80
OPEN_ENOUGH = 0.3      # stop testing a face once this fraction of its rays escapes
HIDDEN_MAX = 0.03      # faces whose rays (nearly) never escape in any test pose are removed

def remove_hidden_faces(low, arm):
    """Openness of a face = best fraction of hemisphere rays that leave the model, over the test poses."""
    t0 = time.time()
    me = low.data
    npoly = len(me.polygons)
    openness = np.zeros(npoly, np.float32)
    dirs = fib_hemisphere(OPEN_RAYS)
    for pose in HIDDEN_TEST_POSES:
        if pose is None:
            arm.data.pose_position = 'REST'; bpy.context.view_layer.update()
        else:
            arm.data.pose_position = 'POSE'; set_action(arm, *pose)
        dg = bpy.context.evaluated_depsgraph_get()
        e = low.evaluated_get(dg); m = e.to_mesh()
        verts = [v.co.copy() for v in m.vertices]
        polys = [tuple(p.vertices) for p in m.polygons]
        bvh = BVHTree.FromPolygons(verts, polys, epsilon=0.0)
        for p in m.polygons:
            if openness[p.index] >= OPEN_ENOUGH: continue
            n = p.normal
            if n.length < 0.5: openness[p.index] = 1.0; continue
            q = n.to_track_quat('Z', 'Y').to_matrix()
            samples = [p.center]
            if p.area > 4e-4:
                samples += [p.center.lerp(verts[vi], 0.7) for vi in p.vertices]
            for s_ in samples:
                o = s_ + n * 0.002
                free = 0
                for i, d in enumerate(dirs):
                    if bvh.ray_cast(o, q @ d, 3.0)[0] is None:
                        free += 1
                        if free >= OPEN_ENOUGH * OPEN_RAYS: break
                openness[p.index] = max(openness[p.index], free / OPEN_RAYS)
                if openness[p.index] >= OPEN_ENOUGH: break
        e.to_mesh_clear()
    arm.data.pose_position = 'REST'
    if arm.animation_data: arm.animation_data.action = None
    bpy.context.view_layer.update()
    op = me.attributes.new('open', 'FLOAT', 'FACE'); op.data.foreach_set('value', openness)
    hidden = np.nonzero(openness < HIDDEN_MAX)[0]
    grp = np.zeros(npoly, int); me.attributes['grp'].data.foreach_get('value', grp)
    report = {GROUPS[g]: int((grp[hidden] == g).sum()) for g in range(len(GROUPS)) if (grp[hidden] == g).any()}
    bm = bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[bm.faces[i] for i in hidden], context='FACES_ONLY')
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context='VERTS')
    bmesh.ops.delete(bm, geom=[e for e in bm.edges if not e.link_faces], context='EDGES')
    bm.to_mesh(me); bm.free()
    print(f'[hidden] removed {len(hidden)} of {npoly} faces {report}; '
          f'{int(((openness >= HIDDEN_MAX) & (openness < OPEN_ENOUGH)).sum())} more are half-hidden ({time.time()-t0:.1f}s)')


def attach_rims(bm):
    """Thin solidify rims would each be a separate sliver island (mostly margin once packed): hinge each
    rim face onto its most open (outer) neighbour by clearing the seam on one long edge."""
    gl = bm.faces.layers.int.get('grp'); ol = bm.faces.layers.float.get('open')
    body_groups = {GROUPS.index(g) for g in ('body', 'head', 'pants', 'feet')}
    def is_rim(f):
        if len(f.verts) != 4 or f[gl] in body_groups: return False
        ls = sorted(e.calc_length() for e in f.edges)
        return ls[0] < 0.012 and ls[-1] > 2.5 * ls[0]
    rim = {f for f in bm.faces if is_rim(f)}
    n = 0
    for f in rim:
        short = min(e.calc_length() for e in f.edges)
        best = None
        for e in f.edges:
            if not e.seam or e.calc_length() < 2 * short or len(e.link_faces) != 2: continue
            g = e.link_faces[0] if e.link_faces[1] is f else e.link_faces[1]
            if g in rim or g[gl] != f[gl] or g.normal.dot(f.normal) < -0.1: continue
            if best is None or g[ol] > best[1]: best = (e, g[ol])
        if best:
            best[0].seam = False; n += 1
    return n


def cut_rings(bm):
    """Seam-bounded islands with holes (rims of solidified bands, rings) get one cut per extra hole,
    so the unwrap lays them out as strips instead of circles."""
    parent = list(range(len(bm.faces)))
    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]; i = parent[i]
        return i
    for e in bm.edges:
        if not e.seam and len(e.link_faces) == 2:
            a, b = find(e.link_faces[0].index), find(e.link_faces[1].index)
            if a != b: parent[a] = b
    islands = {}
    for f in bm.faces: islands.setdefault(find(f.index), set()).add(f)
    cuts = 0
    for faces in islands.values():
        for _ in range(8):
            edges = {e for f in faces for e in f.edges}
            border = {e for e in edges if e.seam or len(e.link_faces) != 2 or any(lf not in faces for lf in e.link_faces)}
            comp = {}
            for e in border:                        # boundary components (union-find on verts)
                for v in e.verts: comp.setdefault(v, v)
            def cf(v):
                while comp[v] is not v:
                    comp[v] = comp[comp[v]]; v = comp[v]
                return v
            for e in border:
                a, b = cf(e.verts[0]), cf(e.verts[1])
                if a is not b: comp[a] = b
            roots = {cf(v) for v in comp}
            if len(roots) < 2: break
            r0 = next(iter(roots))
            start = [v for v in comp if cf(v) is r0]
            prev = {v: None for v in start}; frontier = list(start); goal = None
            inner = edges - border
            while frontier and goal is None:
                nxt = []
                for v in frontier:
                    for e in v.link_edges:
                        if e not in inner: continue
                        w = e.other_vert(v)
                        if w in prev: continue
                        prev[w] = (v, e)
                        if w in comp and cf(w) is not r0: goal = w; break
                        nxt.append(w)
                    if goal: break
                frontier = nxt
            if goal is None: break
            v = goal
            while prev[v] is not None:
                u, e = prev[v]; e.seam = True; cuts += 1; v = u
    return cuts


def uv_islands(bm, uvl):
    """Face islands: faces connected through edges whose two loops share UVs."""
    parent = list(range(len(bm.faces)))
    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]; i = parent[i]
        return i
    for e in bm.edges:
        if len(e.link_loops) != 2: continue
        l1, l2 = e.link_loops
        a1, b1 = l1[uvl].uv, l1.link_loop_next[uvl].uv
        a2, b2 = l2[uvl].uv, l2.link_loop_next[uvl].uv
        if ((a1 - b2).length < 1e-6 and (b1 - a2).length < 1e-6) or ((a1 - a2).length < 1e-6 and (b1 - b2).length < 1e-6):
            ra, rb = find(l1.face.index), find(l2.face.index)
            if ra != rb: parent[ra] = rb
    isl = {}
    for f in bm.faces: isl.setdefault(find(f.index), []).append(f)
    return list(isl.values())


def _island_fill(faces, uvl):
    us = [l[uvl].uv for f in faces for l in f.loops]
    w = max(u.x for u in us) - min(u.x for u in us); h = max(u.y for u in us) - min(u.y for u in us)
    a = 0.0
    for f in faces:
        p = [l[uvl].uv for l in f.loops]
        for k in range(1, len(p) - 1): a += abs((p[k] - p[0]).cross(p[k + 1] - p[0])) / 2
    return a / max(w * h, 1e-12)

def straighten_strips(me):
    """Planar rims unwrap as arcs that waste atlas space; lay quad strips out straight (follow active quads)."""
    bm = bmesh.from_edit_mesh(me); uvl = bm.loops.layers.uv.verify()
    todo = [[f.index for f in faces] for faces in uv_islands(bm, uvl)
            if len(faces) >= 3 and all(len(f.verts) == 4 for f in faces) and _island_fill(faces, uvl) < 0.4]
    for idx in todo:
        bm = bmesh.from_edit_mesh(me); bm.faces.ensure_lookup_table(); uvl = bm.loops.layers.uv.verify()
        for f in bm.faces: f.select_set(False)
        faces = [bm.faces[i] for i in idx]
        for f in faces: f.select_set(True)
        act = faces[len(faces) // 2]
        ls = list(act.loops)
        a = ((ls[0].vert.co - ls[1].vert.co).length + (ls[2].vert.co - ls[3].vert.co).length) / 2
        b = ((ls[1].vert.co - ls[2].vert.co).length + (ls[3].vert.co - ls[0].vert.co).length) / 2
        for l, uv in zip(ls, ((0, 0), (a, 0), (a, b), (0, b))): l[uvl].uv = uv
        bm.faces.active = act
        bmesh.update_edit_mesh(me)
        bpy.ops.uv.select_all(action='SELECT')
        bpy.ops.uv.follow_active_quads(mode='LENGTH_AVERAGE')
    bm = bmesh.from_edit_mesh(me)
    for f in bm.faces: f.select_set(True)
    bmesh.update_edit_mesh(me)
    return len(todo)


def make_uvs(low):
    t0 = time.time()
    me = low.data
    while me.uv_layers: me.uv_layers.remove(me.uv_layers[0])
    me.uv_layers.new(name='UVMap')
    select_only([low])
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.002, area_weight=0.0,
                             correct_aspect=True, scale_to_bounds=False)
    bpy.ops.uv.seams_from_islands(mark_seams=True, mark_sharp=False)
    bpy.ops.object.mode_set(mode='OBJECT')
    bm = bmesh.new(); bm.from_mesh(me)
    attached = attach_rims(bm)
    cuts = cut_rings(bm)
    bm.to_mesh(me); bm.free()
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.select_all(action='SELECT')
    bpy.ops.uv.unwrap(method='ANGLE_BASED', fill_holes=True, correct_aspect=True, margin=0.002)
    bpy.ops.uv.average_islands_scale()
    straightened = straighten_strips(me)
    bpy.ops.uv.select_all(action='SELECT')
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode='OBJECT')
    print(f'[uv] rims attached: {attached}, ring cuts: {cuts} edges, straightened {straightened} curved strips')
    # texel density: scale every island by its faces' density factor
    bm = bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table()
    uvl = bm.loops.layers.uv.active
    dl = bm.faces.layers.float.get('dens')
    ol = bm.faces.layers.float.get('open')
    islands = uv_islands(bm, uvl)
    for faces in islands:
        a = sum(f.calc_area() for f in faces) or 1.0
        # half-hidden faces (inside of shells, seen only through gaps) get less texture
        k = sum(f[dl] * min(1.0, 0.3 + 0.7 * f[ol] / OPEN_ENOUGH) * f.calc_area() for f in faces) / a
        loops = [l for f in faces for l in f.loops]
        c = sum((l[uvl].uv for l in loops), Vector((0, 0))) / len(loops)
        for l in loops: l[uvl].uv = c + (l[uvl].uv - c) * k
    bm.to_mesh(me); bm.free()
    bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.select_all(action='SELECT')
    margin = 3.0 / RES
    bpy.ops.uv.pack_islands(udim_source='CLOSEST_UDIM', rotate=True, rotate_method='CARDINAL', scale=True,
                            merge_overlap=False, margin_method='FRACTION', margin=margin, shape_method='CONCAVE')
    bpy.ops.object.mode_set(mode='OBJECT')
    print(f'[uv] {len(islands)} islands packed ({time.time()-t0:.1f}s)')


def stats(low, arm):
    me = low.data
    me.calc_loop_triangles()
    maxw = max(len([g for g in v.groups if g.weight > 0]) for v in me.vertices)
    grp = np.zeros(len(me.polygons), int); me.attributes['grp'].data.foreach_get('value', grp)
    per = {GROUPS[g]: int((grp == g).sum()) for g in range(len(GROUPS))}
    print(f'[stats] tris={len(me.loop_triangles)} verts={len(me.vertices)} maxw={maxw} bones={len(arm.data.bones)} per-group={per}')


# ===================================================================================== bake
# per-group cage extrusion / max ray distance (metres); thin cords and seams sit up to ~1 cm proud
BAKE_RAYS = {'default': (0.015, 0.05)}
# Crests that float ~1 cm in front of the banner (and cut into its wave) give broken relief: they are
# baked as colour/roughness only, the banner's normal and AO come from the cloth alone.
DECALS = {'banner': ('BannerMon',)}
PASSES = ['normal', 'albedo', 'rmt', 'emit', 'ao']   # rmt = roughness, metallic, team mask

def _principled(mat):
    return next((n for n in mat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED'), None) if mat and mat.node_tree else None

def _feed(nt, src_input, dst_socket, value=None):
    """Connect whatever drives src_input (or its value) into dst_socket."""
    if value is not None:
        dst_socket.default_value = value; return
    if src_input.is_linked:
        nt.links.new(src_input.links[0].from_socket, dst_socket)
    else:
        v = src_input.default_value
        try:
            dst_socket.default_value = v
        except TypeError:
            dst_socket.default_value = v[0] if hasattr(v, '__len__') else (v, v, v, 1)

def setup_high_pass(mats, kind):
    """kind in albedo/rmt/emit: an emission-only output carrying that data; None: original shading."""
    for m in mats:
        nt = m.node_tree
        for n in [n for n in nt.nodes if n.name.startswith('BK_')]: nt.nodes.remove(n)
        orig_out = next(n for n in nt.nodes if n.type == 'OUTPUT_MATERIAL' and not n.name.startswith('BK_'))
        if kind is None:
            orig_out.is_active_output = True; continue
        b = _principled(m)
        em = nt.nodes.new('ShaderNodeEmission'); em.name = 'BK_emit'; em.inputs['Strength'].default_value = 1.0
        out = nt.nodes.new('ShaderNodeOutputMaterial'); out.name = 'BK_out'
        nt.links.new(em.outputs[0], out.inputs['Surface'])
        out.is_active_output = True
        team = m.name.startswith('TeamSilk')
        if kind == 'albedo':
            if team: em.inputs['Color'].default_value = (TEAM_GREY, TEAM_GREY, TEAM_GREY, 1)
            else: _feed(nt, b.inputs['Base Color'], em.inputs['Color'])
        elif kind == 'rmt':
            cc = nt.nodes.new('ShaderNodeCombineColor'); cc.name = 'BK_cc'
            _feed(nt, b.inputs['Roughness'], cc.inputs[0])
            _feed(nt, b.inputs['Metallic'], cc.inputs[1])
            cc.inputs[2].default_value = 1.0 if team else 0.0
            nt.links.new(cc.outputs[0], em.inputs['Color'])
        elif kind == 'emit':
            if b.inputs['Emission Strength'].default_value > 0 or b.inputs['Emission Strength'].is_linked:
                _feed(nt, b.inputs['Emission Color'], em.inputs['Color'])
            else:
                em.inputs['Color'].default_value = (0, 0, 0, 1)

def img_np(img):
    a = np.empty(img.size[0] * img.size[1] * 4, np.float32); img.pixels.foreach_get(a)
    return a.reshape(img.size[1], img.size[0], 4)

def dilate(buf, mask, iters):
    buf = buf.copy(); mask = mask.copy()
    H, W = mask.shape
    for _ in range(iters):
        acc = np.zeros_like(buf); cnt = np.zeros((H, W), np.float32)
        pm = np.pad(mask, 1); pb = np.pad(buf, ((1, 1), (1, 1), (0, 0)))
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                if dy == 0 and dx == 0: continue
                mm = pm[1 + dy:1 + dy + H, 1 + dx:1 + dx + W]
                acc += pb[1 + dy:1 + dy + H, 1 + dx:1 + dx + W] * mm[..., None]; cnt += mm
        new = (~mask) & (cnt > 0)
        if not new.any(): break
        buf[new] = acc[new] / cnt[new][:, None]; mask |= new
    return buf, mask

def lin2srgb(x):
    x = np.clip(x, 0, 1)
    return np.where(x <= 0.0031308, x * 12.92, 1.055 * np.power(x, 1 / 2.4) - 0.055)

def save_png(arr, path, mode='RGB'):
    """arr: (H,W,3) or (H,W) display-ready values 0..1, row 0 = bottom (Blender order)."""
    H, W = arr.shape[:2]
    rgba = np.ones((H, W, 4), np.float32)
    if arr.ndim == 2: rgba[..., 0] = rgba[..., 1] = rgba[..., 2] = arr
    else: rgba[..., :3] = arr
    rgba = np.round(np.clip(rgba, 0, 1) * 255) / 255
    img = bpy.data.images.new(os.path.basename(path), W, H, alpha=False, float_buffer=False)
    img.colorspace_settings.name = 'Non-Color'
    img.pixels.foreach_set(rgba.ravel())
    img.filepath_raw = path; img.file_format = 'PNG'
    sc = bpy.context.scene
    sc.render.image_settings.color_mode = mode; sc.render.image_settings.color_depth = '8'
    sc.render.image_settings.compression = 90
    img.save_render(path, scene=sc)
    bpy.data.images.remove(img)

def stage_bake():
    t0 = time.time()
    bpy.ops.wm.open_mainfile(filepath=LOW_BLEND)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'
    sc.cycles.use_denoising = False
    if not sc.world: sc.world = bpy.data.worlds.new('BakeWorld')
    sc.world.use_nodes = True
    sc.world.node_tree.nodes['Background'].inputs[0].default_value = (0, 0, 0, 1)
    sc.world.light_settings.distance = 0.08           # AO reach
    low = bpy.data.objects['YariAshigaru']
    arm = bpy.data.objects['Ashigaru_Rig']
    arm.data.pose_position = 'REST'
    highs = [o for o in bpy.data.collections['HIGH'].objects]
    high_mats = sorted({s.material for o in highs for s in o.material_slots if s.material}, key=lambda m: m.name)

    tmp = bpy.data.images.new('BK_tmp', RES, RES, alpha=True, float_buffer=True)
    tmp.colorspace_settings.name = 'Non-Color'
    tgt = bpy.data.materials.new('BK_target'); tgt.use_nodes = True
    tn = tgt.node_tree.nodes.new('ShaderNodeTexImage'); tn.image = tmp
    tgt.node_tree.nodes.active = tn

    # per-group low copies for baking (same UVs/normals/tangents as the export mesh)
    bake_col = bpy.data.collections.new('BAKE_LOW'); sc.collection.children.link(bake_col)
    grp = np.zeros(len(low.data.polygons), int); low.data.attributes['grp'].data.foreach_get('value', grp)
    gobj = {}
    for gi, g in enumerate(GROUPS):
        if not (grp == gi).any(): continue
        me = low.data.copy(); me.name = 'BK_' + g
        bm = bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table()
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if grp[f.index] != gi], context='FACES')
        bm.to_mesh(me); bm.free()
        me.materials.clear(); me.materials.append(tgt)
        o = link_new('BK_' + g, me, bake_col)
        for attr in ('visible_shadow', 'visible_diffuse', 'visible_glossy', 'visible_transmission', 'visible_volume_scatter'):
            setattr(o, attr, False)
        gobj[g] = o
    low.hide_render = True; low.hide_set(True)

    def clear_tmp():
        tmp.pixels.foreach_set(np.zeros(RES * RES * 4, np.float32))

    # UV coverage of the whole atlas (to find ray misses)
    cov_mat = bpy.data.materials.new('BK_cov'); cov_mat.use_nodes = True
    nt = cov_mat.node_tree
    for n in list(nt.nodes):
        if n.type == 'BSDF_PRINCIPLED': nt.nodes.remove(n)
    em = nt.nodes.new('ShaderNodeEmission'); nt.links.new(em.outputs[0], nt.nodes['Material Output'].inputs['Surface'])
    cn = nt.nodes.new('ShaderNodeTexImage'); cn.image = tmp; nt.nodes.active = cn
    sc.cycles.samples = 1
    coverage = {}
    for g, o in gobj.items():
        o.data.materials[0] = cov_mat
        select_only([o]); clear_tmp()
        bpy.ops.object.bake(type='EMIT', use_selected_to_active=False, margin=0, use_clear=False, target='IMAGE_TEXTURES')
        coverage[g] = img_np(tmp)[..., 3] > 0
        o.data.materials[0] = tgt
    cov_all = np.zeros((RES, RES), bool)
    for c in coverage.values(): cov_all |= c
    print(f'[bake] coverage {cov_all.mean()*100:.1f}% of atlas ({time.time()-t0:.0f}s)')

    acc = {p: np.zeros((RES, RES, 4), np.float32) for p in PASSES}
    hit = {p: np.zeros((RES, RES), bool) for p in PASSES}
    report = {}
    for p in PASSES:
        setup_high_pass(high_mats, p if p in ('albedo', 'rmt', 'emit') else None)
        sc.cycles.samples = {'normal': 16, 'ao': 96}.get(p, 8)
        for g, o in gobj.items():
            hg = [h for h in highs if h['grp'] == g and not h.name.startswith(DECALS.get(g, ('-',)))]
            decals = [h for h in highs if h['grp'] == g and h.name.startswith(DECALS.get(g, ('-',)))]
            ext, dist = BAKE_RAYS.get(g, BAKE_RAYS['default'])
            select_only(hg + [o], active=o); clear_tmp()
            kw = dict(type={'normal': 'NORMAL', 'ao': 'AO'}.get(p, 'EMIT'), use_selected_to_active=True,
                      cage_extrusion=ext, max_ray_distance=dist, margin=0, use_clear=False, target='IMAGE_TEXTURES')
            if p == 'normal': kw.update(normal_space='TANGENT', normal_r='POS_X', normal_g='POS_Y', normal_b='POS_Z')
            bpy.ops.object.bake(**kw)
            px = img_np(tmp)
            m = (px[..., 3] > 0) & coverage[g]
            miss = coverage[g] & ~m
            n_miss = int(miss.sum())
            # Misses sit on island borders where the subdivided high edge has shrunk inside the low outline
            # (nearest high surface 1-2 mm to the side, so no ray along the normal can reach it; a deeper
            # cage was tried and recovers almost nothing). They are filled from their hit neighbours below.
            if decals and p in ('albedo', 'rmt', 'emit'):
                # floating crests: colour only, laid over the cloth wherever a ray reaches them
                select_only(decals + [o], active=o); clear_tmp(); bpy.ops.object.bake(**kw)
                px2 = img_np(tmp); m2 = (px2[..., 3] > 0) & coverage[g]
                px[m2] = px2[m2]; m |= m2
            acc[p][m] = px[m]; hit[p] |= m
            if p == 'normal':
                report[g] = (int(coverage[g].sum()), n_miss)
        print(f'[bake] pass {p} done ({time.time()-t0:.0f}s)')
    print('[bake] ray misses per group (covered px, missed px):', report)
    setup_high_pass(high_mats, None)
    np.savez_compressed(os.path.join(WORK, 'bake_raw.npz'), cov=cov_all, **{f'acc_{p}': acc[p] for p in PASSES},
                        **{f'hit_{p}': hit[p] for p in PASSES})
    write_textures(acc, hit, cov_all)
    # the export mesh gets a basic material showing the bake (not used by the game)
    for o in list(bake_col.objects): bpy.data.objects.remove(o)
    bpy.data.collections.remove(bake_col)
    low.hide_render = False; low.hide_set(False)
    bpy.ops.wm.save_as_mainfile(filepath=BAKED_BLEND)
    print(f'[bake] done ({time.time()-t0:.0f}s)')

def write_textures(acc, hit, cov):
    bg = {'normal': (0.5, 0.5, 1.0), 'albedo': (0.05, 0.05, 0.05), 'rmt': (0.8, 0.0, 0.0), 'emit': (0, 0, 0), 'ao': (1, 1, 1)}
    out = {}
    for p in PASSES:
        buf, m = dilate(acc[p][..., :3], hit[p], 8)          # also fills the (few) ray misses inside islands
        buf[~m] = bg[p]
        out[p] = buf
    n = out['normal']
    v = n * 2 - 1; v /= np.maximum(np.linalg.norm(v, axis=2, keepdims=True), 1e-6); n = v * 0.5 + 0.5
    save_png(lin2srgb(out['albedo']), os.path.join(OUT, 'albedo.png'))
    save_png(out['rmt'][..., 2], os.path.join(OUT, 'team.png'), mode='BW')
    save_png(n, os.path.join(OUT, 'normal.png'))
    ao = out['ao'][..., 0]
    save_png(np.stack([ao, out['rmt'][..., 0], out['rmt'][..., 1]], axis=2), os.path.join(OUT, 'orm.png'))
    save_png(lin2srgb(out['emit']), os.path.join(OUT, 'emissive.png'))
    print('[bake] wrote PNGs to', OUT)


# ===================================================================================== export
def stage_export():
    t0 = time.time()
    bpy.ops.wm.open_mainfile(filepath=BAKED_BLEND if os.path.exists(BAKED_BLEND) else LOW_BLEND)
    low = bpy.data.objects['YariAshigaru']; arm = bpy.data.objects['Ashigaru_Rig']
    for c in list(bpy.data.collections):
        if c.name in ('HIGH', 'BAKE_LOW'):
            for o in list(c.objects): bpy.data.objects.remove(o)
            bpy.data.collections.remove(c)
    me = low.data
    grp = np.zeros(len(me.polygons), int); me.attributes['grp'].data.foreach_get('value', grp)
    zs = [me.vertices[v].co.z for p in me.polygons if GROUPS[grp[p.index]] in ('head', 'hat', 'feet') for v in p.vertices]
    print(f'[export] rest pose: soles z={min(zs):.3f} m, hat top z={max(zs):.3f} m (banner/spear excluded)')
    # The banner is seen from behind in the game: its back shell baked black, so it reuses the front shell's texels
    # (same cloth, same crest; the crest is a ring so mirroring does not show).
    from mathutils.kdtree import KDTree
    bi = GROUPS.index('banner'); uvl = me.uv_layers[0]
    front_v, back_loops = {}, []
    for p in me.polygons:
        if grp[p.index] != bi or len(p.vertices) != 3: continue
        if p.normal.y < -0.3:
            for li, vi in zip(p.loop_indices, p.vertices): front_v[vi] = tuple(uvl.data[li].uv)
        elif p.normal.y > 0.3:
            back_loops += list(zip(p.loop_indices, p.vertices))
    if front_v and back_loops:
        kd = KDTree(len(front_v)); keys = list(front_v)
        for i, vi in enumerate(keys): kd.insert((me.vertices[vi].co.x, 0.0, me.vertices[vi].co.z), i)
        kd.balance()
        for li, vi in back_loops:
            c = me.vertices[vi].co; _, i, _ = kd.find((c.x, 0.0, c.z)); uvl.data[li].uv = front_v[keys[i]]
        print(f'[export] banner back shell: {len(back_loops)} loops share the front texels')
    for name in ('dens', 'open'):
        if name in me.attributes: me.attributes.remove(me.attributes[name])
    # basic material only (the game reads the PNGs); no images are embedded
    mat = bpy.data.materials.new('YariAshigaru'); mat.use_nodes = True
    b = mat.node_tree.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value = (0.5, 0.5, 0.5, 1); b.inputs['Roughness'].default_value = 0.6
    me.materials.clear(); me.materials.append(mat)
    for p in me.polygons: p.material_index = 0
    arm.data.pose_position = 'POSE'
    if arm.animation_data: arm.animation_data.action = None
    for pb in arm.pose.bones:
        pb.location = (0, 0, 0); pb.rotation_quaternion = (1, 0, 0, 0); pb.scale = (1, 1, 1)
    select_only([arm, low], active=arm)
    path = os.path.join(OUT, 'yari-ashigaru.glb')
    bpy.ops.export_scene.gltf(
        filepath=path, export_format='GLB', use_selection=True, export_yup=True, export_apply=False,
        export_texcoords=True, export_normals=True, export_tangents=True, export_materials='EXPORT',
        export_image_format='NONE', export_attributes=False,
        export_skins=True, export_influence_nb=4, export_all_influences=False, export_def_bones=False,
        export_leaf_bone=False, export_rest_position_armature=True, export_morph=False,
        export_animations=True, export_animation_mode='ACTIONS', export_force_sampling=True,
        export_frame_range=False, export_anim_slide_to_zero=False, export_optimize_animation_size=True,
        export_reset_pose_bones=True, export_cameras=False, export_lights=False, export_extras=False)

    # ---- lower detail levels: same rig, material and UVs; each group is dissolved (flat plates merge into solid shells)
    # and collapsed to its own triangle budget so the big shapes survive
    LODS = {
        'lod1': dict(body=1500, head=700, pants=500, feet=150, do=800, kusa=900, arms=500, legs=200, hat=450, banner=150, sword=150, yari=100),
        'lod2': dict(body=470, head=220, pants=170, feet=60, do=380, kusa=430, arms=210, legs=70, hat=150, banner=70, yari=40),
        'lod3': dict(body=270, head=120, pants=110, feet=40, do=250, kusa=270, arms=140, legs=40, hat=90, banner=50, yari=24),
    }
    import bmesh as _bm
    from mathutils.interpolate import poly_3d_calc
    srco = bpy.data.objects['LOD_SRC']; sme = srco.data
    fuv = me.uv_layers[0]
    fverts = [v.co.copy() for v in me.vertices]
    ftree = BVHTree.FromPolygons(fverts, [tuple(p.vertices) for p in me.polygons], epsilon=0.0)
    def transfer_uv(target):
        tm = target.data
        while tm.uv_layers: tm.uv_layers.remove(tm.uv_layers[0])
        tu = tm.uv_layers.new(name=fuv.name)
        for p in tm.polygons:
            ctr = sum((tm.vertices[v].co for v in p.vertices), Vector()) / len(p.vertices)
            loc, nrm, pi, dist = ftree.find_nearest(ctr)
            op = me.polygons[pi]; ov = [fverts[v] for v in op.vertices]; ouv = [fuv.data[l].uv for l in op.loop_indices]
            for li, vi in zip(p.loop_indices, p.vertices):
                w = poly_3d_calc(ov, tm.vertices[vi].co)
                tu.data[li].uv = (sum(w[k] * ouv[k][0] for k in range(len(w))), sum(w[k] * ouv[k][1] for k in range(len(w))))
    srco.hide_viewport = False
    for lname, budget in LODS.items():
        pieces = []
        for gi, gname in enumerate(GROUPS):
            tgt = budget.get(gname, 0)
            if not tgt: continue
            _s = srco if LODMODE == 'A' else low
            d = _s.copy(); d.data = _s.data.copy(); d.name = f'_lod_{gname}'
            bpy.context.collection.objects.link(d)
            bm = _bm.new(); bm.from_mesh(d.data); gl = bm.faces.layers.int.get('grp') if False else None
            bm.free()
            g_arr = np.zeros(len(d.data.polygons), int); d.data.attributes['grp'].data.foreach_get('value', g_arr)
            bm = _bm.new(); bm.from_mesh(d.data); bm.faces.ensure_lookup_table()
            _bm.ops.delete(bm, geom=[bm.faces[i] for i in range(len(bm.faces)) if g_arr[i] != gi], context='FACES')
            bm.to_mesh(d.data); bm.free()
            cur = len(d.data.loop_triangles) if False else sum(len(p.vertices) - 2 for p in d.data.polygons)
            ref_me = d.data.copy()
            select_only([d]); bpy.context.view_layer.objects.active = d
            if gname not in ('body', 'head', 'pants', 'banner', 'yari'):
                m = d.modifiers.new('dis', 'DECIMATE'); m.decimate_type = 'DISSOLVE'; m.angle_limit = math.radians(22); m.delimit = {'UV'}
                bpy.ops.object.modifier_apply(modifier=m.name)
                m = d.modifiers.new('tri', 'TRIANGULATE'); bpy.ops.object.modifier_apply(modifier=m.name)
                cur = len(d.data.polygons)
            if LODMODE == 'B' and cur > tgt and gname in ('do', 'kusa', 'arms', 'legs'):
                bm = _bm.new(); bm.from_mesh(d.data); bm.faces.ensure_lookup_table()
                order = sorted(bm.faces, key=lambda f_: f_.calc_area())
                _bm.ops.delete(bm, geom=order[:max(0, len(order) - tgt)], context='FACES')
                bm.to_mesh(d.data); bm.free(); cur = tgt
            if cur > tgt:
                m = d.modifiers.new('col', 'DECIMATE'); m.decimate_type = 'COLLAPSE'; m.ratio = max(0.02, tgt / cur); m.use_collapse_triangulate = True
                bpy.ops.object.modifier_apply(modifier=m.name)
            # decimation can flip faces of thin plates (holes under backface culling): point every face the way the
            # nearest pre-decimation face pointed
            ref_bm = _bm.new(); ref_bm.from_mesh(ref_me); ref_bm.transform(Matrix.Identity(4))
            tree = BVHTree.FromBMesh(ref_bm)
            bm = _bm.new(); bm.from_mesh(d.data); bm.faces.ensure_lookup_table(); flip = []
            for f_ in bm.faces:
                loc, nrm, idx, dist = tree.find_nearest(f_.calc_center_median())
                if nrm is not None and f_.normal.dot(nrm) < 0: flip.append(f_)
            if flip: _bm.ops.reverse_faces(bm, faces=flip)
            bm.to_mesh(d.data); bm.free(); ref_bm.free(); bpy.data.meshes.remove(ref_me)
            pieces.append(d)
        for d in pieces:
            for m_ in list(d.modifiers):
                if m_.type == 'ARMATURE': pass
        select_only(pieces, active=pieces[0]); bpy.ops.object.join()
        lo = bpy.context.view_layer.objects.active
        for a_ in list(lo.data.attributes):
            if a_.name in ('grp',): lo.data.attributes.remove(a_)
        if LODMODE == 'A': transfer_uv(lo)
        lo.name = 'YariAshigaru'; low.name = '_full'; lo.data.name = 'YariAshigaru'
        lo.parent = arm; lo.matrix_parent_inverse = low.matrix_parent_inverse.copy()
        if not any(m_.type == 'ARMATURE' for m_ in lo.modifiers):
            am = lo.modifiers.new('Armature', 'ARMATURE'); am.object = arm
        lo.data.materials.clear(); lo.data.materials.append(mat)
        for p in lo.data.polygons: p.material_index = 0
        select_only([arm, lo], active=arm)
        lpath = os.path.join(OUT, f'yari-ashigaru-{lname}.glb' if LODMODE == 'B' else f'yari-ashigaru-{lname}-A.glb')
        bpy.ops.export_scene.gltf(
            filepath=lpath, export_format='GLB', use_selection=True, export_yup=True, export_apply=False,
            export_texcoords=True, export_normals=True, export_tangents=True, export_materials='EXPORT',
            export_image_format='NONE', export_attributes=False,
            export_skins=True, export_influence_nb=4, export_all_influences=False, export_def_bones=False,
            export_leaf_bone=False, export_rest_position_armature=True, export_morph=False,
            export_animations=True, export_animation_mode='ACTIONS', export_force_sampling=True,
            export_frame_range=False, export_anim_slide_to_zero=False, export_optimize_animation_size=True,
            export_reset_pose_bones=True, export_cameras=False, export_lights=False, export_extras=False)
        print(f'[lod] {lpath}: {sum(len(p.vertices) - 2 for p in lo.data.polygons)} tris')
        bpy.data.objects.remove(lo); low.name = 'YariAshigaru'
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(WORK, 'lowpoly_export.blend'))
    print(f'[export] {path} ({os.path.getsize(path)/1024:.0f} KB, {time.time()-t0:.0f}s)')
    print(json.dumps(inspect_glb(path), indent=1))

def inspect_glb(path):
    """Read back the GLB: counts, skin size, max influences, animations and their lengths, rest bounds."""
    import struct
    data = open(path, 'rb').read()
    jlen = struct.unpack_from('<I', data, 12)[0]
    gl = json.loads(data[20:20 + jlen])
    binoff = 20 + jlen + 8
    def acc_np(i):
        a = gl['accessors'][i]; bv = gl['bufferViews'][a['bufferView']]
        comp = {5126: np.float32, 5123: np.uint16, 5121: np.uint8, 5125: np.uint32}[a['componentType']]
        n = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4, 'MAT4': 16}[a['type']]
        start = binoff + bv.get('byteOffset', 0) + a.get('byteOffset', 0)
        stride = bv.get('byteStride', 0)
        isz = np.dtype(comp).itemsize * n
        if stride and stride != isz:
            raw = np.frombuffer(data, np.uint8, a['count'] * stride, start).reshape(a['count'], stride)[:, :isz]
            return np.frombuffer(raw.tobytes(), comp).reshape(a['count'], n)
        return np.frombuffer(data, comp, a['count'] * n, start).reshape(a['count'], n)
    info = {'meshes': len(gl['meshes']), 'nodes_with_mesh': sum(1 for n in gl['nodes'] if 'mesh' in n)}
    tris = verts = 0; maxinf = 0; pos_min = np.full(3, 1e9); pos_max = np.full(3, -1e9); attrs = set()
    for m in gl['meshes']:
        for pr in m['primitives']:
            attrs |= set(pr['attributes'])
            tris += gl['accessors'][pr['indices']]['count'] // 3
            P = acc_np(pr['attributes']['POSITION']); verts += len(P)
            pos_min = np.minimum(pos_min, P.min(0)); pos_max = np.maximum(pos_max, P.max(0))
            W = acc_np(pr['attributes']['WEIGHTS_0']).astype(np.float64)
            if W.dtype != np.float32 and gl['accessors'][pr['attributes']['WEIGHTS_0']]['componentType'] != 5126:
                W = W / 255.0
            maxinf = max(maxinf, int((W > 1e-4).sum(1).max()))
            info['weight_sum_range'] = [float(W.sum(1).min()), float(W.sum(1).max())]
    info.update(triangles=tris, vertices=verts, attributes=sorted(attrs), max_influences=maxinf,
                joints=len(gl['skins'][0]['joints']) if gl.get('skins') else 0,
                bounds_min=[round(float(x), 3) for x in pos_min], bounds_max=[round(float(x), 3) for x in pos_max],
                materials=[m.get('name') for m in gl.get('materials', [])], images=len(gl.get('images', [])))
    anims = []
    for a in gl.get('animations', []):
        t = max(float(gl['accessors'][s['input']]['max'][0]) for s in a['samplers'])
        anims.append((a['name'], round(t, 3)))
    info['animations'] = anims
    return info


# ===================================================================================== main
if __name__ == '__main__':
    if 'build' in STAGES: stage_build()
    if 'bake' in STAGES: stage_bake()
    if 'export' in STAGES: stage_export()
    print('[done]', STAGES)
