"""MakeHuman skin pieces (head, neck, eyes, hands) as atlas parts with decimated detail levels."""
import numpy as np, collections
from scipy.spatial import cKDTree
import bpy
from hdlib import unit

def skin_w(rig, V, W, R, H):
    out = np.zeros_like(V)
    for b in rig.order:
        i = rig.bi[b]; w = W[:, i]; m = w > 0
        if m.any(): out[m] += w[m, None] * ((V[m] - rig.head(b)) @ R[b].T + H[b])
    return out

def islands(rig, tri):
    par = {}
    def f(x):
        while par.setdefault(x, x) != x: par[x] = par[par[x]]; x = par[x]
        return x
    for t in tri:
        for k in (1, 2): par[f(rig.ti[t[0]])] = f(rig.ti[t[k]])
    g = collections.defaultdict(list)
    for t in tri: g[f(rig.ti[t[0]])].append(t)
    return [np.array(v) for v in g.values()]

def boundary_loops(F):
    cnt = collections.Counter()
    for t in F:
        for a, b in ((t[0], t[1]), (t[1], t[2]), (t[2], t[0])): cnt[(a, b) if a < b else (b, a)] += 1
    # directed boundary edges
    dirs = {}
    for t in F:
        for a, b in ((t[0], t[1]), (t[1], t[2]), (t[2], t[0])):
            if cnt[(a, b) if a < b else (b, a)] == 1: dirs[a] = b
    loops = []; seen = set()
    for a in list(dirs):
        if a in seen: continue
        loop = [a]; seen.add(a); b = dirs[a]
        while b != a and b in dirs and b not in seen: loop.append(b); seen.add(b); b = dirs[b]
        loops.append(loop)
    return loops

class MeshPart:
    def __init__(self, name, mat, rig, tris_sets, density=1.0, min_lod=0, caps=True, lod_ratio=(1.0, .22, .06), keep_lod2=True, params=None):
        """tris_sets: expanded-vertex triangles (rig.tris rows) forming ONE uv island."""
        self.name, self.mat, self.density, self.min_lod = name, mat, density, min_lod
        self.params = params or {}; self.isMesh = True; self.rig = rig
        tri = np.asarray(tris_sets)
        vids = np.unique(rig.vi[tri]); loc = {v: i for i, v in enumerate(vids)}
        F = np.array([[loc[rig.vi[c]] for c in t] for t in tri])
        UVc = rig.uv[rig.ti[tri]]                      # (nt, 3, 2) per corner
        V0 = rig.V0[vids]; W0 = rig.Wm[vids]
        self.rest_ids = vids
        if caps:
            loops = boundary_loops(F)
            nv = len(V0); Vn, Wn, Fn, Un = [V0], [W0], [F], [UVc]
            for lp in loops:
                if len(lp) < 3: continue
                c = V0[lp].mean(0); w = W0[lp].mean(0)
                # uv of the loop corners: take uv of first corner that uses each vertex
                uvv = {}
                for fi, t in enumerate(F):
                    for k in range(3):
                        uvv.setdefault(t[k], UVc[fi, k])
                uvc = np.mean([uvv[v] for v in lp], 0)
                Vn.append(c[None]); Wn.append(w[None]); ci = nv; nv += 1
                cap = np.array([[lp[(i + 1) % len(lp)], lp[i], ci] for i in range(len(lp))])
                Fn.append(cap); Un.append(np.array([[uvv[lp[(i + 1) % len(lp)]], uvv[lp[i]], uvc] for i in range(len(lp))]))
            V0 = np.concatenate(Vn); W0 = np.concatenate(Wn); F = np.concatenate(Fn); UVc = np.concatenate(Un)
        # orient outward (signed volume)
        a, b, c_ = V0[F[:, 0]], V0[F[:, 1]], V0[F[:, 2]]
        if np.sum(np.einsum('ij,ij->i', a, np.cross(b, c_))) < 0: F = F[:, [0, 2, 1]]; UVc = UVc[:, [0, 2, 1]]
        self.uvmin = UVc.reshape(-1, 2).min(0); self.uvmax = UVc.reshape(-1, 2).max(0)
        area3 = 0.5 * np.linalg.norm(np.cross(b - a, c_ - a), axis=1).sum()
        uu = UVc; areauv = 0.5 * np.abs((uu[:, 1, 0] - uu[:, 0, 0]) * (uu[:, 2, 1] - uu[:, 0, 1]) - (uu[:, 2, 0] - uu[:, 0, 0]) * (uu[:, 1, 1] - uu[:, 0, 1])).sum()
        self.pxm_per_uv = np.sqrt(area3 / max(areauv, 1e-9))    # metres per uv unit
        sz = np.maximum(self.uvmax - self.uvmin, 1e-6); self.uvsize = sz
        self.lods = {}
        self.lods[0] = self._expand(V0, W0, F, UVc)
        for lod in (1, 2):
            r = lod_ratio[lod]
            self.lods[lod] = self._decimate(V0, W0, F, UVc, r) if len(F) * r > 30 else self.lods[0]
    def _norm_uv(self, uv):
        n = (uv - self.uvmin) / self.uvsize; n[:, 1] = 1 - n[:, 1]; return n
    def _expand(self, V0, W0, F, UVc):
        key = {}; verts = []; uvs = []; tri = []
        for fi in range(len(F)):
            ids = []
            for k in range(3):
                kk = (int(F[fi, k]), round(float(UVc[fi, k, 0]), 6), round(float(UVc[fi, k, 1]), 6))
                if kk not in key: key[kk] = len(verts); verts.append(F[fi, k]); uvs.append(UVc[fi, k])
                ids.append(key[kk])
            tri.append(ids)
        verts = np.array(verts); return dict(V=V0[verts], W=W0[verts], uv=self._norm_uv(np.array(uvs)), T=np.array(tri))
    def _decimate(self, V0, W0, F, UVc, ratio):
        me = bpy.data.meshes.new('d'); me.from_pydata(V0.tolist(), [], F.tolist()); me.update()
        uvl = me.uv_layers.new(name='uv')
        uvl.data.foreach_set('uv', UVc.reshape(-1, 2).ravel())
        ob = bpy.data.objects.new('d', me); bpy.context.scene.collection.objects.link(ob)
        md = ob.modifiers.new('dec', 'DECIMATE'); md.decimate_type = 'COLLAPSE'; md.ratio = ratio; md.use_collapse_triangulate = True
        dg = bpy.context.evaluated_depsgraph_get(); ev = ob.evaluated_get(dg); m2 = ev.to_mesh()
        Vd = np.array([v.co[:] for v in m2.vertices]); Fd = np.array([p.vertices[:] for p in m2.polygons])
        uvd = np.array([l.uv[:] for l in m2.uv_layers['uv'].data]).reshape(len(Fd), 3, 2)
        ev.to_mesh_clear(); bpy.data.objects.remove(ob); bpy.data.meshes.remove(me)
        tree = cKDTree(V0); _, nn = tree.query(Vd); Wd = W0[nn]
        a, b, c_ = Vd[Fd[:, 0]], Vd[Fd[:, 1]], Vd[Fd[:, 2]]
        if np.sum(np.einsum('ij,ij->i', a, np.cross(b, c_))) < 0: Fd = Fd[:, [0, 2, 1]]; uvd = uvd[:, [0, 2, 1]]
        return self._expand(Vd, Wd, Fd, uvd.reshape(len(Fd), 3, 2))
    def rect(self, d):
        s = d * self.density * self.pxm_per_uv
        return int(np.ceil(self.uvsize[0] * s)), int(np.ceil(self.uvsize[1] * s))
    def mesh(self, lod, R, H):
        m = self.lods[lod]
        return skin_w(self.rig, m['V'], m['W'], R, H), m['uv'], m['T']
