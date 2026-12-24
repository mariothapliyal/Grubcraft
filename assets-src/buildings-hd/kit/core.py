"""Realistic building kit, part 1: patches, atlas, meshes and glb files.  numpy only, no Blender.

The idea.  Every surface is a *patch*: a rectangle U x V metres big plus a function that places it in space.
A patch owns one rectangle of the texture atlas for good, whatever detail level, building stage, damage state
or collapse piece draws it, so ONE texture set serves them all.  Materials (materials.py) paint each patch
texel by texel from scanned textures and from height fields, so tile rows, fitted stones and worn edges are
in the normal map at every detail level.  Vertex normals are those of the smooth surface even where the
closest level has real tile rows, so that shape is never counted twice.

Space: metres = game tiles, Z up, front to -Y while building; exported Y up, front +Z, base at y=0.
Patches obey dP/du x dP/dv = outward normal, v up in the texture.
"""
import json, struct, zlib
import numpy as np


def unit(a):
    a = np.asarray(a, float)
    return a / np.maximum(np.linalg.norm(a, axis=-1, keepdims=True), 1e-12)


def seed_of(key):
    return zlib.crc32(key.encode())


class Patch:
    def __init__(s, key, W, H, func, mat, dens=1.0, **par):
        s.key, s.W, s.H, s.func, s.mat, s.dens, s.par = key, float(W), float(H), func, mat, dens, par
        s.seed = seed_of(key)
        s.rect = None      # x, y, w, h in texels, y down
        s.state = None     # the state its occlusion is measured in

    def P(s, u, v):
        u, v = np.broadcast_arrays(np.asarray(u, float), np.asarray(v, float))
        return s.func(u, v)

    def frame(s, u, v):
        """position, normal, tangent (u direction)"""
        e = 1e-3
        u, v = np.broadcast_arrays(np.asarray(u, float), np.asarray(v, float))
        du = s.func(u + e, v) - s.func(u - e, v)
        dv = s.func(u, v + e) - s.func(u, v - e)
        n = unit(np.cross(du, dv))
        t = unit(du)
        t = unit(t - n * (t * n).sum(-1, keepdims=True))
        return s.func(u, v), n, t


def plane(o, eu, ev):
    o, eu, ev = (np.asarray(a, float) for a in (o, eu, ev))
    return lambda u, v: o + u[..., None] * eu + v[..., None] * ev


class Atlas:
    def __init__(s, size=4096, pad=3):
        s.size, s.pad, s.patches = size, pad, {}

    def pack(s):
        """Shelf packing at the largest texel density that fits."""
        ps = sorted(s.patches.values(), key=lambda p: (-p.H * p.dens, -p.W * p.dens))

        def attempt(d, place):
            x = y = shelf = 0
            for p in ps:
                w = max(2, int(np.ceil(p.W * p.dens * d))) + 2 * s.pad
                h = max(2, int(np.ceil(p.H * p.dens * d))) + 2 * s.pad
                if w > s.size:
                    return False
                if x + w > s.size:
                    x, y, shelf = 0, y + shelf, 0
                if y + h > s.size:
                    return False
                if place:
                    p.rect = (x + s.pad, y + s.pad, w - 2 * s.pad, h - 2 * s.pad)
                x += w
                shelf = max(shelf, h)
            return True
        lo, hi = 1.0, 4000.0
        for _ in range(40):
            m = (lo + hi) / 2
            lo, hi = (m, hi) if attempt(m, False) else (lo, m)
        attempt(lo, True)
        s.density = lo
        return lo

    def uv(s, p, u, v):
        x, y, w, h = p.rect
        return np.stack([(x + np.clip(u / p.W, 0, 1) * w) / s.size,
                         (y + (1 - np.clip(v / p.H, 0, 1)) * h) / s.size], -1)


class Mesh:
    """Triangles gathered by node name.  Vertices keep (patch, u, v) until the atlas is packed."""
    def __init__(s):
        s.nodes = {}

    def add(s, node, p, u, v, tri, disp=None, normal=None, tangent=None):
        u, v = np.asarray(u, float).ravel(), np.asarray(v, float).ravel()
        tri = np.asarray(tri, int).reshape(-1, 3)
        P, N, T = p.frame(u, v)
        if normal is not None:
            N = np.broadcast_to(np.asarray(normal, float), P.shape).copy()
        if tangent is not None:
            T = np.broadcast_to(np.asarray(tangent, float), P.shape).copy()
        if disp is not None:
            P = P + (disp if np.ndim(disp) == 2 else N * np.asarray(disp).ravel()[:, None])
        a, b, c = P[tri[:, 0]], P[tri[:, 1]], P[tri[:, 2]]
        tri = tri[np.linalg.norm(np.cross(b - a, c - a), axis=1) > 1e-9]
        if len(tri):
            used, inv = np.unique(tri, return_inverse=True)
            s.nodes.setdefault(node, []).append((p, u[used], v[used], P[used], N[used], T[used], inv.reshape(-1, 3)))

    def triangles(s):
        return sum(len(c[6]) for n in s.nodes.values() for c in n)

    def merged(s, atlas=None, node=None):
        P, N, T, UV, F, k = [], [], [], [], [], 0
        for name, chunks in s.nodes.items():
            if node is not None and name != node:
                continue
            for p, u, v, a, n, t, f in chunks:
                P.append(a); N.append(n); T.append(t); F.append(f + k); k += len(a)
                UV.append(atlas.uv(p, u, v) if atlas else np.zeros((len(a), 2)))
        return [np.concatenate(x) for x in (P, N, T, UV, F)]


def yup(a):
    return np.stack([a[:, 0], a[:, 2], -a[:, 1]], -1)


def write_glb(path, mesh, atlas, textures, name, pivots=False):
    """One primitive per node; node origins at piece centres when `pivots`.  textures: name -> relative file."""
    blob, views, acc, nodes, meshes = bytearray(), [], [], [], []

    def push(arr, ctype, kind, target, mm=False):
        while len(blob) % 4:
            blob.append(0)
        views.append(dict(buffer=0, byteOffset=len(blob), byteLength=arr.nbytes, target=target))
        blob.extend(arr.tobytes())
        a = dict(bufferView=len(views) - 1, componentType=ctype, count=len(arr) if kind != 'SCALAR' else arr.size, type=kind)
        if mm:
            a.update(min=arr.min(0).tolist(), max=arr.max(0).tolist())
        acc.append(a)
        return len(acc) - 1
    for node in mesh.nodes:
        P, N, T, UV, F = mesh.merged(atlas, node)
        P, N, T = yup(P), yup(unit(N)), yup(unit(T))
        c = (P.min(0) + P.max(0)) / 2 if pivots else np.zeros(3)
        nd = dict(name=node, mesh=len(meshes))
        if pivots:
            nd['translation'] = [round(float(x), 5) for x in c]
            c = np.array(nd['translation'])
        attr = dict(POSITION=push((P - c).astype('f4'), 5126, 'VEC3', 34962, True),
                    NORMAL=push(N.astype('f4'), 5126, 'VEC3', 34962),
                    TANGENT=push(np.c_[T, np.ones(len(T))].astype('f4'), 5126, 'VEC4', 34962),
                    TEXCOORD_0=push(UV.astype('f4'), 5126, 'VEC2', 34962))
        F = F.reshape(-1)
        idx = push(F.astype('u4'), 5125, 'SCALAR', 34963) if len(P) > 65535 else push(F.astype('u2'), 5123, 'SCALAR', 34963)
        meshes.append(dict(name=node, primitives=[dict(attributes=attr, indices=idx, material=0)]))
        nodes.append(nd)
    tex = list(textures)
    T = {k: dict(index=i) for i, k in enumerate(tex)}
    g = dict(asset=dict(version='2.0', generator='grubcraft buildings-hd'), scene=0,
             scenes=[dict(name=name, nodes=list(range(len(nodes))))], nodes=nodes, meshes=meshes,
             samplers=[dict(magFilter=9729, minFilter=9987, wrapS=33071, wrapT=33071)],
             images=[dict(uri=textures[k]) for k in tex], textures=[dict(source=i, sampler=0) for i in range(len(tex))],
             materials=[dict(name=name, normalTexture=T['normal'], occlusionTexture=T['orm'],
                             emissiveTexture=T['emissive'], emissiveFactor=[1, 1, 1],
                             pbrMetallicRoughness=dict(baseColorTexture=T['albedo'], metallicRoughnessTexture=T['orm']))],
             buffers=[dict(byteLength=0)], bufferViews=views, accessors=acc)
    while len(blob) % 4:
        blob.append(0)
    g['buffers'][0]['byteLength'] = len(blob)
    js = json.dumps(g, separators=(',', ':')).encode()
    js += b' ' * (-len(js) % 4)
    with open(path, 'wb') as f:
        f.write(struct.pack('<III', 0x46546C67, 2, 28 + len(js) + len(blob)))
        f.write(struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(blob), 0x004E4942) + bytes(blob))
