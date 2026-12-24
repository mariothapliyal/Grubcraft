"""Write a model as one static-mesh glb (external 2K PBR maps by relative uri)."""
import json, struct
import numpy as np


def corner_data(model, crease_deg=42.0):
    P, N, T, U, I = [], [], [], [], []
    JJ, WW = [], []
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
        if hasattr(part, 'J'):
            JJ.append(part.J[F].reshape(-1, 4)); WW.append(part.Wt[F].reshape(-1, 4))
        I.append(np.arange(len(F) * 3) + base)
        base += len(F) * 3
    P = np.concatenate(P); N = np.concatenate(N); T = np.concatenate(T); U = np.concatenate(U); I = np.concatenate(I)
    # dedupe identical corners
    cols = [np.round(P * 1e6), np.round(N * 1e4), np.round(T * 1e4), np.round(U * 1e5)]
    if JJ:
        JJ = np.concatenate(JJ).astype(np.uint8); WW = np.concatenate(WW)
        cols += [JJ.astype(float), np.round(WW * 1e4)]
    rec = np.concatenate(cols, 1)
    _, first, inv = np.unique(rec, axis=0, return_index=True, return_inverse=True)
    inv = inv.reshape(-1)
    skinattr = (JJ[first], WW[first]) if len(JJ) else None
    return P[first], N[first], T[first], U[first], inv[I].astype(np.uint32), skinattr


def write_glb(model, path, name, tex=('albedo.png', 'normal.png', 'orm.png'), skin=None):
    """skin: dict(names, parents, t (nb,3), q (nb,4) bind local TRS, ibm (nb,4,4), anims=[(name, times, T (nf,nb,3), Q (nf,nb,4))])"""
    P, N, T, U, I, skinattr = corner_data(model)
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
        vw = dict(buffer=0, byteOffset=off, byteLength=len(b))
        if target is not None:
            vw['target'] = target
        views.append(vw)
        a = dict(bufferView=len(views) - 1, componentType=ctype, count=count, type=typ)
        if mn is not None:
            a['min'] = mn; a['max'] = mx
        acc.append(a)
        return len(acc) - 1
    ap = add(P, 34962, 5126, len(P), 'VEC3', P.min(0).tolist(), P.max(0).tolist())
    an = add(N, 34962, 5126, len(N), 'VEC3')
    at = add(T, 34962, 5126, len(T), 'VEC4')
    au = add(U, 34962, 5126, len(U), 'VEC2')
    attrs = {'POSITION': ap, 'NORMAL': an, 'TANGENT': at, 'TEXCOORD_0': au}
    if skinattr is not None:
        attrs['JOINTS_0'] = add(skinattr[0].astype('u1'), 34962, 5121, len(P), 'VEC4')
        attrs['WEIGHTS_0'] = add(skinattr[1].astype('<f4'), 34962, 5126, len(P), 'VEC4')
    ai = add(I, 34963, 5123 if use16 else 5125, len(I), 'SCALAR')
    blob = b''.join(chunks)
    pad = (-len(blob)) % 4
    blob += b'\0' * pad
    g = {
        'asset': {'version': '2.0', 'generator': 'grubcraft demo-hd samurai (procedural)'},
        'scene': 0, 'scenes': [{'nodes': [0]}],
        'nodes': [{'name': name, 'mesh': 0}],
        'meshes': [{'name': name, 'primitives': [{'attributes': attrs, 'indices': ai, 'material': 0}]}],
        'materials': [{'name': 'samurai_pbr', 'doubleSided': False,
                       'pbrMetallicRoughness': {'baseColorTexture': {'index': 0}, 'metallicRoughnessTexture': {'index': 2}, 'metallicFactor': 1.0, 'roughnessFactor': 1.0},
                       'normalTexture': {'index': 1}, 'occlusionTexture': {'index': 2}}],
        'textures': [{'source': 0, 'sampler': 0}, {'source': 1, 'sampler': 0}, {'source': 2, 'sampler': 0}],
        'images': [{'uri': tex[0]}, {'uri': tex[1]}, {'uri': tex[2]}],
        'samplers': [{'magFilter': 9729, 'minFilter': 9987, 'wrapS': 33071, 'wrapT': 33071}],
        'accessors': acc, 'bufferViews': views, 'buffers': [{'byteLength': len(blob)}],
    }
    if skin is not None:
        nb = len(skin['names'])
        nodes = [{'name': name, 'mesh': 0, 'skin': 0}]
        for k in range(nb):
            nd = {'name': skin['names'][k], 'translation': [float(x) for x in skin['t'][k]], 'rotation': [float(x) for x in skin['q'][k]]}
            ch = [1 + j for j in range(nb) if skin['parents'][j] == k]
            if ch:
                nd['children'] = ch
            nodes.append(nd)
        g['nodes'] = nodes
        g['scenes'] = [{'nodes': [0, 1]}]
        aibm = add(np.ascontiguousarray(skin['ibm'].transpose(0, 2, 1)).astype('<f4'), None, 5126, nb, 'MAT4')
        g['skins'] = [{'joints': [1 + k for k in range(nb)], 'inverseBindMatrices': aibm, 'skeleton': 1}]
        anims = []
        for aname, times, TT, QQ in skin.get('anims', []):
            at_ = add(np.asarray(times, '<f4'), None, 5126, len(times), 'SCALAR', [float(times[0])], [float(times[-1])])
            samplers, channels = [], []
            for k in range(nb):
                ao = add(np.ascontiguousarray(TT[:, k]).astype('<f4'), None, 5126, len(times), 'VEC3')
                aq = add(np.ascontiguousarray(QQ[:, k]).astype('<f4'), None, 5126, len(times), 'VEC4')
                samplers.append({'input': at_, 'output': ao, 'interpolation': 'LINEAR'}); channels.append({'sampler': len(samplers) - 1, 'target': {'node': 1 + k, 'path': 'translation'}})
                samplers.append({'input': at_, 'output': aq, 'interpolation': 'LINEAR'}); channels.append({'sampler': len(samplers) - 1, 'target': {'node': 1 + k, 'path': 'rotation'}})
            anims.append({'name': aname, 'samplers': samplers, 'channels': channels})
        if anims:
            g['animations'] = anims
        blob = b''.join(chunks)
        blob += b'\0' * ((-len(blob)) % 4)
        g['bufferViews'] = views; g['accessors'] = acc; g['buffers'] = [{'byteLength': len(blob)}]
    js = json.dumps(g, separators=(',', ':')).encode()
    js += b' ' * ((-len(js)) % 4)
    total = 12 + 8 + len(js) + 8 + len(blob)
    with open(path, 'wb') as f:
        f.write(struct.pack('<III', 0x46546C67, 2, total))
        f.write(struct.pack('<II', len(js), 0x4E4F534A)); f.write(js)
        f.write(struct.pack('<II', len(blob), 0x004E4942)); f.write(blob)
    return len(I) // 3, len(P)
