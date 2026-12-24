"""Bone waste set on one shared 2K sheet: ribs, spire, marrow vein, grub seep. python bones.py OUT"""
import sys,os,json,math,glob,cv2,numpy as np
from glb import Mesh,write,U
W=os.environ['SCN_WORK']; N=2048
# x,y,w,h on the sheet; tubes run up their cell
CELL=dict(bone=(0,0,512,2048),knob=(512,0,512,1024),marrow=(1024,0,512,512),ooze=(1536,0,512,1024),grub=(512,1024,512,512),tendril=(512,1536,512,512),scrap=(1024,512,512,512),earth=(1024,1024,1024,1024))
def srgb(h): h=h.lstrip('#'); return np.array([int(h[i:i+2],16) for i in(0,2,4)],np.float32)/255
def fbm(h,w,cs,seed,ws=None,wrap=True):
    r=np.random.default_rng(seed); f=np.zeros((h,w),np.float32)
    for k,(cy,cx) in enumerate(cs):
        g=r.random((cy,cx)).astype(np.float32); g=np.concatenate([g[:,-2:],g,g[:,:2]],1) if wrap else g; p=round(w*2/cx) if wrap else 0
        q=cv2.resize(g,(w+2*p,h),interpolation=cv2.INTER_CUBIC)[:,p:p+w]; f+=q*(ws[k] if ws else .6**k)
    return (f-f.mean())/f.std()
def rel(H,s):
    gx=cv2.Sobel(H,5,1,0,ksize=3)*s; gy=cv2.Sobel(H,5,0,1,ksize=3)*s; return np.dstack([-gx,gy,np.ones_like(gx)])
def rock(name,h,w):
    d=f'{W}/acg/{name}'; g=cv2.imread(glob.glob(d+'/*Color*')[0],0).astype(np.float32)/255; g=cv2.resize(g,(w,h),interpolation=cv2.INTER_AREA); return (g-g.mean())/g.std()
def sheet(OUT):
    os.makedirs(OUT,exist_ok=True); A=np.zeros((N,N,3),np.float32)+.3; Nn=np.zeros((N,N,3),np.float32); Nn[...,2]=1; R=np.ones((N,N),np.float32)*.8; O=np.ones((N,N),np.float32); E=np.zeros((N,N,3),np.float32); SN=np.zeros((N,N),np.float32)
    def put(c,rgb,H,s,ro,em=None,snow=1.):
        x,y,w,h=CELL[c]; q=np.s_[y:y+h,x:x+w]; A[q]=np.clip(rgb,0,1); Nn[q]=rel(H,s); R[q]=ro; O[q]=np.clip(1+.16*np.minimum(H-cv2.GaussianBlur(H,(0,0),7),0)*2,.35,1); SN[q]=np.clip((fbm(h,w,[(h//13,w//24),(h//50,w//80)],99,[.7,.4])*.4+.35*H-.15)*3,0,1)*snow
        if em is not None: E[q]=em
    def bone(c,seed,stri,pore):
        x,y,w,h=CELL[c]; st=fbm(h,w,stri,seed); st2=fbm(h,w,[(h//180,w//5)],seed+1); m=fbm(h,w,[(max(3,h//340),4),(h//90,9)],seed+2); r=np.random.default_rng(seed)
        cr=np.zeros((h,w),np.float32)
        for i in range(int(h*w/60000)):   # long drying cracks
            p=np.array([r.uniform(8,w-8),r.uniform(0,h)]); q=[p.copy()]
            for k in range(int(r.integers(8,34))): p=p+[r.normal(0,2.6),9]; q.append(p.copy())
            for a,b in zip(q[:-1],q[1:]): cv2.line(cr,tuple(int(v) for v in a),tuple(int(v) for v in b),1.,int(r.integers(1,3)),cv2.LINE_AA)
        po=np.zeros((h,w),np.float32)
        for i in range(int(h*w*pore)): cv2.circle(po,(int(r.integers(w)),int(r.integers(h))),int(r.integers(1,6)),1.,-1,cv2.LINE_AA)
        H=.24*st+.15*st2-1.5*cv2.GaussianBlur(cr,(0,0),.8)-1.1*cv2.GaussianBlur(po,(0,0),.9)+.15*rock('Rock035',h,w)
        t=np.clip(.5+.30*m+.12*st,0,1)[...,None]; col=srgb('#b7a581')*(1-t)+srgb('#e6dcc3')*t; col=col*(1+.07*st+.05*st2)[...,None]; k=np.clip(cr*.6+po*.5,0,.8)[...,None]; col=col*(1-k)+srgb('#4b3a28')*k
        g=np.clip(np.linspace(-1.1,1.0,h)[:,None]*1.6-.6+.35*m,0,1)[...,None]*.6 if c=='bone' else np.clip(.3*m-.1,0,.5)[...,None]; col=col*(1-g)+srgb('#6d5a42')*g   # earth stain towards the foot
        put(c,col,H,.32,np.clip(.62-.07*st+.25*k[...,0],.3,1)); return H
    bone('bone',1,[(16,60),(40,130)],.0002); bone('knob',7,[(26,14),(80,44)],.002)
    # broken bone / chips
    h=w=512; f=fbm(h,w,[(9,9),(40,40),(120,120)],21); put('scrap',(srgb('#cbbb97')*(1+.13*f[...,None])),f*.7,.4,.75)
    # marrow: pinkish cream sponge
    r=np.random.default_rng(5); po=np.zeros((h,w),np.float32)
    for i in range(1500): cv2.circle(po,(int(r.integers(w)),int(r.integers(h))),int(r.integers(2,8)),float(r.uniform(.5,1)),-1,cv2.LINE_AA)
    po=cv2.GaussianBlur(po,(0,0),1.4); f=fbm(h,w,[(5,5),(20,20)],6); t=np.clip(.5+.3*f,0,1)[...,None]; mc=(srgb('#d9877a')*(1-t)+srgb('#f2cdb2')*t)*(1-.55*po[...,None])+srgb('#7c2f2c')*.5*po[...,None]; put('marrow',mc,f*.4-po*1.8,.5,.34+.2*po,mc*srgb('#ff9a7a')*.10,.25)
    # honey ooze: bubbles, streaks, glow from inside
    h=1024; f=fbm(h,w,[(7,4),(20,10),(60,30)],8); bu=np.zeros((h,w),np.float32)
    for i in range(320): cv2.circle(bu,(int(r.integers(w)),int(r.integers(h))),int(r.integers(2,12)),float(r.uniform(.3,.9)),-1,cv2.LINE_AA)
    bu=cv2.GaussianBlur(bu,(0,0),1.6); t=np.clip(.5+.32*f,0,1)[...,None]; oc=srgb('#9a4f0c')*(1-t)+srgb('#f0ab2e')*t; oc=oc*(1-.25*bu[...,None])+srgb('#ffe08a')*.32*bu[...,None]; put('ooze',oc,f*.35+bu*1.3,.35,.12+.1*bu,oc**1.6*.16,.05)
    # grub skin: fat rings
    h=512; y=np.arange(h)[:,None]/h; rg=np.abs(np.sin(y*math.pi*11))**.5*np.ones((1,w)); f=fbm(h,w,[(12,8),(50,40)],9); t=np.clip(rg*.8+.12*f,0,1)[...,None]; gc=srgb('#a8794c')*(1-t)+srgb('#efdcb4')*t; put('grub',gc,(rg*2.6+.15*f).astype(np.float32),.5,.38,gc*.03,.2)
    f=fbm(h,w,[(5,40),(20,90)],10); put('tendril',srgb('#6a4a34')*(1+.28*f[...,None]),f*.8,.5,.7)
    # earth, seen from above
    h=w=1024; f=fbm(h,w,[(6,6),(22,22),(80,80),(260,260)],11,[.5,.5,.5,.4]); g=rock('Rock035',h,w); st=np.zeros((h,w),np.float32); sc=np.zeros((h,w,3),np.float32)
    for i in range(900):
        s=r.uniform(3,13); c=(int(r.integers(w)),int(r.integers(h))); ax=(int(s),int(s*r.uniform(.45,.9))); an=r.uniform(0,180); v=r.uniform(.6,1.1); col=(srgb('#b7a581') if r.random()<.35 else srgb('#6f6353'))*v; cv2.ellipse(st,c,ax,an,0,360,float(r.uniform(.6,1)),-1,cv2.LINE_AA); cv2.ellipse(sc,c,ax,an,0,360,col.tolist(),-1,cv2.LINE_AA)
    m=(st>0)[...,None]*1.; t=np.clip(.5+.28*f+.1*g,0,1)[...,None]; ec=srgb('#3a2c20')*(1-t)+srgb('#7a6349')*t; ec=ec*(1-m)+sc*m; put('earth',ec,f*.55+.25*g+cv2.GaussianBlur(st,(0,0),1.5)*2.2,.42,.92)
    Nn/=np.linalg.norm(Nn,axis=-1,keepdims=True); w8=lambda f,q:cv2.imwrite(f'{OUT}/{f}.png',(np.clip(q,0,1)*255+.5).astype('uint8')[...,::-1],[cv2.IMWRITE_PNG_COMPRESSION,5])
    w8('albedo',A); k=SN[...,None]*.9; w8('albedo_snow',A*(1-k)+np.array([.88,.92,.96])*k); w8('normal',Nn*.5+.5); w8('orm',np.dstack([O,R,R*0])); w8('emissive',E); cv2.imwrite(f'{OUT}/team.png',np.zeros((1024,1024),'uint8'))
# ------------------------------------------------------------------ shapes
def spline(p,n):
    from scipy.interpolate import CubicSpline
    p=np.asarray(p,float); return CubicSpline(np.linspace(0,1,len(p)),p)(np.linspace(0,1,n))
def ao(v,lo=.45,h=.7): return np.clip(lo+(1-lo)*v[:,2]/h,lo,1)
def grid_n(P):
    """Smooth normals of a closed-round grid rings x (sides+1)."""
    Q=P[:,:-1]; du=np.roll(Q,-1,1)-np.roll(Q,1,1); dv=np.gradient(Q,axis=0) if len(P)>1 else 0; n=U(np.cross(du,dv)); return np.concatenate([n,n[:,:1]],1)
def tube(m,path,rad,sides,rings,cell,flat=1.,wob=0.,seed=0,ref=(0,1,0),v=(0,1),cap=None,groove=0,u=(0,1),aoh=.7,sway=0,foot=False):
    P=spline(path,rings); R=np.interp(np.linspace(0,1,rings),np.linspace(0,1,len(rad)),rad); d=U(np.gradient(P,axis=0)); a0=U(np.cross(d,np.asarray(ref,float))); b=np.cross(a0,d); th=np.linspace(0,2*np.pi,sides+1); r=np.random.default_rng(seed); ph=r.uniform(0,6,4); t=np.linspace(0,1,rings)[:,None]
    k=1+wob*(np.sin(2*th+ph[0]+5*t)*.5+np.sin(3*th+ph[1]-9*t)*.35+np.sin(t*23+ph[2])*.3)+groove*np.cos(5*th+7*t); q=(R[:,None]*k)[...,None]; V=P[:,None]+q*(a0[:,None]*np.cos(th)[None,:,None]*flat+b[:,None]*np.sin(th)[None,:,None]); n=grid_n(V)
    if ((V-P[:,None])*n).sum()<0: n=-n
    X,Y,w,h=CELL[cell]; uu=np.broadcast_to(X+4+(w-8)*(u[0]+(u[1]-u[0])*th/6.28319),V.shape[:2]); vv=np.broadcast_to(Y+h-4-(h-8)*(v[0]+(v[1]-v[0])*t),V.shape[:2]); S=sides+1; F=[g for i in range(rings-1) for j in range(sides) for g in((i*S+j,i*S+j+1,i*S+S+j+1),(i*S+j,i*S+S+j+1,i*S+S+j))]
    W_=V.reshape(-1,3); orient(F,W_,n.reshape(-1,3)); m.add(W_,n.reshape(-1,3),np.stack([uu,vv],-1).reshape(-1,2)/N,ao(W_,h=aoh),sway*np.repeat(t[:,0],S),F)
    if foot: e=V[0,:-1]; f=[(0,j,j+1) for j in range(1,sides-1)]; nn=np.broadcast_to(-d[0],e.shape); orient(f,e,nn); m.add(e,nn,np.stack([uu,vv],-1)[0,:-1]/N,.45,0,f)
    if cap:
        e=V[-1,:-1]; c=P[-1]+d[-1]*R[-1]*cap[1]; X,Y,w,h=CELL[cap[0]]; s=min(w,h)*.46; vs=np.vstack([c,e]); uv=[((X+w/2)/N,(Y+h/2)/N)]+[((X+w/2+s*math.cos(q))/N,(Y+h/2+s*math.sin(q))/N) for q in th[:-1]]; f=[(0,j+1,(j+1)%sides+1) for j in range(sides)]; nn=np.vstack([d[-1],U(d[-1]+.6*U(e-P[-1]))]); orient(f,vs,nn); m.add(vs,nn,uv,ao(vs,h=aoh),0,f)
    return P,V
def orient(F,v,n):
    for i,(a,b,c) in enumerate(F):
        if np.cross(v[b]-v[a],v[c]-v[a])@(n[a]+n[b]+n[c])<0: F[i]=(a,c,b)
def blob(m,c,R,cell,sd,rg,seed=0,wob=.12,low=-.35,v=(0,1),aoh=.5,ax=(0,0,1)):
    """Rounded lump, open underneath."""
    r=np.random.default_rng(seed); ph=r.uniform(0,6,4); th=np.linspace(0,2*np.pi,sd+1); f=np.linspace(math.acos(low),.0,rg+1); X,Y,w,h=CELL[cell]; R=np.broadcast_to(R,3)
    s=np.stack([np.sin(f)[:,None]*np.cos(th),np.sin(f)[:,None]*np.sin(th),np.broadcast_to(np.cos(f)[:,None],(rg+1,sd+1))],-1); k=1+wob*(np.sin(2*th+ph[0])*np.sin(f)[:,None]+.7*np.sin(3*f[:,None]+ph[1])*np.sin(3*th+ph[2])*np.sin(f)[:,None]); L=s*k[...,None]*R; nn=U(s/R)
    z=U(np.asarray(ax,float)); x=U(np.cross([0,1.,.01],z)); y=np.cross(z,x); M=np.stack([x,y,z]); V=(L@M+c).reshape(-1,3); nn=(nn@M).reshape(-1,3); S=sd+1; F=[g for i in range(rg) for j in range(sd) for g in((i*S+j,i*S+j+1,i*S+S+j+1),(i*S+j,i*S+S+j+1,i*S+S+j))]; F=[q for q in F if len({tuple(np.round(V[i],5)) for i in q})==3]; orient(F,V,nn)
    uv=np.stack([np.broadcast_to(X+4+(w-8)*th/6.28319,(rg+1,S)),np.broadcast_to((Y+h-4-(h-8)*(v[0]+(v[1]-v[0])*np.linspace(0,1,rg+1)))[:,None],(rg+1,S))],-1).reshape(-1,2)/N; m.add(V,nn,uv,ao(V,h=aoh),0,F)
def field(m,hf,R,sd,rg,cell,seed,aof,edge=.09,z0=-.02,rmap=None):
    """Round patch of ground: hf(r 0..1, angle) = height."""
    r=np.random.default_rng(seed); ph=r.uniform(0,6,3); th=np.linspace(0,2*np.pi,sd+1); q=np.linspace(0,1,rg+1) if rmap is None else np.asarray(rmap); ed=1+edge*(np.sin(2*th+ph[0])+.7*np.sin(3*th+ph[1])+.6*np.sin(5*th+ph[2])); X=(q[:,None]*np.cos(th)*ed*R); Y=(q[:,None]*np.sin(th)*ed*R); Z=np.stack([hf(q,t) for t in th],1)+z0; V=np.stack([X,Y,Z],-1); n=np.cross(np.gradient(V,axis=1),np.gradient(V,axis=0)); n[:,0]=n[:,-1]=n[:,0]+n[:,-1]; n=np.where(n[...,2:]<0,-n,n); n[0]=[0,0,1]; n=U(n); S=sd+1
    x,y,w,h=CELL[cell]; uv=np.stack([x+w/2+V[...,0]/(R*1.35)*w/2,y+h/2-V[...,1]/(R*1.35)*h/2],-1).reshape(-1,2)/N; F=[g for i in range(rg) for j in range(sd) for g in((i*S+j,i*S+j+1,i*S+S+j+1),(i*S+j,i*S+S+j+1,i*S+S+j)) if not(i==0 and g[1]==j+1 and g[2]>S-1 and False)]; F=[g for g in F if not(g[0]<S and g[1]<S)]; v=V.reshape(-1,3); nn=n.reshape(-1,3); orient(F,v,nn); m.add(v,nn,uv,np.array([aof(a) for a in np.repeat(q,S)]),0,F)
sh=lambda l,a:a[l]
def ribs(l):
    m=Mesh(); sd=sh(l,(10,7,5,3)); rg=sh(l,(16,9,5,4)); r=np.random.default_rng(4)
    for i,(x,h,y) in enumerate(((-.62,1.42,1.),(-.02,1.74,1.),(.60,1.5,1.))):
        lean=.10*(i-1); tube(m,[(x,.42,-.14),(x-.02+lean*.3,.72,.42*h/1.6),(x+lean*.8,.62,1.08*h/1.6),(x+lean*1.3,.18,h*.955),(x+lean*1.7,-.36,h*.985)],[.115,.125,.105,.085,.045,.001],sd,rg,'bone',.62,.05,i,ref=(1,0,0),v=(0,.93),foot=l<2)
    if l<3:
        for i,(x,h) in enumerate(((-.66,.55),(.0,.92),(.55,.40))): tube(m,[(x,-.34,-.14),(x+.03,-.56,h*.45),(x+.05,-.60,h)],[.11,.105,.085],sd,sh(l,(7,4,3)),'bone',.62,.05,9+i,foot=l<2,ref=(1,0,0),v=(.05,.45),cap=('scrap',.25))   # snapped side
        for i in range(sh(l,(5,5,3))): 
            x=-.95+i*.46 if l<2 else -.7+i*.7; blob(m,(x,.05,.03),(.20,.24,.17) if l<2 else (.3,.24,.17),'knob',sh(l,(9,6,5)),sh(l,(5,3,2)),i,.14,-.1)
            if l<2: tube(m,[(x,.05,.12),(x+.05,.06,.27),(x+.10,.06,.40+.05*(i%2))],[.075,.055,.001],sh(l,(6,4)),sh(l,(5,3)),'knob',1.5,.05,i,ref=(1,0,0),v=(.2,.6))
        blob(m,(1.02,-.52,.05),(.19,.15,.17),'knob',sh(l,(10,6,5)),sh(l,(5,3,2)),31,.12,-.2); 
        if l<2: blob(m,(1.12,-.36,.05),(.14,.13,.14),'knob',sh(l,(9,5)),sh(l,(5,3)),32,.12,-.2); tube(m,[(1.04,-.48,.08),(.82,-.72,.06),(.56,-.88,.02),(.49,-.93,.0)],[.12,.075,.085,.002],sh(l,(8,5)),sh(l,(7,4)),'bone',1,.06,3,v=(.4,.8))
    return m
def spire(l):
    m=Mesh(); sd=sh(l,(14,8,5,3)); rg=sh(l,(26,13,7,4)); r=np.random.default_rng(2); path=[(0,0,-.2),(.10,.04,.7),(.02,.06,1.6),(-.26,.02,2.5),(-.44,-.05,3.2),(-.36,-.12,3.8)]
    P,_=tube(m,path,[.36,.30,.255,.21,.13,.001] if l<3 else [.4,.32,.25,.18,.02],sd,rg,'bone',1,.05,1,v=(0,.98),groove=.045 if l<2 else 0,aoh=1.)
    if l<3: tube(m,[(.30,.16,-.15),(.50,.24,.45),(.52,.30,.95),(.38,.30,1.42)],[.17,.14,.10,.001],sh(l,(9,6,4)),sh(l,(11,6,4)),'bone',1,.05,2,v=(.1,.75),groove=.04 if l<2 else 0); tube(m,[(-.28,-.20,-.15),(-.50,-.32,.25),(-.55,-.36,.62),(-.46,-.32,.92)],[.13,.11,.075,.001],sh(l,(8,5,4)),sh(l,(9,5,3)),'bone',1,.05,3,v=(.15,.7))
    if l<3:
        for i in range(sh(l,(17,10,3))):   # knobbly growths climbing one side
            t=(i/sh(l,(17,10,3)))**1.35*.62; a=i*2.4+.4; p=spline(path,40)[int(t*39)]; q=np.interp(t,[0,.2,.4,.6,.8,1],[.36,.30,.255,.21,.13,.01]); d=np.array([math.cos(a),math.sin(a),.25]); s=(.17-.13*t)*r.uniform(.75,1.2); blob(m,p+d*q*.82+[0,0,.05],(s,s,s*.95),'knob',sh(l,(8,5,4)),sh(l,(4,2,2)),i,.16,-.15,ax=d,aoh=1.)
        for i in range(sh(l,(9,6,0))):   # dry tendrils
            t=.42+.5*i/9; p=spline(path,40)[int(t*39)]; a=i*2.1; d=np.array([math.cos(a),math.sin(a),0]); q=np.interp(t,[0,.2,.4,.6,.8,1],[.36,.30,.255,.21,.13,.01]); L=r.uniform(.5,1.); tube(m,[p+d*q*.9,p+d*(q+.13)+[0,0,-.02],p+d*(q+.16)+[0,0,-L*.55],p+d*(q+.10)+[0,0,-L]],[.022,.018,.012,.003],sh(l,(4,3)),sh(l,(8,4)),'tendril',1,0,i,ref=(d[1],-d[0],.1),aoh=1.,sway=.5)
        for i,(x,y,s) in enumerate(((.62,-.42,.14),(-.66,.30,.12),(.18,-.62,.10),(-.1,.62,.11))): 
            if l<2: blob(m,(x,y,.01),(s,s*.8,s*.7),'knob',sh(l,(8,5)),sh(l,(4,2)),40+i,.2,-.1)
    return m
def vein(l):
    m=Mesh(); mound=lambda q,t:.19*np.clip(1-q**2.2,0,1)+.035*np.sin(q*9+2*t)*(q>.05)*(1-q)
    field(m,mound,1.08,sh(l,(26,15,9,7)),sh(l,(7,4,2,1)),'earth',1,lambda q:.62+.38*q)
    for i,(p,R) in enumerate((([(.02,.12,-.05),(.06,.14,.5),(-.02,.10,1.02)],.27),([(-.34,-.12,-.02),(-.52,-.20,.34),(-.74,-.26,.66)],.21),([(.38,-.10,-.02),(.58,-.22,.28),(.80,-.30,.50)],.185))):
        sd=sh(l,(16,9,6,4)); rg=sh(l,(9,5,3,2)); P=np.array(p,float); d=U(P[-1]-P[-2]); tube(m,p,[R*1.18,R*.96,R*.93,R*1.02],sd,rg,'bone',1,.05,i,v=(.45,.85),aoh=.8,cap=None if l<2 else ('marrow',.25))
        if l<2:   # broken rim, wall of the shaft, marrow standing proud
            a0=U(np.cross(d,[0,1.,0])); b=np.cross(a0,d); th=np.linspace(0,2*np.pi,sd+1); r=np.random.default_rng(i); jag=np.append(r.uniform(-.02,.13,sd),0); jag[-1]=jag[0]; ring=lambda q,z:P[-1]+d*np.asarray(z)[:,None]+(a0*np.cos(th)[:,None]+b*np.sin(th)[:,None])*R*q; lo,hi,inn=ring(1.0,jag*0-.02),ring(1.0,jag),ring(.74,jag*.7-.01); deep=ring(.72,jag*0-.03); X,Y,w,h=CELL['scrap']; S=sd+1
            V=np.concatenate([lo,hi,inn,deep]); out=U(lo-P[-1]+d*.02); nn=np.concatenate([out,U(out+d),U(d*2-out*.3),-out]); uv=np.concatenate([np.stack([X+6+th/6.2832*(w-12),np.full(S,Y+h-8-k*150)],1) for k in range(4)])/N; F=[g for k in range(3) for j in range(sd) for g in((k*S+j,k*S+j+1,k*S+S+j+1),(k*S+j,k*S+S+j+1,k*S+S+j))]; orient(F,V,nn); m.add(V,nn,uv,ao(V,h=.8),0,F); blob(m,P[-1]-d*.03,(R*.74,R*.74,R*.42),'marrow',sd,sh(l,(4,2)),i,.10,0,ax=d,aoh=.8)
    if l<3:
        r=np.random.default_rng(8)
        for i in range(sh(l,(9,6,3))):
            a=i*2.4+.8; q=r.uniform(.55,.95); s=r.uniform(.05,.10); blob(m,(math.cos(a)*q,math.sin(a)*q,.07*(1-q)+.03),(s,s*.85,s*.8),'marrow' if i%3<2 else 'knob',sh(l,(7,5,4)),sh(l,(3,2,1)),i,.15,-.1)
        for i in range(sh(l,(8,5,0))):
            a=i*2.4; q=r.uniform(.5,1.); p=np.array([math.cos(a)*q,math.sin(a)*q,.14*(1-q)+.02]); e=np.array([math.cos(a+1.4+i),math.sin(a+1.4+i),.35]); L=r.uniform(.12,.26); tube(m,[p-e*L*.4,p+[0,0,.02],p+e*L*.7],[.05,.045,.006],4,3,'bone',.45,0,i,v=(.5,.6),u=(.1,.4))
    return m
def seep(l):
    m=Mesh(); pr=lambda q,t:np.interp(q,[0,.5,.6,.72,.86,1],[.02,.04,.13+.03*math.sin(3*t+1)+.02*math.sin(5*t),.17+.04*math.sin(3*t+1)+.025*math.sin(7*t),.09,0]); qm=[(0,.45,.56,.64,.72,.8,.9,1),(0,.52,.64,.74,.87,1),(0,.6,.74,1),(0,.7,1)][l]
    field(m,pr,1.1,sh(l,(30,17,10,8)),len(qm)-1,'earth',2,lambda q:np.interp(q,[0,.5,.7,1],[.45,.5,.8,1]),edge=.06,rmap=qm)
    dome=lambda q,t:.115+.12*(1-q**2)+.03*q*np.sin(q*7+3*t)*(1-q); r=np.random.default_rng(3); field(m,dome,.72,sh(l,(24,14,9,6)),sh(l,(5,3,2,1)),'ooze',2,lambda q:1-.25*q,edge=.06,z0=0)
    if l<3:
        for i in range(sh(l,(12,7,3))):   # bubbles
            a=i*2.4; q=.12+.5*math.sqrt(i/12); s=r.uniform(.035,.085)*(1 if l<2 else 1.3); blob(m,(math.cos(a)*q*.9,math.sin(a)*q*.9,.115+.12*(1-(q/.72)**2)),(s,s,s*.8),'ooze',sh(l,(9,6,5)),sh(l,(4,2,1)),i,0,-.1)
        for i in range(sh(l,(5,4,2))):   # runs over the rim
            a=i*1.26+.5; d=np.array([math.cos(a),math.sin(a),0]); e=np.array([-d[1],d[0],0]); tube(m,[d*.56+[0,0,.13],d*.76+[0,0,.20]+e*.02,d*.95+[0,0,.085]+e*.04,d*1.06+[0,0,-.0]+e*.03],[.09,.065,.06,.002],sh(l,(8,5,3)),sh(l,(8,5,3)),'ooze',1.5,.08,i,ref=(0,0,1))
        for i,(x,y,a,s) in enumerate(((.36,-.42,.4,1.),(-.44,-.34,2.2,.9),(-.18,.50,4.1,1.05),(.62,.30,5.4,.8),(-.80,.20,1.2,.8),(.10,-.90,3.,.85))[:sh(l,(6,5,3))]):   # curled grubs
            b=np.linspace(-2.1,2.1,6)+a; R=.105*s; z=.25-.11*max(0,(math.hypot(x,y)-.5)/.4); tube(m,[(x+math.cos(q)*R,y+math.sin(q)*R,z) for q in b],[.001,.062*s,.072*s,.07*s,.058*s,.001],sh(l,(8,6,4)),sh(l,(13,7,4)),'grub',1,.02,i,ref=(0,0,1),aoh=.25)
    return m
M={'bone-ribs':ribs,'bone-spire':spire,'marrow-vein':vein,'grub-seep':seep}
if __name__=='__main__':
    OUT=sys.argv[1]
    if len(sys.argv)<3: sheet(OUT+'/_bones')
    for nm,f in M.items():
        d=f'{OUT}/{nm}'; os.makedirs(d,exist_ok=True); tr=[write(f'{d}/{nm}_lod{l}.glb',f(l),'../_bones/',nm,False,nm in('marrow-vein','grub-seep')) for l in range(4)]; v=f(0).get()[0]; json.dump(dict(name=nm,family='prop',height=round(float(v[:,2].max()),2),radius=round(float(np.hypot(v[:,0],v[:,1]).max()),2),tris=tr,textures='../_bones/',states=['snow']),open(d+'/facts.json','w')); print(nm,v.min(0).round(2),v.max(0).round(2),tr)
