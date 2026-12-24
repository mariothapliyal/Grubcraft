"""Bushes, ferns, grasses, reeds, flowers and mushrooms on one shared 2K sheet, six seasons and states.
python undergrowth.py OUT sheet|models"""
import sys,os,json,math,cv2,numpy as np
from cards import *
from glb import Mesh,write,U
N=2048
CELL=dict(fern1=(0,0,256,512),fern2=(256,0,256,512),bush1=(512,0,512,512),bush2=(1024,0,512,512),thorn=(1536,0,512,512),grassA=(0,512,512,512),grassB=(512,512,512,512),dry=(1024,512,512,512),sedge=(1536,512,512,512),
 tallA=(0,1024,512,1024),tallB=(512,1024,512,1024),reeds=(1024,1024,512,1024),heather1=(1536,1024,256,512),heather2=(1792,1024,256,512),daisy=(1536,1536,128,128),gold=(1664,1536,128,128),poppy=(1536,1664,128,128),bell=(1664,1664,128,128),cap=(1792,1536,256,256),stalk=(1536,1792,256,256),gills=(1792,1792,256,256))
r0=np.random.default_rng
def sheet(OUT):
    os.makedirs(OUT,exist_ok=True); alb={s:np.zeros((N,N,4),np.float32) for s in STATES}; nrm=np.zeros((N,N,3),np.float32); nrm[...,2]=1; orm=np.ones((N,N,3),np.float32)*[1,.8,0]
    def put(cell,st,rgb,n,a,main=False):
        x,y,w,h=CELL[cell]; a=a.copy(); a[:3]=0;a[:,:3]=0;a[:,-3:]=0; alb[st][y:y+h,x:x+w]=np.dstack([rgb,a])
        if main: nrm[y:y+h,x:x+w]=n; orm[y:y+h,x:x+w,0]=np.clip(.55+.5*cv2.GaussianBlur(rgb.mean(-1),(0,0),5)/max(.05,rgb.mean()),0,1)
    oval=leafset('LeafSet024'); wil=leafset('LeafSet013'); bl=leafset('Foliage001',min_area=5000); seeds=[l for l in leafset('Foliage002',min_area=1500) if l.a.shape[0]>900 and l.a.shape[0]>3*l.a.shape[1]]; reed=leafset('Foliage006',min_area=4000,keep=None); fl=leafset('FlowerSet001'); fine=leafset('LeafSet002')
    T=sum_leaves
    # ferns: narrow scanned leaves as leaflets down an arching frond
    def frond(seed):
        r=r0(seed); m=curve((128,506),0,470,r.uniform(-.12,.12),24); lv=[]
        for i in range(3,25):
            t=i/24; q=m[i]; 
            for sd in(-1,1): lv.append((q[0],q[1],sd*(1.35-.45*t),(math.sin(math.pi*min(1,.18+.86*t))**.8+.06)*r.uniform(.92,1.08),r.random(),int(r.integers(1e6))))
        lv.append((m[-1][0],m[-1][1],0,.3,.1,1)); return [(m,2.6,1.)],lv
    fc=dict(spring=T(wil,['#7f9c44','#90ab4e'],.9,.5),summer=T(wil,['#4d6c2e','#587a34','#41602a'],.92,.5),autumn=T(wil,['#a87a34','#94642a','#b58d40'],.92,.5),winter=T(wil,['#6b4a2c','#7a5836'],.95,.5),snow=T(wil,['#6b4a2c','#7a5836'],.95,.5),charred=T(wil,['#1b1613'],1.))
    bush=dict(spring=T(oval,['#84a345','#93b04f'],.8),summer=T(oval,['#4c6b2e','#587a35','#415f2a'],.85),autumn=T(oval,['#a3642a','#b8863a','#8c4a28'],.88),charred=T(oval,['#1b1613'],1.))
    for c,seed in(('fern1',1),('fern2',2)):
        for s in STATES: put(c,s,*paint(256,512,frond(seed),fc,.235,'#5a5a2c',s,seed,keep=1. if s in('spring','summer','autumn') else .72),main=s=='summer')
    for c,seed,sp in(('bush1',3,.95),('bush2',4,1.15)):
        for s in STATES: put(c,s,*paint(512,512,branch(512,512,seed,sp,12,10,.44),bush,.115,'#4c3f33',s,seed),main=s=='summer')
    # thorn scrub: grey tangle, thorns, a few dry leaves
    for s in STATES:
        r=r0(5); c=Canvas(512,512); b=srgb('#17130f' if s=='charred' else '#8a7a66'); pts=[]
        for i in range(9):
            p=curve((256+r.uniform(-20,20),506),r.uniform(-.75,.75),r.uniform(330,470),r.uniform(-1.3,1.3),14); c.stem(p,3.4,1.4,b,rng=r); pts.append(p)
            for k in range(5): q=p[3+2*k]; e=curve(q,r.uniform(-1.6,1.6),r.uniform(70,150),r.uniform(-1,1),7); c.stem(e,1.8,.8,b,rng=r); pts.append(e)
        for p in pts:
            for q in p[1:]:
                for _ in range(2): c.stem(curve(q,r.uniform(-3.1,3.1),r.uniform(8,17),0,2),1.3,.55,b*.8,rng=r)
        lv={'spring':'#8f9455','summer':'#8c8a58','autumn':'#9a7440'}.get(s)
        if lv:
            L=T(oval,[lv],.9)
            for i in range(70): p=pts[r.integers(len(pts))]; q=p[r.integers(2,len(p))]; c.stamp(L[r.integers(len(L))],*q,r.uniform(-2,2),r.uniform(16,26),shade=r.uniform(.7,1.1),width=.6)
        if s=='snow': c.snow(.36,5)
        put('thorn',s,*c.out(),main=s=='summer')
    # grasses
    def tuft(cell,w,h,n,length,spread,cols,seed,width=1.,heads=0,headcol=None,bend=.0,headlen=.4,cat=0,lean=.0):
        for s in STATES:
            r=r0(seed); c=Canvas(w,h); L=T(bl[:8],cols[s],.93,.8); H=T(seeds,headcol[s],.8) if heads and s!='charred' else []
            snow_flat=.55 if s in('winter','snow') else (.4 if s=='charred' else 1)
            for i in range(n):
                q=i/n; u=r.uniform(-1,1); x=w*(.5+.34*u); a=u*spread+r.normal(0,.12); ln=h*length*r.uniform(.55,1.)*(1-.18*abs(u)); 
                keep=r.random()<(1 if s not in('snow','charred') else .8); wd=width*r.uniform(.8,1.3); k=int(r.integers(len(L))); sh=.5+.55*q; fl_=r.uniform(.75,1.15) if snow_flat<1 else 1
                if keep: c.stamp(L[k],x,h*.995,a*fl_*(1.25 if snow_flat<1 else 1),ln*(.85 if snow_flat<1 else 1)*(.6 if s=='charred' else 1),shade=sh,width=wd,shadow=.3)
                if heads and i%max(1,n//heads)==0 and s not in('charred',) and not(s=='spring' and i%3): c.stamp(H[int(r.integers(len(H)))],x,h*.995,a*.7,h*min(.98,length*1.12)*r.uniform(.85,1.),shade=.85+.25*q,width=1.5,shadow=.15)
                if cat and i%(n//cat)==0 and s!='charred':
                    e=curve((x,h*.995),a*.4,h*.86*r.uniform(.85,1.),a*.25,14); c.stem(e,2.4,1.6,srgb('#7d7f45' if s in('spring','summer') else '#8f7a4c'),rng=r); hd=np.array(e[-4:]); hd=np.array(e[10:14]); c.stem(hd,8.5,8.,srgb('#5a3a22'),rng=r); c.stem(e[13:15],1.5,.8,srgb('#8f7a4c'),rng=r)
            if s=='snow': c.snow(.34,seed)
            put(cell,s,*c.out(),main=s=='summer')
    G=lambda sp,su,au,wi:dict(spring=sp,summer=su,autumn=au,winter=wi,snow=wi,charred=['#1c1714','#2a231d'])
    green=G(['#7fa044','#8eae4e'],['#5b7a35','#6b8a3e','#4e6c30'],['#8c8a45','#a0924c','#74793c'],['#8f8458','#a39768'])
    tall=G(['#7c9a48','#8aa852'],['#7a8a45','#8d9850','#6a7c3c'],['#b09a56','#c0a862','#9c8a4c'],['#a8976a','#b8a87c']); straw=G(['#a39c5a','#8f9650'],['#b3a164','#a3925a','#c2b074'],['#b89c5c','#a88a4e'],['#a8966a','#b5a47a'])
    sed=G(['#7f9a48','#90a850'],['#76863c','#879546','#66783a'],['#a88c48','#94803f'],['#94835a','#a39368']); rd=G(['#84a050','#92ac58'],['#66803e','#768f48','#587236'],['#b0954e','#a08848'],['#b09c68','#a08c5c'])
    hc=dict(spring=['#a8a070'],summer=['#c0a878','#b09868'],autumn=['#c8b080'],winter=['#b0a07a'],snow=['#b0a07a'])
    tuft('grassA',512,512,58,.86,.62,green,11,1.0); tuft('grassB',512,512,46,.8,.85,green,12,1.05); tuft('dry',512,512,70,.86,.8,straw,13,.6,heads=6,headcol=hc); tuft('sedge',512,512,66,.92,.95,sed,14,.85)
    tuft('tallA',512,1024,64,.80,.26,tall,15,.62,heads=12,headcol=hc); tuft('tallB',512,1024,58,.76,.34,tall,16,.66,heads=14,headcol=hc); tuft('reeds',512,1024,44,.93,.2,rd,17,.85,cat=5)
    # heather: fine sprigs with flower spikes
    for c_,seed in(('heather1',21),('heather2',22)):
        for s in STATES:
            r=r0(seed); c=Canvas(256,512); b=srgb('#17130f' if s=='charred' else '#5a4636')
            fol={'spring':['#6f8248'],'summer':['#55683a','#4a5c34'],'autumn':['#6a5a34','#5a5230'],'winter':['#5c4c34','#4e4630'],'snow':['#5c4c34'],'charred':['#1b1613']}[s]; F=T(fine,fol,.95,.7); P=T(fine,{'summer':['#a0608c','#8c4f80','#b87aa4'],'autumn':['#9a6a78','#a87a70']}.get(s,fol),.95,.6)
            for i in range(13):
                p=curve((128+r.uniform(-14,14),506),r.uniform(-.42,.42),r.uniform(330,480),r.uniform(-.4,.4),16); c.stem(p,2.,.9,b,rng=r)
                for j in range(3,17):
                    for sd in(-1,1): 
                        if s=='charred' and r.random()<.75: continue
                        X=P if j>8 else F; c.stamp(X[int(r.integers(len(X)))],*p[j],sd*r.uniform(.35,.9),r.uniform(30,46)*(1.15-.5*j/16),shade=.6+.45*i/13,width=.75)
            if s=='snow': c.snow(.34,seed)
            put(c_,s,*c.out(),main=s=='summer')
    # flower heads (gone in winter)
    for nm,col,k in(('daisy',None,0),('gold','#e0b030',1),('poppy','#b03022',2),('bell','#7a62b0',3)):
        for s in STATES:
            c=Canvas(128,128)
            if s in('spring','summer') or (s=='autumn' and k==1):
                f=fl[k]; c.stamp(f if col is None else Leaf(tint(f,srgb(col),.93,.6).rgb,f.a,f.n),64,122,0,116,shadow=0)
                if col is not None: cv2.circle(c.rgb,(64*SS,64*SS),13*SS,srgb('#3a2a1a' if k==2 else '#b88a28').tolist(),-1,cv2.LINE_AA)
            put(nm,s,*c.out(),main=s=='summer')
    # mushrooms: cap (seen from above, centre = top), stalk, gills
    r=r0(9); y,x=np.mgrid[0:256,0:256].astype(np.float32); q=np.hypot(x-128,y-128)/126; an=np.arctan2(y-128,x-128); nz=cv2.resize(r.random((24,24)).astype(np.float32),(256,256),interpolation=cv2.INTER_CUBIC); fn=cv2.GaussianBlur(r.random((256,256)).astype(np.float32),(0,0),1.5); fn=(fn-fn.mean())/fn.std()
    cap=srgb('#b9772a')*(1-np.clip(q,0,1)[...,None]**2)+srgb('#8c8a3a')*np.clip(q,0,1)[...,None]**2; cap*=(.75+.35*nz+.05*fn)[...,None]; sp=np.zeros((256,256),np.float32)
    for i in range(46): a,d=r.uniform(0,6.28),r.uniform(.05,.9)*118; cv2.circle(sp,(int(128+math.cos(a)*d),int(128+math.sin(a)*d)),int(r.integers(3,8)),1.,-1,cv2.LINE_AA)
    cap=cap*(1-sp[...,None]*.85)+srgb('#ece2c4')*(.85+.1*fn[...,None])*sp[...,None]*.85
    st=srgb('#d8cba8')*(.72+.2*nz+.12*np.sin(x*.5+nz*5)*.6)[...,None]; gl=srgb('#b8ab80')*(.55+.35*np.abs(np.sin(an*36)))[...,None]
    for s in STATES:
        for nm,im in(('cap',cap),('stalk',st),('gills',gl)):
            X,Y,w,h=CELL[nm]; i=im.copy()
            if s=='charred': i=i.mean(-1,keepdims=True)*srgb('#3a322c')
            if s=='autumn' and nm=='cap': i=i*[1.05,.85,.8]
            if s=='snow' and nm=='cap': k=np.clip((1.05-q+.3*(nz-.5))*5,0,1)[...,None]; i=i*(1-k)+np.array([.92,.94,.97])*k
            alb[s][Y:Y+h,X:X+w]=np.dstack([np.clip(i,0,1),np.ones((h,w))])
    X,Y,w,h=CELL['cap']; H=cv2.GaussianBlur(sp,(0,0),1.5); gx=cv2.Sobel(H,5,1,0);gy=cv2.Sobel(H,5,0,1); nrm[Y:Y+h,X:X+w]=np.dstack([-gx*.5,gy*.5,np.ones_like(gx)]); orm[Y:Y+h,X:X+w]=[1,.42,0]
    nrm/=np.maximum(np.linalg.norm(nrm,axis=-1,keepdims=True),1e-4)
    w8=lambda f,q:cv2.imwrite(f'{OUT}/{f}.png',(np.clip(q,0,1)*255+.5).astype('uint8')[...,[2,1,0]+([3] if q.shape[2]==4 else [])],[cv2.IMWRITE_PNG_COMPRESSION,6])
    for s in STATES: w8('albedo_'+s,alb[s])
    if 'summer' in STATES: w8('albedo',alb['summer']); w8('normal',nrm*.5+.5); w8('orm',orm); cv2.imwrite(f'{OUT}/team.png',np.zeros((1024,1024),'uint8'))

# ------------------------------------------------------------------ models
def quadstrip(m,p,d,n,L,W,cell,droop,nl,nw,fold,H,c,up=.6,sway=1.):
    X,Y,w,h=CELL[cell]; d=U(np.asarray(d,float)); n=U(np.asarray(n,float)-d*(d@n)); x=np.cross(d,n); V=[];UV=[];Nn=[];S=[];A=[]
    for i in range(nl+1):
        t=i/nl; q=np.asarray(p,float)+d*L*t*(1-.12*droop*t)+np.array([0,0,-droop*L*t*t])
        for j in range(nw+1):
            u=j/nw-.5; v=q+x*u*W-n*abs(u)*2*fold*W; V.append(v); UV.append(((X+3+(u+.5)*(w-6))/N,(Y+h-2-t*(h-5))/N)); Nn.append(U(U(v-c)*.5+n*.3+np.array([0,0,up]))); S.append(sway*t); A.append(.55+.45*min(1,max(0,v[2]+.02)/(H*.75)))
    k=nw+1; f=[g for i in range(nl) for j in range(nw) for g in((i*k+j,i*k+j+1,i*k+k+j+1),(i*k+j,i*k+k+j+1,i*k+k+j))]; m.add(V,np.array(Nn),UV,np.array(A).clip(.3,1),S,f)
def tuft_model(lod,cells,H,W,R,counts,lean,droop,seed,flowers=None):
    m=Mesh(); r=r0(seed); n=counts[lod]; grow=[1,1.08,1.2,1.3][lod]; c=np.array([0,0,-.3*H])
    for i in range(n):
        a=i*2.39996*(1 if n>3 else 1)+(0 if n>3 else i*(math.pi/n-2.39996)); rad=R*.85*math.sqrt(i/n)*(1 if n>3 else .1); h=np.array([math.cos(a),math.sin(a),0]); l=lean*(.1+1.25*rad/max(R,1e-3))*(1 if n>3 else 2.)
        d=h*math.sin(l)+np.array([0,0,math.cos(l)]); nn=np.array([0,0,1.])*math.sin(l)*1-h*math.cos(l); nn=-nn; k=r.uniform(.85,1.12)
        quadstrip(m,h*rad+np.array([0,0,-.02]),d,nn,H*k/max(.6,math.cos(l*.7)),W*k*grow,cells[i%len(cells)],droop,2 if lod==0 else 1,1,0,H,c)
    if flowers:
        q=r0(seed+1)
        for i in range([13,8,4,2][lod]):
            a=q.uniform(0,6.28); d=q.uniform(.1,1)**.6*R*1.9; z=H*q.uniform(.72,1.05); s=q.uniform(.045,.065)*[1,1.15,1.5,2][lod]; X,Y,w,h=CELL[flowers[i%len(flowers)]]; p=np.array([math.cos(a)*d,math.sin(a)*d,z]); t=U(np.array([math.cos(a)*.4,math.sin(a)*.4,1])); x=U(np.cross([0,1.,0],t)); y=np.cross(t,x)
            m.add([p-x*s-y*s,p+x*s-y*s,p+x*s+y*s,p-x*s+y*s],t,[((X+2)/N,(Y+h-2)/N),((X+w-2)/N,(Y+h-2)/N),((X+w-2)/N,(Y+2)/N),((X+2)/N,(Y+2)/N)],1,1,[(0,1,2),(0,2,3)])
    return m
def dome(lod,cells,H,R,counts,size,seed,up=.35,aspect=1.,stem=True,wild=.2):
    m=Mesh(); r=r0(seed); n=counts[lod]; k=[1,1.25,1.75,2.3][lod]; c=np.array([0,0,H*.1])
    lobes=[(np.array([math.cos(b),math.sin(b),0])*R*.32,s) for b,s in((.4,1.),(2.6,.82),(4.5,.9))] if n>8 else [(np.zeros(3),1.)]
    for i in range(n):
        o,sc=lobes[i%len(lobes)]; j=i//len(lobes); M=max(1,n//len(lobes)); z=1-(j+.4)/M*1.0; a=j*2.39996+i; q=np.array([math.cos(a)*math.sqrt(max(0,1-z*z)),math.sin(a)*math.sqrt(max(0,1-z*z)),z]); q=U(q+r.normal(0,wild,3)); q[2]=abs(q[2]); s=size*k*r.uniform(.85,1.15); p=o+q*[R*.62*sc,R*.62*sc,H*.8*sc]
        t=np.cross(q,r.normal(0,1,3)); d=U(U(t)*(.55 if i%2 else .1)+q+[0,0,up]); nn=U(q+r.normal(0,.3,3)+[0,0,.3]) if i%2 else U(np.cross(d,r.normal(0,1,3))+q*.4); b=p-d*s*.62; b[2]=max(b[2],-.03)
        quadstrip(m,b,d,nn,s,s*aspect,cells[i%len(cells)],.18,2 if lod==0 else 1,1,0,H,c,.5,.9)
    return m
def fern(lod):
    m=Mesh(); r=r0(3); n=[13,10,8,4][lod]
    for i in range(n):
        a=i*2.39996; h=np.array([math.cos(a),math.sin(a),0]); e=1.2-.45*(i/n)+r.uniform(-.08,.08); d=h*math.cos(e)+np.array([0,0,math.sin(e)]); nn=np.array([0,0,1.])*math.cos(e)-h*math.sin(e); L=.82*r.uniform(.85,1.1)
        quadstrip(m,h*.02,d,nn,L,L*.5*[1,1.08,1.3,2.][lod],('fern1','fern2')[i%2],.42,[5,3,2,1][lod],2 if lod<2 else 1,.12 if lod<2 else 0,.6,np.array([0,0,-.3]),.7)
    return m
def glowcap(lod):
    m=Mesh(); sd=[14,9,6,4][lod]; rg=[5,3,2,1][lod]; H=.6
    for (x,y,h,R,tx,ty) in [(0,0,.5,.19,.05,-.03),(.21,.09,.36,.14,.12,.05),(-.19,.08,.31,.13,-.12,.04),(.06,-.21,.25,.115,.04,-.13),(-.14,-.16,.17,.085,-.08,-.1),(.23,-.13,.14,.07,.09,-.06)][:6 if lod<3 else 3]:
        th=np.linspace(0,2*np.pi,sd+1); ring=np.stack([np.cos(th),np.sin(th),0*th],1); X,Y,w,hh=CELL['stalk']; P=[np.array([x+tx*t*t,y+ty*t*t,-.03+(h+.03)*t]) for t in np.linspace(0,1,3 if lod<2 else 2)]; sr=[R*.36,R*.24,R*.22] if lod<2 else [R*.33,R*.22]
        k=sd+1; V=np.concatenate([p+ring*q for p,q in zip(P,sr)]); UV=np.concatenate([np.stack([(X+3+th/6.2832*(w-6))/N,np.full(k,(Y+hh-3-t*(hh-6))/N)],1) for t in np.linspace(0,1,len(P))])
        if lod<3: m.add(V,np.tile(ring,(len(P),1)),UV,np.repeat(np.linspace(.6,.6,len(P)),k),0,[f for i in range(len(P)-1) for j in range(sd) for f in((i*k+j,i*k+j+1,i*k+k+j+1),(i*k+j,i*k+k+j+1,i*k+k+j))])
        ax=U(np.array([tx*1.6,ty*1.6,1])); u=U(np.cross([0,1.,0],ax)); v=np.cross(ax,u); top=P[-1]; X,Y,w,hh=CELL['cap']; V=[top+ax*R*.62];Nn=[ax];UV=[((X+128)/N,(Y+128)/N)]
        for i in range(1,rg+1):
            f_=i/rg*1.62; rr=math.sin(min(f_,1.57))*R*(1 if f_<1.57 else .985); z=math.cos(f_)*R*.62
            for t in th[:-1]: e=u*math.cos(t)+v*math.sin(t); V.append(top+e*rr+ax*z); Nn.append(e*math.sin(f_)+ax*max(.05,math.cos(f_))); UV.append(((X+128+math.cos(t)*122*i/rg)/N,(Y+128-math.sin(t)*122*i/rg)/N))
        F=[(0,1+j,1+(j+1)%sd) for j in range(sd)]+[g for i in range(rg-1) for j in range(sd) for g in((1+i*sd+j,1+(i+1)*sd+j,1+(i+1)*sd+(j+1)%sd),(1+i*sd+j,1+(i+1)*sd+(j+1)%sd,1+i*sd+(j+1)%sd))]; m.add(V,Nn,UV,1,.1,F)
        if lod<2:
            X,Y,w,hh=CELL['gills']; V=[top+ax*R*.1]+[top+(u*math.cos(t)+v*math.sin(t))*R*.97-ax*R*.03 for t in th[:-1]]; m.add(V,-ax,[((X+128)/N,(Y+128)/N)]+[((X+128+math.cos(t)*122)/N,(Y+128+math.sin(t)*122)/N) for t in th[:-1]],.5,.1,[(0,1+(j+1)%sd,1+j) for j in range(sd)])
    return m
M={'grass-clump':lambda l:tuft_model(l,['grassA','grassB'],.36,.40,.17,(11,7,4,2),.75,.18,1),'tall-grass':lambda l:tuft_model(l,['tallA','tallB'],.98,.52,.22,(13,8,4,2),.42,.12,2),'reeds':lambda l:tuft_model(l,['reeds'],1.05,.52,.2,(10,6,3,2),.3,.04,3),
 'dry-grass':lambda l:tuft_model(l,['dry'],.4,.42,.15,(11,7,4,2),.8,.2,4),'sedge':lambda l:tuft_model(l,['sedge'],.52,.56,.14,(12,7,4,2),.95,.35,5),'wildflowers':lambda l:tuft_model(l,['grassB','grassA'],.32,.38,.18,(8,5,3,2),.75,.15,6,['daisy','gold','daisy','poppy','bell']),
 'leafy-bush':lambda l:dome(l,['bush1','bush2'],.72,.62,(57,30,12,5),.46,7),'heather':lambda l:dome(l,['heather1','heather2'],.36,.52,(54,27,12,5),.33,8,.6,.6),'thorn-scrub':lambda l:dome(l,['thorn'],.62,.56,(33,18,9,4),.56,9,.4,1.,wild=.45),'fern':fern,'glowcap':glowcap}
def models(OUT):
    for nm,f in M.items():
        d=f'{OUT}/{nm}'; os.makedirs(d,exist_ok=True); tr=[write(f'{d}/{nm}_lod{l}.glb',f(l),'../_undergrowth/',nm,True) for l in range(4)]; v=f(0).get()[0]; json.dump(dict(name=nm,family='plant',height=round(float(v[:,2].max()),2),radius=round(float(np.hypot(v[:,0],v[:,1]).max()),2),tris=tr,textures='../_undergrowth/',states=STATES),open(d+'/facts.json','w')); print(nm,v.min(0).round(2),v.max(0).round(2),tr)
if __name__=='__main__':
    if len(sys.argv)>3: STATES=[sys.argv[3]]   # one state only
    if sys.argv[2]=='models': models(sys.argv[1])
    elif len(sys.argv)>3: sheet(sys.argv[1]+'/_undergrowth')
    else:   # the six states in parallel
        import subprocess
        p=[subprocess.Popen([sys.executable,__file__,sys.argv[1],'sheet',s]) for s in STATES]; sys.exit(max(q.wait() for q in p))
