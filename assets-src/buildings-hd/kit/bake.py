"""Realistic building kit, part 3: paint every patch into the atlas (albedo, normal, ORM, team, emissive)."""
import os
import numpy as np
from multiprocessing import get_context
from multiprocessing.shared_memory import SharedMemory
from PIL import Image
from scipy.ndimage import map_coordinates
import trimesh
from trimesh.ray.ray_pyembree import RayMeshIntersector
from . import materials as M

AO_RAYS, AO_DIST = 48, 1.6
G = {}


def _tracer(mesh, ground=-.002):
    P, _, _, UV, F = mesh
    g = np.array([[-30, -30, ground], [30, -30, ground], [30, 30, ground], [-30, 30, ground]], float)
    P2 = np.r_[P, g]
    F2 = np.r_[F, np.array([[0, 1, 2], [0, 2, 3]]) + len(P)]
    return RayMeshIntersector(trimesh.Trimesh(P2, F2, process=False), scale_to_box=False)


def _dirs(n):
    i = np.arange(n) + 0.5
    r, a = np.sqrt(i / n), np.pi * (1 + 5 ** .5) * i
    return np.stack([r * np.cos(a), r * np.sin(a), np.sqrt(1 - r * r)], -1)


def occlusion(ray, P, N, T, lift):
    B = np.cross(N, T)
    n = len(P)
    D = _dirs(AO_RAYS)
    rot = np.random.RandomState(1).rand(n) * 6.283
    c, s = np.cos(rot), np.sin(rot)
    T2, B2 = T * c[:, None] + B * s[:, None], B * c[:, None] - T * s[:, None]
    d = (D[None, :, 0:1] * T2[:, None] + D[None, :, 1:2] * B2[:, None] + D[None, :, 2:3] * N[:, None]).reshape(-1, 3)
    o = np.repeat(P + N * lift, AO_RAYS, 0)
    t = np.full(len(o), np.inf)
    tri = ray.intersects_first(o + d * 1e-4, d)
    hit = tri >= 0
    m = ray.mesh
    a = m.triangles[tri[hit], 0]
    nn = m.face_normals[tri[hit]]
    dn = (d[hit] * nn).sum(1)
    t[hit] = ((a - o[hit]) * nn).sum(1) / np.where(np.abs(dn) < 1e-9, 1e-9, dn)
    occ = np.where(t < AO_DIST, 1 - np.clip(t / AO_DIST, 0, 1) ** 1.5, 0)
    return 1 - occ.reshape(n, AO_RAYS).mean(1)


def _grid(p, pad, w=None, h=None):
    x, y, W, H = p.rect
    u = (np.arange(-pad, W + pad) + .5) / W * p.W
    v = (1 - (np.arange(-pad, H + pad) + .5) / H) * p.H
    return np.meshgrid(u, v)


def _paint(key):
    at, maps = G['atlas'], G['maps']
    p = at.patches[key]
    x, y, w, h = p.rect
    pad = at.pad
    sl = np.s_[y - pad:y + h + pad, x - pad:x + w + pad]
    U, V = _grid(p, pad)
    if p.mat == 'impostor':
        return _impostor(p, U, V, sl)
    P, N, T = p.frame(U, V)
    M.TEXEL = p.W / w
    r = M.MATS[p.mat](p, U.astype('f4'), V.astype('f4'), P.astype('f4'), N, **p.par.get('mat', {}))
    hh = np.broadcast_to(r['h'], U.shape).astype('f4')
    gy, gx = np.gradient(hh, p.H / h, p.W / w)
    k = p.par.get('bump', 1.0)
    n = np.stack([-gx * k, gy * k, np.ones_like(gx)], -1)       # image rows run against v
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    # occlusion on a coarse grid, smoothly enlarged
    nx, ny = max(3, min(w, int(p.W / 0.045) + 2)), max(3, min(h, int(p.H / 0.045) + 2))
    uu, vv = np.meshgrid((np.arange(nx) + .5) / nx * p.W, (1 - (np.arange(ny) + .5) / ny) * p.H)
    a = p.frame(uu, vv)
    ao = np.ones((ny, nx))
    if p.state in G['rays']:
        ao = occlusion(G['rays'][p.state], *[q.reshape(-1, 3) for q in a], p.par.get('lift', 0.012)).reshape(ny, nx)
    gyy, gxx = np.meshgrid((np.arange(-pad, h + pad) + .5) / h * ny - .5, (np.arange(-pad, w + pad) + .5) / w * nx - .5, indexing='ij')
    ao = map_coordinates(ao, [gyy, gxx], order=1, mode='nearest')
    cav = np.broadcast_to(r.get('cav', 1.0), U.shape)
    rgb = r['rgb'] * (0.62 + 0.38 * ao)[..., None]      # grime gathers where light does not
    maps['albedo'][sl] = M.srgb(rgb) * 255 + .5
    maps['normal'][sl] = np.clip((n * .5 + .5) * 255 + .5, 0, 255)
    orm = np.stack([np.clip(ao * cav, 0, 1), np.clip(np.broadcast_to(r['rough'], U.shape), .04, 1),
                    np.clip(np.broadcast_to(r.get('metal', 0), U.shape), 0, 1)], -1)
    maps['orm'][sl] = orm * 255 + .5
    maps['team'][sl] = (np.clip(np.broadcast_to(r.get('team', 0), U.shape), 0, 1) * 255 + .5)[..., None]
    if 'emis' in r:
        maps['emissive'][sl] = M.srgb(r['emis']) * 255 + .5


def _impostor(p, U, V, sl):
    """A flat picture of the closest level, for the two far levels: rays go in along -normal."""
    at, maps = G['atlas'], G['maps']
    P, N, T = p.frame(U, V)
    sh = U.shape
    o, d = (P + N * p.par['start']).reshape(-1, 3), -N.reshape(-1, 3)
    ray, uv, F = G['rays'][p.state], G['uv'][p.state], G['faces'][p.state]
    B = np.cross(N, T).reshape(-1, 3)
    T, N = T.reshape(-1, 3), N.reshape(-1, 3)
    tri = ray.intersects_first(o, d)
    tri = np.where(tri < len(F), tri, -1)
    fn = ray.mesh.face_normals
    # step through faces seen from behind
    for _ in range(4):
        back = (tri >= 0) & ((fn[tri] * d).sum(1) > 0)
        if not back.any():
            break
        a = ray.mesh.triangles[tri[back], 0]; nn = fn[tri[back]]
        t = ((a - o[back]) * nn).sum(1) / (d[back] * nn).sum(1)
        o[back] += d[back] * (t + 1e-3)[:, None]
        q = ray.intersects_first(o[back], d[back])
        tri[back] = np.where(q < len(F), q, -1)
    ok = tri >= 0
    f = tri[ok]
    a = ray.mesh.triangles[f]; nn = fn[f]
    t = ((a[:, 0] - o[ok]) * nn).sum(1) / (d[ok] * nn).sum(1)
    X = o[ok] + d[ok] * t[:, None]
    bc = trimesh.triangles.points_to_barycentric(a, X)
    q = (uv[F[f]] * bc[..., None]).sum(1) * at.size
    j, i = np.clip(q[:, 1].astype(int), 0, at.size - 1), np.clip(q[:, 0].astype(int), 0, at.size - 1)
    vn, vt = G['vn'][p.state], G['vt'][p.state]
    n0 = (vn[F[f]] * bc[..., None]).sum(1); t0 = (vt[F[f]] * bc[..., None]).sum(1)
    m = maps['normal'][j, i] / 255. * 2 - 1
    wn = t0 * m[:, :1] + np.cross(n0, t0) * m[:, 1:2] + n0 * m[:, 2:3]
    loc = np.stack([(wn * T[ok]).sum(1), (wn * B[ok]).sum(1), np.maximum((wn * N[ok]).sum(1), .15)], -1)
    loc /= np.linalg.norm(loc, axis=1, keepdims=True)
    deep = np.where(t > p.par['start'] + .45, .22, 1.0)[:, None]      # through a doorway: keep it dim
    for k in maps:
        buf = np.zeros((len(o), 3), 'u1')
        if k == 'normal':
            buf[:] = (128, 128, 255); buf[ok] = np.clip((loc * .5 + .5) * 255 + .5, 0, 255)
        else:
            buf[:] = {'orm': (40, 240, 0), 'albedo': (12, 11, 10)}.get(k, (0, 0, 0))
            buf[ok] = maps[k][j, i] * (deep if k in ('albedo', 'emissive') else 1)
        maps[k][sl] = buf.reshape(sh + (3,))


def bake(atlas, scenes, out, jobs=4, only=None, ground=-.002):
    """scenes: state -> Mesh at the closest level (what shades what). Writes the PNGs."""
    S = atlas.size
    shm = {}
    maps = {}
    for k in ('albedo', 'normal', 'orm', 'team', 'emissive'):
        shm[k] = SharedMemory(create=True, size=S * S * 3)
        maps[k] = np.ndarray((S, S, 3), 'u1', shm[k].buf)
        maps[k][:] = {'normal': (128, 128, 255), 'orm': (255, 200, 0), 'albedo': (70, 62, 54)}.get(k, (0, 0, 0))
    G.update(atlas=atlas, maps=maps, rays={}, uv={}, faces={}, vn={}, vt={})
    for st, me in scenes.items():
        m = me.merged(atlas)
        G['rays'][st] = _tracer(m, ground); G['uv'][st] = m[3]; G['faces'][st] = m[4]; G['vn'][st] = m[1]; G['vt'][st] = m[2]
    ks = sorted(atlas.patches, key=lambda k: -atlas.patches[k].rect[2] * atlas.patches[k].rect[3])
    if only:
        ks = [k for k in ks if only(k)]
    imp = [k for k in ks if atlas.patches[k].mat == 'impostor']
    ks = [k for k in ks if atlas.patches[k].mat != 'impostor']
    with get_context('fork').Pool(jobs) as pool:
        for _ in pool.imap_unordered(_paint, ks, chunksize=1):
            pass
        for _ in pool.imap_unordered(_paint, imp):
            pass
    os.makedirs(out, exist_ok=True)
    for k in maps:
        im = Image.fromarray(np.array(maps[k]))
        if k == 'team':
            im = im.convert('L')
        im.save(f'{out}/{k}.png', compress_level=6)
        im.resize((S // 2, S // 2), Image.BOX).save(f'{out}/{k}_2k.png')
    G.clear()
    maps.clear()
    for s in shm.values():
        try:
            s.close()
        except BufferError:
            pass
        s.unlink()
