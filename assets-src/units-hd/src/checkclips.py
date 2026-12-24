"""python checkclips.py model.glb: skins every clip at 9 frames and prints foot height, top height and the longest edge stretch"""
import sys, os, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from body import load_glb,accessor
j,b=load_glb(sys.argv[1]);A=lambda i:accessor(j,b,i).astype(float)
N=j['nodes'];par={c:i for i,n in enumerate(N) for c in n.get('children',[])};sk=j['skins'][0];ibm=A(sk['inverseBindMatrices']).reshape(-1,4,4).transpose(0,2,1)
p=j['meshes'][0]['primitives'][0];P=A(p['attributes']['POSITION']);J=A(p['attributes']['JOINTS_0']).astype(int);W=A(p['attributes']['WEIGHTS_0']);I=A(p['indices']).astype(int).reshape(-1,3)
def M(t,r,s):
    x,y,z,w=r/np.linalg.norm(r);R=np.array([[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],[2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],[2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]]);m=np.eye(4);m[:3,:3]=R*s;m[:3,3]=t;return m
def pose(loc):
    G={}
    def g(i):
        if i not in G:
            n=N[i];l=loc.get(i,{});m=M(np.array(l.get('translation',n.get('translation',[0,0,0]))),np.array(l.get('rotation',n.get('rotation',[0,0,0,1]))),np.array(l.get('scale',n.get('scale',[1,1,1]))));G[i]=g(par[i])@m if i in par else m
        return G[i]
    S=np.stack([g(k)@ibm[a] for a,k in enumerate(sk['joints'])]);X=np.einsum('nk,nkab->nab',W,S[J]);return np.einsum('nab,nb->na',X,np.c_[P,np.ones(len(P))])[:,:3]
e=np.concatenate([I[:,[0,1]],I[:,[1,2]],I[:,[2,0]]]);L0=np.linalg.norm(P[e[:,0]]-P[e[:,1]],axis=1);names=[N[k]['name'] for k in sk['joints']]
ft=np.isin(J[:,0],[names.index(x) for x in ('Foot.L','Foot.R')])&(W[:,0]>.9)
hard={'worst':0}
for a in j['animations']:
    T=max(A(s['input'])[-1].ravel()[0] for s in a['samplers']);r=[]
    for t in np.linspace(0,T,9):
        loc={}
        for c in a['channels']:
            s=a['samplers'][c['sampler']];ti=A(s['input']).ravel();o=A(s['output']);k=np.clip(np.searchsorted(ti,t),1,max(len(ti)-1,1)) if len(ti)>1 else 0
            if len(ti)>1:
                f=np.clip((t-ti[k-1])/(ti[k]-ti[k-1]),0,1);q0,q1=o[k-1],o[k]
                if c['target']['path']=='rotation' and q0@q1<0:q1=-q1
                v=q0+(q1-q0)*f
            else:v=o[0]
            loc.setdefault(c['target']['node'],{})[c['target']['path']]=v
        Q=pose(loc);L=np.linalg.norm(Q[e[:,0]]-Q[e[:,1]],axis=1);x=L-L0;r.append((Q[ft,1].min(),Q[:,1].max(),x.max(),np.isfinite(Q).all()))
    r=np.array(r);print('%-26s foot low %+.2f..%+.2f  top %.2f..%.2f  max edge stretch %.3f %s'%(a['name'],r[:,0].min(),r[:,0].max(),r[:,1].min(),r[:,1].max(),r[:,2].max(),'' if r[:,3].all() else 'NAN'))
