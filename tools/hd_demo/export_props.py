# Blender (headless): turn the downloaded Poly Haven glTFs into the demo's
# HD prop meshes. Run: blender -b -P hd-src/export_props.py
# Writes hd-assets/props.bin (meshes) and leaves textures to make_textures.py.
import bpy, bmesh, os, struct, json, math

ROOT = os.path.dirname(os.path.abspath(__file__))
DL = os.path.join(ROOT, "..", "..", "hd-src", "dl")
OUT = os.path.join(ROOT, "..", "..", "hd-assets")
os.makedirs(OUT, exist_ok=True)

# texture set: (folder, alpha) ; props: (set, role, split pieces?, lod0 target tris, lod1 target)
ROCK, BUSH, COVER = 0, 1, 2
SETS = [
    ("boulder_01", False),
    ("namaqualand_boulder_02", False),
    ("rock_moss_set_01", False),
    ("rock_moss_set_02", False),
    ("shrub_02", True),
    ("shrub_04", True),
    ("fern_02", True),
    ("nettle_plant", True),
    ("weed_plant_02", True),
    ("grass_medium_02", True),
    ("shrub_sorrel_01", True),
]
PLAN = {
    "boulder_01": (ROCK, False, 16000, 2500),
    "namaqualand_boulder_02": (ROCK, False, 16000, 2500),
    "rock_moss_set_01": (ROCK, True, 8000, 1200),
    "rock_moss_set_02": (ROCK, True, 8000, 1200),
    "shrub_02": (BUSH, True, 9000, 2500),
    "shrub_04": (COVER, False, 12000, 3000),
    "fern_02": (BUSH, True, 2400, 900),
    "nettle_plant": (COVER, True, 8000, 2000),
    "weed_plant_02": (COVER, True, 3000, 1000),
    "grass_medium_02": (COVER, True, 3000, 800),
    "shrub_sorrel_01": (COVER, True, 1000, 400),
}

def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)

def mesh_objects():
    return [o for o in bpy.context.scene.objects if o.type == "MESH"]

def decimated_copy(obj, target):
    tris = sum(len(p.vertices) - 2 for p in obj.data.polygons)
    o = obj.copy()
    o.data = obj.data.copy()
    bpy.context.scene.collection.objects.link(o)
    if tris > target:
        bm = bmesh.new(); bm.from_mesh(o.data)
        bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=0.0005)
        bm.to_mesh(o.data); bm.free()
        tris = sum(len(p.vertices) - 2 for p in o.data.polygons)
    if tris > target:
        m = o.modifiers.new("dec", "DECIMATE")
        m.ratio = max(target / tris, 0.01)
        m.use_collapse_triangulate = True
        bpy.context.view_layer.objects.active = o
        bpy.ops.object.modifier_apply(modifier=m.name)
    return o

def extract(o, origin):
    me = o.data
    bm = bmesh.new()
    bm.from_mesh(me)
    bmesh.ops.triangulate(bm, faces=bm.faces[:])
    bm.to_mesh(me)
    bm.free()
    if not me.uv_layers:
        return None
    me.calc_tangents()
    uv = me.uv_layers.active.data
    verts, index, idx = [], {}, []
    for poly in me.polygons:
        for li in poly.loop_indices:
            l = me.loops[li]
            p = me.vertices[l.vertex_index].co
            n = l.normal
            t = l.tangent
            s = l.bitangent_sign
            u, v = uv[li].uv
            # Blender z-up to game y-up: (x, y, z) -> (x, z, -y)
            key = (round(p.x, 5), round(p.y, 5), round(p.z, 5), round(n.x, 3), round(n.y, 3), round(n.z, 3), round(u, 5), round(v, 5))
            k = index.get(key)
            if k is None:
                k = len(verts)
                index[key] = k
                verts.append((p.x - origin[0], p.z - origin[2], -(p.y - origin[1]),
                              n.x, n.z, -n.y, t.x, t.z, -t.y, s, u, 1.0 - v))
            idx.append(k)
    return verts, idx

def bounds(objs):
    xs, ys, zs = [], [], []
    for o in objs:
        for v in o.data.vertices:
            xs.append(v.co.x); ys.append(v.co.y); zs.append(v.co.z)
    return (min(xs), max(xs)), (min(ys), max(ys)), (min(zs), max(zs))

props = []
for si, (name, alpha) in enumerate(SETS):
    role, split, t0, t1 = PLAN[name]
    clear()
    bpy.ops.import_scene.gltf(filepath=os.path.join(DL, name, f"{name}.gltf"))
    objs = mesh_objects()
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    if not split and len(objs) > 1:
        bpy.ops.object.join()
        objs = mesh_objects()
    pieces = objs
    if split:
        # each piece on its own; pieces under a fifth of the largest are kept anyway
        pieces = sorted(objs, key=lambda o: -len(o.data.polygons))
    for o in pieces:
        if len(o.data.polygons) < 120:
            continue
        (x0, x1), (y0, y1), (z0, z1) = bounds([o])
        origin = ((x0 + x1) / 2, (y0 + y1) / 2, z0)
        height = z1 - z0
        radius = max(x1 - x0, y1 - y0) / 2
        lods = []
        for target in (t0, t1):
            c = decimated_copy(o, target)
            r = extract(c, origin)
            bpy.data.objects.remove(c, do_unlink=True)
            if r is None:
                break
            lods.append(r)
        if len(lods) != 2:
            continue
        props.append((si, role, int(alpha), height, radius, lods, f"{name}:{o.name}"))
        print("prop", name, o.name, [len(l[1]) // 3 for l in lods], "h", round(height, 2))

with open(os.path.join(OUT, "props.bin"), "wb") as f:
    f.write(struct.pack("<4sII", b"HDP1", len(SETS), len(props)))
    for si, role, alpha, h, r, lods, _ in props:
        f.write(struct.pack("<IIIffI", si, role, alpha, h, r, len(lods)))
        for verts, idx in lods:
            f.write(struct.pack("<II", len(verts), len(idx)))
            for v in verts:
                f.write(struct.pack("<12f", *v))
            f.write(struct.pack(f"<{len(idx)}I", *idx))
json.dump({"sets": [s for s, _ in SETS], "props": [p[6] for p in props]}, open(os.path.join(OUT, "props.json"), "w"), indent=1)
print("wrote", len(props), "props")
