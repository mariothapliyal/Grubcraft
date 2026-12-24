"""Skull and long bone: sculpted as signed-distance shapes, meshed, thinned to four detail levels and
baked (normal, cavity) into front and back pictures. Run once: writes bones.npz."""
import numpy as np, trimesh, fast_simplification as fs, cv2, sys
from skimage import measure
from trimesh.ray.ray_pyembree import RayMeshIntersector
def smin(a,b,k): h=np.clip(.5+.5*(b-a)/k,0,1); return b*(1-h)+a*h-k*h*(1-h)
def smax(a,b,k): return -smin(-a,-b,k)
def ell(p,c,r):
    q=(p-np.array(c))/np.array(r); l=np.linalg.norm(q,axis=-1); g=np.linalg.norm(q/np.array(r),axis=-1)+1e-6
    return l*(l-1)/g
def cap(p,a,b,ra,rb=None):
    a,b=np.array(a,float),np.array(b,float); rb=ra if rb is None else rb
    t=np.clip(((p-a)@(b-a))/((b-a)@(b-a)),0,1); return np.linalg.norm(p-a-t[...,None]*(b-a),axis=-1)-(ra+(rb-ra)*t)
def skull(p):
    """faces -Y, about 2 units tall (cranium radius ~.8), origin mid."""
    q=p.copy(); q[...,0]=np.abs(q[...,0])
    d=ell(p,(0,.12,.32),(.70,.88,.70))
    d=smin(d,ell(p,(0,-.45,.22),(.56,.36,.50)),.15)
    d=smin(d,ell(p,(0,-.50,-.36),(.36,.34,.34)),.14)                    # upper jaw
    d=smin(d,cap(q,(.30,-.72,-.08),(.60,-.30,-.10),.105,.08),.07)       # cheekbone
    d=smin(d,cap(q,(.60,-.30,-.10),(.66,.12,-.02),.06),.06)
    d=smin(d,cap(q,(.10,-.80,.30),(.46,-.66,.30),.085,.07),.08)          # brow
    d=smin(d,cap(q,(0,-.80,.16),(0,-.80,.02),.07),.05)
    d=smin(d,cap(q,(.52,-.0,-.30),(.46,-.12,-.72),.09,.08),.08)         # jaw
    d=smin(d,cap(q,(.46,-.12,-.74),(.10,-.74,-.90),.10,.12),.08)
    d=smin(d,cap(q,(0,-.78,-.88),(.14,-.74,-.88),.12),.08)
    d=smax(d,-ell(q,(.27,-.80,.07),(.205,.30,.185)),.05)                # eyes
    tri=np.maximum(np.abs(p[...,0])*1.9+(p[...,2]+.10)*.8-.10,-(p[...,2]+.30)); tri=np.maximum(tri,p[...,1]+.55)
    d=smax(d,-tri,.03)                                                   # nose
    d=smax(d,-ell(q,(.62,-.42,.10),(.13,.26,.26)),.08)                   # temple
    d=smax(d,-ell(q,(.36,-.52,-.36),(.10,.22,.16)),.08)                  # cheek hollow
    a=np.arctan2(p[...,0],-(p[...,1]+.35)); R=np.hypot(p[...,0],p[...,1]+.35)
    for zc in(-.63,-.77):                                                # teeth
        s=a/.17; f=np.abs(s-np.round(s))*.17*.42; f2=np.round(s)
        t=np.maximum(np.maximum(np.abs(R-.40)-.05,np.abs(p[...,2]-zc)-.066),f-.031); t=np.maximum(t,np.abs(a)-.95)
        d=smin(d,t,.022)
    mg=np.maximum(np.maximum(np.abs(R-.42)-.08,np.abs(p[...,2]+.70)-.006),np.abs(a)-1.0); d=np.maximum(d,-mg)
    return d
def femur(p):
    """along Z, half length 3, shaft radius ~.3"""
    b=.10*np.cos(p[...,2]*.5); q=p-np.stack([b*0,b,b*0],-1)
    d=cap(q,(0,0,-2.6),(0,0,2.6),.27); d=smin(d,cap(q,(0,0,-2.3),(0,0,-2.7),.28,.40),.2)
    for s in(-1,1): d=smin(d,ell(q,(.30*s,.02,-2.72),(.33,.42,.36)),.10)
    d=smax(d,-cap(q,(0,-.5,-3.1),(0,.5,-3.1),.15),.08)
    d=smin(d,cap(q,(0,0,2.3),(.36,0,2.66),.26,.2),.15); d=smin(d,ell(q,(.46,0,2.72),(.34,.34,.34)),.05)
    return smin(d,ell(q,(-.30,0,2.58),(.27,.34,.36)),.12)
def rib(p): return None
def mesh(f,lo,hi,h):
    g=[np.arange(a,b,h) for a,b in zip(lo,hi)]; P=np.stack(np.meshgrid(*g,indexing='ij'),-1)
    v,t,_,_=measure.marching_cubes(np.concatenate([f(P[i:i+16]) for i in range(0,len(P),16)]),0,spacing=(h,)*3); m=trimesh.Trimesh(v+np.array(lo),t[:,::-1]);
    if m.volume<0: m.invert()
    return m
def bake(name,hi,levels,ext,px,out,low=None):
    """ext: half extents in x,z. chart front looks along +Y, u=x ; back mirrored u=-x."""
    R=RayMeshIntersector(hi); lows=[]
    for n in levels:
        b=low or hi; v,f=fs.simplify(b.vertices.astype(np.float32),b.faces.astype(np.int32),1-n/len(b.faces)); lows.append(trimesh.Trimesh(v,f,process=True))
    ex,ez=ext; W=int(px*ex/max(ext)); H=int(px*ez/max(ext)); im=[]
    xs=(np.arange(W)+.5)/W*2*ex-ex; zs=ez-(np.arange(H)+.5)/H*2*ez; X,Z=np.meshgrid(xs,zs)
    Rl=RayMeshIntersector(lows[0]); rng=np.random.default_rng(1)
    for s in(1,-1):
        O=np.stack([X*s,np.full_like(X,-9*s),Z],-1).reshape(-1,3); D=np.tile([[0,float(s),0]],(len(O),1)); r=[]
        for M,I in((hi,R),(lows[0],Rl)):
            loc,ir,it=I.intersects_location(O,D,multiple_hits=False); n=np.zeros((len(O),3)); b=trimesh.triangles.points_to_barycentric(M.triangles[it],loc)
            n[ir]=(M.vertex_normals[M.faces[it]]*b[:,:,None]).sum(1); pp=np.zeros((len(O),3)); pp[ir]=loc; ok=np.zeros(len(O),bool); ok[ir]=1; r.append((n,pp,ok))
        (nh,ph,oh),(nl,pl,ol)=r; T=np.array([s,0,0.]); T=T-nl*(nl@T)[:,None]; T/=np.linalg.norm(T,axis=1)[:,None]+1e-6; B=np.cross(nl,T)
        tn=np.stack([(nh*T).sum(1),(nh*B).sum(1),np.maximum((nh*nl).sum(1),.15)],-1); tn[~(oh&ol)]=(0,0,1)
        ao=np.zeros(len(O)); K=24
        for k in range(K):
            d=rng.normal(size=(len(O),3)); d/=np.linalg.norm(d,axis=1)[:,None]; d+=nh*1.02; ao+=~R.intersects_any(ph+nh*.012,d)
        ao/=K; ao[~oh]=1
        I=np.concatenate([tn,ao[:,None],(oh)[:,None]],1).reshape(H,W,5).astype(np.float32)
        m=(I[...,4]<.5).astype(np.uint8); 
        from scipy import ndimage; ix=ndimage.distance_transform_edt(m,return_distances=False,return_indices=True); I=I[ix[0],ix[1]]
        I[...,3]=cv2.GaussianBlur(I[...,3],(0,0),1.2); im.append(I)
    out[name+'_img']=np.stack(im); out[name+'_ext']=np.array(ext)
    for i,l in enumerate(lows): out[f'{name}_v{i}']=l.vertices; out[f'{name}_f{i}']=l.faces; out[f'{name}_n{i}']=l.vertex_normals; print(name,len(l.faces))
def real(names,f):
    """real bones (BodyParts3D, CC BY 4.0) from the Concord army thread, turned to Z up, facing -Y"""
    B=np.load(f); M=[]
    for n in names:
        v=B[n+'|V']; M.append(trimesh.Trimesh(np.stack([v[:,0],-v[:,2],v[:,1]],1),B[n+'|F'],process=True))
    return trimesh.util.concatenate(M)
def teeth(m):
    """two rows of teeth along the real jaws"""
    v=m.vertices; q=v[(np.abs(v[:,2]+.66)<.07)&(np.abs(v[:,0])<.06)]; yf=np.percentile(q[:,1],8); print('jaw front',yf); T=[]; R=.33
    for z,h,d in((-.70,.085,0),(-.815,.075,.02)):
        for i in range(-6,7):
            a=(i+(.5 if d else 0))*.19; w=.034 if abs(a)<.45 else .045; b=trimesh.creation.icosphere(2,1.); b.vertices=np.sign(b.vertices)*np.abs(b.vertices)**.7; b.apply_scale((w,.05,h)); b.apply_transform(trimesh.transformations.rotation_matrix(a,(0,0,1))); b.apply_translation(((R-d)*np.sin(a),yf+.06+d+R*1.25*(1-np.cos(a)),z)); T.append(b)
    return trimesh.util.concatenate([m]+T)
def wrap(m,p):
    """one closed skin round loose bones, for the low levels"""
    from scipy import ndimage as nd
    v=m.voxelized(p).fill(); g=np.pad(v.matrix,3).astype(np.float32); g=nd.gaussian_filter(nd.binary_closing(g>0,iterations=2).astype(np.float32),.9)
    V,F,_,_=measure.marching_cubes(g,.55); w=trimesh.Trimesh(V-3,F[:,::-1]); w.apply_transform(v.transform)
    if w.volume<0: w.invert()
    return max(w.split(only_watertight=False),key=lambda c:len(c.faces))
def star(v,f,seg,rings):
    """a clean closed far skull: rays from the middle out to the surface (decimation folds it)"""
    M=trimesh.Trimesh(v,f); O=np.array([0,.05,-.05]); D=[]
    for i in range(rings+1):
        a=np.pi*i/rings
        for j in range(seg if 0<i<rings else 1): t=2*np.pi*(j+.5)/seg; D.append((np.sin(a)*np.cos(t),np.sin(a)*np.sin(t),np.cos(a)))
    D=np.array(D); loc,ir,_=M.ray.intersects_location(np.tile(O,(len(D),1)),D,multiple_hits=True); R=np.full(len(D),.5)
    for k in range(len(D)):
        q=loc[ir==k]
        if len(q): R[k]=np.linalg.norm(q-O,axis=1).max()
    V=O+D*R[:,None]; I=lambda i,j:0 if i==0 else len(D)-1 if i==rings else 1+(i-1)*seg+j%seg; F=[]
    for i in range(rings):
        for j in range(seg):
            a,b,c,d=I(i,j),I(i+1,j),I(i+1,j+1),I(i,j+1)
            if i<rings-1: F.append((a,b,c))
            if i>0: F.append((a,c,d))
    m=trimesh.Trimesh(V,np.array(F),process=False); return m.vertices,m.faces,m.vertex_normals
if __name__=='__main__':
    o={}; F='/mnt/project-files/assets-src/revamp/concord/_shared/bones.npz'; k=np.load(F).files
    pick=lambda *w:[n[:-2] for n in k if n.endswith('|V') and any(x in n.lower() for x in w)]
    sk=pick('frontal bone','occipital bone','sphenoid','ethmoid','parietal bone','temporal bone','zygomatic','nasal bone','maxilla','lacrimal','palatine bone','mandible'); print(sk)
    m=real(sk,F); lo,hi=m.bounds; c=(lo+hi)/2; print(hi-lo); m.apply_translation(-c); m.apply_scale(2.16/(hi-lo)[2]); print(m.bounds)
    m=teeth(m)
    ex=np.abs(m.bounds[:,0]).max()+.01; bake('skull',m,(1100,360,110,36),(ex,1.09),512,o,wrap(m,.03))
    m=real(['Left femur'],F); m.apply_translation(-m.centroid); w,vv=np.linalg.eigh(np.cov(m.vertices.T)); z=vv[:,2]*np.sign(vv[2,2]); x=np.cross((0,1,0),z); x/=np.linalg.norm(x); m.vertices=m.vertices@np.stack([x,np.cross(z,x),z],1); lo,hi=m.bounds; m.apply_translation(-(lo+hi)/2); m.apply_scale(6.36/(hi-lo)[2])
    mid=m.vertices[np.abs(m.vertices[:,2])<1]; r=np.hypot(*(mid[:,:2]-mid[:,:2].mean(0)).T).mean(); s_=.27/r; print('shaft',r); m.vertices[:,:2]=(m.vertices[:,:2]-[*mid[:,:2].mean(0)])*min(s_,1.35)
    ex=np.abs(m.bounds[:,0]).max()+.02; bake('femur',m,(260,100,44,20),(ex,3.2),768,o,wrap(m,.05))
    for l,(s_,r_) in {2:(8,8),3:(6,4)}.items(): o['skull_v%d'%l],o['skull_f%d'%l],o['skull_n%d'%l]=star(o['skull_v0'],o['skull_f0'],s_,r_)
    np.savez_compressed('bones.npz',**o)
    cv2.imwrite('/tmp/b.png',np.hstack([np.hstack([(o[k][s][...,:3][...,::-1]*.5+.5)*255*o[k][s][...,3:4]*(o[k][s][...,4:5]*.5+.5) for s in(0,1)])[:512] for k in('skull_img','femur_img')]).astype(np.uint8))
