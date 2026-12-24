"""Grave Bank and Burial Ditch, tile by tile, to plans/bank-and-channel-layout.md: at every open side the cross-section
is exact and bare of bumps, so any two tiles meet. Working axes: the game's -z is +y here, its +x is +x.
    python earthworks.py grave-bank | burial-ditch"""
import sys
from parts2 import *
BANK=dict(D=[(0,.09,.18,.25,.32,.39,.46,.52,.58),(0,.18,.31,.45,.58),(0,.18,.58),(0,.18,.58)],P=((0,.5),(.18,.5),(.58,0),(9,0)),base=-.15,mats=((0,.58,'graveearth'),),foot=.58)
DITCH=dict(D=[(0,.12,.24,.29,.34,.39,.44,.48,.52,.56,.60),(0,.24,.34,.44,.52,.60),(0,.24,.44,.52,.60),(0,.24,.44,.52,.60)],P=((0,-.5),(.24,-.5),(.44,0),(.52,.05),(.60,0),(9,0)),base=-.60,mats=((0,.24,'graveearth'),(.24,.44,'ossa'),(.44,.60,'graveearth')),foot=.60)
OPEN=dict(straight='NS',corner='SE',tee='NSE',cross='NSEW',end='N',lone='',side='NSE',middle='NSEW'); OPEN.update({'side-end':'NE','side-end-b':'NW','middle-end':'NEW'})
WIDE=('side-end','side-end-b','middle-end')
def sst(a,b,x): t=np.clip((x-a)/(b-a),0,1); return t*t*(3-2*t)
def nz(x,y,f,s): return noise3(np.stack([x*1.,y*1.,x*0],-1),f,s)
class Tile:
    """the ground of one tile: a height for every x,y"""
    def __init__(s,K,shape,scale=1.,wear=None,rough=.02,seed=1): s.K,s.shape,s.scale,s.wear,s.rough,s.seed=K,shape,scale,wear,rough,seed
    def d(s,x,y):
        k=s.shape
        if k=='straight': return np.abs(x)
        if k=='corner': return np.abs(np.hypot(x-.5,y+.5)-.5)
        if k=='side': return np.maximum(-x,0)
        if k=='middle': return np.abs(x)*0
        if k in WIDE: e={'side-end':np.maximum(-x,0),'side-end-b':np.maximum(x,0),'middle-end':x*0}[k]; return np.hypot(e,np.minimum(y,0))
        if k=='tee': return np.where(x<0,np.abs(x),np.minimum(np.abs(x),np.abs(y)))
        if k=='cross': return np.minimum(np.abs(x),np.abs(y))
        if k=='end': return np.where(y>0,np.abs(x),np.hypot(x,y))
        return np.hypot(x,y)
    def h(s,x,y):
        x,y=np.asarray(x,float),np.asarray(y,float); d=s.d(x,y); p=np.array(s.K['P']); h=np.interp(d,p[:,0],p[:,1])*s.scale
        e=sst(0,.16,.5-np.maximum(np.abs(x),np.abs(y)))*sst(0,.08,s.K['foot']-d)
        if s.wear: h=s.wear(x,y,h,e)
        return h+s.rough*nz(x,y,5.,s.seed)*e
    def n(s,x,y,e=.022):
        g=np.stack([-(s.h(x+e,y)-s.h(x-e,y))/(2*e),-(s.h(x,y+e)-s.h(x,y-e))/(2*e),np.ones_like(np.asarray(x,float))],-1); return g/np.linalg.norm(g,axis=-1,keepdims=True)
def sheet_(L,key,mat,X,Y,UV,T=None,z=None):
    """grid of points draped on the tile"""
    lo=UV.reshape(-1,2).min(0); UV=UV-lo; w,h=np.maximum(UV.reshape(-1,2).max(0),.02); ch=L.A(key,w,h,mat,noground=1); Z=T.h(X,Y) if z is None else np.full(X.shape,z); Q=np.stack([X,Y,Z],-1); N=T.n(X,Y) if z is None else np.broadcast_to(V(0,0,1),Q.shape)
    m,n=X.shape; i,j=[a.ravel() for a in np.meshgrid(np.arange(m-1),np.arange(n-1),indexing='ij')]; I=[(i,j),(i,j+1),(i+1,j+1),(i+1,j)]
    for t in((0,1,2),(0,2,3)):
        P=np.stack([Q[I[k]] for k in t],1); c=np.cross(P[:,1]-P[:,0],P[:,2]-P[:,0]); ok=np.linalg.norm(c,axis=1)>1e-6; t2=np.where((c[:,2]<0)[:,None],np.array([0,2,1]),np.array([0,1,2])); r=np.arange(len(P))[:,None]
        L.add(ch,P[r,t2][ok],np.stack([N[I[k]] for k in t],1)[r,t2][ok],np.stack([UV[I[k]] for k in t],1)[r,t2][ok])
def arclen(K,d):
    q=np.linspace(0,.62,400); p=np.array(K['P']); h=np.interp(q,p[:,0],p[:,1]); return np.interp(d,q,np.r_[0,np.cumsum(np.hypot(np.diff(q),np.diff(h)))])
def parts_(shape):
    if shape=='straight': return [('strip',1,-.5,.5),('strip',-1,-.5,.5)]
    if shape=='corner': return [('bend',)]
    if shape=='side': return [('strip',-1,-.5,.5),('flat',0,.5,-.5)]
    if shape=='middle': return [('flat',-.5,.5,-.5)]
    if shape=='side-end': return [('strip',-1,0,.5),('flat',0,.5,0),('cap',PI,1.5*PI),('across',0,.5)]
    if shape=='side-end-b': return [('strip',1,0,.5),('flat',-.5,0,0),('cap',1.5*PI,2*PI),('across',-.5,0)]
    if shape=='middle-end': return [('flat',-.5,.5,0),('across',-.5,.5)]
    if shape=='tee': return [('strip',-1,-.5,.5),('mitre',1,1),('mitre',1,-1)]
    if shape=='cross': return [('mitre',a,b) for a in(1,-1) for b in(1,-1)]
    if shape=='end': return [('strip',1,0,.5),('strip',-1,0,.5),('cap',PI,2*PI)]
    return [('cap',0,PI),('cap',PI,2*PI)]
def ground(L,T,key,rng,mat,z=None):
    """drape one band of distance from the middle line"""
    a0,a1=rng; D=np.array(sorted({a0,a1}|{d for d in T.K['D'][L.lod] if a0<d<a1})); m={0:10,1:5,2:2,3:1}[L.lod]
    if z is not None: D=np.array([a0,a1]); m=min(m,4)
    for i,p in enumerate(parts_(T.shape)):
        k='%s_%d'%(key,i)
        if p[0]=='flat':
            if a0==0: x,y=np.meshgrid(np.linspace(p[1],p[2],max(1,round((m if m<9 else 6)*(p[2]-p[1])))+1),np.linspace(p[3],.5,max(1,round(m*(.5-p[3])))+1),indexing='ij'); sheet_(L,k,mat if z is not None else 'graveearth',x,y,np.stack([y,x],-1),T,z)
        elif p[0]=='across': d,x=np.meshgrid(D,np.linspace(p[1],p[2],max(1,round(m*(p[2]-p[1])))+1),indexing='ij'); sheet_(L,k,mat,x,-d,np.stack([x,arclen(T.K,d)],-1),T,z)
        elif p[0]=='strip': d,y=np.meshgrid(D,np.linspace(p[2],p[3],max(1,round(m*(p[3]-p[2])))+1),indexing='ij'); sheet_(L,k,mat,p[1]*d,y,np.stack([y,arclen(T.K,d)],-1),T,z)
        elif p[0]=='mitre':
            D2=np.unique(np.minimum(D,.5))
            if len(D2)<2: continue
            for sw in(0,1):
                d,t=np.meshgrid(D2,np.linspace(0,1,max(1,m//2)+1),indexing='ij'); l=d+(.5-d)*t; X,Y=(d,l) if not sw else (l,d); sheet_(L,k+'ab'[sw],mat,p[1]*X,p[2]*Y,np.stack([l,arclen(T.K,d)],-1),T,z)
        elif p[0]=='cap':
            n={0:12,1:8,2:5,3:3}[L.lod]; d,a=np.meshgrid(D,np.linspace(p[1],p[2],n+1),indexing='ij'); s=arclen(T.K,d); sheet_(L,k,mat,d*np.cos(a),d*np.sin(a),np.stack([a*(a0+a1)/2,s],-1) if a0>.1 else np.stack([s*np.cos(a),s*np.sin(a)],-1),T,z)
        else:
            n={0:12,1:7,2:4,3:2}[L.lod]
            for sg_ in(1,-1):
                D2=D if sg_>0 else np.unique(np.minimum(D,.5))
                if len(D2)<2: continue
                d,a=np.meshgrid(D2,np.linspace(PI/2,PI,n+1),indexing='ij'); r=.5+sg_*d; sheet_(L,k+'oi'[sg_<0],mat,.5+r*np.cos(a),-.5+r*np.sin(a),np.stack([a*(.5+sg_*(a0+a1)/2),arclen(T.K,d)],-1),T,z)
def wallstrip(L,key,X,Y,Z,base,out):
    """close the soil below a line of ground points"""
    P=np.stack([X,Y,Z],-1); l=np.r_[0,np.cumsum(np.hypot(np.diff(X),np.diff(Y)))]; ch=L.A(key,l[-1],max(Z.max()-base,.02),'graveearth',noground=1,dens=.4)
    for i in range(len(P)-1):
        a,b=P[i],P[i+1]; a0,b0=V(a[0],a[1],base),V(b[0],b[1],base); n=nrm(np.cross(b0-a0,UP)); q=[a0,b0,b,a]; uv=[(l[i],0),(l[i+1],0),(l[i+1],b[2]-base),(l[i],a[2]-base)]
        if n@V(*out((a+b)/2))<0: n=-n; q=q[::-1]; uv=uv[::-1]
        for t in((0,1,2),(0,2,3)):
            if np.linalg.norm(np.cross(q[t[1]]-q[t[0]],q[t[2]]-q[t[0]]))>1e-7: L.add(ch,[[q[k] for k in t]],n,[[uv[k] for k in t]])
def edges(L,T,key='soil'):
    K=T.K; f=K['foot']; D=np.array(K['D'][L.lod]); b=K['base']; op=OPEN[T.shape]; axis={'N':(0,1),'S':(0,-1),'E':(1,0),'W':(-1,0)}
    for o in op:
        ax=axis[o]
        def lim(s):    # how far the section runs to this side along the edge
            if T.shape=='corner': return f if (o=='S' and s<0 or o=='E' and s>0) else .5
            side=('E' if s>0 else 'W') if o in'NS' else ('N' if s>0 else 'S'); return .5 if side in op else f
        S=np.array(sorted({-min(d,lim(-1)) for d in D}|{min(d,lim(1)) for d in D})); X,Y=(S,S*0+.5*ax[1]) if o in'NS' else (S*0+.5*ax[0],S)
        wallstrip(L,'%s_end%d'%(key,len(op)>2),X,Y,T.h(X,Y),b,lambda c:(ax[0],ax[1],0))
    n={0:6,1:3,2:1,3:1}[L.lod]
    for p in parts_(T.shape):
        if p[0]=='strip': y=np.linspace(p[2],p[3],2); wallstrip(L,key+'_side%d'%(10*(p[3]-p[2])),y*0+p[1]*f,y,y*0,b,lambda c:(p[1],0,0))
        elif p[0]=='across': x=np.array([p[1],p[2]]); wallstrip(L,key+'_side%d'%(10*(p[2]-p[1])),x,x*0-f,x*0,b,lambda c:(0,-1,0))
        elif p[0]=='cap': a=np.linspace(p[1],p[2],{0:12,1:8,2:5,3:3}[L.lod]+1); wallstrip(L,key+'_cap',f*np.cos(a),f*np.sin(a),a*0,b,lambda c:(c[0],c[1],0))
        elif p[0]=='bend': a=np.linspace(PI/2,PI,{0:12,1:7,2:4,3:2}[L.lod]+1); wallstrip(L,key+'_bend',.5+(.5+f)*np.cos(a),-.5+(.5+f)*np.sin(a),a*0,b,lambda c:(c[0]-.5,c[1]+.5,0))
def frame(T,x,y,a=0):
    n=T.n(np.array(x),np.array(y),.05); t=V(math.cos(a),math.sin(a),0); t=nrm(t-n*(t@n)); return V(x,y,float(T.h(x,y))),np.stack([t,np.cross(n,t),n],1)
def lie(L,T,mat,x,y,a,size,up=.02,**k):
    """a slab sunk flush: its face stands `up` above the ground"""
    p,R=frame(T,x,y,a); L.box(mat,p+R[:,2]*(up-size[2]/2),size,rot=R,skip='-z',**k)
def sunkskull(L,T,x,y,r=.075,a=0,up=.038):
    if L.lod>2: return
    p,R=frame(T,x,y,a); L.lod<2 and L.skull(p+R[:,2]*(up-r*.95),r,face=R[:,2]+R[:,0]*.35,minl=1)
def sunkbone(L,T,x,y,a,l=.3,r=.02):
    if L.lod>1: return
    p,R=frame(T,x,y,a); L.femur(p-R[:,0]*l/2+R[:,2]*.004,p+R[:,0]*l/2+R[:,2]*.004,r,minl=1)
def lid(L,T,x,y,a,l=.46):
    """a coffin lid showing through the earth"""
    if L.lod>2: return
    p,R=frame(T,x,y,a)
    with L.at(p,M=R):
        w=.17; g=sg.Polygon([(.03,0),(w-.03,0),(w,.68*l),(w-.04,l),(.04,l),(0,.68*l)]); L.panel('lid%d'%(l*50),(-w/2,-l/2,.022),(1,0,0),(0,1,0),g,.05,'timber',back=None,rim='timber',wh=(w,l),far=False)
        if L.lod<2: L.box('brass',(0,l*.18,.024),(.02,.15,.008),skip='-z',key='lidc'); L.box('brass',(0,l*.21,.024),(.08,.018,.008),skip='-z',key='lidd')
def dress_bank(L,T,shape,seed):
    q=rnd('bank',shape,seed); op=OPEN[shape]; k=0
    pts={'straight':[(.40,.22,1.45),(-.38,-.20,-1.7),(.36,-.27,1.6),(-.40,.24,1.5)],'corner':[(-.27,.16,2.3),(.12,-.12,2.4),(-.36,-.22,1.8),(.22,.37,2.9)],'tee':[(-.39,.18,1.5),(-.37,-.24,1.6),(.36,.36,.8),(.36,-.36,-.8)],'cross':[(.36,.36,.8),(-.36,-.36,.8),(.36,-.36,-.8),(-.36,.36,-.8)],'end':[(.39,.18,1.5),(-.38,.20,1.6),(0,-.38,.0),(.30,-.24,.8)],'lone':[(.36,.10,1.6),(-.34,.16,1.5),(.05,-.37,.1),(-.05,.38,.1)]}[shape]
    if seed%2==0: pts=[(-x,-y,a) for x,y,a in pts] if shape=='straight' else pts
    for i,(x,y,a) in enumerate(pts):
        j=(i+seed)%4
        if j==0: lid(L,T,x,y,a-PI/2,.42)
        elif j==1: L.lod<3 and (lie(L,T,'bone',x,y,a,(.26,.20,.06),.018,key='gst',bev=.01),L.lod<2 and lie(L,T,'name%d'%((seed+i)%6),x,y,a,(.22,.16,.02),.022,key='gnm%d'%((seed+i)%6)))
        elif j==2: sunkskull(L,T,x,y,.075,a+PI/2); sunkskull(L,T,x+.10*math.cos(a),y+.10*math.sin(a),.06,a+PI/2+.5)
        else: sunkbone(L,T,x,y,a+.3); sunkbone(L,T,x*.92,y*.92,a-.5,.26)
    # worn grave slabs along the crest
    crest={'straight':[(0,-.30,PI/2),(0,.02,PI/2),(0,.32,PI/2)],'corner':[(.5-.5*math.cos(t),-.5+.5*math.sin(t),PI/2-t) for t in(.28,.79,1.29)],'tee':[(0,.32,PI/2),(0,-.32,PI/2),(.31,0,0),(0,0,.3)],'cross':[(0,.33,PI/2),(0,-.33,PI/2),(.33,0,0),(-.33,0,0),(0,0,.7)],'end':[(0,.31,PI/2),(0,.0,PI/2)],'lone':[(0,0,.5)]}[shape]
    if L.lod<3:
        for i,(x,y,a) in enumerate(crest):
            if T.wear and abs(y)<.25: continue
            lie(L,T,'stone' if i%2 else 'darkstone',x,y,a+q.uniform(-.05,.05),(.255,.24,.07),.012,key='crst%d'%(i%2),bev=.012)
    for i in range(5): t=q.uniform(-.33,.33); s=1 if i%2 else -1; x,y=(s*q.uniform(.24,.5),t) if shape in('straight','end') and t>-.1 or shape=='straight' else (s*q.uniform(.1,.28),t*.8); L.lod==0 and float(T.d(x,y))<.5 and lie(L,T,'darkstone',x,y,q.uniform(0,3),(.07,.05,.05),.02,key='peb%d'%(i%2))
def dress_ditch(L,T,shape,seed):
    q=rnd('ditch',shape,seed); bed={'straight':[(.06,.16),(-.08,-.22)],'corner':[(.12,-.16),(-.05,-.30)],'tee':[(.0,.24),(.18,-.02)],'cross':[(.02,.2),(-.2,-.04)],'end':[(.05,.22),(-.02,-.04)],'lone':[(.05,.05),(-.08,-.06)],'side':[(.0,.24),(.22,-.10)],'middle':[(.05,.2),(-.2,-.1)],'side-end':[(.02,.2),(.26,.02)],'side-end-b':[(-.02,.2),(-.26,.02)],'middle-end':[(.1,.22),(-.2,.02)]}[shape]
    for i,(x,y) in enumerate(bed):
        if (i+seed)%2: lid(L,T,x,y,q.uniform(-.5,.5),.42)
        else: sunkskull(L,T,x,y,.07,1.,.05); sunkbone(L,T,x+.08,y+.08,q.uniform(0,3),.28); sunkbone(L,T,x-.09,y-.04,q.uniform(0,3),.24)
    A_=.7854; lip={'side-end':[(-.52,.24,PI/2),(-.52*math.cos(A_),-.52*math.sin(A_),-A_),(.10,-.52,0),(.38,-.52,0)],'side-end-b':[(.52,.24,PI/2),(.52*math.cos(A_),-.52*math.sin(A_),A_),(-.10,-.52,0),(-.38,-.52,0)],'middle-end':[(x,-.52,0) for x in(-.36,-.12,.12,.36)],'straight':[(.52,.2,PI/2),(-.52,-.15,PI/2),(-.52,.25,PI/2),(.52,-.24,PI/2)],'corner':[(.5-1.02*math.cos(t),-.5+1.02*math.sin(t),PI/2-t) for t in(.3,.75,1.25)],'tee':[(-.52,.2,PI/2),(-.52,-.2,PI/2)],'cross':[],'middle':[],'side':[(-.52,.2,PI/2),(-.52,-.2,PI/2)],'end':[(.52,.22,PI/2),(-.52,.24,PI/2),(0,-.52,0),(.37,-.37,.8),(-.37,-.37,-.8)],'lone':[(.52*math.cos(t),.52*math.sin(t),t+PI/2) for t in np.arange(6)*PI/3]}[shape]
    for i,(x,y,a) in enumerate(lip):
        if L.lod<3: lie(L,T,'darkstone' if i%3 else 'bone',x,y,a+q.uniform(-.06,.06),(.24,.11,.08),.025,key='lipst%d'%(i%3),bev=.012)
    if L.lod<2:       # skulls set in the bone lining, one row
        wall_={'side-end':[(-.365,.3,0),(-.258,-.258,0),(.05,-.365,0),(.35,-.365,0)],'side-end-b':[(.365,.3,0),(.258,-.258,0),(-.05,-.365,0),(-.35,-.365,0)],'middle-end':[(x,-.365,0) for x in(-.3,0,.3)],'straight':[(s*.365,y,0) for s in(-1,1) for y in(-.3,0,.3)],'corner':[(.5-.865*math.cos(t),-.5+.865*math.sin(t),0) for t in(.25,.6,.97,1.32)],'tee':[(-.365,y,0) for y in(-.3,0,.3)],'cross':[],'middle':[],'side':[(-.365,y,0) for y in(-.3,0,.3)],'end':[(s*.365,y,0) for s in(-1,1) for y in(.05,.32)]+[(0,-.365,0)],'lone':[(.365*math.cos(t),.365*math.sin(t),0) for t in np.arange(6)*PI/3+.5]}[shape]
        for x,y,_ in wall_:
            if T.wear and abs(y)<.25: continue
            p,R=frame(T,x,y); n=V(R[0,2],R[1,2],.12); L.skull(p-R[:,2]*.03,.075,face=n,minl=1)
def solid(L,K,s,d0,d1,y0,y1,mat):
    """closed chunk of one side between two distances"""
    p=np.array(K['P']); D=[d0]+[d for d in K['D'][min(L.lod,2)] if d0<d<d1]+[d1]; H=[float(np.interp(d,p[:,0],p[:,1])) for d in D]; b=K['base']; c=V(s*(d0+d1)/2,(y0+y1)/2,(max(H)+b)/2); key='chk%d%d%d'%(d0*50,d1*50,(y1-y0)*50)
    with L.whole(c):
        for a,e,h0,h1 in zip(D,D[1:],H,H[1:]):
            l=math.hypot(e-a,h1-h0); u=V(0,s*(y1-y0),0); o=V(s*e,y0 if s>0 else y1,h1); v=V(s*(a-e),0,h0-h1)
            L.quad(L.A(key+'%d'%(a*50),y1-y0,l,mat,noground=1),o,u,v)
        P=[(d,h) for d,h in zip(D,H)]+[(d1,b),(d0,b)]
        for y,n in((y0,-1),(y1,1)):
            ch=L.A(key+'e',d1-d0,max(H)-b,'graveearth',noground=1); q=[V(s*d,y,h) for d,h in P]; t=[(d-d0,h-b) for d,h in P]; bt=V(s*d0,y,b)
            for i in range(len(D)-1):
                for tri in(([D[i],b],[D[i+1],b],[D[i+1],H[i+1]]),([D[i],b],[D[i+1],H[i+1]],[D[i],H[i]])):
                    w=[V(s*d,y,h) for d,h in tri]; uv=[(d-d0,h-b) for d,h in tri]
                    if np.cross(w[1]-w[0],w[2]-w[0])[1]*n<0: w=w[::-1]; uv=uv[::-1]
                    if np.linalg.norm(np.cross(w[1]-w[0],w[2]-w[0]))>1e-7: L.add(ch,[w],V(0,n,0),[uv])
        ch=L.A(key+'f',y1-y0,max(H)-b,'graveearth',noground=1)
        for d,h,sg_ in((d0,H[0],-s),(d1,H[-1],s)):
            if h-b>.01: L.quad(ch,(s*d,y0 if sg_>0 else y1,b),(0,sg_*(y1-y0),0),(0,0,h-b))
        L.quad(L.A(key+'b',d1-d0,y1-y0,'graveearth',noground=1),(min(s*d0,s*d1),y1,b),(d1-d0,0,0),(0,y0-y1,0))
Y3=((-.5,-.17),(-.17,.17),(.17,.5))
def cells(K,cuts): return [(s*(a+e)/2,(y0+y1)/2,(max(np.interp([a,e],*np.array(K['P']).T))+K['base'])/2) for y0,y1 in Y3 for s in(-1,1) for a,e in cuts]
def base(L,T,key,mats=None):
    for a,b,m in mats or T.K['mats']: ground(L,T,'%s%d'%(key,a*50),(a,b),m)
    edges(L,T)
def bank(L):
    K=L.look; L.farall=True; L.capfar=True; k={'final':'straight','b':'straight'}.get(K,K)
    if K=='pieces':
        for y0,y1 in Y3:
            for s in(-1,1): solid(L,BANK,s,0,.58,y0,y1,'graveearth')
        return
    if K in('s1','s2'):
        T=Tile(BANK,'straight',.36 if K=='s1' else .82,rough=.05,seed=4); base(L,T,'gb'+K)
        if K=='s1': [L.tube('bone',[(x,y,-.05),(x,y,.42)],.018,6,key='peg',cap=True) for x in(-.55,.55) for y in(-.42,.42)]; coffin(L,(.10,.05,.17),.35,.62); L.lod<2 and [L.tube('rope',[(x,-.42,.36),(x,.42,.36)],.006,4,key='line') for x in(-.55,.55)]
        else: lid(L,T,.38,.12,.1); lid(L,T,-.38,-.12,.1); coffin(L,(.02,.05,.40),.2,.62); L.lod<2 and [L.box('stone',(-.12+.2*i,-.32,.42+.05*(i%2)),(.24,.2,.05),rot=rz(.3*i),key='wst',bev=.01) for i in range(2)]
        return
    if K=='damaged':
        T=Tile(BANK,'straight',wear=lambda x,y,h,e:h*(1-.72*np.exp(-((y-.02-.10*x)/.17)**2)*sst(0,.3,e)),rough=.05,seed=7); base(L,T,'gbdmg'); dress_bank(L,T,'straight',1); rubble(L,(.40,.02,.02),.16,.10,16,2,mats=('darkstone','bone'),beams=0,s=.08); sunkskull(L,T,.12,.03,.08,1.,.05); return
    T=Tile(BANK,k,seed=2 if K=='b' else 1); base(L,T,'gb'+K); dress_bank(L,T,k,{'final':0,'b':1,'corner':1,'tee':0,'cross':1,'end':3,'lone':1}[K])
def causeway(L,e=.62):
    p=np.array(DITCH['P']); w=(.62+e)/2; o=(e-.62)/2; b=min(e,.6); t='s' if e<.6 else ''
    L.box('graveearth',((b-.6)/2,0,-.33),(b+.6,.94,.54),skip='-z -y +y',key='cwcore'+t,noground=1)
    n=4 if L.lod<2 else 1; m=3 if L.lod<2 else 1
    for i in range(m):
        for j in range(n): L.box(('darkstone','stone')[(i+j)%2] if L.lod<2 else 'darkstone',(o-w+2*w*(j+.5)/n,-.5+(i+.5)/m,-.041),(2*w/n-(.004 if n>1 else 0),1/m-(.004 if m>1 else 0),.13),bev=.010,skip='-z',key='cws'+t+'%d_%d'%(n,(i*n+j)%4),noground=1)
    if L.lod<2: [L.box('name%d'%i,(x+o,0,.024),(.22,.17,.012),skip='-z',key='cwn%d'%i,noground=1) for i,x in((1,-.155),(4,.155))]
    a=np.linspace(PI,0,{0:9,1:7,2:4,3:3}[L.lod]); mouth=sg.Polygon([(.6-.17,.10),*[(.6+.17*math.cos(t),.30+.13*math.sin(t)) for t in a],(.6+.17,.10)]); A=[(.17*math.cos(t),-.30+.13*math.sin(t)) for t in a]
    for r in(0,PI):
        with L.at((0,0,0),r):
            g=rect(0 if not r else .6-b,0,b+.6,.52).difference(mouth)
            for q in polys(g.intersection(rect(0,0,.6,1)))+polys(g.intersection(rect(.6,0,.6,1))): L.panel('cwend'+t,(-.6,-.5,-.6),(1,0,0),(0,0,1),q,.04,'slab',back=None,wh=(1.2,.52),far=False,noground=1)
            L.quad(L.A('cwbk',.34,.27,'crackdark',noground=1),(-.17,-.22,-.5),(.34,0,0),(0,0,.33)); L.quad(L.A('cwfl',.34,.28,'graveearth',noground=1),(-.17,-.5,-.5),(.34,0,0),(0,.28,0))
            for s in(-1,1): L.quad(L.A('cwsd',.28,.2,'core',noground=1),(s*.17,-.5 if s<0 else -.22,-.5),(0,.28*(1 if s<0 else -1),0),(0,0,.2))
            for p_,q_ in zip(A,A[1:]): l=math.hypot(q_[0]-p_[0],q_[1]-p_[1]); L.quad(L.A('cwvl%d'%(l*200),l,.28,'core',noground=1),(q_[0],-.5,q_[1]),(0,.28,0),(p_[0]-q_[0],0,p_[1]-q_[1]))
            if L.lod<2:
                for p_,q_ in zip(A,A[1:]): c=V((p_[0]+q_[0])/2,-.495,(p_[1]+q_[1])/2); d=nrm(V(c[0],0,c[2]+.30)); L.box('bone',c+d*.035,(math.hypot(q_[0]-p_[0],q_[1]-p_[1])*1.12,.05,.08),rot=np.stack([V(d[2],0,-d[0]),V(0,1,0),d],1),key='cwvo',noground=1)
                for s in(-1,1): L.femur((s*.225,-.505,-.50),(s*.225,-.505,-.24),.022,minl=1); L.skull((s*.34,-.49,-.22),.065,minl=1)
            z=-.12; L.quad(L.A('murkmouth',.34,.28,'murk',noground=1),(-.17,-.5,-.36),(.34,0,0),(0,.28,0)) if 0 else None
def ditch(L):
    K=L.look; L.farall=True; L.capfar=True
    if K=='causeway': return causeway(L)
    if K=='causeway-side': return causeway(L,.5)
    if K=='pieces':
        for y0,y1 in Y3:
            for s in(-1,1): solid(L,DITCH,s,0,.24,y0,y1,'graveearth'); solid(L,DITCH,s,.24,.60,y0,y1,'ossa')
        return
    soil=((0,.60,'graveearth'),)
    if K in('s1','s2'):
        T=Tile(DITCH,'straight',.38 if K=='s1' else .95,rough=.05,seed=4); base(L,T,'bd'+K,soil)
        if K=='s1': [L.tube('bone',[(x,y,-.05),(x,y,.36)],.018,6,key='peg',cap=True) for x in(-.55,.55) for y in(-.42,.42)]; L.lod<2 and [L.tube('rope',[(x,-.42,.30),(x,.42,.30)],.006,4,key='line') for x in(-.55,.55)]
        else:
            for s in(-1,1):
                for y in(-.3,.3): L.beam('rawwood',(s*.24,y,-.50),(s*.46,y,.10),.05,.05,key='shp'); 
                L.lod<3 and L.beam('plank',(s*.335,-.46,-.20),(s*.335,.46,-.20),.03,.13,key='shb',roll=(s,0,-.4))
            coffin(L,(.02,.02,-.47),.1,.7)
        return
    full='full' in K; k=K.replace('-full','').replace('full','final'); sh={'final':'straight','damaged':'straight','b':'straight'}.get(k,k)
    if k=='damaged':
        def wear(x,y,h,e): g=np.exp(-((y-.03+.1*x)/.20)**2)*sst(0,.35,e); f=-.05+.05*nz(x,y,7.,3); return np.where(h<f,h+(f-h)*g,h)
        T=Tile(DITCH,'straight',wear=wear,rough=.03,seed=7); base(L,T,'bddmg'); dress_ditch(L,T,'straight',1); rubble(L,(.0,.03,-.10),.26,.08,22,3,mats=('darkstone','core','bone'),beams=0,s=.09)
    else: T=Tile(DITCH,sh,seed=1); base(L,T,'bd'+k); dress_ditch(L,T,sh,{'final':0,'corner':1,'tee':0,'cross':1,'end':0,'lone':1,'side':0,'middle':1,'side-end':0,'side-end-b':1,'middle-end':1}[k])
    if full: ground(L,T,'murk'+k,(0,.392),'murk',z=-.12)
SETS={'grave-bank':(bank,('final','b','corner','tee','cross','end','lone','s1','s2','damaged','pieces'),cells(BANK,((0,.58),)),'Grave Bank'),
 'burial-ditch':(ditch,('final','corner','tee','cross','end','lone','full','corner-full','tee-full','cross-full','end-full','lone-full','side','middle','side-full','middle-full',*WIDE,*[w+'-full' for w in WIDE],'causeway','causeway-side','s1','s2','damaged','damaged-full','pieces'),cells(DITCH,((0,.24),(.24,.6))),'Burial Ditch')}
if __name__=='__main__':
    s=sys.argv.pop(1); f,lk,seeds,n=SETS[s]; build(s,f,looks=lk,size=2048,seeds=seeds,foot=(1,1),name=n)
