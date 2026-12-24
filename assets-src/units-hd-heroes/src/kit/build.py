"""python build.py samurai A OUT [--size 2048] [--fast]: builds one variant: maps + four detail levels + a clip-test glb.
Order: parts -> pack charts -> paint and derive normals per chart -> ambient occlusion (Cycles) -> write glbs."""
import sys, os, argparse, time, importlib
import numpy as np
from scipy import ndimage as ndi
from PIL import Image
import bpy, rectpack
import rig
from body import nz
from core import Part, MeshPart, grid_faces, seed, smooth

PADPX = 4


class Ctx: pass


def pack(parts, size):
    def go(D):
        p = rectpack.newPacker(rotation=True, sort_algo=rectpack.SORT_LSIDE, pack_algo=rectpack.MaxRectsBssf)
        for i, q in enumerate(parts): p.add_rect(max(int(q.wm * q.dens * D), 6) + 2 * PADPX, max(int(q.hm * q.dens * D), 6) + 2 * PADPX, i)
        p.add_bin(size, size); p.pack(); return p
    lo, hi = 200., 6000.
    for _ in range(12):
        m = (lo + hi) / 2
        if len(go(m)[0]) == len(parts): lo = m
        else: hi = m
    out = {}
    for r in go(lo)[0]:
        q = parts[r.rid]; w = max(int(q.wm * q.dens * lo), 6) + 2 * PADPX; out[r.rid] = (r.x, r.y, r.width, r.height, (r.width, r.height) != (w, max(int(q.hm * q.dens * lo), 6) + 2 * PADPX))
    print('texel density %.0f px/m, fill %.0f%%' % (lo, 100 * sum(a[2] * a[3] for a in out.values()) / size ** 2)); return out, lo


class Chart:
    """maps part uv (0..1) into the atlas; rot swaps axes"""
    def __init__(self, r, size): self.x, self.y, self.w, self.h, self.rot = r; self.size = size; self.tw, self.th = (self.h, self.w) if self.rot else (self.w, self.h)

    def uv(self, u, v):
        a = PADPX + u * (self.tw - 2 * PADPX); b = PADPX + v * (self.th - 2 * PADPX)
        if self.rot: a, b = self.w - b, a          # quarter turn (keeps handedness)
        return np.stack([(self.x + a) / self.size, (self.y + b) / self.size], -1)

    def paste(self, img, tile):
        if self.rot: tile = np.rot90(tile, -1, (0, 1))
        img[self.y:self.y + self.h, self.x:self.x + self.w] = tile


def vert_frames(P, N, U, F):
    """per-vertex tangent (glTF convention, xyz + sign) from faces"""
    e1, e2 = P[F[:, 1]] - P[F[:, 0]], P[F[:, 2]] - P[F[:, 0]]; d1, d2 = U[F[:, 1]] - U[F[:, 0]], U[F[:, 2]] - U[F[:, 0]]
    det = d1[:, 0] * d2[:, 1] - d2[:, 0] * d1[:, 1]; s = np.sign(det)[:, None]; s[s == 0] = 1
    tu = (e1 * d2[:, 1:2] - e2 * d1[:, 1:2]) * s; tv = (e2 * d1[:, 0:1] - e1 * d2[:, 0:1]) * s; T = np.zeros_like(P); B = np.zeros_like(P)
    for k in range(3): np.add.at(T, F[:, k], tu); np.add.at(B, F[:, k], tv)
    T = T - N * (T * N).sum(1, keepdims=True); L = np.linalg.norm(T, axis=1, keepdims=True); alt = np.cross(N, np.where(np.abs(N[:, :1]) < .9, [[1., 0, 0]], [[0, 1., 0]])); T = np.where(L > 1e-12, T / np.maximum(L, 1e-12), nz(alt + 1e-12))
    w = np.where((np.cross(N, T) * -B).sum(1) < 0, -1., 1.); return np.concatenate([T, w[:, None]], 1)


def interp_grid(us, vs, A, U, V):
    """triangle-exact interpolation of vertex data on the part grid (same split as grid_faces)"""
    i = np.clip(np.searchsorted(us, U, 'right') - 1, 0, len(us) - 2); j = np.clip(np.searchsorted(vs, V, 'right') - 1, 0, len(vs) - 2)
    s = ((U - us[i]) / (us[i + 1] - us[i]))[..., None]; t = ((V - vs[j]) / (vs[j + 1] - vs[j]))[..., None]
    a, b, c, d = A[i, j], A[i + 1, j], A[i + 1, j + 1], A[i, j + 1]
    return np.where(s >= t, a + (b - a) * s + (c - b) * t, a + (c - d) * s + (d - a) * t)


def orient(p):
    """decide which way the surface faces: away from its own core (or p.core)"""
    if hasattr(p, 'sgn'): return
    us, vs, P = p.grid(0); p.flip = False; N_ = p.normals(us, vs, P); core = getattr(p, 'core', None)
    if core is None: core = P.mean(0, keepdims=True) if p.wrap else P.reshape(-1, 3).mean(0)
    elif isinstance(core, str): core = P.mean(1, keepdims=True)          # section runs along v
    core = np.asarray(core)
    p.flip = bool((N_ * (P - core)).sum() < 0); p.sgn = -1. if p.flip else 1.


def paint_grid(p, ch, uid):
    c = Ctx(); c.shape = (ch.th, ch.tw); u = (np.arange(ch.tw) + .5 - PADPX) / (ch.tw - 2 * PADPX); v = (np.arange(ch.th) + .5 - PADPX) / (ch.th - 2 * PADPX); U, V = np.meshgrid(u, v)
    c.U, c.V = U.clip(0, 1), V.clip(0, 1); c.wm, c.hm = p.wm, p.hm; c.X, c.Y = U * p.wm, V * p.hm; c.px = p.wm / (ch.tw - 2 * PADPX); c.rng = seed(uid, p.name); c.part = p
    q = p.f(c.U.ravel(), c.V.ravel()).reshape(c.shape + (3,)); c.pos = q; l = p.paint(c)
    def nrm(x):
        n = np.cross(np.gradient(x, axis=1), np.gradient(x, axis=0)) * p.sgn; return n / np.maximum(np.linalg.norm(n, axis=2, keepdims=True), 1e-15)
    n0 = nrm(q); ok = np.linalg.norm(n0, axis=2) > .5; hi = nrm(q + n0 * l['h'][..., None])
    us, vs, P = p.grid(0); N_ = p.normals(us, vs, P); a, b = np.meshgrid(us, vs, indexing='ij'); uv = ch.uv(a, b)
    T = vert_frames(P.reshape(-1, 3), N_.reshape(-1, 3), uv.reshape(-1, 2), grid_faces(len(us), len(vs)) if not p.flip else grid_faces(len(us), len(vs))[:, ::-1]).reshape(len(us), len(vs), 4)
    nl = interp_grid(us, vs, N_, c.U, c.V); tl = interp_grid(us, vs, T, c.U, c.V); nl /= np.maximum(np.linalg.norm(nl, axis=2, keepdims=True), 1e-9); t = tl[..., :3]; t = t - nl * (t * nl).sum(2, keepdims=True); t /= np.maximum(np.linalg.norm(t, axis=2, keepdims=True), 1e-9)
    bt = np.cross(nl, t) * np.sign(tl[..., 3:]); ts = np.stack([(hi * t).sum(2), (hi * bt).sum(2), (hi * nl).sum(2)], 2); bad = ~ok | (np.abs(ts).sum(2) < .1); ts[bad] = [0, 0, 1]; ts[..., 2] = np.maximum(ts[..., 2], .15)
    l['n'] = ts / np.linalg.norm(ts, axis=2, keepdims=True); cav(l, c.px); return l


def cav(l, px):
    """small-scale occlusion from the height field"""
    h = l['h']; o = np.zeros_like(h)
    for s in (.0012, .004): b = ndi.gaussian_filter(h, max(s / px, .6)); o += np.clip((b - h) / s, 0, 1.0)
    l['o'] = np.clip(1 - 1.1 * o, .25, 1)


def raster(ch, UV, attrs):
    """UV corner (nf,3,2) in chart-local 0..1; attrs (nf,3,k) -> image, mask"""
    w, h = ch.tw - 2 * PADPX, ch.th - 2 * PADPX; img = np.zeros((ch.th, ch.tw, attrs.shape[2])); m = np.zeros((ch.th, ch.tw), bool)
    q = UV * [w, h] + PADPX
    for f in range(len(q)):
        a, b, c = q[f]; x0, y0 = np.floor(q[f].min(0) - .5).astype(int).clip(0); x1, y1 = np.ceil(q[f].max(0) + .5).astype(int); X, Y = np.meshgrid(np.arange(x0, min(x1, ch.tw)) + .5, np.arange(y0, min(y1, ch.th)) + .5)
        d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
        if abs(d) < 1e-9 or X.size == 0: continue
        s = ((X - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (Y - a[1])) / d; t = ((b[0] - a[0]) * (Y - a[1]) - (X - a[0]) * (b[1] - a[1])) / d; k = (s >= -.02) & (t >= -.02) & (s + t <= 1.02)
        if k.any(): yy, xx = np.nonzero(k); S, T_ = s[k][:, None], t[k][:, None]; img[yy + y0, xx + x0] = attrs[f, 0] * (1 - S - T_) + attrs[f, 1] * S + attrs[f, 2] * T_; m[yy + y0, xx + x0] = True
    i = ndi.distance_transform_edt(~m, return_distances=False, return_indices=True); return img[i[0], i[1]], m


def paint_mesh(p, ch, uid):
    V, F, U = p.lods[0]; loc = (U - p.lo) / (p.hi - p.lo); c = Ctx(); c.shape = (ch.th, ch.tw); img, m = raster(ch, loc, np.concatenate([V[F], U], 2)); c.pos = img[..., :3]; c.src = img[..., 3:5]
    u = (np.arange(ch.tw) + .5 - PADPX) / (ch.tw - 2 * PADPX); v = (np.arange(ch.th) + .5 - PADPX) / (ch.th - 2 * PADPX); c.U, c.V = np.meshgrid(u, v); c.wm, c.hm = p.wm, p.hm; c.X, c.Y = c.U * c.wm, c.V * c.hm; c.px = p.wm / (ch.tw - 2 * PADPX); c.rng = seed(uid, p.name); c.part = p
    l = p.paint(c); gy, gx = np.gradient(l['h'], c.px); n = np.stack([-gx, gy, np.ones_like(gx)], 2); l['n'] = n / np.linalg.norm(n, axis=2, keepdims=True); cav(l, c.px); return l


def rotate_n(l, ch):
    """tile is painted in chart axes; if the chart is turned in the atlas the tangent frame turns with the UVs, so grid parts
    (which used atlas UVs) are already right; mesh parts used chart axes and need the same turn"""
    if ch.rot: n = l['n']; l['n'] = np.stack([-(-n[..., 1]), -n[..., 0], n[..., 2]], 2) if False else np.stack([n[..., 1], -n[..., 0], n[..., 2]], 2)


def lod_mesh(parts, charts, lod):
    out = {k: [] for k in 'PNTUJWI'}; back = []; nv = 0
    def put(P, N_, U, W, F, isback=False):
        nonlocal nv
        T = vert_frames(P, N_, U, F); J, w = rig.quantise(W); a = P[F]; ar = np.linalg.norm(np.cross(a[:, 1] - a[:, 0], a[:, 2] - a[:, 0]), axis=1); F = F[ar > 1e-10]
        for k, x in zip('PNTUJWI', (P, N_, T, U, J, w, F + nv)): out[k].append(x)
        back.append(np.full(len(F), isback)); nv += len(P)
    for i, p in enumerate(parts):
        ch = charts[i]
        if isinstance(p, MeshPart):
            m = p.lods[lod] if lod < len(p.lods) else None
            if m is None: continue
            V, F, U = m; fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]]); n = np.zeros_like(V)
            for k in range(3): np.add.at(n, F[:, k], fn)
            n = n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12); loc = ((U - p.lo) / (p.hi - p.lo)).clip(0, 1).reshape(-1, 2); uv = ch.uv(loc[:, 0], loc[:, 1])
            key = np.concatenate([F.reshape(-1, 1), np.round(uv * 1e5)], 1); _, fi, inv = np.unique(key, axis=0, return_index=True, return_inverse=True); vi = F.reshape(-1)[fi]
            put(V[vi], n[vi], uv[fi], p.bind(V[vi]), inv.reshape(-1, 3)); continue
        g = p.grid(lod)
        if g is None: continue
        us, vs, P = g; N0 = p.normals(us, vs, P)
        if lod: u0, v0, P0 = p.grid(0); A, B = np.meshgrid(us, vs, indexing='ij'); n0 = interp_grid(u0, v0, p.normals(u0, v0, P0), A, B); n0 = n0 / np.maximum(np.linalg.norm(n0, axis=2, keepdims=True), 1e-9); N0 = np.where(np.linalg.norm(n0, axis=2, keepdims=True) > .5, n0, N0) if lod == 1 else N0
        a, b = np.meshgrid(us, vs, indexing='ij'); uv = ch.uv(a, b).reshape(-1, 2); F = grid_faces(len(us), len(vs)); F = F[:, ::-1] if p.flip else F; q = P.reshape(-1, 3); W = p.bind(q)
        put(q, N0.reshape(-1, 3), uv, W, F)
        if p.back:
            th = p.back * (1 if lod < 2 else 1.5); r = q - N0.reshape(-1, 3) * th; put(r, -N0.reshape(-1, 3), uv, W, F[:, ::-1], True)
            if lod < 2:        # rim
                n, m = len(us), len(vs); id_ = np.arange(n * m).reshape(n, m); loop = np.r_[id_[:, 0], id_[-1, 1:], id_[-2::-1, -1], id_[0, -2::-1]] if not p.wrap else None
                for lp in ([loop] if loop is not None else [id_[:, 0], id_[::-1, -1]]):
                    A_, B_ = q[lp], r[lp]; k = len(lp); d = nz(np.gradient(A_, axis=0) + 1e-9); en = np.cross(d, N0.reshape(-1, 3)[lp]); cen = q.mean(0); en *= np.sign(((A_ - cen) * en).sum()) or 1
                    PP = np.r_[A_, B_]; FF = np.array([t for z in range(k - 1) for t in ((z, z + 1, z + 1 + k), (z, z + 1 + k, z + k))]); fn = np.cross(PP[FF[:, 1]] - PP[FF[:, 0]], PP[FF[:, 2]] - PP[FF[:, 0]])
                    if (fn * en[FF[:, 0] % k]).sum() < 0: FF = FF[:, ::-1]
                    put(PP, nz(np.r_[en, en] + 1e-9), np.r_[uv[lp], uv[lp]], np.r_[W[lp], W[lp]], FF, True)
    m = {k: np.concatenate(v) for k, v in out.items()}; m['back'] = np.concatenate(back); return m


def bake_ao(m, size, samples=48, dist=.22):
    bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; w = bpy.data.worlds.new('w'); sc.world = w; w.light_settings.distance = dist
    def mk(F, nm):
        us = np.unique(F); re = np.zeros(len(m['P']), int); re[us] = np.arange(len(us)); me = bpy.data.meshes.new(nm); p = m['P'][us]; me.from_pydata(np.stack([p[:, 0], -p[:, 2], p[:, 1]], 1).tolist(), [], re[F].tolist()); u = me.uv_layers.new(name='u'); q = m['U'][F].reshape(-1, 2).copy(); q[:, 1] = 1 - q[:, 1]; u.data.foreach_set('uv', q.reshape(-1).astype('f4')); me.shade_smooth(); o = bpy.data.objects.new(nm, me); sc.collection.objects.link(o); return o
    o = mk(m['I'][~m['back']], 'f')
    if m['back'].any(): mk(m['I'][m['back']], 'b')
    im = bpy.data.images.new('ao', size, size, float_buffer=True); mt = bpy.data.materials.new('m'); mt.use_nodes = True; n = mt.node_tree.nodes.new('ShaderNodeTexImage'); n.image = im; mt.node_tree.nodes.active = n; o.data.materials.append(mt)
    o.select_set(True); bpy.context.view_layer.objects.active = o; bpy.ops.object.bake(type='AO', margin=6); a = np.empty(size * size * 4, 'f4'); im.pixels.foreach_get(a); a = a.reshape(size, size, 4)[::-1, :, 0]
    return ndi.gaussian_filter(ndi.median_filter(a, 3), .8)


def main():
    ap = argparse.ArgumentParser(); ap.add_argument('unit'); ap.add_argument('vid'); ap.add_argument('out'); ap.add_argument('--size', type=int, default=2048); ap.add_argument('--fast', action='store_true'); a = ap.parse_args(); t0 = time.time()
    mod = importlib.import_module(a.unit); parts = mod.parts(a.vid); uid = a.unit + a.vid; os.makedirs(a.out, exist_ok=True); print('parts', len(parts), round(time.time() - t0, 1), 's', flush=True)
    for p in parts:
        if isinstance(p, Part): orient(p)
    R, D = pack(parts, a.size); ch = {i: Chart(R[i], a.size) for i in R}; S = a.size
    alb = np.full((S, S, 3), .2); nor = np.zeros((S, S, 3)); nor[..., 2] = 1; orm = np.ones((S, S, 3)); orm[..., 2] = 0; team = np.zeros((S, S)); cavm = np.ones((S, S)); emi = np.zeros((S, S, 3))
    for i, p in enumerate(parts):
        if isinstance(p, MeshPart): l = paint_mesh(p, ch[i], uid); rotate_n(l, ch[i])
        else: l = paint_grid(p, ch[i], uid)
        ch[i].paste(alb, l['a']); ch[i].paste(nor, l['n']); ch[i].paste(cavm, l['o']); ch[i].paste(team, l['t']); ch[i].paste(emi, l['e'] if 'e' in l else np.zeros(l['a'].shape)); q = np.ones(l['h'].shape + (3,)); q[..., 1] = l['r']; q[..., 2] = l['m']; ch[i].paste(orm, q)
    print('painted', round(time.time() - t0, 1), flush=True)
    ms = [lod_mesh(parts, ch, k) for k in range(4)]; print('tris', [len(m['I']) for m in ms])
    ao = bake_ao(ms[0], S if not a.fast else S // 2, 16 if a.fast else 48)
    if a.fast: ao = np.repeat(np.repeat(ao, 2, 0), 2, 1)
    ao = np.clip(ao * 1.08, 0, 1); orm[..., 0] = np.clip((.12 + .88 * ao) * cavm, 0, 1); alb *= (.72 + .28 * np.clip(ao * cavm * 1.1, 0, 1))[..., None]
    sv = lambda n, x: Image.fromarray((np.clip(x, 0, 1) * 255 + .5).astype('u1')).save(f'{a.out}/{n}.png', optimize=not a.fast)
    sv('albedo', alb); sv('normal', nor * .5 + .5); sv('orm', orm); sv('team', team)
    glow = emi.max() > 0
    if glow: sv('emissive', emi)
    nm = f'{a.unit}_{a.vid}'; model = getattr(mod, 'MODEL', a.unit) + ('' if a.vid == 'A' else '-' + a.vid.lower()); own = [(mod.OLD, n) for n in rig.clip_names(mod.OLD)] if hasattr(mod, 'OLD') else []
    for k, m in enumerate(ms): rig.write(f'{a.out}/{model}_lod{k}.glb', model, m, own if k == 0 else (), emissive=glow)
    if hasattr(mod, 'CLIPS'): rig.write(f'{os.environ.get("TESTDIR", "/tmp/w")}/{nm}_clips.glb', nm, ms[0], mod.CLIPS)
    print('done', round(time.time() - t0, 1))


if __name__ == '__main__': main()
