"""Turns Pieces into game files: one atlas (albedo, normal, orm, team) for a set of pieces and four glb per piece.

Every piece is laid SPACING apart, its dense source baked onto the game geometry (levels 0 and 1 share it) and onto
the simple far-off shapes of levels 2 and 3, all on one UV set."""
import math
import os
import sys
import time
import json
import numpy as np
import bpy

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mats
import geom

SPACING = 12.0
UVSIZE = {k: v['size'] for k, v in mats.SPEC.items()}
WOOD = ('timber', 'log', 'raw', 'black', 'lacquer')
RECIPE = {   # bevel width, bevel segs, subdivision kind, levels, noise amplitude, frequency
    'beam': (0.008, 2, 'SIMPLE', 2, 0.0035, 7), 'stone': (0.012, 2, 'SIMPLE', 2, 0.013, 7), 'chunk': (0.012, 1, 'CATMULL_CLARK', 2, 0.010, 9),
    'dense': (0, 0, None, 0, 0.0, 1), 'flat': (0, 0, None, 0, 0.0025, 5), 'cloth': (0, 0, None, 0, 0.0, 1), 'spoil': (0, 0, None, 0, 0.030, 7),
    'plank': (0.005, 1, 'SIMPLE', 2, 0.004, 6), 'fine': (0.004, 2, 'SIMPLE', 1, 0.001, 9),
}


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.use_denoising = False
    sc.render.use_persistent_data = True
    sc.view_settings.view_transform = 'Standard'
    return sc


def mesh_obj(name, V, F, mat=None, smooth=True):
    me = bpy.data.meshes.new(name)
    me.from_pydata([tuple(v) for v in V], [], F)
    me.update()
    if smooth:
        me.polygons.foreach_set('use_smooth', np.ones(len(me.polygons), bool))
    if mat:
        me.materials.append(mat)
    o = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(o)
    return o


def face_uv(h):
    """Source UVs: each face projected along its main axis in the part's own frame, grain along U."""
    V, R, size = h['V'] @ h['R'], h['R'], h['scale'] or UVSIZE[h['mat']]
    if h['mat'] in WOOD:        # long grain: it still reads as grain when a texel is big
        V[:, 0] *= 0.38
    out = []
    if h['cyl'] is not None:
        c, r = h['cyl']
        c = np.asarray(c) @ R
        an = np.arctan2(V[:, 2] - c[2], V[:, 1] - c[1])
        for f in h['F']:
            a = an[list(f)]
            a = np.where(a - a[0] > math.pi, a - 2 * math.pi, np.where(a - a[0] < -math.pi, a + 2 * math.pi, a))
            n = len(f)
            ax = V[list(f), 0]
            if np.ptp(ax) < 1e-4 and n > 4:
                uv = np.stack([V[list(f), 1], V[list(f), 2]], 1)
            else:
                uv = np.stack([ax, a * r], 1)
            out.append(uv / size + h['off'])
        return np.vstack(out)
    for f in h['F']:
        P = V[list(f)]
        n = np.zeros(3)
        for i in range(len(f)):
            n += np.cross(P[i] - P[0], P[(i + 1) % len(f)] - P[0])
        k = int(np.argmax(np.abs(n) * (0.8, 1, 1)))
        uv = P[:, [(1, 2), (0, 2), (0, 1)][k]]
        out.append(uv / size + h['off'])
    return np.vstack(out)


def build_source(p, ox, mat):
    """The dense source of piece p, one object per material and recipe, its noise already in it."""
    groups = {}
    for h in p.hi:
        groups.setdefault((h['mat'], h['recipe']), []).append(h)
    objs = []
    for (m, rec), hs in groups.items():
        V, F, U, C, k = [], [], [], [], 0
        for h in hs:
            V.append(h['V'])
            F += [tuple(i + k for i in f) for f in h['F']]
            U.append(face_uv(h))
            c = np.zeros((len(h['V']), 4))
            c[:, 0], c[:, 1], c[:, 3] = 0.5 + h['val'] / 2, 0.5 + h['hue'] / 2, h['char']
            if h['dmg'] is not None:
                c[:, 2] = h['dmg']
            C.append(c)
            k += len(h['V'])
        V, U, C = np.vstack(V), np.vstack(U), np.vstack(C)
        o = mesh_obj(f'hi {p.name} {m} {rec}', V, F, mat[m][0])
        me = o.data
        uvl = me.uv_layers.new(name='src')
        uvl.data.foreach_set('uv', U.astype(np.float32).ravel())
        ca = me.color_attributes.new('part', 'FLOAT_COLOR', 'POINT')
        ca.data.foreach_set('color', C.astype(np.float32).ravel())
        bw, bs, kind, lv, amp, fr = RECIPE[rec]
        if bw:
            b = o.modifiers.new('b', 'BEVEL')
            b.width, b.segments, b.limit_method, b.angle_limit = bw, bs, 'ANGLE', 0.6
            b.use_clamp_overlap = True
        if kind:
            s = o.modifiers.new('s', 'SUBSURF')
            s.subdivision_type, s.levels, s.render_levels = kind, lv, lv
        if o.modifiers:
            dg = bpy.context.evaluated_depsgraph_get()
            me2 = bpy.data.meshes.new_from_object(o.evaluated_get(dg), preserve_all_data_layers=True, depsgraph=dg)
            o.modifiers.clear()
            o.data = me2
            me = me2
        if amp:
            n = len(me.vertices)
            co = np.zeros(n * 3, np.float32)
            me.vertices.foreach_get('co', co)
            co = co.reshape(-1, 3).astype(float)
            no = np.zeros(n * 3, np.float32)
            me.vertex_normals.foreach_get('vector', no)
            no = no.reshape(-1, 3)
            W = co + ox * 3.1
            d = geom.fbm(W, fr, 3, 11) * amp + geom.fbm(W, fr * 4.5, 2, 5) * amp * 0.35
            if rec in ('stone', 'chunk'):    # chisel facets and chips
                d -= np.clip(geom.noise(W, fr * 1.7, 31) - 0.35, 0, 1) * amp * 2.2
            co += no * d[:, None]
            me.vertices.foreach_set('co', co.astype(np.float32).ravel())
            me.update()
        me.polygons.foreach_set('use_smooth', np.ones(len(me.polygons), bool))
        o.location.x = ox
        objs.append(o)
    return objs


def bake_set(pieces, out, size=2048, samples=6, targets=None, scale_far=0.42):
    t0 = time.time()
    sc = reset()
    os.makedirs(out, exist_ok=True)
    mat = {k: mats.build(k) for k in {h['mat'] for p in pieces for h in p.hi}}
    src = []
    for i, p in enumerate(pieces):
        src += build_source(p, i * SPACING, mat)
    # one object: Blender renders the whole bake again for every source object
    bpy.ops.object.select_all(action='DESELECT')
    for o in src:
        o.select_set(True)
    bpy.context.view_layer.objects.active = src[0]
    bpy.ops.object.join()
    src = [src[0]]
    nhi = sum(len(o.data.polygons) for o in src)
    print(f'[{time.time()-t0:.0f}s] source {nhi} faces', flush=True)

    # one mesh of every unique part, near ones and far-only ones apart
    book = []       # (piece index, lods, first face, faces) per part, in joined order
    joined = {}
    kind = lambda q: 'near' if 0 in q['lods'] else 'mid' if q.get('mid') else 'far'
    for grp in ('near', 'mid', 'far'):
        V, F, S, k = [], [], [], 0
        for i, p in enumerate(pieces):
            for q in p.lo:
                if kind(q) != grp:
                    continue
                book.append((grp, i, q['lods'], len(F), len(q['F']), q))
                V.append(q['V'] + np.array([i * SPACING, 0, 0]))
                F += [tuple(a + k for a in f) for f in q['F']]
                k += len(q['V'])
        if not V:
            continue
        o = mesh_obj('lo ' + grp, np.vstack(V), F)
        o.data.uv_layers.new(name='UVMap')
        joined[grp] = o
    # unwrap both together
    vl = bpy.context.view_layer
    bpy.ops.object.select_all(action='DESELECT')
    for o in joined.values():
        o.select_set(True)
        o.data.set_sharp_from_angle(angle=math.radians(42))
    vl.objects.active = joined['near']
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=math.radians(50), island_margin=0.0, area_weight=0.2, scale_to_bounds=False)
    bpy.ops.object.mode_set(mode='OBJECT')
    # equal texel density, far shapes coarser, then buried and hidden faces coarser still
    for g, o in joined.items():
        me = o.data
        n = len(me.loops)
        uv = np.zeros(n * 2, np.float32)
        me.uv_layers[0].data.foreach_get('uv', uv)
        uv = uv.reshape(-1, 2)
        if g != 'near':
            uv *= scale_far
        me.uv_layers[0].data.foreach_set('uv', uv.ravel())
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.select_all(action='SELECT')
    bpy.ops.uv.pack_islands(rotate=True, scale=True, margin_method='FRACTION', margin=4 / size, shape_method='AABB')
    bpy.ops.object.mode_set(mode='OBJECT')
    print(f'[{time.time()-t0:.0f}s] unwrapped', flush=True)

    # bake
    tm = bpy.data.materials.new('bake')
    tm.use_nodes = True
    tn = tm.node_tree.nodes.new('ShaderNodeTexImage')
    tm.node_tree.nodes.active = tn
    for o in joined.values():
        o.data.materials.clear()
        o.data.materials.append(tm)
        o.data.polygons.foreach_set('use_smooth', np.ones(len(o.data.polygons), bool))
    imgs = {}
    chans = ['albedo', 'normal', 'orm', 'team'] + (['emissive'] if any(mats.SPEC[k].get('glow') for k in mat) else [])
    for ch in chans:
        im = bpy.data.images.new(ch, size, size, alpha=False, float_buffer=False)
        im.colorspace_settings.name = 'sRGB' if ch in ('albedo', 'emissive') else 'Non-Color'
        im.generated_color = {'normal': (0.5, 0.5, 1, 1), 'orm': (1, 0.9, 0, 1), 'team': (0, 0, 0, 1), 'emissive': (0, 0, 0, 1), 'albedo': (0.2, 0.18, 0.16, 1)}[ch]
        imgs[ch] = im
        tn.image = im
        for _, sw in mat.values():
            sw(ch)
        sc.cycles.samples = {'albedo': samples, 'normal': samples, 'orm': samples, 'team': 1, 'emissive': 1}[ch]
        for grp, ext, dist in (('near', 0.035, 0.09), ('mid', 0.05, 0.16), ('far', 0.16, 0.42)):      # mid: ribs of far roofs, close to the dense tiles
            if grp not in joined:
                continue
            bpy.ops.object.select_all(action='DESELECT')
            for o in src:
                o.select_set(True)
            a = joined[grp]
            for b in joined.values():
                b.hide_render = True
            a.hide_render = False
            a.select_set(True)
            vl.objects.active = a
            bpy.ops.object.bake(type='NORMAL' if ch == 'normal' else 'EMIT', use_selected_to_active=True, cage_extrusion=ext,
                                max_ray_distance=dist, margin=6, margin_type='EXTEND', use_clear=False)
        im.filepath_raw = f'{out}/{ch}.png'
        im.file_format = 'PNG'
        im.save()
        print(f'[{time.time()-t0:.0f}s] {ch}', flush=True)

    # split into pieces and levels, and write
    facts = {}
    for o in src:
        bpy.data.objects.remove(o)
    fm = final_material(out)
    arr = {}
    for g, o in joined.items():
        me = o.data
        n = len(me.loops)
        uv = np.zeros(n * 2, np.float32)
        me.uv_layers[0].data.foreach_get('uv', uv)
        co = np.zeros(len(me.vertices) * 3, np.float32)
        me.vertices.foreach_get('co', co)
        arr[g] = (co.reshape(-1, 3), uv.reshape(-1, 2), [(f.loop_start, tuple(f.vertices)) for f in me.polygons])
    # what each piece ships as: itself, and any models made of a share of its parts (stages, collapse chunks)
    jobs = []
    for i, p in enumerate(pieces):
        if not getattr(p, 'hidden', False):
            jobs.append((p.name, i, getattr(p, 'only', None), None))
        for nm, (fn, org) in getattr(p, 'derived', {}).items():
            jobs.append((nm, i, fn, org))
    for name, i, fn, org in jobs:
        p = pieces[i]
        fact = {'tris': []}
        slug = name.lower().replace(' ', '_').replace('-', '_')
        for lod in range(4):
            want = 0 if lod == 1 else lod
            V, F, U, idx = [], [], [], {}
            for (g, pi, lods, f0, nf, q) in book:
                if (pi != i and pieces[pi] is not getattr(p, 'site', None)) or want not in lods or (fn and not fn(q)):
                    continue
                co, uv, polys = arr[g]
                for (ls, vs) in polys[f0:f0 + nf]:
                    f = []
                    for a, v in enumerate(vs):
                        if (g, v) not in idx:
                            idx[(g, v)] = len(V)
                            V.append(co[v] - np.array([pi * SPACING, 0, 0], np.float32) - (np.array(org, np.float32) if org is not None else 0))
                        f.append(idx[(g, v)])
                        U.append(uv[ls + a])
                    F.append(f)
            if not F:
                print('EMPTY', name, lod)
                continue
            o = mesh_obj(f'{slug}_lod{lod}', V, F, fm)
            o.data.uv_layers.new(name='UVMap').data.foreach_set('uv', np.array(U, np.float32).ravel())
            o.data.set_sharp_from_angle(angle=math.radians(42))
            n = sum(len(f) - 2 for f in F)
            if lod == 1:
                goal = (targets or {}).get(name) or max(120, int(n * (0.90 if fn and n < 1000 else 0.50 if fn and n < 4000 else 0.36)))
                goal = max(goal, int(1.2 * sum(nn and len(q['F']) and sum(len(f) - 2 for f in q['F']) for (_, pi, lods, _, nn, q) in book if pi == i and 2 in lods and (not fn or fn(q)))))
                if n > goal:
                    d = o.modifiers.new('d', 'DECIMATE')
                    d.ratio, d.use_collapse_triangulate = goal / n, True
            o.modifiers.new('t', 'TRIANGULATE')
            bpy.ops.object.select_all(action='DESELECT')
            o.select_set(True)
            vl.objects.active = o
            dg = bpy.context.evaluated_depsgraph_get()
            fact['tris'].append(len(o.evaluated_get(dg).data.polygons))
            if lod == 0:
                a = np.array(V)
                lo, hi = a.min(0), a.max(0)      # as the game has it: x stays, up is y, Blender y is -z
                fact['min'], fact['max'] = [round(float(q), 3) for q in (lo[0], lo[2], -hi[1])], [round(float(q), 3) for q in (hi[0], hi[2], -lo[1])]
            path = f'{out}/{slug}_lod{lod}.glb'
            bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', use_selection=True, export_apply=True, export_yup=True,
                                      export_image_format='NONE', export_materials='EXPORT', export_animations=False, export_tangents=True)
            link_maps(path, 'emissive' in chans)
            bpy.data.objects.remove(o)
        if org is not None:
            fact['origin'] = [round(float(q), 3) for q in (org[0], org[2], -org[1])]
        fact.update(p.notes)
        facts[name] = fact
        print(name, fact['tris'], flush=True)
    json.dump(facts, open(f'{out}/facts.json', 'w'), indent=1)
    print(f'[{time.time()-t0:.0f}s] done {out}', flush=True)


def link_maps(path, glow=False):
    """Points the glb's material at the PNGs beside it."""
    import struct
    d = open(path, 'rb').read()
    n = struct.unpack('<I', d[12:16])[0]
    j = json.loads(d[20:20 + n])
    rest = d[20 + n:]
    j['images'] = [{'uri': f + '.png', 'name': f} for f in ('albedo', 'normal', 'orm')]
    j['samplers'] = [{'magFilter': 9729, 'minFilter': 9987}]
    j['textures'] = [{'source': k, 'sampler': 0} for k in range(3)]
    j['materials'] = [{'name': 'atlas', 'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}},
                       'normalTexture': {'index': 1}, 'occlusionTexture': {'index': 2}, 'extras': {'team': 'team.png'}}]
    if glow:
        j['images'].append({'uri': 'emissive.png', 'name': 'emissive'})
        j['textures'].append({'source': 3, 'sampler': 0})
        j['materials'][0].update(emissiveTexture={'index': 3}, emissiveFactor=[1, 1, 1])
    for m in j['meshes']:
        for q in m['primitives']:
            q['material'] = 0
    s = json.dumps(j, separators=(',', ':')).encode()
    s += b' ' * (-len(s) % 4)
    open(path, 'wb').write(struct.pack('<4sII', b'glTF', 2, 20 + len(s) + len(rest)) + struct.pack('<I4s', len(s), b'JSON') + s + rest)


def final_material(out):
    m = bpy.data.materials.new('atlas')
    m.use_nodes = True
    return m
