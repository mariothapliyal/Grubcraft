"""Building kit for the graphics revamp (Carrion Concord).

One script makes every look of a building (finished, stages, damaged, collapse pieces) at every
detail level. All looks share one atlas: each face belongs to a named CHART measured in metres;
asking for the same chart name again reuses its place in the atlas. The baker fills charts from
CC0 scans (fetch_scans.py), then adds ambient occlusion, dirt, streaks, worn edges.

Working axes: Z up, front faces -Y, 1 unit = 1 tile = 1 metre. Files: Y up, front +Z.
Far looks (detail levels 2 and 3) draw walls as flat panels whose far chart is photographed from
the full-detail finished model."""
import numpy as np, cv2, json, os, math, struct, hashlib, zlib
import shapely, shapely.geometry as sg, mapbox_earcut as earcut
from shapely.ops import unary_union
SCAN=os.environ.get('SCAN','/home/user/scan/t'); HERE=os.path.dirname(os.path.abspath(__file__))
UP=np.array([0,0,1.]); V=lambda *a:np.array(a,float)
def nrm(a): a=np.asarray(a,float); return a/(np.linalg.norm(a)+1e-12)
def rnd(*k): return np.random.default_rng(zlib.crc32(repr(k).encode()))

# ------------------------------------------------------------------ charts
class Chart:
    def __init__(s,key,w,h,mat,**o):
        s.key,s.w,s.h,s.mat,s.o=key,max(w,.004),max(h,.004),mat,o; s.id=None; s.first=None; s.seed=zlib.crc32(key.encode())
class Atlas:
    def __init__(s): s.c={}; s.l=[]
    def __call__(s,key,w,h,mat,**o):
        if key not in s.c:
            c=Chart(key,w,h,mat,**o); c.id=len(s.l); s.c[key]=c; s.l.append(c)
        return s.c[key]
    def pack(s,size):
        PAD=3 if size>1024 else 2
        def tryk(k):
            r=[]
            for c in s.l:
                d=k*c.o.get('dens',1); r.append((max(4,round(c.w*d))+2*PAD,max(4,round(c.h*d))+2*PAD,c.id))
            if max(a[0] for a in r)>size: return None
            r.sort(key=lambda a:(-a[1],-a[0])); sh=[]; pos={}; y=0
            for w,h,i in r:
                best=None
                for q in sh:
                    if q[2]+w<=size and h<=q[1] and (best is None or q[1]<best[1]): best=q
                if best is None:
                    if y+h>size: return None
                    best=[y,h,0]; sh.append(best); y+=h
                # stack small charts in the slack of a shelf column
                pos[i]=(best[2]+PAD,best[0]+PAD,w-2*PAD,h-2*PAD); best[2]+=w
            return pos
        lo,hi=4.,3000.
        for _ in range(22):
            m=(lo*hi)**.5
            if tryk(m): lo=m
            else: hi=m
        p=tryk(lo); s.k=lo; s.size=size; s.pad=PAD
        for c in s.l: c.x,c.y,c.pw,c.ph=p[c.id]
        return lo

# ------------------------------------------------------------------ meshes
class Look:
    """one look at one detail level"""
    def __init__(s,A,look,lod,cells=None):
        s.A,s.look,s.lod=A,look,lod; s.i=[];s.inst=0;s.part=None;s.p=[];s.n=[];s.uv=[];s.c=[];s.g=[]; s.cells=cells; s.cur=None; s.dmg=[]; s.top=99; s.T=np.eye(4); s.skip=False
    real=None; fine=True; eco=False; topf=None; farall=False; capfar=False
    def as_(s,look):
        """draw as another look, e.g. the finished lower half of an upgrade still being built"""
        class C:
            def __enter__(q): q.o=(s.look,s.real,s.top); s.real=s.real or s.look; s.look=look; s.top=99
            def __exit__(q,*a): s.look,s.real,s.top=q.o
        return C()
    def at(s,o=(0,0,0),rz=0,M=None,sc=1):
        """with L.at(...): moves everything drawn inside"""
        class C:
            def __enter__(q):
                q.old=s.T; c,t=math.cos(rz),math.sin(rz); m=np.eye(4); m[:3,:3]=np.array([[c,-t,0],[t,c,0],[0,0,1]])*sc
                if M is not None: m[:3,:3]=np.array(M)*sc
                m[:3,3]=o; s.T=s.T@m
            def __exit__(q,*a): s.T=q.old
        return C()
    def gone(s,p,m=.0):
        """is this spot broken off or not built yet?"""
        w=s.T[:3,:3]@V(*p)+s.T[:3,3]; return w[2]>s.top or (s.topf is not None and w[2]>s.topf(w[None])[0]) or any(np.linalg.norm(w-V(*c))<r*1.05+m for c,r in s.dmg)
    def cutf(s,bw=.25,bh=.142):
        if s.lod==3: bw,bh=.6,.568
        if s.lod==2: bw,bh=(.5,.426) if s.dmg else (.4,.284)
        if s.lod==1 and s.eco and s.dmg: bw,bh=.35,.284
        if s.topf is not None:
            f=lambda g,o,u,v:blocks(g,o,u,v,lambda W,C:W[:,2]<s.topf(W),bw*.5,bh)
            return (lambda g,o,u,v:hole_cut(s.dmg,bw*.5,bh*.5)(f(g,o,u,v),o,u,v)) if s.dmg else f
        if s.dmg: return hole_cut(s.dmg,bw,bh)
        if s.top<90: return height_cut(s.top,bw=bw,bh=bh) if s.lod<3 else (lambda g,o,u,v:g.intersection(sg.box(-99,-99,99,(s.top-o[2])/max(v[2],1e-6))) if v[2]>.5 else g)
    def add(s,ch,P,N,UV,cell=None):
        """P (n,3,3) triangles, N same or (3,), UV (n,3,2) metres in the chart"""
        P=np.asarray(P,float).reshape(-1,3,3)
        if not len(P) or s.skip: return
        N=np.broadcast_to(np.asarray(N,float),P.shape); R=s.T[:3,:3]
        P=P@R.T+s.T[:3,3]; N=N@R.T; N=N/(np.linalg.norm(N,axis=-1,keepdims=True)+1e-12)
        if ch.first is None: ch.first=(s.real or s.look,s.lod)
        if s.cells is not None and cell is None:
            if s.cur is not None: cell=s.cur
            else: cell=s.cells.of(P.reshape(-1,3).mean(0))
        s.inst=s.inst+1; s.i.append(np.full(len(P),s.inst if s.part is None else s.part)); s.p.append(P); s.n.append(N); s.uv.append(np.asarray(UV,float).reshape(-1,3,2)); s.c.append(np.full(len(P),ch.id)); s.g.append(np.full(len(P),0 if cell is None else cell))
    def whole(s,c):
        """everything drawn inside falls as one piece (centre c)"""
        class C:
            def __enter__(q):
                q.o=s.cur
                if s.cells is not None and s.cur is None: s.cur=s.cells.of(s.T[:3,:3]@V(*c)+s.T[:3,3])
            def __exit__(q,*a): s.cur=q.o
        return C()
    def insts(s): return np.concatenate(s.i)
    def arrays(s): return [np.concatenate(a) for a in (s.p,s.n,s.uv,s.c,s.g)]
    def tris(s): return sum(len(a) for a in s.p)
    # ---- primitives
    def quad(s,ch,o,u,v,n=None,uv0=(0,0)):
        o,u,v=V(*o),V(*u),V(*v); n=np.cross(u,v) if n is None else n; a,b=np.linalg.norm(u),np.linalg.norm(v); x,y=uv0
        q=[o,o+u,o+u+v,o+v]; t=[(x,y),(x+a,y),(x+a,y+b),(x,y+b)]
        s.add(ch,[[q[0],q[1],q[2]],[q[0],q[2],q[3]]],n,[[t[0],t[1],t[2]],[t[0],t[2],t[3]]])
    def box(s,mat,c,size,rot=None,bev=0,key=None,nv=3,skip='',tag=None,**o):
        """bevelled block. rot: 3x3 whose columns are its axes. skip: faces left out, e.g. '-z'"""
        c=V(*c); S=V(*size); R=np.eye(3) if rot is None else np.asarray(rot,float); k=key or '%s_%d_%d_%d'%(mat,*np.round(S*100))
        if key is None: k+='_%d'%(zlib.crc32(repr(np.round(c@[1,3.3,7.7],2)).encode())%nv)
        bev=bev if s.lod==0 else 0; h=S/2; sk=[] if s.look=='pieces' else ['-z']*('-z' in skip) if s.look=='s1' else skip.split()
        for ax in range(3):
            # face frame: u horizontal, v up where possible
            ua,va={0:(1,2),1:(0,2),2:(0,1)}[ax]
            for sg_ in(-1,1):
                nm='-+'[int(sg_>0)]+'xyz'[ax]
                if nm in sk: continue
                n=np.zeros(3); n[ax]=sg_; u=np.zeros(3); v=np.zeros(3); u[ua]=1; v[va]=1
                if np.dot(np.cross(u,v),n)<0: u=-u
                w_,h_=S[ua],S[va]; ch=s.A(k+'xyz'[ax],w_,h_,mat,edge=True,**o)
                b=min(bev,w_*.4,h_*.4); O=n*h[ax]-u*w_/2-v*h_/2
                f=lambda x,y,d=0:c+R@(O+u*x+v*y-n*d)
                if b<=0: s.quad(ch,f(0,0),R@u*w_,R@v*h_,R@n); continue
                q=[(b,b),(w_-b,b),(w_-b,h_-b),(b,h_-b)]; P=[f(*a) for a in q]; Nn=R@n
                s.add(ch,[[P[0],P[1],P[2]],[P[0],P[2],P[3]]],Nn,[[q[0],q[1],q[2]],[q[0],q[2],q[3]]])
                # chamfers: this face owns the ones towards +u,+v neighbours it shares with a later axis
                for (e0,e1,dirv) in((0,1,-v),(1,2,u),(2,3,v),(3,0,-u)):
                    ax2=int(np.argmax(np.abs(dirv)))
                    if ax2<ax: continue
                    nm2='-+'[int(dirv[ax2]>0)]+'xyz'[ax2]
                    if nm2 in sk: continue
                    a,b2=P[e0],P[e1]; dd=R@(dirv-n)*b; N2=R@dirv; o1=np.array(q[e0]),np.array(q[e1]); od=np.array([dirv@u,dirv@v])*b
                    t=[o1[0],o1[0]+od,o1[1]+od,o1[1]]; pp=[a,a+dd,b2+dd,b2]; nn=[Nn,N2,N2,Nn]
                    s.add(ch,[[pp[0],pp[1],pp[2]],[pp[0],pp[2],pp[3]]],[[nn[0],nn[1],nn[2]],[nn[0],nn[2],nn[3]]],[[t[0],t[1],t[2]],[t[0],t[2],t[3]]])
                if ax==0 and not sk:
                    for i in range(4):   # corner triangles, sharing the chamfers' own corners
                        du=[-u,u,u,-u][i]; dv=[-v,-v,v,v][i]; a=P[i]; t=np.array(q[i]); I=[(a,Nn,t),(a+R@(dv-n)*b,R@dv,t+np.array([dv@u,dv@v])*b),(a+R@(du-n)*b,R@du,t+np.array([du@u,du@v])*b)]
                        if np.dot(np.cross(I[1][0]-a,I[2][0]-a),R@(n+du+dv))<0: I=[I[0],I[2],I[1]]
                        s.add(ch,[[x[0] for x in I]],[[x[1] for x in I]],[[x[2] for x in I]])
    def beam(s,mat,a,b,w,d,bev=0,roll=None,**k):
        """square timber or bar from a to b, w across, d deep"""
        a,b=V(*a),V(*b); z=nrm(b-a); r=V(*roll) if roll is not None else (UP if abs(z[2])<.95 else V(0,1,0)); x=nrm(np.cross(r,z)); y=np.cross(z,x)
        s.box(mat,(a+b)/2,(w,d,np.linalg.norm(b-a)),rot=np.stack([x,y,z],1),bev=bev,**k)
    def tube(s,mat,pts,r,seg=8,key=None,cap=False,nv=3,dens=1,closed=False,lodseg=(1,.75,.5,.375),**o):
        """round bar through pts, radius r (number or list)"""
        P=np.asarray(pts,float); r=np.broadcast_to(np.asarray(r,float),(len(P),)); L=np.r_[0,np.cumsum(np.linalg.norm(np.diff(P,axis=0),axis=1))]
        seg=max(3,round(seg*lodseg[s.lod]))
        if s.lod>=2 and len(P)>3 and not closed: ix=np.unique(np.linspace(0,len(P)-1,3 if s.lod==2 else 2).round().astype(int)); P,r,L=P[ix],r[ix],L[ix]
        W=2*math.pi*max(r); k=key or '%s_t%d_%d_%d'%(mat,round(max(r)*1000),round(L[-1]*20),zlib.crc32(repr(np.round(P[0]@[1,3.3,7.7],2)).encode())%nv)
        ch=s.A(k,W,L[-1],mat,dens=dens,**o); T=np.gradient(P,axis=0); T/=np.linalg.norm(T,axis=1)[:,None]+1e-9
        ref=UP if abs(T[0]@UP)<.9 else V(0,1,0); X=nrm(np.cross(ref,T[0])); ring=[]
        a=np.linspace(0,2*math.pi,seg+1)
        for i in range(len(P)):
            X=nrm(X-T[i]*(X@T[i])); Y=np.cross(T[i],X); ring.append((np.cos(a)[:,None]*X+np.sin(a)[:,None]*Y))
        ring=np.array(ring); Q=P[:,None]+ring*r[:,None,None]; dr=np.gradient(r,np.maximum(L,1e-9)) if len(P)>1 and L[-1]>0 else r*0
        N=ring-T[:,None]*np.clip(dr,-3,3)[:,None,None]; U=np.stack(np.broadcast_arrays((a/(2*math.pi)*ch.w)[None],(L/L[-1]*ch.h)[:,None]),-1)
        i,j=np.meshgrid(np.arange(len(P)-1),np.arange(seg),indexing='ij'); i,j=i.ravel(),j.ravel(); I=[(i,j),(i,j+1),(i+1,j+1),(i+1,j)]
        for tri in((0,1,2),(0,2,3)): s.add(ch,np.stack([Q[I[t]] for t in tri],1),np.stack([N[I[t]] for t in tri],1),np.stack([U[I[t]] for t in tri],1))
        if cap or s.look=='pieces':
            for e,sgn in((0,-1),(-1,1)):
                if r[e]<.004: continue
                c2=s.A(k+'cap',2*r[e],2*r[e],mat,dens=dens,**o); f=[Q[e][m] for m in range(seg)][::sgn]; t=[(r[e]+r[e]*math.cos(a[m]),r[e]+r[e]*math.sin(a[m])) for m in range(seg)][::sgn]
                for m in range(1,seg-1): s.add(c2,[[f[0],f[m],f[m+1]]],T[e]*sgn,[[t[0],t[m],t[m+1]]])
    def lathe(s,mat,c,prof,seg=12,axis=(0,0,1),**k):
        """prof: list of (radius, height) from bottom to top"""
        p=np.array(prof,float); s.tube(mat,V(*c)+p[:,1:2]*V(*axis),p[:,0],seg,**k)
    def grid(s,ch,Q,flip=False,double=False):
        """a sheet of points Q (m,n,3), n along u, m along v (up)"""
        m,n=Q.shape[:2]; du=np.gradient(Q,axis=1); dv=np.gradient(Q,axis=0); N=np.cross(du,dv); N/=np.linalg.norm(N,axis=-1,keepdims=True)+1e-9
        U=np.stack(np.meshgrid(np.linspace(0,ch.w,n),np.linspace(0,ch.h,m)),-1); i,j=np.meshgrid(np.arange(m-1),np.arange(n-1),indexing='ij'); i,j=i.ravel(),j.ravel(); I=[(i,j),(i,j+1),(i+1,j+1),(i+1,j)]
        for tri in((0,1,2),(0,2,3)):
            s.add(ch,np.stack([Q[I[t]] for t in tri],1),np.stack([N[I[t]] for t in tri],1),np.stack([U[I[t]] for t in tri],1))
            if double: s.add(ch,np.stack([Q[I[t]] for t in tri[::-1]],1),-np.stack([N[I[t]] for t in tri[::-1]],1),np.stack([U[I[t]] for t in tri[::-1]],1))
    def panel(s,key,o,u,v,poly,t,mat,back='plaster',rim=None,wh=None,holes=None,fardens=.42,backdens=.35,far=True,uo=0,vo=0,cut=None,front=True,rimd=1.,**op):
        """a thick flat sheet: o bottom-left of its front, u right, v up (unit vectors), poly in (u,v) metres.
        holes: openings, left as holes near and drawn as pictures far. cut: function that keeps or removes ground."""
        o,u,v=V(*o),nrm(u),nrm(v); n=np.cross(u,v); b=poly.bounds; W,H=wh or (b[2],b[3])
        fr=s.A(key+'F',W,H,mat,uo=uo,vo=vo,**op) if front else None
        fc=s.A(key+'far',W,H,'far',dens=fardens,plane=(s.T[:3,:3]@o+s.T[:3,3],s.T[:3,:3]@u,s.T[:3,:3]@v)) if far else fr
        if fc is not fr and fc.first is None and (s.farall or s.look=='final' and s.real is None): fc.first=(s.real or s.look,0)
        bk=s.A(key+'B',W,H,back,dens=backdens) if back else None
        rm=s.A('rim_%s_%d'%(rim or mat,round(t*100)),1.,t,rim or mat,dens=.8)
        g=poly
        if holes is not None and not(s.lod==3 or s.lod==2 and s.look not in('s1','s2')): g=g.difference(holes)
        if cut is not None: g=cut(g,s.T[:3,:3]@o+s.T[:3,3],s.T[:3,:3]@u,s.T[:3,:3]@v)
        parts=[(None,g)]
        if s.cells is not None and s.cur is None: parts=s.cells.split(g,o,u,v,s.lod,s.T)
        for cell,gg in parts:
            if s.lod==1: gg=gg.simplify(.02)
            if s.lod>=2: gg=gg.simplify(.09 if s.lod==2 else .16)
            for q in polys(gg):
                q=sg.polygon.orient(q); R=[np.array(q.exterior.coords)[:-1]]+[np.array(i.coords)[:-1] for i in q.interiors]
                pt=np.concatenate(R); ix=earcut.triangulate_float64(pt,np.cumsum([len(r) for r in R]).astype(np.uint32)).reshape(-1,3).astype(int)
                e=pt[ix]; ar=(e[:,1,0]-e[:,0,0])*(e[:,2,1]-e[:,0,1])-(e[:,1,1]-e[:,0,1])*(e[:,2,0]-e[:,0,0]); ix[ar<0]=ix[ar<0][:,::-1]
                X=lambda p,d=0:o+p[...,0:1]*u+p[...,1:2]*v-n*d
                c=fc if s.lod>=2 else fr
                if c is not None: s.add(c,X(pt)[ix],n,pt[ix],cell)
                if bk is not None and (s.lod<3 or s.look!='final'): 
                    q2=pt.copy(); q2[:,0]=W-q2[:,0]; s.add(bk,X(pt,t)[ix[:,::-1]],-n,q2[ix[:,::-1]],cell)
                if t>0 and (s.lod<3 or s.look!='final'):
                    for r in R:
                        for a,b_ in zip(r,np.roll(r,-1,0)):
                            l=np.linalg.norm(b_-a)
                            if l<1e-5: continue
                            if s.lod==3 and s.look!='pieces' and ((b_-a)[1]*u-(b_-a)[0]*v)[2]<.5*l: continue
                            m=max(1,math.ceil(l-1e-6)); st=(b_-a)/m; off=(zlib.crc32(repr(np.round(a,2)).encode())%50)/100*(1-l/m) if m==1 else 0
                            for i in range(m):
                                p0,p1=a+st*i,a+st*(i+1); nn=st[1]*u-st[0]*v; A0,A1,B0,B1=X(p0),X(p1),X(p0,t),X(p1,t); w=min(1,l/m)
                                s.add(rm,[[A0,B0,B1],[A0,B1,A1]],nn,[[(off,t),(off,0),(off+w,0)],[(off,t),(off+w,0),(off+w,t)]],cell)
    _B=None
    def bone(s,name,c,scale,R=None,length=None,nv=2,dens=None,mat='bonemesh',minl=0):
        """skull (faces -Y) or femur (along Z). scale: metres per unit. length stretches a femur's shaft."""
        if Look._B is None: Look._B=dict(np.load(HERE+'/bones.npz'))
        B=Look._B; l=min(s.lod+minl,3 if minl>1 else 2); p=B[f'{name}_v{l}'].copy(); f=B[f'{name}_f{l}']; n=B[f'{name}_n{l}']; ex,ez=B[name+'_ext']
        q=p.copy(); 
        if length is not None:
            half=length/scale/2; d=half-3.; z=p[:,2]; p[:,2]=np.where(np.abs(z)<2,z/2*(2+d),z+np.sign(z)*d)
        fn=np.cross(q[f[:,1]]-q[f[:,0]],q[f[:,2]]-q[f[:,0]])
        k=int(zlib.crc32(repr(np.round(np.asarray(c)@[1,3.3,7.7],2)).encode())%nv); d=dens or(1.0 if name=='skull' else .6); dd=.2 if name=='skull' else .11
        R=np.eye(3) if R is None else np.asarray(R); P=(p*scale)@R.T+V(*c); N=n@R.T
        for sd,m in((1,fn[:,1]<0),(-1,fn[:,1]>=0)):
            if not m.any(): continue
            ch=s.A('%s_%s%d%d'%(mat,name,k,sd),2*ex*dd,2*ez*dd,mat,img=(name,(1-sd)//2),dens=d*(1 if sd==1 else .6)); t=f[m]
            uv=np.stack([(q[:,0]*sd+ex)*dd,(q[:,2]+ez)*dd],-1); s.add(ch,P[t],N[t],np.clip(uv[t],0,[ch.w,ch.h]))
    def skull(s,c,r,face=(0,-1,0),tilt=0,**k):
        f=nrm(face); x=nrm(np.cross(f*-1,UP)) if abs(f[2])<.95 else V(1,0,0); y=-f; z=np.cross(x,y); R=np.stack([x,y,z],1); a=tilt; R=R@np.array([[math.cos(a),0,math.sin(a)],[0,1,0],[-math.sin(a),0,math.cos(a)]]); s.bone('skull',c,r/.8,R,**k)
    def femur(s,a,b,r,**k):
        """long bone from a to b, shaft radius r"""
        a,b=V(*a),V(*b); z=nrm(b-a); L=np.linalg.norm(b-a)
        if s.lod>=2: return s.tube('bone',[a,b],r*1.25,4,key='bone_far',dens=.3,cap=s.capfar)
        x=nrm(np.cross(UP if abs(z[2])<.95 else V(0,1,0),z)); s.bone('femur',(a+b)/2,r/.27,np.stack([x,np.cross(z,x),z],1),length=L,**k)
def polys(g):
    if g.is_empty: return []
    if g.geom_type=='Polygon': return [g] if g.area>2e-4 else []
    return [q for x in getattr(g,'geoms',[]) for q in polys(x)]

def _whole(name,ctr):
    f=getattr(Look,name)
    def g(s,mat,*a,**k):
        if s.cells is None or s.cur is not None: return f(s,mat,*a,**k)
        with s.whole(ctr(a)): return f(s,mat,*a,**k)
    setattr(Look,name,g)
_whole('box',lambda a:a[0]); _whole('tube',lambda a:np.mean(np.asarray(a[0],float),0)); _whole('bone',lambda a:a[0]); _whole('grid',lambda a:a[0].reshape(-1,3).mean(0))
# ------------------------------------------------------------------ breaking things
def blocks(g,o,u,v,keep,bw=.25,bh=.142):
    """cut a sheet along brick joints: keep(world points (n,3), uv (n,2)) -> bool per block"""
    if g.is_empty: return g
    b=g.bounds; o2=int(math.floor(b[1]/bh)); L=[];C=[]
    for r in range(o2,int(math.ceil(b[3]/bh))+1):
        off=(r%2)*bw/2
        for c in range(int(math.floor((b[0]-off)/bw)),int(math.ceil(b[2]/bw))+1): L.append((c*bw+off,r*bh)); C.append((c*bw+off+bw/2,r*bh+bh/2))
    L,C=np.array(L),np.array(C); W=o+C[:,:1]*u+C[:,1:]*v; k=keep(W,C); k=np.asarray(k)
    if k.dtype==bool:
        if k.all(): return g
        if (~k).sum()==0: return g
        return g.difference(unary_union(shapely.box(L[~k,0]-1e-6,L[~k,1]-1e-6,L[~k,0]+bw+1e-6,L[~k,1]+bh+1e-6)))
    return [(int(i),g.intersection(unary_union(shapely.box(L[k==i,0]-1e-6,L[k==i,1]-1e-6,L[k==i,0]+bw+1e-6,L[k==i,1]+bh+1e-6)))) for i in np.unique(k)]
def noise3(p,f=2.,seed=0):
    r=np.random.default_rng(seed); s=0
    for k in range(6): d=nrm(r.normal(size=3))*f*(1+k*.6); s=s+np.sin(p@d*2.6+r.uniform(0,6.3))/(1+k*.5)
    return s/2.6
def hole_cut(holes,bw=.25,bh=.142):
    """holes: list of (centre, radius). returns a cut function for panels"""
    def f(g,o,u,v):
        def keep(W,C):
            k=np.ones(len(W),bool)
            for i,(c,r) in enumerate(holes): k&=np.linalg.norm((W-V(*c)),axis=1)>r*(1+.28*noise3(W,1.6,i+3))
            return k
        return blocks(g,o,u,v,keep,bw,bh)
    return f
def height_cut(z,amp=.25,seed=1,bw=.25,bh=.142):
    return lambda g,o,u,v:blocks(g,o,u,v,lambda W,C:W[:,2]<z+amp*noise3(W*[1,1,0],1.1,seed),bw,bh)
class Cells:
    def __init__(s,seeds): s.s=np.array(seeds,float)
    def of(s,p): return int(np.argmin(np.linalg.norm(s.s-p,axis=1)))
    def split(s,g,o,u,v,lod,T):
        big=lod>0
        def keep(W,C):
            W=W@T[:3,:3].T+T[:3,3]; W=W+.18*np.stack([noise3(W,1.3,i) for i in(7,8,9)],1); return np.argmin(np.linalg.norm(W[:,None]-s.s[None],axis=2),1)
        r=blocks(g,o,u,v,keep,.5 if big else .3,.284 if big else .213); return r if isinstance(r,list) else [(0,g)]

# ------------------------------------------------------------------ baking
_n={}
def noise_tile(beta,seed,n=1024):
    if (beta,seed) not in _n:
        r=np.random.default_rng(seed); f=np.fft.fftfreq(n)[:,None]; g=np.fft.rfftfreq(n)[None]; k=np.hypot(f,g); k[0,0]=1; a=np.fft.rfft2(r.normal(size=(n,n)))/k**beta; a[0,0]=0; a=np.fft.irfft2(a,s=(n,n)); _n[beta,seed]=(a/a.std()).astype(np.float32)
    return _n[beta,seed]
def samp(im,x,y):
    return cv2.remap(im,(x%im.shape[1]).astype(np.float32),(y%im.shape[0]).astype(np.float32),cv2.INTER_LINEAR,borderMode=cv2.BORDER_WRAP)
def fnoise(u,v,f,beta=1.1,seed=0): return samp(noise_tile(beta,seed),u*f*1024/8+seed*37,v*f*1024/8+seed*91)     # f=1: 8 m per repeat
_s={}
def scan(name,scale,dens):
    n=int(np.clip(round(scale*dens),16,2048)); k=(name,n)
    if k not in _s:
        g=lambda c,f:cv2.resize(cv2.imread(f'{SCAN}/{name}_{c}.png',f),(n,n),interpolation=cv2.INTER_AREA)
        a=g('a',1)[...,::-1].astype(np.float32)/255; no=g('n',1)[...,::-1].astype(np.float32)/127.5-1; r=g('r',0).astype(np.float32)/255; h=g('h',0).astype(np.float32)/255; h=(h-h.mean())/(h.std()+1e-4)
        _s[k]=(np.dstack([a,r]),np.dstack([no,h]),a.reshape(-1,3).mean(0))
    return _s[k]
def tile(name,scale,dens,U,V_,rot=False):
    a,n,m=scan(name,scale,dens); k=a.shape[0]/scale
    if rot: x,y=V_*k,U*k
    else: x,y=U*k,-V_*k
    A=samp(a,x,y); N=samp(n,x,y)
    if rot: N=np.dstack([-N[...,1],-N[...,0],N[...,2],N[...,3]]) if False else np.dstack([-N[...,1]*1.0,N[...,0]*-1.0,N[...,2],N[...,3]])
    return A[...,:3],A[...,3],N[...,:3],N[...,3],m
def ss(a,b,x): t=np.clip((x-a)/(b-a),0,1); return t*t*(3-2*t)
def hexc(h): return np.array([int(h[i:i+2],16) for i in(1,3,5)],np.float32)/255
# name: scan, metres per repeat, target colour (None keeps the scan), colour spread kept, normal strength, roughness (add), metal, wear colour, dirt strength
MATS=dict(
 brick=('brick',1.0,'#5C3C33',1.0,1.3,.02,0,'#8A5A48',1.),
 brickdark=('brick',1.0,'#4A3632',1.0,1.3,.02,0,'#6A4B40',1.),
 core=('core',1.3,'#8A6450',1.0,1.6,.08,0,None,1.),
 stone=('rock',1.6,'#6B6864',.8,1.1,.03,0,'#8C8984',1.),
 darkstone=('rock',1.6,'#45444A',.8,1.1,0,0,'#6C6B70',1.),
 cobble=('cobble',1.5,'#5C5B5A',1.,1.4,-.05,0,None,1.),
 bone=('bone2',.9,'#A89A7C',.85,.8,.0,0,'#C6B896',1.1),
 bonecap=('bone2',.9,'#A89A7C',.85,.8,.0,0,'#C6B896',1.1),
 plaster=('plaster',1.6,'#6E675B',1.,1.,0,0,None,1.),
 stucco=('plaster',1.6,'#302D2E',1.,1.2,0,0,'#5B5450',.9),
 timber=('timber',1.4,'#4B3B2E',1.2,1.3,.05,0,'#7A634B',1.),
 plank=('timber',1.4,'#77614A',1.2,1.3,.08,0,'#96805F',1.),
 rawwood=('timber',1.4,'#957B5A',1.1,1.1,.1,0,'#B09A78',.8),
 char=('timber',1.4,'#1E1A18',1.2,1.6,.15,0,'#3A332E',.6),
 iron=('iron',.7,'#3A393B',1.,1.,.02,.75,'#77736E',.9),
 brass=('bronze',.8,'#8F6F36',.7,.7,-.05,.9,'#C9A45A',1.),
 copper=('verd',1.7,'#4F8576',.85,1.,.1,.12,'#8A6A4A',.95),
 slate=('rock',1.2,'#3E444B',.7,.9,0,0,'#6B7178',1.),
 paper=('plaster',.8,'#CFC2A0',.4,.4,.1,0,None,.7), wax=('iron',.5,'#7E1C24',.3,.3,-.3,0,None,.4), rope=('wool',.12,'#7D6A4A',1.,1.5,.1,0,None,.8),
 ink=('timber',1.1,'#25304A',1.1,1.2,-.1,0,'#5D5144',.9), earth=('ground',1.3,'#5A4C3A',1.,1.2,0,0,None,.4),
 cloth=('wool',.16,'#A79C86',.8,.9,.1,0,None,.9), team=('wool',.16,'#C9C6C0',.55,.9,.05,0,None,.8), teamwood=('timber',1.1,'#BDB9B2',1.0,1.3,-.05,0,'#7A634B',.9),
 slab=('rock',1.6,'#4E4D52',.8,1.1,.02,0,'#77757A',1.), stain=('timber',1.1,'#25304A',1.1,1.2,-.1,0,'#5D5144',.9),
 crystal=('plaster',.7,'#8CA2B0',.55,.5,-.45,0,'#C4D6DE',.25), crystaldark=('plaster',.7,'#5E7688',.6,.5,-.45,0,'#A9C0CB',.25), chitin=('rock',.5,'#5A2F24',1.,.9,-.45,0,'#8A5A44',.6), chitininner=('plaster',.5,'#7C5A44',1.1,1.1,-.1,0,'#9A7A5C',.8), murk=('plaster',1.6,'#18231D',.25,.35,-.78,0,None,.0), graveearth=('ground',1.0,'#4A4034',1.1,1.5,.03,0,None,.5), crackdark=('rock',1.6,'#0D0B0A',.5,.4,.1,0,None,.2), ossa=('bone2',.9,'#8F8166',.7,.6,.02,0,None,1.2),
 glass=('iron',.7,'#0F1316',.6,.3,-.45,0,None,.6),
)
def shade(ch,k,P,Nw,ao):
    """colour, tangent normal, roughness, metal, team, glow for one chart (padding included)"""
    H,W=ao.shape; pad=S_PAD; pxu=ch.pw/ch.w; pxv=ch.ph/ch.h
    u=(np.arange(W)-pad+.5)/pxu; v=(ch.ph-(np.arange(H)-pad+.5))/pxv; U,V_=np.meshgrid(u.astype(np.float32),v.astype(np.float32)); r=rnd(ch.key); o=ch.o
    mat=ch.mat; team=np.zeros((H,W),np.float32); emi=np.zeros((H,W,3),np.float32); pane=None; d=np.clip((pxu*pxv)**.5,20,1500)
    if mat.startswith('pane'): pane=mat[5:]; mat='glass'
    names=mat.startswith('name'); mat='stone' if names else mat
    img=None
    if mat=='bonemesh': img=o['img']; mat='bone'
    M=MATS[mat]; sc=M[1]; masonry=mat in('brick','brickdark','core')
    uo=o.get('uo',0)+(0 if masonry else r.uniform(0,sc)); vo=o.get('vo',0)+(0 if masonry else r.uniform(0,sc)); rot=o.get('grain')=='u'
    A,R,N,h,m=tile(M[0],sc,d,U+uo,V_+vo,rot); t=hexc(M[2]); lum=A.mean(-1,keepdims=True); ml=m.mean()
    A=t*np.clip(1+(A/m-1)*M[3],.15,2.6) if mat!='copper' else t*(1+(A/m-1)*.75)
    R=np.clip(R+M[5],.12,1); N=N*[M[4],M[4],1]; mt=np.full((H,W),M[6],np.float32)
    wx=P[...,0]+P[...,1]*.7; wz=P[...,2]
    big=fnoise(wx+U*.3,wz+V_*.3,1.,1.3,1); fine=fnoise(U+uo,V_+vo,5.,.9,2); st=samp(noise_tile(.9,3),(wx*1.+ch.seed%97)*150,wz*9.)
    if mat=='copper':   # brown metal shows on worn ribs, pale runs where water sits
        q=ss(.4,1.7,fine+.5*big); A=A*(1-q[...,None]*.6)+hexc('#4A3B2C')*q[...,None]*.6; mt+=q*.45; A=A*(1+.10*st[...,None])
    if o.get('sheet'):   # copper laid in sheets: laps between the standing seams, each sheet its own tone
        bw,rh=o['sheet']; iu=np.floor(U/bw); yv=V_/rh+(iu%2)*.5; iv=np.floor(yv); f=(yv-iv)*rh; rr=np.sin(iu*12.9+iv*78.2+ch.seed%50)*43758.5; rr=rr-np.floor(rr); A=A*(1+(rr-.5)*.34)[...,None]; l=np.exp(-f/.014); A=A*(1-l*.6)[...,None]; N=N+np.dstack([(rr-.5)*.10,-np.exp(-np.abs(f-.01)/.010)*.9,np.zeros((H,W))]); bu=(U/bw)%1; N[...,0]+=np.sin(bu*6.283)*.10
    if o.get('jv'): j=o['jv']; f=(V_/j)%1; f=np.minimum(f,1-f)*j; q=np.exp(-f/.006); A=A*(1-q*.75)[...,None]
    if o.get('joints'):
        j=o['joints']; f=(U/j)%1; f=np.minimum(f,1-f)*j; q=np.exp(-f/.006); A=A*(1-q*.75)[...,None]; N=N+np.dstack([q*np.sign(((U/j)%1)-.5)*.8,np.zeros((H,W,2))]); rr=np.sin(np.floor(U/j)*12.9+1)*43758.5; rr-=np.floor(rr); A=A*(.86+.28*rr)[...,None]
    if mat=='slab':      # dressed blocks in running bond
        bw,rh=.52,.355; yv=V_/rh; iv=np.floor(yv); xu=(U+uo)/bw+(iv%2)*.5; iu=np.floor(xu); fx=(xu-iu)*bw; fy=(yv-iv)*rh; ex=np.minimum(fx,bw-fx); ey=np.minimum(fy,rh-fy); e=np.minimum(ex,ey); rr=np.sin(iu*12.9+iv*78.2+3)*43758.5; rr=rr-np.floor(rr)
        A=A*(.80+.40*rr)[...,None]; q=1-ss(.004,.011,e); A=A*(1-q*.7)[...,None]; w=np.exp(-np.maximum(e-.006,0)/.012); N=N+np.dstack([np.sign(fx-bw/2)*(ex<ey)*w*.7,np.sign(fy-rh/2)*(ey<=ex)*w*.7,np.zeros((H,W))])
    if mat=='ossa':      # thigh bones stacked like firewood, knuckle ends out
        p_,q_=.092,.080; best=np.zeros((H,W),np.float32)-1; col=np.zeros((H,W),np.float32); h1=lambda a,b,c:(lambda z:z-np.floor(z))(np.sin(a*12.9+b*78.2+c+ch.seed%97)*43758.5); xu=U+uo
        for dj in(-1,0,1):
            iv=np.floor(V_/q_)+dj; iu0=np.floor(xu/p_-(iv%2)*.5)
            for di in(-1,0,1):
                iu=iu0+di; cx=(iu+.5+(iv%2)*.5+(h1(iu,iv,1)-.5)*.22)*p_; cy=(iv+.5+(h1(iu,iv,2)-.5)*.22)*q_; t_=(h1(iu,iv,3)-.5)*2.2; R0=.030+.007*h1(iu,iv,4); X=xu-cx; Y=V_-cy; a_=X*np.cos(t_)+Y*np.sin(t_); b_=-X*np.sin(t_)+Y*np.cos(t_)
                hh=np.maximum(*[1-((a_-s_*R0*.62)**2+(b_*.86)**2)/(R0*.92)**2 for s_ in(-1,1)]); hh=np.sqrt(np.clip(hh,0,1))*(.75+.35*h1(iu,iv,5)); hh=np.where(hh>0,hh,-1); w_=hh>best; best=np.where(w_,hh,best); col=np.where(w_,h1(iu,iv,6),col)
        hm=cv2.GaussianBlur(np.clip(best,0,1.2),(0,0),max(.4,d*.0016)); gy,gx=np.gradient(hm); N=N+np.dstack([-gx*d*.018,gy*d*.018,np.zeros((H,W))]); A=A*(.55+.75*ss(.0,.7,hm))[...,None]*(.80+.45*col)[...,None]; dk=(1-ss(.02,.35,hm)); A=A*(1-dk[...,None]*.86)+hexc('#17110C')*dk[...,None]*.86; ao=ao*(1-.45*dk)
    if names:            # carved names: rows of cut strokes with a little old gilding left in them
        rh=.052; m_=.022; iv=np.floor((V_-m_)/rh); fy=((V_-m_)/rh-iv); cw=.021; ic=np.floor(U/cw+iv*.37); fx=U/cw+iv*.37-ic; h1=lambda a,b,c:(lambda z:z-np.floor(z))(np.sin(a*12.9+b*78.2+c+ch.seed%97)*43758.5)
        word=h1(np.floor(ic/6),iv,1)>.12; let=(h1(ic,iv,2)>.14)&word; inn=(U>m_)&(U<ch.w-m_)&(V_>m_)&(V_<ch.h-m_*1.4); k1=np.abs(fx-.25-.2*h1(ic,iv,3))<.13; k2=(np.abs(fy-.30-.4*h1(ic,iv,4))<.09)&(np.abs(fx-.5)<.36); k3=np.abs(fx-.5-(fy-.5)*(h1(ic,iv,5)-.5)*1.6)<.11
        st_=(np.where(h1(ic,iv,6)<.4,k1|k2,np.where(h1(ic,iv,6)<.7,k3|k2,k1|k3)))&let&inn&(np.abs(fy-.5)<.33); q=cv2.GaussianBlur(st_.astype(np.float32),(0,0),max(.5,d*.0012)); gy,gx=np.gradient(q); N=N+np.dstack([gx*1.6,-gy*1.6,np.zeros((H,W))]); gild=q*ss(-.6,.6,fine)
        A=A*(1-q[...,None]*.72)+hexc('#A8854A')*gild[...,None]*.75; mt=mt+gild*.6; R=R-gild*.15
    if o.get('jit'): A=A*(1+r.uniform(-1,1)*o['jit'])
    if pane is not None:
        pw,phh=.085,.115; gu,gv=U/pw,V_/phh; iu,iv=np.floor(gu),np.floor(gv); du=np.minimum(gu%1,1-gu%1)*pw; dv=np.minimum(gv%1,1-gv%1)*phh; lead=1-ss(.004,.009,np.minimum(du,dv)); rr=np.sin(iu*12.9+iv*78.2+ch.seed%100)*43758.5; rr=rr-np.floor(rr); r2=np.sin(iu*39.3+iv*11.1+ch.seed%77)*24634.6; r2=r2-np.floor(r2)
        N=np.dstack([N[...,0]*.3+(rr-.5)*.16,N[...,1]*.3+(r2-.5)*.16,np.ones_like(rr)]); gl=np.array({'amber':(1.,.52,.16),'green':(.36,.80,.55),'dark':(0,0,0)}[pane],np.float32)
        hot=np.exp(-(((U/ch.w-.5)/.42)**2+((V_/ch.h-.32)/.45)**2)); cur=.75+.25*np.sin(U/ch.w*38+np.sin(V_*9)); side=ss(.16,.30,np.abs(U/ch.w-.5)); I=(.20+.80*hot)*(1-.45*side*cur)*(.72+.45*rr)*(1-ss(.93,.97,r2)*.85)
        A=A*(1-lead[...,None])+hexc('#2B2A2A')*lead[...,None]; A=A+gl*.30*I[...,None]*(1-lead[...,None]); emi=gl*(I*(1-lead)*.75)[...,None]; R=np.where(lead>.5,.6,.16+.1*rr)
    if img is not None:
        I=Look._B[img[0]+'_img'][img[1]][...,:4].copy(); q=cv2.resize(I,(ch.pw,ch.ph),interpolation=cv2.INTER_AREA); q=cv2.copyMakeBorder(q,pad,pad,pad,pad,cv2.BORDER_REPLICATE); c=q[...,3]
        N=np.dstack([N[...,0]*.6+q[...,0]/np.maximum(q[...,2],.3),N[...,1]*.6+q[...,1]/np.maximum(q[...,2],.3),np.ones((H,W))]); A=A*(1+.12*r.uniform(-1,1)); dk=ss(.80,.12,c)[...,None]; A=A*(1-dk*.93)+hexc('#1F150E')*dk*.93; ao=ao*np.clip(c*1.25,0,1)
    if ch.mat in('team','teamwood'):
        team=np.ones((H,W),np.float32)*(.97-.12*np.clip(fine*.3+.3,0,1))
        if ch.mat=='teamwood': team*=1-ss(.9,1.6,fine)
    if ch.mat=='cloth' and o.get('stripe'): team=(((U/o['stripe'])%1)<.5).astype(np.float32)*.95
    # worn, rounded edges
    if o.get('edge') and M[7]:
        e=[U,ch.w-U,V_,ch.h-V_]; rd=min(.022,.18*min(ch.w,ch.h)); wob=1+.6*fine
        g=[np.exp(-np.maximum(x,0)/rd*1.6) for x in e]; N=N+np.dstack([(g[1]-g[0])*.75,(g[3]-g[2])*.75,np.zeros((H,W))]); q=(np.maximum.reduce(g)*wob*ss(.25,.7,ao)); q=ss(.55,1.05,q)*.75; A=A*(1-q[...,None])+hexc(M[7])*(.8+.25*lum/ml)*q[...,None]; team=team*(1-ss(.5,.75,q)*(ch.mat=='teamwood'))
        if mat in('iron','brass'): R=R-q*.15
    ds=M[8]*o.get('dirt',1)
    A=A*(1+.09*big*ds)[...,None]
    occ=1-ao; occ=np.clip(occ,0,1)
    g=np.clip(occ**1.3*1.05,0,.85)*ds; A=A*(1-g[...,None])+A*hexc('#4A3C2C')*g[...,None]
    down=ss(-.2,.6,1-np.abs(Nw[...,2]))
    sk=ss(.25,1.8,st+.35*big)*down*.42*ds; A=A*(1-sk[...,None])+A*hexc('#5A5042')*sk[...,None]
    if not o.get('noground'):
        gr=ss(.75,.0,wz-.12*big)*ss(-.05,.02,wz+.4)*.6*ds; mud=hexc('#4E4636')*(.7+.5*lum/ml); A=A*(1-gr[...,None])+mud*gr[...,None]*(1-.0); team=team*(1-gr*.5); R=np.clip(R+gr*.15,0,1)
        gm=ss(.8,1.7,fnoise(wx,wz,2.,1.1,5)+.6*ss(1.3,.1,wz)+.35*occ)*.55*(mat in('brick','brickdark','stone','darkstone','cobble','slate','plaster','core','slab')); A=A*(1-gm[...,None])+hexc('#4B5230')*(.7+.5*lum/ml)*gm[...,None]
    up=ss(.55,.95,Nw[...,2])*ss(-.2,1.4,fine+.5*big)*.35*ds*(mat not in('glass','cobble')); A=A*(1-up[...,None])+hexc('#5B5344')*up[...,None]
    mt=mt*(1-.6*np.clip(g+up,0,1)); R=np.clip(R+.12*up+.10*g,.08,1)
    if o.get('soot') is not None: pass
    if o.get('glow'):    # light held inside: brightest in cracks (embers) or clouded through (crystal)
        g=np.array(o['glow'][:3],np.float32); q=ss(-.4,1.3,fine) if o['glow'][3]=='ember' else (.35+.65*ss(-.8,1.6,big+.5*fine))*.8; emi=emi+g*q[...,None]
    N=N/np.linalg.norm(N,axis=-1,keepdims=True); return np.clip(A,0,1),N,R,np.clip(mt,0,1),team,emi
S_PAD=3
def lookups(L,A):
    P,N,UV,C,G=L.arrays(); x=np.array([c.x for c in A.l]);y=np.array([c.y for c in A.l]);pw=np.array([c.pw for c in A.l]);ph=np.array([c.ph for c in A.l]);w=np.array([c.w for c in A.l]);h=np.array([c.h for c in A.l])
    a=(x[C][:,None]+np.clip(UV[...,0]/w[C][:,None],0,1)*pw[C][:,None])/A.size; b=(y[C][:,None]+(1-np.clip(UV[...,1]/h[C][:,None],0,1))*ph[C][:,None])/A.size
    return P,N,np.stack([a,b],-1),C,G
import numba
@numba.njit(cache=True)
def raster(T,P,N,C,x0,y0,x1,y1,oP,oN,oM):
    H,W=oM.shape
    for i in range(len(T)):
        ax,ay=T[i,0];bx,by=T[i,1];cx,cy=T[i,2]; d=(by-cy)*(ax-cx)+(cx-bx)*(ay-cy)
        if abs(d)<1e-9: continue
        for yy in range(max(0,int(min(ay,by,cy)-.5)),min(H,int(max(ay,by,cy)+1.5))):
            for xx in range(max(0,int(min(ax,bx,cx)-.5)),min(W,int(max(ax,bx,cx)+1.5))):
                a=((by-cy)*(xx+.5-cx)+(cx-bx)*(yy+.5-cy))/d; b=((cy-ay)*(xx+.5-cx)+(ax-cx)*(yy+.5-cy))/d; c=1-a-b
                if a<-.02 or b<-.02 or c<-.02 or oM[yy,xx]: continue
                oM[yy,xx]=1
                for k in range(3): oP[yy,xx,k]=a*P[i,0,k]+b*P[i,1,k]+c*P[i,2,k]; oN[yy,xx,k]=a*N[i,0,k]+b*N[i,1,k]+c*N[i,2,k]
def bake(A,looks,size,out,log=print):
    """looks: {(look,lod): Look}. fills the atlas and writes the PNGs"""
    global S_PAD
    from embreex import rtcore_scene as rs; from embreex.mesh_construction import TriangleMesh
    import concurrent.futures as cf, time; t0=time.time(); k=A.pack(size); S_PAD=A.pad; q=4 if size>=2048 else 2; n=size//q; log('atlas',size,'px, %d px per metre, %d charts'%(k,len(A.l)))
    fP=np.zeros((n,n,3),np.float32);fN=fP.copy();fM=np.zeros((n,n),np.uint8);fA=np.ones((n,n),np.float32); rng=np.random.default_rng(5)
    order=['final','s3','s2','s1','damaged','pieces']; done=set(); scenes={}
    for (lk,lod),L in sorted(looks.items(),key=lambda a:(order.index(a[0][0]) if a[0][0] in order else 9,a[0][1])):
        ids=[c.id for c in A.l if c.first==(lk,lod) and c.mat!='far']
        if not ids: continue
        P,N,T,C,G=lookups(L,A); m=np.isin(C,ids)
        sc=rs.EmbreeScene(); ext=8.; gnd=np.array([[[-ext,-ext,-.002],[ext,-ext,-.002],[ext,ext,-.002]],[[-ext,-ext,-.002],[ext,ext,-.002],[-ext,ext,-.002]]]); TriangleMesh(sc,np.concatenate([P,gnd]).astype(np.float32))
        I=L.insts()[m]; Cm=C[m]; u=np.unique(np.stack([Cm,I],1),axis=0); st=np.r_[0,np.flatnonzero(np.diff(u[:,0]))+1]; rank=np.arange(len(u))-np.repeat(st,np.diff(np.r_[st,len(u)])); cnt=np.repeat(np.diff(np.r_[st,len(u)]),np.diff(np.r_[st,len(u)])); key=u[:,0].astype(np.int64)*10**7+u[:,1]; pos=np.searchsorted(key,Cm.astype(np.int64)*10**7+I); rk=rank[pos]; ct=cnt[pos]
        # quads of one face come as separate instances: charts used once keep them all in pass 0
        acc=np.zeros((n,n),np.float32); num=np.zeros((n,n),np.float32); Tm=(T[m]*n).astype(np.float64); Pm,Nm=P[m],N[m]
        for ps in range(5):
            M=np.zeros((n,n),np.uint8); oP=np.zeros_like(fP); oN=np.zeros_like(fN); sel=np.ones(len(rk),bool) if ps==0 else rk>=ps*np.maximum(1,ct//5)
            if not sel.any(): break
            sel=np.flatnonzero(sel); raster(Tm[sel],Pm[sel],Nm[sel],Cm[sel],0,0,n,n,oP,oN,M)
            if ps==0: fP[M>0]=oP[M>0]; fN[M>0]=oN[M>0]; fM|=M
            yy,xx=np.nonzero(M); p=oP[yy,xx]; nn=oN[yy,xx]; nn/=np.linalg.norm(nn,axis=1)[:,None]+1e-9; K=20 if ps==0 else 10; hit=np.zeros(len(p),np.float32); og=(p+nn*.006).astype(np.float32)
            for _ in range(K):
                d=rng.normal(size=p.shape).astype(np.float32); d/=np.linalg.norm(d,axis=1)[:,None]; d+=nn*1.01; d/=np.linalg.norm(d,axis=1)[:,None]; r=sc.run(og,d.astype(np.float32),query='DISTANCE'); hit+=np.clip(1-r/1.1,0,1)**.7
            acc[yy,xx]+=1-hit/K; num[yy,xx]+=1
        w=num>0; fA[w]=acc[w]/num[w]
    log('occlusion %.0fs'%(time.time()-t0))
    ix=None
    alb=np.zeros((size,size,3),np.uint8);nor=np.full((size,size,3),(128,128,255),np.uint8);orm=np.zeros((size,size,3),np.uint8);orm[...,0]=255;tea=np.zeros((size,size),np.uint8);emi=np.zeros((size,size,3),np.uint8); pad=A.pad
    from scipy import ndimage
    def one(c):
        if c.mat=='far' or c.first is None: return
        x0,y0,x1,y1=c.x//q,c.y//q,-(-(c.x+c.pw)//q),-(-(c.y+c.ph)//q); m=fM[y0:y1,x0:x1]; a,p,nn=fA[y0:y1,x0:x1].copy(),fP[y0:y1,x0:x1],fN[y0:y1,x0:x1]
        if not m.any(): m=np.ones_like(m); 
        elif not m.all(): i=ndimage.distance_transform_edt(m==0,return_distances=False,return_indices=True); a,p,nn=a[i[0],i[1]],p[i[0],i[1]],nn[i[0],i[1]]
        if min(a.shape)>4: a=cv2.GaussianBlur(a,(0,0),.8)
        W,H=c.pw+2*pad,c.ph+2*pad; X=((np.arange(W)-pad+.5+c.x)/q-x0-.5).astype(np.float32); Y=((np.arange(H)-pad+.5+c.y)/q-y0-.5).astype(np.float32); X,Y=np.meshgrid(X,Y); f=lambda z:cv2.remap(np.ascontiguousarray(z),X,Y,cv2.INTER_LINEAR,borderMode=cv2.BORDER_REPLICATE)
        ao=f(a); nn=f(nn); nn=nn/(np.linalg.norm(nn,axis=-1,keepdims=True)+1e-6)
        al,no,ro,mt,te,em=shade(c,k,f(p),nn,ao); s=np.s_[c.y-pad:c.y+c.ph+pad,c.x-pad:c.x+c.pw+pad]
        alb[s]=al*255+.5; nor[s]=np.clip(no*127.5+128,0,255); orm[s]=np.dstack([ao,ro,mt])*255+.5; tea[s]=np.clip(te*255,0,255); emi[s]=np.clip(em,0,1)*255
    with cf.ThreadPoolExecutor(4) as e: list(e.map(one,A.l))
    log('surfaces %.0fs'%(time.time()-t0))
    far=[c for c in A.l if c.mat=='far' and c.first]
    for lk in sorted({c.first[0] for c in far}):
        L=looks[lk,0]; P,N,T,C,G=lookups(L,A); sc=rs.EmbreeScene(); TriangleMesh(sc,P.astype(np.float32)); tx=np.array([1.,0,0])
        E1=P[:,1]-P[:,0];E2=P[:,2]-P[:,0];t1=T[:,1]-T[:,0];t2=T[:,2]-T[:,0]; det=t1[:,0]*t2[:,1]-t1[:,1]*t2[:,0]; det=np.where(np.abs(det)<1e-12,1e-12,det); TT=(E1*t2[:,1:2]-E2*t1[:,1:2])/det[:,None]; TT/=np.linalg.norm(TT,axis=1)[:,None]+1e-9
        for c in [c for c in far if c.first[0]==lk]:
            o,u,v=c.o['plane']; nn=np.cross(u,v); W,H=c.pw+2*pad,c.ph+2*pad; us=(np.arange(W)-pad+.5)/c.pw*c.w; vs=(1-(np.arange(H)-pad+.5)/c.ph)*c.h; U,Vv=np.meshgrid(np.clip(us,.004,c.w-.004),np.clip(vs,.004,c.h-.004)); O=(o+U[...,None]*u+Vv[...,None]*v).reshape(-1,3)
            r=sc.run((O+nn*.34).astype(np.float32),np.tile(-nn,(len(O),1)).astype(np.float32),output=1); pid=r['primID']; ok=(pid>=0)&(r['tfar']<.75); pid=np.where(ok,pid,0); b1,b2=r['u'],r['v']; b0=1-b1-b2
            t=T[pid,0]*b0[:,None]+T[pid,1]*b1[:,None]+T[pid,2]*b2[:,None]; ix=np.clip((t*size).astype(int),0,size-1); y,x=ix[:,1],ix[:,0]; no=nor[y,x]/127.5-1; Nw=N[pid,0]*b0[:,None]+N[pid,1]*b1[:,None]+N[pid,2]*b2[:,None]; Tw=TT[pid]; Bw=np.cross(Nw,Tw); w=no[:,:1]*Tw+no[:,1:2]*Bw+no[:,2:]*Nw; w=np.stack([w@u,w@v,np.maximum(w@nn,.2)],1); w/=np.linalg.norm(w,axis=1)[:,None]
            s=np.s_[c.y-pad:c.y+c.ph+pad,c.x-pad:c.x+c.pw+pad]; sh=(H,W)
            f=lambda im,bg:np.where(ok[:,None],im[y,x].reshape(len(y),-1),bg).reshape(H,W,-1)
            al=f(alb,(60,58,55)); 
            alb[s]=al; nor[s]=np.clip(np.where(ok[:,None],w,(0,0,1)).reshape(H,W,3)*127.5+128,0,255); orm[s]=f(orm,(255,200,0)); tea[s]=f(tea,(0,))[...,0]; emi[s]=f(emi,(0,0,0))
    os.makedirs(out,exist_ok=True); [os.remove(f'{out}/{f}') for f in os.listdir(out) if f.endswith('.glb')]; w=lambda f,im:cv2.imwrite(f'{out}/{f}.png',im if im.ndim==2 else im[...,::-1],[cv2.IMWRITE_PNG_COMPRESSION,5])
    with cf.ThreadPoolExecutor(5) as e: list(e.map(lambda a:w(*a),[('albedo',alb),('normal',nor),('orm',orm),('team',tea)]+([('emissive',emi)] if emi.any() else [])))
    A.emissive=bool(emi.any()); log('done %.0fs'%(time.time()-t0))
def glb(L,A,path,name,only=None):
    P,N,T,C,G=lookups(L,A)
    if only is not None: m=G==only; P,N,T,G=P[m],N[m],T[m],G[m]*0
    E1=P[:,1]-P[:,0];E2=P[:,2]-P[:,0]; ar=np.linalg.norm(np.cross(E1,E2),axis=1); k=ar>1e-9; P,N,T,G,E1,E2=P[k],N[k],T[k],G[k],E1[k],E2[k]
    t1=T[:,1]-T[:,0];t2=T[:,2]-T[:,0]; det=t1[:,0]*t2[:,1]-t1[:,1]*t2[:,0]; det=np.where(np.abs(det)<1e-14,1e-14,det); Tg=(E1*t2[:,1:2]-E2*t1[:,1:2])/det[:,None]
    Tg=np.repeat(Tg[:,None],3,1); Tg=Tg-N*(Tg*N).sum(-1,keepdims=True); l=np.linalg.norm(Tg,axis=-1,keepdims=True); alt=np.cross(N,[.3,.5,.81]); Tg=np.where(l>1e-9,Tg/np.maximum(l,1e-12),alt/np.linalg.norm(alt,axis=-1,keepdims=True))
    ax=lambda a:np.stack([a[...,0],a[...,2],-a[...,1]],-1); buf=b'';views=[];acc=[];meshes=[];nodes=[]
    def put(a,ty,ct,tgt,mm=False):
        nonlocal buf
        while len(buf)%4: buf+=b'\0'
        views.append(dict(buffer=0,byteOffset=len(buf),byteLength=a.nbytes,target=tgt)); buf+=a.tobytes(); d=dict(bufferView=len(views)-1,componentType=ct,count=len(a),type=ty)
        if mm: d['min']=a.min(0).tolist(); d['max']=a.max(0).tolist()
        acc.append(d); return len(acc)-1
    gs=np.unique(G); multi=False
    for g in gs:
        m=G==g; p=P[m].reshape(-1,3); c=(p.min(0)+p.max(0))/2 if multi else np.zeros(3); D=np.concatenate([ax(p-c),ax(N[m].reshape(-1,3)),ax(Tg[m].reshape(-1,3)),T[m].reshape(-1,2)],1).astype(np.float32)
        _,ii,inv=np.unique(np.round(D,5),axis=0,return_index=True,return_inverse=True); D=D[ii]; ix=inv.reshape(-1).astype(np.uint32)
        at=dict(POSITION=put(D[:,:3],'VEC3',5126,34962,True),NORMAL=put(D[:,3:6],'VEC3',5126,34962),TANGENT=put(np.c_[D[:,6:9],np.ones(len(D),np.float32)].astype(np.float32),'VEC4',5126,34962),TEXCOORD_0=put(D[:,9:11],'VEC2',5126,34962)); i=put(ix,'SCALAR',5125,34963)
        meshes.append(dict(name=name,primitives=[dict(attributes=at,indices=i,material=0)])); nd=dict(mesh=len(meshes)-1,name=f'{name}_piece{int(g):02d}' if multi else name)
        if multi: nd['translation']=ax(c).tolist()
        nodes.append(nd)
    im=['albedo','normal','orm','team']+(['emissive'] if A.emissive else []); mt=dict(name=name,pbrMetallicRoughness=dict(baseColorTexture=dict(index=0),metallicRoughnessTexture=dict(index=2)),normalTexture=dict(index=1),occlusionTexture=dict(index=2),extras=dict(team='team.png'))
    if A.emissive: mt.update(emissiveTexture=dict(index=4),emissiveFactor=[1,1,1])
    j=json.dumps(dict(asset=dict(version='2.0',generator='grubcraft concord kit'),scene=0,scenes=[dict(nodes=list(range(len(nodes))))],nodes=nodes,meshes=meshes,accessors=acc,bufferViews=views,buffers=[dict(byteLength=len(buf))],materials=[mt],textures=[dict(source=i) for i in range(len(im))],images=[dict(uri=i+'.png') for i in im])).encode()
    j+=b' '*(-len(j)%4); buf+=b'\0'*(-len(buf)%4); open(path,'wb').write(struct.pack('<4sII',b'glTF',2,28+len(j)+len(buf))+struct.pack('<I4s',len(j),b'JSON')+j+struct.pack('<I4s',len(buf),b'BIN\0')+buf); return int(len(P))
def build(slug,fn,looks=('final','s1','s2','s3','damaged','pieces'),size=4096,seeds=None,out=None,foot=None,name=None,lods=4,faction='concord'):
    """fn(L) draws the building into L, reading L.look and L.lod"""
    import sys
    out=out or (sys.argv[1] if len(sys.argv)>1 else '/home/user/out')+'/'+slug; A=Atlas(); LL={}
    for lk in looks:
        for l in range(lods):
            L=Look(A,lk,l,Cells(seeds) if lk=='pieces' else None); fn(L); LL[lk,l]=L
    bake(A,LL,size,out); f={}; piv=[]
    pre={'final':'','s1':'_stage1','s2':'_stage2','s3':'_stage3','damaged':'_damaged','pieces':'_pieces'}
    for (lk,l),L in LL.items():
        if lk=='pieces':
            G=L.arrays()[4]; P0=LL[lk,0].arrays(); ids=sorted(set(P0[4]))
            for i,g in enumerate(ids,1):
                if l==0: q=P0[0][P0[4]==g].reshape(-1,3); piv.append([round(float(v),3) for v in((q[:,0].min()+q[:,0].max())/2,(q[:,2].min()+q[:,2].max())/2,-(q[:,1].min()+q[:,1].max())/2)])
                gg=g if (G==g).any() else None
                f.setdefault('piece%d'%i,[]).append(glb(L if gg is not None else LL[lk,l-1],A,f'{out}/{slug}_piece{i}_lod{l}.glb',f'{slug}_piece{i}',only=g))
            continue
        f.setdefault(lk,[]).append(glb(L,A,f'{out}/{slug}{pre.get(lk,"_"+lk)}_lod{l}.glb',slug+pre.get(lk,'_'+lk)))
    P=LL[looks[0],0].arrays()[0].reshape(-1,3); fa=dict(name=name or slug,faction=faction,footprint=foot,bounds=[P.min(0).round(3).tolist(),P.max(0).round(3).tolist()],triangles=f,piece_centres=piv,texture=size,px_per_m=round(A.k)); json.dump(fa,open(out+'/facts.json','w'),indent=1); print(fa); return LL
