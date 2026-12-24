"""Small things every faction shares: loose building chunks (common/chips) and torches (common/torch).
    python debris.py chips | torch
Chips: pivot at the middle so they tumble, longest side 0.25 m. Torches: foot at y=0, no flame (the game draws it)."""
import sys
from parts2 import *
from scipy.spatial import ConvexHull
def hull(L,key,mat,pts,**o):
    """convex lump, flat faces, one chart a side"""
    P=np.asarray(pts,float); h=ConvexHull(P); lo,hi=np.array(o.pop('bounds',(P.min(0),P.max(0)))); T=P[h.simplices]; n=h.equations[:,:3]; f=np.cross(T[:,1]-T[:,0],T[:,2]-T[:,0]); bad=(f*n).sum(1)<0; T[bad]=T[bad][:,::-1]
    ax=np.abs(n).argmax(1)
    for a in range(3):
        for s in(1,-1):
            m=(ax==a)&(n[np.arange(len(n)),a]*s>0)
            if not m.any(): continue
            u,v={0:(1,2),1:(0,2),2:(0,1)}[a]; w,hh=hi[u]-lo[u],hi[v]-lo[v]; uv=np.stack([T[m][...,u]-lo[u],T[m][...,v]-lo[v]],-1)
            if (s>0)!=(a!=1): uv[...,0]=w-uv[...,0]
            k=dict(o)
            if o.get('grain')=='x': k['grain']='u' if u==0 else None
            L.add(L.A('%s_%d%d'%(key,a,s+1),w,hh,mat,noground=1,**k),T[m],np.repeat(n[m][:,None],3,1),uv)
def lump(key,r,n,flat=()):
    """rough broken block: points on a squashed ball, some sides sawn flat"""
    q=rnd('lump',key); v=q.normal(size=(n,3)); v/=np.linalg.norm(v,axis=1)[:,None]; v=np.sign(v)*np.abs(v)**.6; v*=q.uniform(.85,1.05,(n,1))
    for a,s,d in flat: v[:,a]=np.minimum(v[:,a]*s,d)*s
    return v*V(*r)
def thin(P,n):
    """keep the n furthest-apart points"""
    c=[int(np.argmax(np.linalg.norm(P-P.mean(0),axis=1)))]
    while len(c)<min(n,len(P)): c.append(int(np.argmax(np.min(np.linalg.norm(P[:,None]-P[c][None],axis=2),1))))
    return P[c]
def solid_(L,key,mat,P,ns=(99,14,8,5),**o): hull(L,key,mat,thin(P,ns[L.lod]),bounds=(P.min(0),P.max(0)),**o)
def split(key,l,w,t,y,z,sk):
    """riven slab along x, torn ends"""
    q=rnd('split',key); E=[]
    for s in(-1,1):
        for a,b in((-1,-1),(1,-1),(1,1),(-1,1)): E.append((s*l/2-s*q.uniform(0,sk),y+a*w/2,z+b*t/2))
        E.append((s*(l/2+sk*.3),y+q.uniform(-.3,.3)*w,z+q.uniform(-.3,.3)*t))
    return np.array(E)
def plate(L,key,mats,F,n,th):
    """curved shard with thickness; F(u,v)->point"""
    nu,nv=n[L.lod]; u,v=np.meshgrid(np.linspace(0,1,nu+1),np.linspace(0,1,nv+1),indexing='ij'); Q=F(u,v); e=1e-3; N=np.cross(F(u+e,v)-F(u-e,v),F(u,v+e)-F(u,v-e)); N/=np.linalg.norm(N,axis=-1,keepdims=True); I=Q-N*th
    w,h=np.linalg.norm(F(1.,.5)-F(0.,.5))*1.1,np.linalg.norm(F(.5,1.)-F(.5,0.))*1.1
    for k,(X,M,s) in enumerate(((Q,N,1),(I,-N,-1))):
        ch=L.A(key+'_f%d'%k,w,h,mats[k],noground=1)
        for i in range(nu):
            for j in range(nv):
                c=[(i,j),(i+1,j),(i+1,j+1),(i,j+1)]
                for t in((0,1,2),(0,2,3)): t=t[::s]; L.add(ch,[[X[c[a]] for a in t]],[[M[c[a]] for a in t]],[[(u[c[a]]*w,v[c[a]]*h) for a in t]])
    rim=[(i,0) for i in range(nu)]+[(nu,j) for j in range(nv)]+[(i,nv) for i in range(nu,0,-1)]+[(0,j) for j in range(nv,0,-1)]; ch=L.A(key+'_r',.14,th,mats[1],noground=1); m=len(rim)
    for a in range(m):
        p,q=rim[a],rim[(a+1)%m]; A,B,C,D=I[p],I[q],Q[q],Q[p]; k=np.cross(B-A,D-A); k=k/np.linalg.norm(k); x0,x1=.14*a/m,.14*(a+1)/m; L.add(ch,[[A,B,C],[A,C,D]],k,[[(x0,0),(x1,0),(x1,th)],[(x0,0),(x1,th),(x0,th)]])
def chips(L):
    K='timber1' if L.look=='final' else L.look; L.farall=True; L.capfar=True; k,n=K[:-1],int(K[-1])
    if k=='timber':
        S={1:[(.25,.030,.075,-.032,0,.05),(.20,.030,.070,0,.004,.06),(.23,.028,.072,.031,-.003,.05)],2:[(.25,.034,.030,0,0,.09),(.17,.022,.024,.026,.004,.06)],3:[(.24,.055,.026,-.026,0,.07),(.19,.050,.024,.027,.002,.07)]}[n]
        if L.lod==3: S=S[:1] if n==2 else [(S[0][0],sum(s[1] for s in S),S[0][2],0,0,.04)]
        elif L.lod==2: S=S[:2]
        for i,s in enumerate(S): solid_(L,'tm%d_%d%s'%(n,i,'f' if L.lod==3 else ''),'rawwood' if (i+n)%2 else 'timber',split((n,i),*s),(99,10,8,6),grain='x')
    elif k=='stone':
        r,f={1:((.125,.085,.075),((2,1,.72),(1,-1,.75),(0,1,.8))),2:((.12,.095,.045),((2,1,.8),(2,-1,.8))),3:((.09,.075,.07),((1,1,.6),))}[n]; P=lump('st%d'%n,r,34,f); P*=.25/np.ptp(P,axis=0).max() if n<3 else 1; solid_(L,'st%d'%n,'darkstone' if n==2 else 'stone',P,(24,14,8,5))
    elif k=='bone':
        if n==1: L.lod<2 and L.femur((-.112,0,0),(.105,0,.0),.0165,minl=1) or L.lod>1 and L.tube('bone',[(-.12,0,0),(.12,0,0)],.024,4 if L.lod==2 else 3,key='bnf',cap=True,lodseg=(1,1,1,1))
        elif n==2:
            a=np.linspace(-.95,.95,{0:7,1:5,2:3,3:2}[L.lod]); L.tube('bone',[(.145*math.sin(t),.012*t,.145*math.cos(t)-.115) for t in a],np.linspace(.015,.008,len(a)),{0:6,1:5,2:3,3:3}[L.lod],key='rib%d'%len(a),cap=True,lodseg=(1,1,1,1))
        else: plate(L,'skc',('bone','ossa'),lambda u,v:np.stack([(u-.5)*(.24-.09*v)+.012*np.sin(9*v),(v-.5)*(.18-.05*np.abs(u-.4)),.055-1.6*(u-.5)**2*.09-1.7*(v-.5)**2*.10],-1),((5,4),(3,3),(2,1),(1,1)),.016)
    elif k=='crystal':
        def prism(l,r,sk,key,sides=6):
            q=rnd(key); o=[]
            for i in range(sides):
                a=2*PI*i/sides+q.uniform(-.15,.15); c,s=math.cos(a)*r,math.sin(a)*r*.8; o+=[(l*.28+q.uniform(-.02,.02),c,s),(-l/2+q.uniform(0,sk),c*.9,s*.9)]
            return np.array(o+[(l/2,r*.15,0)])
        if n==1: P=[prism(.25,.048,.07,'c1')]
        elif n==2: P=[lump('c2',(.11,.075,.035),12)]
        else: P=[prism(.25,.032,.05,'c3',5),prism(.15,.028,.04,'c4',5)@rz(.5)+V(-.03,.04,.012)]
        for i,p in enumerate(P[:1] if L.lod==3 else P): solid_(L,'cr%d_%d'%(n,i),'crystaldark' if n==2 else 'crystal',p,(99,11,7,5),glow=(.03,.11,.12,'in'),edge=1)
    else:
        F={1:lambda u,v:np.stack([(u-.5)*.25*(1-.35*v),(v-.5)*.17+.02*np.sin(u*11),.06-.30*(u-.5)**2-.55*(v-.5)**2*.5+.012*np.abs(np.sin(u*6.3))],-1),2:lambda u,v:np.stack([(u-.5)*.24,(v-.5)*.10*(1.15-.9*u),.05*np.sin(u*2.2)-.9*(v-.5)**2*.08],-1),3:lambda u,v:np.stack([(u-.5)*.15*(1.1-.5*v)+.02*v,(v-.5)*.18,.05-.8*(u-.5)**2*.12-.5*(v-.5)**2*.16],-1)}[n]
        plate(L,'sh%d'%n,('chitin','chitininner'),F,((5,4),(3,3),(2,1),(1,1)),.016)
def torch(L):
    K='standing' if L.look=='final' else L.look; L.farall=True; L.capfar=True; l=L.lod; em=(1.,.30,.05,'ember'); g=(8,6,4,3)[l]; ls=(1,1,1,1)
    if K=='hand':
        L.tube('rawwood',[(0,0,0),(.004,0,.24),(0,0,.46)] if l<2 else [(0,0,0),(0,0,.46)],[.015,.017,.019] if l<2 else [.017,.019],g,key='hsh%d'%(l<2),cap=True,lodseg=ls)
        if l<2: L.tube('cloth',[(0,0,.10),(0,0,.20)],.0205,g,key='hgr',lodseg=ls,cap=True); [L.tube('rope',[(0,0,z),(0,0,z+.018)],.036,g,key='hrp',lodseg=ls,cap=True) for z in(.42,.475)]
        z=[(.022,.40),(.034,.43),(.040,.49),(.036,.55),(.016,.585)] if l<2 else [(.026,.40),(.040,.49),(.018,.585)] if l==2 else [(.030,.40),(.034,.58)]
        L.tube('char',[(0,0,b) for a,b in z],[a for a,b in z],g,key='hhd%d'%l,cap=True,lodseg=ls,glow=em)
    else:
        top=1.42; L.tube('timber',[(0,0,0),(0,0,top)],[.034,.028],g,key='spl',cap=True,lodseg=ls)
        for i in range(3):
            a=2*PI*i/3+.4; c,s=math.cos(a),math.sin(a)
            if l<3: L.tube('timber',[(c*.27,s*.27,0),(c*.02,s*.02,.52)],.020,(6,4,3,3)[l],key='sleg',cap=True,lodseg=ls)
        if l==0: L.tube('rope',[(0,0,.46),(0,0,.52)],.046,8,key='srp',cap=True,lodseg=ls)
        if l<2:
            for z,r in((1.40,.075),(1.60,.125)): n=(12,6)[l]; L.tube('iron',[(r*math.cos(t),r*math.sin(t),z) for t in np.linspace(0,2*PI,n,endpoint=False)],.010,(5,3)[l],key='srg%d'%(r*100),closed=True,lodseg=ls)
            for i in range((6,4)[l]): a=2*PI*i/(6,4)[l]; c,s=math.cos(a),math.sin(a); L.tube('iron',[(c*.03,s*.03,1.36),(c*.078,s*.078,1.41),(c*.128,s*.128,1.61),(c*.15,s*.15,1.68)],[.010,.010,.009,.003],(4,3)[l],key='sba',cap=True,lodseg=ls)
        hull(L,'cup%d'%l,'char',[(r*math.cos(t),r*math.sin(t),z) for r,z in((.05,1.38),(.108,1.57)) for t in np.arange((8,6,5,4)[l])*2*PI/(8,6,5,4)[l]]+[(0,0,1.62)],glow=em)
        if l<2:
            for i in range((7,3)[l]): q=rnd('coal',i); a=i*2.4; r=.02+.012*i; hull(L,'coal%d'%(i%3),'char',lump(i%3,(.045,.035,.032),(12,8)[l])@rz(a)+V(r*math.cos(a),r*math.sin(a),1.61),glow=em) if 0 else hull(L,'coal%d'%i,'char',lump(i%3,(.045,.035,.032),(12,8)[l])@rz(a)+V(r*math.cos(a),r*math.sin(a),1.61),glow=em)
CH=tuple(m+str(i) for m in('timber','stone','bone','crystal','shell') for i in(1,2,3))
if __name__=='__main__':
    s=sys.argv.pop(1); f,lk=dict(chips=(chips,('final',)+CH),torch=(torch,('final','hand','standing')))[s]; build(s,f,looks=lk,size=1024,foot=(1,1),name=s.title(),faction='common')
