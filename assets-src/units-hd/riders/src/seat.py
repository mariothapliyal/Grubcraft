"""Turn a standing, T-posed soldier into the game's rider: legs into the saddle and hands closed, on the rider rig."""
import numpy as np
from glb import Skeleton, load_glb, accessor
from body import SK
G = '/mnt/project-files/assets-src/grubcraft/ember/'


def _q(q):
    x, y, z, w = q; return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


def grip(clip='Idle_Sword', t=.375):
    """rest-to-posed matrices of the right hand's finger joints in a clip, with the wrist held at rest"""
    j, b = SK.j, SK.b; a = next(x for x in j['animations'] if x['name'] == clip); nodes = j['nodes']; par = {c: i for i, n in enumerate(nodes) for c in n.get('children', [])}; R = {}
    for c in a['channels']:
        if c['target']['path'] == 'rotation':
            s = a['samplers'][c['sampler']]; T = accessor(j, b, s['input']).ravel(); q = accessor(j, b, s['output']); q = q[np.abs(T - t).argmin()]; R[c['target']['node']] = q / np.linalg.norm(q)
    ids = {nm: SK.joints[k] for nm, k in SK.i.items()}; out = {}; glob = {ids['Wrist.R']: SK.bind[SK.i['Wrist.R']]}
    def world(n):
        if n not in glob:
            m = np.eye(4); q = R.get(n, nodes[n].get('rotation', [0, 0, 0, 1])); m[:3, :3] = _q(q) * np.array(nodes[n].get('scale', [1, 1, 1])); m[:3, 3] = nodes[n].get('translation', [0, 0, 0]); glob[n] = world(par[n]) @ m
        return glob[n]
    S = np.diag([-1., 1, 1, 1])
    for nm in SK.names:
        if nm.startswith(('Index', 'Middle', 'Ring', 'Pinky', 'Thumb')) and nm.endswith('.R'):
            M = world(ids[nm]) @ SK.ibm[SK.i[nm]]; out[nm] = M; out[nm[:-1] + 'L'] = S @ M @ S
    return out


class Seat:
    def __init__(self, rig):
        self.sk = Skeleton(rig); g = grip(); self.M = np.tile(np.eye(4), (len(SK.names), 1, 1)); self.to = np.zeros(len(SK.names), int)
        for n, k in SK.i.items():
            if n in g: self.M[k] = g[n]; self.to[k] = self.sk.i['Wrist.' + n[-1]]
            elif n in self.sk.i: self.M[k] = self.sk.bind[self.sk.i[n]] @ SK.ibm[k]; self.to[k] = self.sk.i[n]

    def __call__(self, m):
        """m from build.lod_mesh (P N T, J W over the standing rig) -> the same, seated, with rider joints as full weights"""
        A = np.einsum('nk,nkij->nij', m['W'], self.M[m['J']]); P = np.einsum('nij,nj->ni', A[:, :3, :3], m['P']) + A[:, :3, 3]; nz = lambda v: v / np.maximum(np.linalg.norm(v, axis=1, keepdims=True), 1e-9)
        C = np.linalg.inv(A[:, :3, :3]).transpose(0, 2, 1); N = nz(np.einsum('nij,nj->ni', C, m['N'])); T = np.einsum('nij,nj->ni', A[:, :3, :3], m['T'][:, :3]); T = nz(T - N * (T * N).sum(1, keepdims=True))
        W = np.zeros((len(P), len(self.sk.names))); np.add.at(W, (np.arange(len(P))[:, None], self.to[m['J']]), m['W'])
        return dict(P=P, N=N, T=np.concatenate([T, m['T'][:, 3:]], 1), U=m['U'], W=W, F=m['I'], back=m['back'])
