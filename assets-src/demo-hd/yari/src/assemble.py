"""Assemble parts into LOD meshes, pack the atlas, write glb (external texture URIs)."""
import numpy as np, json, struct, sys, os
from hdlib import *

LOD_TRIS = [40000, 8000, 2000]
LOD_MIN = [(10, 4), (6, 3), (4, 3)]
ATLAS = 2048
PAD = 6

def pack(parts):
    """Return {name: (x0,y0,Wpx,Hpx)} and px/m density. Shelf packing."""
    lo, hi = 300.0, 2500.0
    def layout(d):
        items = []
        for p in parts:
            if getattr(p, 'isMesh', False):
                w, h = p.rect(d); w += 2 * PAD; h += 2 * PAD
            else:
                w = int(np.ceil(p.perim * d * p.uvs)) + 2 * PAD
                h = int(np.ceil(p.length * d * p.uvs)) + 2 * PAD
            items.append((h, w, p.name))
        items.sort(reverse=True)
        x = y = 0; rowh = 0; out = {}
        for h, w, n in items:
            if w > ATLAS or h > ATLAS: return None
            if x + w > ATLAS:
                x = 0; y += rowh; rowh = 0
            if y + h > ATLAS: return None
            out[n] = (x + PAD, y + PAD, w - 2 * PAD, h - 2 * PAD); x += w; rowh = max(rowh, h)
        return out
    for _ in range(40):
        mid = (lo + hi) / 2
        if layout(mid): lo = mid
        else: hi = mid
    return layout(lo), lo

def lod_at(parts, lod, h, ps=None):
    meshes = []
    for p in parts:
        if p.min_lod > lod: continue
        if getattr(p, 'isMesh', False):
            V, uv, T = p.mesh(lod, ps.R, ps.H); meshes.append((p, V, uv, T)); continue
        V, uv, T, _ = gen_part(p, h, LOD_MIN[lod])
        T, vol = clean_orient(V, T)
        meshes.append((p, V, uv, T))
    return meshes

def count(meshes): return sum(len(m[3]) for m in meshes)

def build_lod(parts, lod, ps=None):
    target = LOD_TRIS[lod]
    lo, hi = .002, .2
    for _ in range(18):
        mid = np.sqrt(lo * hi)
        n = count(lod_at(parts, lod, mid, ps))
        if n > target: lo = mid
        else: hi = mid
    return lod_at(parts, lod, hi, ps), hi

def merge(meshes, rects):
    P, UV, TRI, NRM, TAN, PID = [], [], [], [], [], []
    off = 0
    for pi, (p, V, uv, T) in enumerate(meshes):
        x0, y0, W, H = rects[p.name]
        px = (x0 + uv[:, 0] * W) / ATLAS; py = (y0 + uv[:, 1] * H) / ATLAS
        UVa = np.stack([px, py], 1)
        # smooth normals welded by position
        key = np.round(V / 1e-6).astype(np.int64)
        _, inv = np.unique(key, axis=0, return_inverse=True)
        inv = inv.reshape(-1)
        fa, fb, fc = V[T[:, 0]], V[T[:, 1]], V[T[:, 2]]
        fn = np.cross(fb - fa, fc - fa)
        acc = np.zeros((inv.max() + 1, 3))
        for k in range(3): np.add.at(acc, inv[T[:, k]], fn)
        N = unit(acc[inv])
        # tangents: dP/du direction with v flipped bitangent
        e1, e2 = fb - fa, fc - fa
        u1 = UVa[T[:, 1]] - UVa[T[:, 0]]; u2 = UVa[T[:, 2]] - UVa[T[:, 0]]
        det = u1[:, 0] * u2[:, 1] - u2[:, 0] * u1[:, 1]
        det = np.where(np.abs(det) < 1e-12, 1e-12, det)
        tf = (e1 * u2[:, 1:2] - e2 * u1[:, 1:2]) / det[:, None]
        acc2 = np.zeros((inv.max() + 1, 3))
        for k in range(3): np.add.at(acc2, inv[T[:, k]], tf)
        t_ = acc2[inv]; t_ = unit(t_ - N * np.sum(N * t_, 1, keepdims=True))
        # handedness: bitangent should point to decreasing v (image up)
        bf = (e2 * u1[:, 0:1] - e1 * u2[:, 0:1]) / det[:, None]   # dP/dv
        acc3 = np.zeros((inv.max() + 1, 3))
        for k in range(3): np.add.at(acc3, inv[T[:, k]], bf)
        dpdv = acc3[inv]
        w = np.where(np.sum(np.cross(N, t_) * (-dpdv), 1) >= 0, 1.0, -1.0)
        P.append(V); UV.append(UVa); NRM.append(N); TAN.append(np.concatenate([t_, w[:, None]], 1)); TRI.append(T + off); off += len(V)
    return (np.concatenate(P).astype(np.float32), np.concatenate(NRM).astype(np.float32), np.concatenate(UV).astype(np.float32),
            np.concatenate(TAN).astype(np.float32), np.concatenate(TRI).astype(np.uint32))

def write_glb(path, P, N, UV, TAN, TRI, tex, name, embed=False):
    """tex: dict(albedo, normal, orm) -> filenames relative to glb."""
    blobs = []; views = []; acc = []
    def add(arr, target, ctype, typ, minmax=False):
        data = arr.tobytes()
        while len(b''.join(blobs)) % 4: blobs.append(b'\0')
        off = len(b''.join(blobs)); blobs.append(data)
        views.append(dict(buffer=0, byteOffset=off, byteLength=len(data), target=target))
        a = dict(bufferView=len(views) - 1, componentType=ctype, count=len(arr), type=typ)
        if minmax: a['min'] = arr.min(0).tolist(); a['max'] = arr.max(0).tolist()
        acc.append(a); return len(acc) - 1
    ap = add(P, 34962, 5126, 'VEC3', True); an = add(N, 34962, 5126, 'VEC3'); at = add(TAN, 34962, 5126, 'VEC4')
    au = add(UV, 34962, 5126, 'VEC2'); ai = add(TRI.reshape(-1), 34963, 5125, 'SCALAR')
    buf = b''.join(blobs)
    imgs = [dict(uri=tex['albedo']), dict(uri=tex['normal']), dict(uri=tex['orm'])]
    g = dict(asset=dict(version='2.0', generator='yari demo-hd builder'),
             scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0, name=name)],
             meshes=[dict(name=name, primitives=[dict(attributes=dict(POSITION=ap, NORMAL=an, TANGENT=at, TEXCOORD_0=au), indices=ai, material=0, mode=4)])],
             materials=[dict(name='yari_pbr', doubleSided=False, pbrMetallicRoughness=dict(baseColorTexture=dict(index=0), metallicFactor=1.0, roughnessFactor=1.0, metallicRoughnessTexture=dict(index=2)),
                             normalTexture=dict(index=1), occlusionTexture=dict(index=2))],
             textures=[dict(source=0, sampler=0), dict(source=1, sampler=0), dict(source=2, sampler=0)], samplers=[dict(magFilter=9729, minFilter=9987, wrapS=33071, wrapT=33071)],
             images=imgs, accessors=acc, bufferViews=views, buffers=[dict(byteLength=len(buf))])
    js = json.dumps(g, separators=(',', ':')).encode()
    while len(js) % 4: js += b' '
    while len(buf) % 4: buf += b'\0'
    total = 12 + 8 + len(js) + 8 + len(buf)
    with open(path, 'wb') as f:
        f.write(struct.pack('<4sII', b'glTF', 2, total)); f.write(struct.pack('<I4s', len(js), b'JSON')); f.write(js)
        f.write(struct.pack('<I4s', len(buf), b'BIN\0')); f.write(buf)

def check_closed(meshes):
    import trimesh
    bad = []
    for p, V, uv, T in meshes:
        m = trimesh.Trimesh(V, T, process=True, validate=False)
        m.merge_vertices(digits_vertex=5)
        if not (m.is_watertight and m.is_winding_consistent and m.volume > 0): bad.append((p.name, m.is_watertight, m.is_winding_consistent, round(float(m.volume), 6)))
    return bad
