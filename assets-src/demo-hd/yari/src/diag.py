import sys; sys.path.insert(0,'.')
import numpy as np, yari2, assemble as A
cfg = yari2.VARIANTS['A']|dict(shape=[], height=1.62)
parts, ps = yari2.build_parts(cfg, 'stand')
A.pack(parts)
meshes, h = A.build_lod(parts, 0, ps)
for p,V,uv,T in meshes:
    V=np.asarray(V);T=np.asarray(T)
    a,b,c=V[T[:,0]],V[T[:,1]],V[T[:,2]]
    vol=np.einsum('ij,ij->i',a,np.cross(b,c)).sum()/6
    print(p.name, round(vol,5), len(T))
