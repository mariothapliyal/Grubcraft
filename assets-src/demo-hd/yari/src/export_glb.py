"""Write a model as one static-mesh glb (external 2K PBR maps by relative uri)."""
import json, struct
import numpy as np


def corner_data(model, crease_deg=42.0):
    P, N, T, U, I = [], [], [], [], []
    cos_c = np.cos(np.radians(crease_deg))
    base = 0
    for part in model.parts:
        V, F, UV = part.V, part.F, part.UV
        tri = V[F]
        fn = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
        area = np.linalg.norm(fn, axis=1)
        ok = area > 1e-14
        fnu = fn / np.maximum(area, 1e-14)[:, None]
        # tangent per face
        e1, e2 = tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]
        uvt = UV[F]
        du1 = uvt[:, 1, 0] - uvt[:, 0, 0]; dv1 = -(uvt[:, 1, 1] - uvt[:, 0, 1])
        du2 = uvt[:, 2, 0] - uvt[:, 0, 0]; dv2 = -(uvt[:, 2, 1] - uvt[:, 0, 1])
        det = du1 * dv2 - du2 * dv1
        det = np.where(np.abs(det) < 1e-14, 1e-14, det)
        tan = (e1 * dv2[:, None] - e2 * dv1[:, None]) / det[:, None]
        bit = (e2 * du1[:, None] - e1 * du2[:, None]) / det[:, None]
        # weld by position
        key = np.round(V * 1e5).astype(np.int64)
        _, inv = np.unique(key, axis=0, return_inverse=True)
        inv = inv.reshape(-1)
        w = inv[F]
        nf = len(F)
        corner_n = np.zeros((nf, 3, 3))
        corner_t = np.zeros((nf, 3, 3))
        corner_b = np.zeros((nf, 3, 3))
        # group faces by welded vertex
        order = np.argsort(w.ravel(), kind='stable')
        sw = w.ravel()[order]
        cuts = np.flatnonzero(np.diff(sw)) + 1
        for grp in np.split(order, cuts):
            fi = grp // 3
            ci = grp % 3
            nn = fnu[fi]
            wgt = area[fi]
            dots = nn @ nn.T
            m = (dots >= cos_c) & ok[fi][None, :]
            acc = (m * wgt[None, :]) @ nn
            corner_n[fi, ci] = acc
            corner_t[fi, ci] = (m * wgt[None, :]) @ tan[fi]
            corner_b[fi, ci] = (m * wgt[None, :]) @ bit[fi]
        cn = corner_n.reshape(-1, 3)
        cn = cn / np.maximum(np.linalg.norm(cn, axis=1, keepdims=True), 1e-12)
        ct = corner_t.reshape(-1, 3)
        cb = corner_b.reshape(-1, 3)
        ct = ct - cn * np.einsum('ij,ij->i', ct, cn)[:, None]
        ct = ct / np.maximum(np.linalg.norm(ct, axis=1, keepdims=True), 1e-12)
        wsign = np.where(np.einsum('ij,ij->i', np.cross(cn, ct), cb) < 0, -1.0, 1.0)
        P.append(V[F].reshape(-1, 3))
        N.append(cn)
        T.append(np.concatenate([ct, wsign[:, None]], 1))
        U.append(UV[F].reshape(-1, 2))
        I.append(np.arange(len(F) * 3) + base)
        base += len(F) * 3
    P = np.concatenate(P); N = np.concatenate(N); T = np.concatenate(T); U = np.concatenate(U); I = np.concatenate(I)
    # dedupe identical corners
    rec = np.concatenate([np.round(P * 1e6), np.round(N * 1e4), np.round(T * 1e4), np.round(U * 1e5)], 1)
    _, first, inv = np.unique(rec, axis=0, return_index=True, return_inverse=True)
    inv = inv.reshape(-1)
    return P[first], N[first], T[first], U[first], inv[I].astype(np.uint32)


def write_glb(model, path, name, tex=('albedo.png', 'normal.png', 'orm.png')):
    P, N, T, U, I = corner_data(model)
    P = P.astype('<f4'); N = N.astype('<f4'); T = T.astype('<f4'); U = U.astype('<f4')
    use16 = len(P) < 65535
    I = I.astype('<u2' if use16 else '<u4')
    chunks = []
    views = []
    acc = []

    def add(arr, target, ctype, count, typ, mn=None, mx=None):
        b = arr.tobytes()
        pad = (-sum(len(c) for c in chunks)) % 4
        if pad:
            chunks.append(b'\0' * pad)
        off = sum(len(c) for c in chunks)
        chunks.append(b)
        views.append(dict(buffer=0, byteOffset=off, byteLength=len(b), target=target))
        a = dict(bufferView=len(views) - 1, componentType=ctype, count=count, type=typ)
        if mn is not None:
            a['min'] = mn; a['max'] = mx
        acc.append(a)
        return len(acc) - 1
    ap = add(P, 34962, 5126, len(P), 'VEC3', P.min(0).tolist(), P.max(0).tolist())
    an = add(N, 34962, 5126, len(N), 'VEC3')
    at = add(T, 34962, 5126, len(T), 'VEC4')
    au = add(U, 34962, 5126, len(U), 'VEC2')
    ai = add(I, 34963, 5123 if use16 else 5125, len(I), 'SCALAR')
    blob = b''.join(chunks)
    pad = (-len(blob)) % 4
    blob += b'\0' * pad
    g = {
        'asset': {'version': '2.0', 'generator': 'grubcraft demo-hd samurai (procedural)'},
        'scene': 0, 'scenes': [{'nodes': [0]}],
        'nodes': [{'name': name, 'mesh': 0}],
        'meshes': [{'name': name, 'primitives': [{'attributes': {'POSITION': ap, 'NORMAL': an, 'TANGENT': at, 'TEXCOORD_0': au}, 'indices': ai, 'material': 0}]}],
        'materials': [{'name': 'samurai_pbr', 'doubleSided': False,
                       'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}, 'metallicFactor': 1.0, 'roughnessFactor': 1.0},
                       'normalTexture': {'index': 1}, 'occlusionTexture': {'index': 2}}],
        'textures': [{'source': 0, 'sampler': 0}, {'source': 1, 'sampler': 0}, {'source': 2, 'sampler': 0}],
        'images': [{'uri': tex[0]}, {'uri': tex[1]}, {'uri': tex[2]}],
        'samplers': [{'magFilter': 9729, 'minFilter': 9987, 'wrapS': 33071, 'wrapT': 33071}],
        'accessors': acc, 'bufferViews': views, 'buffers': [{'byteLength': len(blob)}],
    }
    js = json.dumps(g, separators=(',', ':')).encode()
    js += b' ' * ((-len(js)) % 4)
    total = 12 + 8 + len(js) + 8 + len(blob)
    with open(path, 'wb') as f:
        f.write(struct.pack('<III', 0x46546C67, 2, total))
        f.write(struct.pack('<II', len(js), 0x4E4F534A)); f.write(js)
        f.write(struct.pack('<II', len(blob), 0x004E4942)); f.write(blob)
    return len(I) // 3, len(P)
