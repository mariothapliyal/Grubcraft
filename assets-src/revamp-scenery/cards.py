"""Paints leaf, twig and needle cards from scanned CC0 leaves (ambientCG), one picture per season
on the same layout, so a tree changes season by swapping one texture."""
import cv2,glob,os,math,numpy as np
S=os.environ.get('SCN_WORK','.')
STATES=['spring','summer','autumn','winter','snow','charred']
SS=2  # supersampling

def srgb(h): h=h.lstrip('#'); return np.array([int(h[i:i+2],16) for i in(0,2,4)],np.float32)/255

class Leaf:
    def __init__(s,rgb,a,n): s.rgb,s.a,s.n=rgb,a,n   # base of the leaf at bottom centre, tip up

def leafset(name,rot=0,min_area=6000,keep=None):
    d=f'{S}/acg/{name}'
    rd=lambda k,f: cv2.imread(glob.glob(f'{d}/*{k}*')[0],f)
    c=rd('Color',1)[...,::-1].astype(np.float32)/255; a=rd('Opacity',0).astype(np.float32)/255
    n=rd('NormalGL',1)[...,::-1].astype(np.float32)/127.5-1
    k,lab,st,_=cv2.connectedComponentsWithStats((a>.35).astype('uint8'))
    out=[]
    for i in range(1,k):
        x,y,w,h,ar=st[i]
        if ar<min_area: continue
        m=(lab[y:y+h,x:x+w]==i).astype(np.uint8); m=cv2.dilate(m,np.ones((3,3)))
        L=[c[y:y+h,x:x+w],a[y:y+h,x:x+w]*m,n[y:y+h,x:x+w].copy()]
        # flood the colour outside the leaf so edges carry no backdrop
        b=(L[1]>.8).astype(np.float32)[...,None]; bl=cv2.GaussianBlur(L[0]*b,(0,0),6)/(cv2.GaussianBlur(b,(0,0),6)[...,None]+1e-4)
        L[0]=L[0]*b+bl*(1-b)
        if rot:
            L=[np.rot90(q,rot) for q in L]
            nx,ny=L[2][...,0].copy(),L[2][...,1].copy(); th=rot*math.pi/2; cs,sn=math.cos(th),math.sin(th)
            L[2]=np.stack([nx*cs-ny*sn,nx*sn+ny*cs,L[2][...,2]],-1)
        out.append(Leaf(*[np.ascontiguousarray(q) for q in L]))
    return out if keep is None else [out[i] for i in keep]

def tint(leaf,col,mix=.8,detail=1.):
    """Recolour a scanned leaf, keeping its veins, spots and shading."""
    l=leaf.rgb.mean(-1,keepdims=True); m=(l*leaf.a[...,None]).sum()/leaf.a.sum()
    t=np.clip(np.asarray(col,np.float32)*(1+(l/m-1)*detail),0,1)
    return Leaf(leaf.rgb*(1-mix)+t*mix,leaf.a,leaf.n)

class Canvas:
    def __init__(s,w,h):
        s.w,s.h=w*SS,h*SS; s.rgb=np.zeros((s.h,s.w,3),np.float32); s.a=np.zeros((s.h,s.w),np.float32)
        s.n=np.zeros((s.h,s.w,3),np.float32); s.n[...,2]=1
    def stamp(s,leaf,x,y,ang,length,shade=1.,shadow=.45,width=1.,alpha=1.):
        """Base of the leaf at x,y (pixels, y down), pointing along ang (0 = up, clockwise)."""
        h,w=leaf.a.shape; k=length*SS/h; c,sn=math.cos(ang),math.sin(ang)
        M=np.array([[k*c*width,-k*sn,0],[k*sn*width,k*c,0]],np.float32)
        M[:,2]=[x*SS,y*SS]-M[:,:2]@np.array([w/2,h],np.float32)
        cr=(M[:,:2]@np.array([[0,w,0,w],[0,0,h,h]],np.float32)).T+M[:,2]
        x0,y0=np.maximum(np.floor(cr.min(0)-8).astype(int),0); x1,y1=np.minimum(np.ceil(cr.max(0)+8).astype(int),[s.w,s.h])
        if x1-x0<2 or y1-y0<2: return
        M[:,2]-=[x0,y0]; sz=(int(x1-x0),int(y1-y0))
        # shrink the source first so small leaves do not alias
        W=lambda q:cv2.warpAffine(q,M,sz,flags=cv2.INTER_AREA if k>.5 else cv2.INTER_LINEAR)
        src=(leaf.rgb,leaf.a,leaf.n)
        if k<.5:
            f=max(k*1.4,.02); src=[cv2.resize(q,None,fx=f,fy=f,interpolation=cv2.INTER_AREA) for q in src]
            g=np.array([w/src[1].shape[1],h/src[1].shape[0]],np.float32); M[:,:2]*=g
        a=np.clip(W(src[1]),0,1)*alpha; rgb=W(src[0])*shade; g_=rgb.mean(-1,keepdims=True); rgb=g_+(rgb-g_)*.86; n=W(src[2])
        n=np.stack([n[...,0]*c+n[...,1]*sn,-n[...,0]*sn+n[...,1]*c,n[...,2]],-1)
        R=np.s_[y0:y1,x0:x1]
        if shadow:
            q=cv2.GaussianBlur(a,(0,0),2.5*SS); q=cv2.warpAffine(q,np.float32([[1,0,0],[0,1,3*SS]]),sz)
            s.rgb[R]*=(1-shadow*np.clip(q,0,1))[...,None]
        A=a[...,None]; s.rgb[R]=s.rgb[R]*(1-A)+rgb*A; s.n[R]=s.n[R]*(1-A)+n*A; s.a[R]=s.a[R]*(1-a)+a
    def stem(s,pts,r0,r1,col,jit=.15,rng=None):
        """A tapered round twig through pts."""
        P=np.asarray(pts,np.float32)*SS; m=len(P)
        for i in range(m-1):
            t=i/max(1,m-2); r=(r0*(1-t)+r1*t)*SS; d=P[i+1]-P[i]; L=np.hypot(*d)+1e-6; nx,ny=-d[1]/L,d[0]/L
            for q,sh in((1.,.45),(.72,.75),(.35,1.05)):
                off=np.array([-r*.28*(1-q)]*2); sz=max(1,int(round(2*r*q)))
                a=tuple(((P[i]+off)*16).astype(int).tolist()); b=tuple(((P[i+1]+off)*16).astype(int).tolist())
                cc=np.clip(col*sh*(1+(rng.random()-.5)*jit if rng else 1),0,1)
                cv2.line(s.rgb,a,b,cc.tolist(),sz,cv2.LINE_AA,4)
                if q==1.: cv2.line(s.a,a,b,1.,sz,cv2.LINE_AA,4)
            cv2.line(s.n,a,b,[0,0,1],max(1,int(2*r)),cv2.LINE_AA,4)
    def snow(s,amount,seed,lift=0):
        r=np.random.default_rng(seed); f=np.zeros_like(s.a)
        for o,w in((26,.5),(11,.35),(5,.25)): 
            q=r.random((s.h//(o*SS)+3,s.w//(o*SS)+3)).astype(np.float32); f+=w*cv2.resize(q,(s.w,s.h),interpolation=cv2.INTER_CUBIC)
        # snow lies on the upper edge of what is there
        up=np.clip(s.a-np.roll(s.a,5*SS,0),0,1)*.35
        thick=cv2.GaussianBlur(s.a,(0,0),5*SS)*.25
        m=np.clip((f+up+thick-(1.05-amount))*7,0,1)*np.clip(s.a*1.5,0,1)
        e=m-np.roll(m,-3*SS,0); c=np.array([.90,.93,.97],np.float32)*(1-.35*np.clip(-e,0,1))[...,None]*(.9+.12*f[...,None])
        s.rgb=s.rgb*(1-m[...,None])+c*m[...,None]; s.n=s.n*(1-.6*m[...,None])+np.array([0,.2,.6])*.6*m[...,None]
    def out(s):
        """rgba and normal at final size, colour bled into the empty part."""
        a=cv2.resize(s.a,None,fx=1/SS,fy=1/SS,interpolation=cv2.INTER_AREA)
        A=s.a[...,None]; f=lambda q:cv2.resize((q*A).astype(np.float32),None,fx=1/SS,fy=1/SS,interpolation=cv2.INTER_AREA)
        return bleed(f(s.rgb),a),bleed(f(s.n),a,(0,0,1)),a

def bleed(pm,a,empty=None):
    """pm = colour already multiplied by alpha; pushes it outwards under the see-through part."""
    acc=pm.copy().astype(np.float32); w=a.copy().astype(np.float32); out=np.zeros_like(acc); done=np.zeros_like(w)
    for sg in(0,2,6,20,60):
        p,q=(acc,w) if sg==0 else (cv2.GaussianBlur(acc,(0,0),sg),cv2.GaussianBlur(w,(0,0),sg))
        v=p/np.maximum(q,1e-5)[...,None]; k=np.clip(q*(3 if sg else 1.5),0,1)*(1-done); out+=v*k[...,None]; done+=k
    out+=(np.array(empty if empty else pm.sum((0,1))/max(a.sum(),1),np.float32))*(1-done)[...,None]
    return out

# ------------------------------------------------------------------ branch layouts
def curve(p,ang,L,bend,n=9):
    pts=[np.array(p,float)]
    for i in range(n): a=ang+bend*(i/n); pts.append(pts[-1]+np.array([math.sin(a),-math.cos(a)])*L/n)
    return pts

def branch(w,h,seed,spread=.9,twigs=9,leaves=8,reach=.42,droop=0.):
    """A leafy bough seen flat: stems, and where each leaf hangs."""
    r=np.random.default_rng(seed); st=[]; lv=[]
    main=curve((w*.5,h*.985),r.uniform(-.1,.1),h*.72,r.uniform(-.3,.3),14); st.append((main,w*.011,w*.004))
    for i in range(twigs):
        t=.22+.72*i/(twigs-1); p=main[min(13,int(t*14))]; sd=1 if i%2 else -1
        a=sd*(spread*(1.15-.55*t)+r.uniform(-.15,.15)); L=h*reach*(1.05-.5*abs(t-.45))*r.uniform(.85,1.1)
        c=curve(p,a,L,-sd*r.uniform(.1,.5)+sd*droop,9); st.append((c,w*.0055,w*.002))
        for j in range(leaves):
            u=.18+.82*j/(leaves-1); q=c[min(9,int(u*9.99))]; d=c[min(9,int(u*9.99)+1)]-c[max(0,int(u*9.99)-1)]
            ba=math.atan2(d[0],-d[1]); lv.append((q[0],q[1],ba+(0 if j==leaves-1 else (1 if j%2 else -1)*r.uniform(.4,1.15)),r.uniform(.75,1.15),r.random(),int(r.integers(1e6))))
    for j in range(6):
        q=main[8+j]; lv.append((q[0],q[1],r.uniform(-.9,.9),r.uniform(.8,1.1),r.random(),int(r.integers(1e6))))
    r.shuffle(lv); return st,[tuple([*l[:5],int(l[5])]) for l in lv]

def paint(w,h,layout,leaves,size,bark,state,seed,thin=1.,keep=1.):
    """leaves: dict state -> list of Leaf."""
    st,lv=layout; c=Canvas(w,h); r=np.random.default_rng(seed); bare=state in('winter','snow','charred')
    b=srgb('#17130f') if state=='charred' else srgb(bark)
    for p,r0,r1 in st: c.stem(p,r0*(1.2 if bare else 1)*thin,max(.55,r1*(1.35 if bare else 1)*thin),b,rng=r)
    if bare:   # fine bare twigs where leaves were
        for x,y,a,s,u,k in lv: c.stem(curve((x,y),a,size*h*s*.75,(u-.5)*.9,4),1.0*thin,.55,b,rng=r)
    set_=leaves.get(state)
    if set_:
        m=len(lv)
        for i,(x,y,a,s,u,k) in enumerate(lv):
            if u>(.07 if state=='charred' else keep): continue
            q=i/m; c.stamp(set_[k%len(set_)],x,y,a,size*h*s,shade=.62+.42*q+.12*(u-.5),width=.62+.38*((k//7)%10)/10)
    if state=='snow': c.snow(.38 if not set_ else .34,seed)
    return c.out()

def sum_leaves(ls,cols,mix,detail=1.): return [tint(l,srgb(c),mix,detail) for l in ls for c in cols]

def tuft_leaf(cols,n=70,seed=0,spread=.62,L=512):
    """A brush of pine needles drawn as one 'leaf'."""
    r=np.random.default_rng(seed); W=int(L*1.3); rgb=np.zeros((L,W,3),np.float32); a=np.zeros((L,W),np.float32)
    nm=np.zeros((L,W,3),np.float32); nm[...,2]=1
    cv2.line(rgb,(W//2,L),(W//2,int(L*.35)),srgb('#5a4630').tolist(),12,cv2.LINE_AA); cv2.line(a,(W//2,L),(W//2,int(L*.35)),1.,12,cv2.LINE_AA)
    for i in range(n):
        t=i/n; y=L*(.98-.6*t*r.uniform(.8,1.)); an=(1 if i%2 else -1)*r.uniform(.12,1)*spread*(1.5-.9*t); ln=L*r.uniform(.42,.58)*(1-.2*t)
        x1,y1=W/2+math.sin(an)*ln,y-math.cos(an)*ln; mx,my=(W/2+x1)/2+r.uniform(-9,9),(y+y1)/2
        col=(srgb(cols[r.integers(len(cols))])*r.uniform(.6,1.15)*(.7+.4*t)).clip(0,1)
        pts=np.array([[W/2,y],[mx,my],[x1,y1]],np.float32); pts=(pts*16).astype(np.int32)
        cv2.polylines(rgb,[pts],False,col.tolist(),8,cv2.LINE_AA,4); cv2.polylines(a,[pts],False,1.,8,cv2.LINE_AA,4)
        cv2.polylines(nm,[pts],False,[math.sin(an)*.5,.2,.8],8,cv2.LINE_AA,4)
    return Leaf(rgb,a,nm)
