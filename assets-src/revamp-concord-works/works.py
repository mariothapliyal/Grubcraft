"""Carrion Concord field works: bridge set, Ossuary Dam, bone ramp, bone stakes, coffin barricade.

  SCAN=<scans from fetch_scans.py>/t python works.py OUT_DIR [bridge weir earth-ramp stakes barricade]

Piece names, heights, widths and pivots are the game's own (crates/gc_game/src/{bridge,dam,ramp}_kit.rs) and the
same as the Ember set. Working axes: Z up, the lane runs along Y (the game's +z is -Y here), outer side +X.
Every piece is one 'look' of the kit, so a whole set shares one sheet."""
import sys, kit
from kit import *
from parts import rect, rz, rx, ry, crate, barrel, lamp_head, sheet, PI
DECK,TH,RX,RAIL=.28,.07,.56,.70
DEPTH=dict(short=.6,mid=1.1,tall=1.7)
kit.MATS['earth']=('ground',1.3,'#40342A',.75,.75,.14,0,None,.4)       # trodden, not cracked mud
_skull=Look.skull
def skull(L,c,r_,*a,**k):
    _skull(L,c,r_,*a,**k)
    if L.lod==2: L.box('bone',c,(r_*1.1,r_*1.1,r_*1.5),key='skin%d'%(r_*200),dens=.3)      # closes the gaps of the far skull
Look.skull=skull
K={}                                     # set -> [(piece, function)]
def P(kit_,name,f,*a,**k): K.setdefault(kit_,[]).append((name,lambda L:f(L,*a,**k)))

# ------------------------------------------------------------------ small parts
def collar(L,c,r,h=.05,axis=(0,0,1),mat='iron'):
    if L.lod<2: a=V(*axis); L.lathe(mat,V(*c)-a*h/2,[(r*.9,0),(r,.004),(r,h-.004),(r*.9,h)],10,axis=axis,cap=True,key='col%s%d_%d'%(mat,r*500,h*100))
def rivets(L,pts,n,r=.011,mat='iron'):
    if L.lod==0:
        for p in pts: L.lathe(mat,p,[(r,0),(r*.8,r*.6),(0.001,r*.8)],6,axis=n,key='rivet'+mat)
def legbone(L,a,b,r,fl=1.45,key=None,seg=10):
    """a great beast's leg bone from a to b: smooth shaft, flared ends, closed"""
    a,b=V(*a),V(*b); l=np.linalg.norm(b-a); t=np.array([0,.02,.09,.22,.5,.78,.91,.98,1]); f=np.array([.80,1.,.92,.70,.64,.70,.92,1.,.80])*fl
    if L.lod>1: t,f=t[[0,-1]],np.array([1.,1.])
    L.tube('bone',a+(b-a)*t[:,None],r*f,seg,key=key or 'leg%d_%d'%(r*500,l*10),nv=4,cap=True,lodseg=(1,.7,.5,.5))
def board(L,mat,a,b,w,t,jag='',key=None):
    """a plank from a to b, w wide in y, top at the points' height; jag '0','1': that end is snapped"""
    a,b=V(*a),V(*b); d=b-a; l=np.linalg.norm(d); u=d/l; y=V(0,1,0); n=np.cross(u,y); n*=np.sign(n[2]); R=np.stack([u,np.cross(n,u),n],1); q=rnd(*np.round(a,2),*np.round(b,2))
    if not jag or L.lod>1: L.box(mat,(a+b)/2-n*t/2,(l,w,t),rot=R,bev=.006,key=key or '%sbd%d_%d'%(mat,l*20,w*100),nv=5,grain='u'); return
    for i in range(3):
        e0=q.uniform(.0,.12) if '0' in jag else 0; e1=q.uniform(.0,.12) if '1' in jag else 0; p0,p1=a+u*e0,b-u*e1; m=np.linalg.norm(p1-p0); o=y*(i-1)*w/3
        L.box(mat,(p0+p1)/2-n*(t/2+.002*i)+o,(m,w/3-.001,t),rot=R,key='%sjg%d'%(mat,m*10),nv=4,grain='u')
def pennant(L,c,w,h,face=(1,0,0),mat='team',tails=True):
    """a small hanging cloth whose top middle is c, seen from both sides"""
    f=nrm(face); s=np.cross(UP,f); n,m={0:(7,6),1:(4,3),2:(2,2),3:(2,2)}[L.lod]; U,W=np.meshgrid(np.linspace(-.5,.5,n),np.linspace(0,1,m)); lo=(1-W)
    ln=h*(1-(.22*np.abs(np.cos(U*2*PI)) if tails and L.lod<2 else 0)); Q=V(*c)+s*(U*w*(1-.1*lo))[...,None]-UP*(lo*ln)[...,None]+f*((.012+.018*np.sin(U*9+1.)*lo+.02*lo*np.sin(lo*3))[...,None])
    sheet(L,mat,Q,'pen%s%d_%d'%(mat,w*100,h*100),dens=1.1)
def tag(L,c,face,s=.09):
    """a sealed toll notice"""
    if L.lod<2: f=nrm(face); x=np.cross(UP,f); R=np.stack([x,-f,UP],1)@ry(.06); L.box('paper',V(*c)+f*.003,(s,.004,s*1.4),rot=R,key='tag'); L.lathe('wax',V(*c)+f*.004-UP*s*.4,[(.018,0),(.015,.007)],7,axis=f,cap=True,key='seal')
def spike(L,a,b,r,mat='bone',bend=.0,side=(1,0,0)):
    """a long bone ground to a point at b"""
    a,b=V(*a),V(*b); t=np.linspace(0,1,7); Q=a+(b-a)*t[:,None]+V(*side)*(np.sin(t*PI)*bend)[:,None]; rr=r*np.interp(t,[0,.12,.3,.6,.85,1],[1.25,1.05,.86,.80,.5,.03])
    L.tube(mat,Q,rr,8,key='spike%d%s'%(r*1000,mat),nv=4,cap=True,lodseg=(1,.75,.5,.5))
def nails(L,x,ys,z=DECK):
    if L.lod==0:
        for y in ys: L.lathe('brass',(x,y,z-.004),[(.011,0),(.008,.004),(.001,.005)],6,key='nail')
def blocks_(L,mat,x0,x1,y0,y1,z0,z1,n,ax=1,gap=.006,bev=.012,jit=.004,skip='',seed=0):
    """a course of n dressed blocks"""
    r=rnd('bl',seed,round(z0,2),round(x0,2),round(y0,2)); lo,hi=(y0,y1) if ax else (x0,x1); c=lo+(hi-lo)*(np.arange(1,n)+r.uniform(-.14,.14,n-1))/n; c=np.r_[lo,c,hi]
    if L.lod>1: c=np.array([lo,hi])
    for a,b in zip(c,c[1:]):
        j=r.uniform(-jit,0); q=(x0,x1+(j if ax else 0),a+gap/2,b-gap/2,z0,z1) if ax else (a+gap/2,b-gap/2,y0,y1,z0,z1); L.box(mat,((q[0]+q[1])/2,(q[2]+q[3])/2,(q[4]+q[5])/2),(q[1]-q[0],q[3]-q[2],q[5]-q[4]),bev=bev,skip=skip,key='%sbk%d_%d_%d'%(mat,round((q[1]-q[0])*25),round((q[3]-q[2])*25),round((z1-z0)*50)),nv=3)
def ossuary(L,x,y0,y1,z0,s=1,rows=1,r=.075,ends=True,seed=0):
    """a niche packed with skulls over knuckle ends, in a wall face at x looking to s*x"""
    n=max(1,int((y1-y0)/(r*2.05))); f=(s,0,0); q=rnd('oss',seed,x)
    for j in range(rows):
        for i in range(n):
            y=y0+(y1-y0)*(i+.5)/n; z=z0+r*1.2+j*r*2.5
            if L.lod<3: L.skull((x+s*.0,y,z),r,f,tilt=q.uniform(-.12,.12),minl=1)
# ================================================================== bridge
def deck(L,kind,half=False,k0=0):
    ws=dict(b=[.17,.12,.15,.13,.16,.14,.13],c=[.125]*8).get(kind,[1/7]*7); r=rnd('deck',kind); burnt=kind=='burnt'; m0='char' if burnt else 'plank'
    if L.lod==3 and not half: L.box(m0,(0,0,DECK-TH/2),(1,1,TH),key='dkfar'+m0,grain='u'); return
    y=-.5
    for i,w in enumerate(ws):
        yc=y+w/2; y+=w; z=DECK-.003*r.random()-.001; x0,x1=-.5+.006*r.random(),.5-.006*r.random(); m=m0
        if half and i>=4: continue
        q=lambda a,b,d0=0,d1=0,jag='',mt=None:board(L,mt or m,(a,yc,z+d0),(b,yc,z+d1),w-.010,TH,jag)
        if kind=='b' and i in(1,4):            # long bones laid side by side in the gap of a lost board
            for d in(-1,1): L.femur((-.5,yc+d*w*.24,DECK-.038),(.5,yc+d*w*.24,DECK-.038),.0100 if 0 else .0115)
            L.box('timber',(0,yc,DECK-.060),(1,w-.012,.02),key='bbed',grain='u'); continue
        if kind=='c' and i in(2,5): q(x0,.1,mt='rawwood' if i==2 else 'ink'); q(.108,x1); continue
        if kind=='broken':
            if i==2: q(x0,-.30,jag='1'); continue
            if i==3: q(x0,-.02,0,-.02,'1'); q(.33,x1,jag='0'); continue
            if i==4: q(x0,.02,jag='1'); q(.10,x1-.02,-.24,-.005,'0'); continue
        if burnt:
            if i==1: q(x0,-.18,0,-.03,'1'); continue
            if i==5: q(.22,x1,-.02,0,'0'); continue
            if i==3: q(x0,.12,jag='1'); q(.20,x1,-.17,-.01,'0'); continue
            if i==6: x0+=.14
        q(x0,x1)
    if kind in 'abc' and L.lod<2:             # iron wear straps let in flush, nailed with brass
        for x in(-.34,.34): L.box('iron',(x,(-.5+(.07 if half else .5))/2,DECK-.004),(.045,.57 if half else 1,.010),skip='-z',key='strap%d'%half); nails(L,x,np.arange(-.43,.05 if half else .5,.143),DECK+.001)
def stringer(L,x=0.):
    L.box('timber',(x,0,.155),(.12,1,.11),key='string')
    for y in(-.42,.42):
        if L.lod<2: L.box('iron',(x,y,.155),(.134,.05,.124),key='strband'); rivets(L,[(x+s*.067,y,.155) for s in(-1,1)][1:],(1,0,0))
def post(L,H=RAIL,skull=True,cloth=True):
    """an iron-shod timber post with a bone cap and a skull on top; it stands outside the lane"""
    L.box('timber',(RX,0,(.04+H+.02)/2),(.10,.10,H-.02),bev=.010,key='post%d'%(H*20))
    if L.lod<3:
        for z in((.16,H-.04) if H<.8 else (.16,.70,H-.06)): L.box('iron',(RX,0,z),(.114,.114,.05),bev=.004,key='pband')
        L.box('bone',(RX+.015,0,H+.035),(.145,.145,.04),bev=.010,key='pcap')
    if skull and L.lod<3: L.skull((RX+.028,0,H+.120),.064,(1,0,0),minl=0)
    if cloth: pennant(L,(RX+.062,0,H-.08),.13,.25)
def kerbbone(L):
    L.femur((RX-.005,-.5,.315),(RX-.005,.5,.315),.017) if L.lod<2 else L.box('bone',(RX-.005,0,.315),(.07,1,.06),key='kbf')
    L.box('timber',(RX-.005,0,.255),(.10,1,.07),key='kbt')
def rail(L):
    L.box('iron',(RX,0,RAIL-.012),(.075,1,.026),bev=.006,key='railtop'); L.box('timber',(RX,0,RAIL-.050),(.055,1,.05),key='railt'); 
    if L.lod<3: L.box('iron',(RX,0,.385),(.03,1,.03),key='raillow')
    kerbbone(L)
    n=6 if L.lod<2 else 3
    for i in range(n):
        y=-.5+(i+.5)/n
        if L.lod<2: L.femur((RX,y,.395),(RX,y,RAIL-.07),.0125,minl=int(i%2))
        elif L.lod==2: L.beam('bone',(RX,y,.36),(RX,y,RAIL-.05),.035,.035,key='balf')
def rope_rail(L):
    y=np.linspace(-.5,.5,9 if L.lod<2 else 3)
    for z,s in((RAIL-.03,.045),(.47,.04)): L.tube('rope',np.stack([0*y+RX+.02,y,z-s*(1-(2*y)**2)],-1),.017,7,key='rrope',cap=True,lodseg=(1,.8,.6,.45))
    kerbbone(L); pennant(L,(RX+.04,-.16,RAIL-.06),.13,.19); tag(L,(RX+.042,.13,RAIL-.17),(1,0,0))
def lantern(L):
    H=RAIL+.52; post(L,H,True,False)
    o=.27; L.tube('iron',[(RX,0,H-.10),(RX+o*.5,0,H-.03),(RX+o,0,H-.06)],.016,7,key='larm',cap=True)
    if L.lod<2: L.tube('iron',[(RX+.05,0,H-.36),(RX+.10,0,H-.24),(RX+o*.6,0,H-.05)],.011,6,key='larm2')
    lamp_head(L,(RX+o,0,H-.06),s=1.15); pennant(L,(RX+.062,0,.84),.15,.27)
def bone_pier(L,lv,H):
    """bent of great long bones under a timber cap; braced and banded at level 2"""
    k=.13; ly=lambda z:.075+k*(.02-z); xs=(0.,) if lv==1 else (-.25,.25); r=.052
    L.box('timber',(0,0,.05),(1,.22,.10),key='pcapb')
    for x in xs:
        if L.lod<3: L.box('iron',(x,0,.05),(.06,.232,.112),key='pstrap')
        for s in(-1,1):
            a,b=V(x,s*ly(-H),-H),V(x,s*.07,.02); d=b-a; n=1 if H<.8 else 2
            for i in range(n):
                legbone(L,a+d*i/n,a+d*(i+1)/n,.066)
                if i: collar(L,a+d*i/n,.102,.09,nrm(d))
            if L.lod<2: collar(L,a+d*.5/n,.052,.05,nrm(d))
    zs=[z for z in(-.30,-.85,-1.4) if z>-H+.2]
    for j,z in enumerate(zs):
        for s in(-1,1):
            if L.lod<3 or j==0: L.box('timber',(0,s*(ly(z)+.09),z),(1,.05,.08),key='ledg')
    if lv==2:
        lvs=[-.05]+zs+[-H+.12]
        for j,(a,b) in enumerate(zip(lvs,lvs[1:])):
            if L.lod==3 and j: break
            for s in(-1,1):
                q=lambda x,z,o:(x,s*(ly(z)+o),z); L.beam('iron',q(-.25,b,.13),q(.25,a,.13),.045,.02,key='xbr%d'%(abs(a-b)*20))
                if L.lod<3: L.beam('iron',q(-.25,a,.155),q(.25,b,.155),.045,.02,key='xbr%d'%(abs(a-b)*20)); L.lod<2 and L.lathe('brass',q(0,(a+b)/2,.17),[(.05,0),(.05,.012),(.02,.028),(.001,.03)],10,axis=(0,s,0),key='boss')
def stone_pier(L,H):
    T=.03; h=T+H; hw=.36
    L.box('brickdark',(0,0,-H/2-.02),(1,hw*2-.02,H-.04+.04),key='sp%d'%(H*20))
    if L.lod<3:
        for z,t,e in((-H+.09,.18,.045),(-.06,.08,.02)): blocks_(L,'darkstone' if z<-.3 or t>.1 else 'bone',-.5,.5,-hw-e,hw+e,z-t/2,z+t/2,2,0,.004)
        if L.lod<2:
            nz=int((h-.36)/.16)
            for i in range(nz):       # bone long-and-short work down the joint of every lane
                z=-.10-.08-i*.16
                for s in(-1,1):
                    for sx in(-1,1): w=(.13,.08)[i%2]; L.box('bone',(sx*(.5-w/2),s*(hw+.0),z),(w,.05,.15),bev=.010,key='spq%d'%(i%2),nv=4)
            for s in(-1,1): L.box('iron',(0,s*(hw+.004),-.24),(1,.022,.05),key='sptie'); L.skull((0,s*(hw+.035),-.24),.075,(0,s,0),minl=1)
    L.box('darkstone',(0,0,.012),(1,hw*2+.10,.045),bev=.008,key='spcope'); L.box('timber',(0,0,.068),(1,.24,.066),key='spcap')
def cutwater(L,H):
    """pointed stone prow with an iron shoe on its nose; x 0 to .62"""
    T=.03; hs=[(-H,-H+.18),(-H+.18,-.10),(-.10,-.02),(-.02,.055)]; mats=['darkstone','brickdark','bone','darkstone']; ex=[.03,0,.02,.03]
    for (z0,z1),m,e in zip(hs,mats,ex):
        ring=lambda z:(lambda i:np.array([(-.01,-.38+i-e),(.30-i*.5+e*.6,-(.38-i)*.82-e),(.62-i*1.4+e*1.3,0),(.30-i*.5+e*.6,(.38-i)*.82+e),(-.01,.38-i+e)]))(.05*(z+H)/(H+T))
        a,b=ring(z0),ring(z1); lay=1 if L.lod>1 or m!='brickdark' else 1
        for j in range(4):
            p=[V(*a[j],z0),V(*a[j+1],z0),V(*b[j+1],z1),V(*b[j],z1)]; w=np.linalg.norm(a[j+1]-a[j]); n=nrm(np.cross(p[1]-p[0],p[3]-p[0])); t=[(0,0),(w,0),(w,z1-z0),(0,z1-z0)]; c=L.A('cw%s%d%d'%(m,j,(z1-z0)*20),w,z1-z0,m,edge=m!='brickdark')
            L.add(c,[[p[0],p[1],p[2]],[p[0],p[2],p[3]]],n,[[t[0],t[1],t[2]],[t[0],t[2],t[3]]])
        q=[V(*a[4],z0),V(*a[0],z0),V(*b[0],z1),V(*b[4],z1)]; w,h=a[4][1]-a[0][1],z1-z0; e=a[4][1]-b[4][1]; t=[(0,0),(w,0),(w-e,h),(e,h)]; L.add(L.A('cwback%d'%(h*20),w,h,m,dens=.3),[[q[0],q[1],q[2]],[q[0],q[2],q[3]]],V(-1,0,0),[[t[0],t[1],t[2]],[t[0],t[2],t[3]]])
        for R,z,up in((b,z1,1),(a,z0,0)):
            c=L.A('cwtop%d'%up,.8,.9,'darkstone'); q=[V(*x,z) for x in R][::1 if up else -1]; t=[(x[0]+.05,x[1]+.45) for x in q]
            for i in(1,2,3): L.add(c,[[q[0],q[i],q[i+1]]],UP*(1 if up else -1),[[t[0],t[i],t[i+1]]])
    if L.lod<3:
        nx=lambda z:.62-.07*(z+H)/(H+T)
        for s in(-1,1): 
            z0,z1=-H+.17,-.10; a=V(nx(z0)+.012,0,z0); b=V(nx(z1)+.012,0,z1); d=nrm(V(.32,-.31*s,0)); L.beam('iron',(a+b)/2-(b-a)/2-d*.09,(a+b)/2+(b-a)/2-d*.09,.20,.02,roll=np.cross(d,b-a) if 0 else V(d[1],-d[0],0),key='shoe%d'%(H*10))
        if L.lod<2: L.box('iron',(.28,0,.058),(.26,.04,.012),skip='-z',key='cramp')
def abutment(L):
    if L.lod==3: return L.box('brickdark',(0,0,-.215),(1,1,.63),key='abf')
    L.box('brickdark',(0,0,-.24),(.96,.96,.58),key='abb')
    for z0,z1,m,e,n in((-.53,-.38,'darkstone',.5,3),(-.03,.10,'darkstone',.5,3)):
        for s in(-1,1): blocks_(L,m,-e,e,min(s*e,s*(e-.2)),max(s*e,s*(e-.2)),z0,z1,n,0); blocks_(L,m,min(s*e,s*(e-.2)),max(s*e,s*(e-.2)),-.3,.3,z0,z1,2,1)
    L.quad(L.A('abfill',.62,.62,'earth'),(-.31,-.31,.07),(.62,0,0),(0,.62,0))
    if L.lod<2:
        for sx in(-1,1):
            for sy in(-1,1):
                for i,z in enumerate((-.31,-.17)[:2]): L.box('bone',(sx*.43,sy*.43,z-.0),((.14,.18)[i],(.18,.14)[i],.135),bev=.012,key='abq%d'%i,nv=4)
def lane(L,n=4):
    bone_pier(L,1,.6)
    if n==1:
        for x in(-.45,.45):
            for y in(-.45,.45): L.femur((x,y,-.5),(x,y,.30),.02)
        if L.lod<3: L.tube('rope',[(-.45,-.45,.2),(.45,-.45,.2),(.45,.45,.2),(-.45,.45,.2)],.008,4,key='siterope')
        return
    for x in(-.3,.3): stringer(L,x)
    if n==2: board(L,'rawwood',(-.32,-.1,.25),(.34,-.1,.25),.15,.035); board(L,'rawwood',(-.3,.08,.25),(.36,.08,.25),.15,.035); crate(L,(.0,.3,.21),.16,.3) if 0 else None; return
    if n!=3 or 1: deck(L,'broken' if n==5 else 'a',half=n==3)
    if n==3: post(L,cloth=False,skull=False); return
    if n==5: post(L,cloth=False); kerbbone(L); L.beam('timber',(RX,0,.66),(RX+.08,.42,.42),.06,.05,key='hang'); return
    rail(L); post(L)
for a in('a','b','c','broken','burnt'): P('bridge','deck-'+a,deck,a)
P('bridge','stringer',stringer); P('bridge','rail-post',post); P('bridge','rail',rail); P('bridge','rail-rope',rope_rail); P('bridge','lantern-post',lantern); P('bridge','abutment',abutment)
for n_,H_ in DEPTH.items():
    P('bridge','pier-l1-'+n_,bone_pier,1,H_); P('bridge','pier-l2-'+n_,bone_pier,2,H_); P('bridge','pier-l3-'+n_,stone_pier,H_); P('bridge','cutwater-'+n_,cutwater,H_)
for n_,a in((1,1),(2,2),(3,3)): P('bridge','s%d'%n_,lane,a)
P('bridge','final',lane); P('bridge','damaged',lane,5); P('bridge','pieces',lane)
# ================================================================== the Ossuary Dam
TOP,XO,BOT=1.,.70,-1.5
def flags(L,x0=-.5,x1=.5,hurt=False,half=False):
    if L.lod>=2: L.box('stone',(0,0,TOP-.05),(x1-x0,1,.10),key='flagf%d'%hurt); return
    L.box('earth',(0,0,TOP-.085),(x1-x0,1,.07),key='flagbed'); i=0
    for r,(y0,y1,cuts) in enumerate(((-.5,-.17,(-.5,-.08,.5)),(-.17,.16,(-.5,-.22,.24,.5)),(.16,.5,(-.5,.06,.5)))):
        for a,b in zip(cuts,cuts[1:]):
            i+=1
            if hurt and i in(2,4,5) or half and r==2: continue
            L.box('bone' if i==4 else 'stone',((a+b)/2,(y0+y1)/2,TOP-.035-.002*(i%3)),(b-a-.008,y1-y0-.008,.07),bev=.007,key='flag%d'%i)
def dam_face(L,x,s,z1,hole=False,skulls=True,hurt=False):
    """outer face: brick over a stone foot, a bone course, and a band of skulls set in a niche"""
    o=V(x,-s*.5,BOT); u=V(0,s,0); g=rect(0,0,1,z1-BOT); k='dface%d%d%d'%(z1*20,hole,hurt)
    nz0,nz1=.66,.86; niche=skulls and z1>.9 and L.lod<3
    H=[]
    if niche: H.append(rect(.06,nz0-BOT,.88,nz1-nz0))
    if hole: H.append(sg.box(.26,-.22-BOT,.74,.38-BOT).union(sg.Point(.5,.38-BOT).buffer(.24,16)))
    if H: g=g.difference(unary_union(H))
    L.panel(k,o,u,UP,g,.09 if niche else 0,'brick',back=None,rim='bone',wh=(1,z1-BOT),far=False)
    if niche:
        L.quad(L.A('nicheb',.88,.2,'char'),(x-s*.09,-s*.44,nz0),(0,s*.88,0),(0,0,.2)); ossuary(L,x-s*.055,-.44,.44,nz0-.006,s,1,.078)
        if L.lod<2:
            for i,y in enumerate((-.505,.505)): pass
            blocks_(L,'bone',min(x,x+s*.025),max(x,x+s*.025),-.5,.5,nz1,nz1+.05,3); blocks_(L,'bone',min(x,x+s*.035),max(x,x+s*.035),-.5,.5,nz0-.06,nz0,3)
def body(L,x0,x1,z1,faces='',hole=False,hurt=False):
    if L.look=='pieces':
        zs=np.linspace(BOT,z1,6); r=rnd('burst')
        for a,b in zip(zs,zs[1:]):
            cx=np.r_[-XO,-XO+1.4*(np.array([1,2])/3+r.uniform(-.05,.05,2)),XO]
            for p,q in zip(cx,cx[1:]):
                m=r.uniform(-.1,.1)
                for y0,y1 in((-.5,m),(m,.5)): L.box(['brick','core','brick','stone'][int(r.random()*4)],((p+q)/2,(y0+y1)/2,(a+b)/2),(q-p,y1-y0,b-a),key='burst%d'%int(r.random()*4))
        return
    h=z1-BOT
    for s in(-1,1): L.quad(L.A('dend%d%d'%((x1-x0)*100,z1*20),x1-x0,h,'core',dens=.7),(x0 if s<0 else x1,s*.5,BOT),(-s*(x1-x0) if 0 else (x1-x0)*(1 if s<0 else -1),0,0),(0,0,h))
    for t,x,s in(('e',x1,1),('w',x0,-1)):
        if t in faces: dam_face(L,x,s,z1,hole and s>0,True,hurt)
        elif abs(x)<.6: L.quad(L.A('dside%d'%(z1*20),1,h,'core',dens=.5),(x,-s*.5,BOT),(0,s,0),(0,0,h))
def parapet(L,s=1,hurt=False):
    """stone kerb, bone posts under brass balls and an iron rail, all outside x .52"""
    with L.at((0,0,0),0 if s>0 else PI):
        L.box('darkstone',((.5+XO)/2,0,TOP-.03),(XO-.5+.04 if 0 else XO-.5,1,.05),key='ledge')
        c=[(-.5,-.17),(-.17,.17),(.17,.5)] if L.lod<2 else [(-.5,.5)]
        for i,(a,b) in enumerate(c):
            if hurt and i==2: continue
            L.box('darkstone',(.615,(a+b)/2,TOP+.045),(.19,b-a-.006,.11),bev=.014,key='pkerb%d'%((b-a)*50),nv=4)
        X=.61; L.box('bone',(X,0,TOP+.29),(.105,.105,.40),bev=.012,key='ppost')
        if L.lod<3: L.box('bone',(X,0,TOP+.50),(.145,.145,.045),bev=.012,key='ppcap'); L.box('iron',(X,0,TOP+.16),(.118,.118,.045),key='ppb'); L.box('iron',(X,0,TOP+.42),(.118,.118,.03),key='ppb2')
        if L.lod<2: L.lathe('brass',(X,0,TOP+.52),[(.03,0),(.02,.015),(.05,.05),(.05,.075),(.03,.10),(.002,.112)],10,key='pball')
        e=.10 if hurt else .5
        for z,t in((TOP+.44,.042),(TOP+.22,.03)):
            if L.lod<3 or t>.04: L.beam('iron',(X,-.5,z),(X,e,z-(.03 if hurt else 0)),t,t,key='prail%d%d'%(t*1000,hurt))
        if L.lod<2:
            for i,y in enumerate(np.linspace(-.42,.42,6)):
                if abs(y)>.07 and y<e: L.femur((X,y,TOP+.225),(X,y,TOP+.43),.0085,minl=1)
        if not hurt: pennant(L,(X+.065,0,TOP+.47),.13,.33)
def up_face(L):
    """battered stone foot and buttresses on the reservoir side"""
    zs=[-1.5,-1.05,-.62,-.22,.16]; xs=[.30,.24,.18,.12,.07]
    for i,(a,b) in enumerate(zip(zs,zs[1:])): blocks_(L,'darkstone' if i<3 else 'bone',XO-.06,XO+xs[i],-.5,.5,a,b-.004,(2,3,2,3)[i],1,.006,.018,.012,seed=i)
    if L.lod<3:
        for s in(-1,1): 
            L.box('brickdark',(XO+.05,s*.44,.34),(.14,.12,.60),key='butt'); L.box('bone',(XO+.055,s*.44,.62),(.17,.12,.05),bev=.012,key='buttc')
        L.beam('iron',(XO+.10,.0,.10),(XO+.06,.0,TOP+.0),.035,.02,key='gauge'); 
        if L.lod<2:
            for i in range(7): L.box('brass',(XO+.105-.005*i,0,.18+.07*i),(.012,.10 if i%2 else .06,.012),key='gmark%d'%(i%2))
STEPS=((XO,.86,.50),(.86,1.02,.10),(1.02,1.18,-.28))
def apron(L,gated=False):
    for k,(xa,xb,top) in enumerate(STEPS):
        low=STEPS[k+1][2]-.05 if k<2 else BOT
        for a,b in(((-.5,-.26),(.26,.5)) if gated else ((-.5,.5),)):
            if L.lod==3: L.box('darkstone',((xa+xb)/2-.02,(a+b)/2,(low+top)/2),(xb-xa+.05,b-a,top-low),key='apf%d%d'%(k,gated)); continue
            blocks_(L,'darkstone',xa-.05,xb,a,b,low,top-.06,1 if gated else 2+k%2,1,.006,.016,.012,seed=k); blocks_(L,'bone' if k==0 else 'stone',xa-.05,xb+.02,a,b,top-.06,top,1 if gated else 3-k%2,1,.005,.012,.004,seed=k+9)
    if gated: L.box('darkstone',(XO+.21,0,(BOT-.62)/2),(.50,.52,-.62-BOT),key='gfoot')
def gate(L):
    x0,x1,z0,z1=0.,XO,-.22,.62; l=x1-x0
    for s in(-1,1): L.quad(L.A('gside',l,.84,'brickdark',dens=.7),(x1 if s<0 else x0,s*.24,z0),(-l if s<0 else l,0,0),(0,0,.84))
    L.quad(L.A('groof',l,.48,'brickdark',dens=.5),(x0,.24,z1),(l,0,0),(0,-.48,0)); L.quad(L.A('gback',.48,.84,'char',dens=.3),(x0,-.24,z0),(0,.48,0),(0,0,.84))
    L.quad(L.A('gchute',1.2,.52,'darkstone'),(x0,-.26,z0),(1.18-x0,0,-.22),(0,.52,0)); L.quad(L.A('glip',.52,.2,'darkstone'),(1.18,-.26,-.64),(0,.52,0),(0,0,.20))
    # leaf: iron-bound oak, half drawn
    if L.lod<2:
        for i in range(4): L.box('timber',(.52,-.1725+.115*i,.33),(.05,.111,.56),bev=.005,key='leaf',nv=4)
        for z in(.12,.36,.55): L.box('iron',(.552,0,z),(.014,.46,.045),key='lband'); rivets(L,[(.559,y,z) for y in(-.17,-.057,.057,.17)],(1,0,0))
        L.skull((.59,0,.36),.07,(1,0,0),minl=0)
        n=9
        for i in range(n):      # bone voussoirs round the mouth
            a=PI*(i+.5)/n; c=V(XO+.015,math.cos(a)*.30,.38+math.sin(a)*.30); L.box('bone',c,(.07,PI*.30/n*.96+.012,.115),rot=rx(a-PI/2),bev=.010,key='vous',nv=4)
        for s in(-1,1):
            for i,z in enumerate((-.13,.07,.27)): L.box('bone',(XO+.015,s*(.30+.01*(i%2)),z),(.07,.12+.02*(i%2),.19),bev=.012,key='jamb%d'%(i%2),nv=3)
        L.skull((XO+.085,0,.72),.088,(1,0,0),minl=0)
    else: L.box('timber',(.52,0,.33),(.05,.47,.56),key='leaffar'); L.box('bone',(XO+.02,0,.68),(.06,.7,.09),key='vfar')
    # hoist: iron frame, geared wheel and chain, outside the parapet
    X=XO+.14
    for y in(-.27,.27): L.beam('timber',(X,y,.45),(X,y,TOP+.60),.075,.075,key='hpost'); L.lod<2 and L.box('bone',(X,y,TOP+.615),(.11,.11,.04),bev=.01,key='hcap')
    L.box('timber',(X,0,TOP+.555),(.085,.50,.085),key='hbeam')
    if L.lod<3:
        L.lathe('timber',(X,-.25,TOP+.30),[(.04,0),(.04,.5)],8,axis=(0,1,0),key='drum'); lamp_head(L,(X,0,TOP+.52),green=True,s=1.)
    if L.lod<2:
        for y in(-.13,.13): L.tube('iron',[(X,y,.60),(X,y,TOP+.30)],.013,5,key='chain'); L.lathe('iron',(X,y-.04,TOP+.30),[(.052,0),(.052,.08)],9,axis=(0,1,0),key='turn')
        W=.17; a=np.linspace(0,2*PI,17); L.tube('iron',[(X,.335,TOP+.30)+W*V(math.cos(q),0,math.sin(q)) for q in a],.014,6,key='wheel',closed=True)
        for i in range(3): q=PI*i/3; d=V(math.cos(q),0,math.sin(q))*W; L.beam('iron',V(X,.335,TOP+.30)-d,V(X,.335,TOP+.30)+d,.022,.016,key='spoke')
        L.lathe('brass',(X,.30,TOP+.30),[(.03,0),(.035,.05),(.02,.065),(.001,.07)],9,axis=(0,1,0),key='hub')
def weir(L,kind,hurt=False):
    if kind=='rail': return parapet(L,1,hurt)
    both=kind=='both'; x0=-XO if both else -.5; x1=.5 if kind=='inner' else XO
    body(L,x0,x1,TOP-.05,'ew' if both else '' if kind=='inner' else 'e',kind=='sluice',hurt); flags(L,hurt=hurt)
    if kind!='inner': parapet(L,1,hurt)
    if both: parapet(L,-1)
    if kind=='up': up_face(L)
    if kind in('down','sluice'): apron(L,kind=='sluice')
    if kind=='sluice': gate(L)
    if hurt and L.lod<2:       # fallen blocks lie where slabs are gone, below the walking line
        r=rnd('fall')
        for i in range(5): L.box(('bone','stone','brick')[i%3],(r.uniform(-.1,.4),r.uniform(-.15,.42),TOP-.045),(.11,.08,.06),rot=rz(r.uniform(0,3)),key='fall%d'%(i%3))
def weir_site(L,n):
    top={1:0.,2:.52,3:TOP-.05}[n]; x0,x1=-.5,.5; h=top-BOT
    for s in(-1,1): L.quad(L.A('dend_s%d'%n,1,h,'core',dens=.7),(x0 if s<0 else x1,s*.5,BOT),(1 if s<0 else -1,0,0),(0,0,h)); L.quad(L.A('dfs%d'%n,1,h,'brick'),(s*.5,-s*.5,BOT),(0,s,0),(0,0,h))
    if n<3:
        L.quad(L.A('dtop%d'%n,1,1,'core'),(-.5,-.5,top),(1,0,0),(0,1,0)); r=rnd('ws',n)
        if L.lod<3:
            for i in range(9 if n==1 else 6):
                x,y=(i%3-1)*.33,(i//3-1)*.33; L.box(('brick','darkstone','bone')[i%3 if n==2 else 0],(x,y,top+.05),(.31,.31,.12+.03*(i%2)),bev=.016,key='sblk%d%d'%(i%3 if n==2 else 0,i%2))
    else: flags(L,half=True)
    if n==1:
        for x in(-.46,.46):
            for y in(-.46,.46): L.femur((x,y,-.1),(x,y,.52),.018)
        return
    for sx in(-1,1):
        for y in(-.40,.40): L.femur((sx*.58,y,-.3),(sx*.58,y,.55),.027); L.femur((sx*.58,y,.50),(sx*.58,y,1.36 if n==2 else 1.55),.027)
        for z in(top-.08,top+.42): L.box('iron',(sx*.61,0,z),(.03,1,.035),key='sledg')
        if L.lod<3: L.box('plank',(sx*.64,0,top-.045),(.16,1,.025),key='sdeck',grain='u')
P('weir','deck',weir,'inner'); P('weir','parapet',weir,'rail'); P('weir','upstream',weir,'up'); P('weir','downstream',weir,'down'); P('weir','sluice',weir,'sluice')
P('weir','deck-damaged',weir,'inner',True); P('weir','upstream-damaged',weir,'up',True); P('weir','downstream-damaged',weir,'down',True)
for n_ in(1,2,3): P('weir','s%d'%n_,weir_site,n_)
P('weir','final',weir,'both'); P('weir','damaged',weir,'both',True); P('weir','pieces',weir,'both')
# ================================================================== the bone ramp
RT,EX=.30,2.56
def bed(L,key,x0,x1,y0,y1,zf,mat='earth',bottom=.05,n=((30,8),(14,4),(5,1),(2,1)),amp=.020,hole=None,sides='nsew'):
    """trodden earth, true along its rim so that rows meet"""
    a,b=n[L.lod]; X,Y=np.meshgrid(np.linspace(x0,x1,a+1),np.linspace(y0,y1,b+1)); e=np.clip(np.minimum(np.minimum(X-x0,x1-X),np.minimum(Y-y0,y1-Y))/.12,0,1)
    Z=np.array([[zf(q) for q in r] for r in Y])+(noise3(np.stack([X,Y,0*X],-1),2.6,len(key))*amp*e if L.lod<2 else 0)
    ch=L.A(key,x1-x0,y1-y0,mat); Q=np.stack([X,Y,Z],-1)
    if hole is None: L.grid(ch,Q)
    else:
        for j in range(b):
            for i in range(a):
                c=Q[j:j+2,i:i+2]; m=c.mean((0,1))
                if hole(m[0],m[1]): continue
                t=np.stack([X[j:j+2,i:i+2]-x0,Y[j:j+2,i:i+2]-y0],-1); q=[c[0,0],c[0,1],c[1,1],c[1,0]]; u=[t[0,0],t[0,1],t[1,1],t[1,0]]; nn=nrm(np.cross(q[1]-q[0],q[3]-q[0])); L.add(ch,[[q[0],q[1],q[2]],[q[0],q[2],q[3]]],nn,[[u[0],u[1],u[2]],[u[0],u[2],u[3]]])
                for (p,r_),(di,dj) in zip(((0,1),(1,2),(2,3),(3,0)),((0,-1),(1,0),(0,1),(-1,0))):   # broken lip
                    ii,jj=i+di,j+dj
                    if 0<=ii<a and 0<=jj<b and hole(*Q[jj:jj+2,ii:ii+2].mean((0,1))[:2]):
                        A_,B_=q[p],q[r_]; d=V(0,0,.17); w=np.linalg.norm(B_-A_); cc=L.A('lip',.3,.17,'earth',dens=.7); w=min(w,.3); no=nrm(np.cross(B_-A_,V(0,0,1)))
                        L.add(cc,[[A_-d,B_-d,B_],[A_-d,B_,A_]],no,[[(0,0),(w,0),(w,.17)],[(0,0),(w,.17),(0,.17)]])
    for s,y in((1,y1),(-1,y0)): 
        t=zf(y)-bottom; L.quad(L.A(key+'e%d'%s,x1-x0,t,'earth',dens=.5),(x1 if s>0 else x0,y,bottom),(-s*(x1-x0),0,0),(0,0,t))
    ys=np.linspace(y0,y1,b+1)
    for s,x in((1,x1),(-1,x0)):
        for p,q in zip(ys,ys[1:]):
            A_,B_=(p,q) if s>0 else (q,p); c=L.A(key+'s',y1-y0,.4,'earth',dens=.4); a0,b0=abs(A_-y0),abs(B_-y0); L.add(c,[[(x,A_,bottom),(x,B_,bottom),(x,B_,zf(B_))],[(x,A_,bottom),(x,B_,zf(B_)),(x,A_,zf(A_))]],V(s,0,0),[[(a0,0),(b0,0),(b0,zf(B_)-bottom)],[(a0,0),(b0,zf(B_)-bottom),(a0,zf(A_)-bottom)]])
def tread(L,x0,x1,y,z,mat='bone',r=.045):
    """cleat across the ramp: great bones end to end, sunk to a finger's height"""
    if L.lod>1 or mat!='bone': L.tube(mat,[(x0,y,z),(x1,y,z)],r,8,key='treadf%s%d'%(mat,(x1-x0)*4),cap=True,dens=.6); return
    n=max(1,round((x1-x0)/.95)); q=rnd('tr',y,x0)
    for i in range(n): a,b=x0+(x1-x0)*i/n,x0+(x1-x0)*(i+1)/n; legbone(L,(a,y+q.uniform(-.012,.012),z),(b,y+q.uniform(-.012,.012),z),.043,1.28,seg=8)
def edge(L,a,b,r=.036,mat='bone'):
    """bundle of three long bones bound with iron, along the side of the way"""
    a,b=V(*a),V(*b)
    if L.lod>1: L.tube(mat,[a,b],r*2,6,key='edgef%s%d'%(mat,np.linalg.norm(b-a)*4),cap=True,dens=.5); return
    d=nrm(b-a); s=np.cross(d,UP)
    for o in(s*r*1.1,-s*r*1.1,np.cross(s,d)*r*1.5):
        if mat=='bone': legbone(L,a+o,b+o,r*.92,seg=7)
        else: L.tube(mat,[a+o,b+o],r,7,key='edgec',cap=True)
    for t in(.28,.72): L.tube('iron',[a+(b-a)*t+ (s*math.cos(q)+np.cross(s,d)*math.sin(q))*r*2.35+np.cross(s,d)*r*.4 for q in np.linspace(0,2*PI,11)],.012,5,key='eband',closed=True)
def ramp_deck(L,kind):
    burnt=kind=='burnt'; zf=lambda y:RT-.012; hole=None
    if kind=='broken': hole=lambda x,y:math.hypot(x-.55,(y+.02)*1.3)+.10*math.sin(x*9+y*7)<.42
    if L.lod==3: L.box('char' if burnt else 'earth',(0,0,(RT+.05)/2),(5,1,RT-.05),key='rdf%d'%burnt,dens=.5)
    else:
        if L.look=='pieces':
            for i in range(4):
                with L.whole((-1.9+1.25*i,0,.2)): bed(L,'rdp%d'%i,-2.5+1.25*i,-1.25+1.25*i,-.5,.5,zf,n=((8,8),(4,4),(2,1),(1,1))); L.quad(L.A('rdpb',1.25,1,'earth',dens=.4),(-1.25+1.25*i,-.5,.05),(-1.25,0,0),(0,1,0))
        else: bed(L,'rd%d'%burnt,-2.5,2.5,-.5,.5,zf,'earth',n=((50,12),(26,8),(10,4),(2,1)) if hole else ((30,8),(14,4),(5,1),(2,1)),hole=hole)
        if hole:
            L.quad(L.A('pit',1.5,.92,'earth',dens=.7),(-.2,-.46,.14),(1.5,0,0),(0,.92,0))
            L.femur((-.1,-.18,.20),(.62,-.10,.17),.03); L.femur((1.25,.16,.21),(.70,.10,.17),.03); L.beam('char',(.1,.25,.17),(.9,-.25,.2),.08,.06,key='snapb')
        ys=(-.33,0.,.33) if kind!='b' else (-.36,-.12,.12,.36)
        for i,y in enumerate(ys):
            if L.lod==2 and i%2: continue
            for a,b in([(-2.30,.05),(1.1,2.30)] if kind=='broken' and i!=2 else [(-2.30,2.30)]): tread(L,a,b,y,RT-.037,'char' if burnt else ('timber' if (i%2 and kind!='b') else 'bone'))
        if kind=='b' and L.lod<2:
            for i in range(3): L.box(('ink','rawwood','plank')[i],(-1.35+.19*i,-.005,RT+.004),(.17,.92,.03),rot=rz(.03*(i-1)),bev=.004,key='throw%d'%i)
        if burnt and L.lod<2:
            q=rnd('ash')
            for i in range(9): L.box('char',(q.uniform(-2.1,2.1),q.uniform(-.35,.35),RT-.005),(.22,.10,.03),rot=rz(q.uniform(0,3)),key='ash')
    if L.lod<3:
        for s in(-1,1): edge(L,(s*2.40,-.5,RT+.03),(s*2.40,.5,RT+.03),mat='char' if burnt else 'bone')
def footing(L):
    if L.lod==3: return L.box('earth',(0,0,.10),(5,1,.30),key='ftf',dens=.4)
    bed(L,'ftbed',-2.5,2.5,-.5,.5,lambda y:.04,bottom=-.05,amp=.015)
    for i,y in enumerate((-.28,.28)):
        for j in range(5): L.box(('timber','ink','timber','plank','ink')[(j+i*2)%5],(-2+j*1.,y,.14),(.94,.34,.22),bev=.012,key='fbox%d'%((j+i*2)%5),grain='u')   # coffins filled with earth
        if L.lod<2:
            for j in range(5):
                for d in(-.3,.3): L.box('iron',(-2+j+d,y,.14),(.04,.352,.232),key='fbband')
def frame(L):
    if L.lod==3: return L.box('timber',(0,0,.05),(5,1,.30),key='frf',dens=.4)
    bed(L,'ftbed',-2.5,2.5,-.5,.5,lambda y:.04,bottom=-.05,amp=.015)
    for y in(-.40,0.,.40): L.box('timber',(0,y,.07),(4.94,.13,.13),key='sleeper',dens=.7,grain='u')
    for k in range(7):
        x=float(np.clip(-2.4+.8*k,-2.25,2.25)); L.femur((x,-.5,.185),(x,.5,.185),.026)
        if L.lod<2:
            for y in(-.4,0,.4): L.box('iron',(x,y,.15),(.12,.05,.10),key='frcl')
    for s in(-1,1): L.box('timber',(s*2.44,0,.21),(.11,1,.13),key='fredge')
def kerb(L):
    """coffin boards stood on edge between iron stanchions, bones heaped behind, a bone coping; |x| from 2.50"""
    for s in(-1,1):
        for j in range(3):
            z=.21+.185*j; L.box(('timber','ink','timber')[j],(EX+s*.062,0,z),(.030,1,.178),bev=.005 if s else 0,key='kbd%d'%j,nv=4)
    L.box('earth',(EX,0,.38),(.10,.998,.56),key='kfill',dens=.5)
    if L.lod<3:
        for y in(-.36,.0,.36) if L.lod<2 else (0,):
            for s in(-1,1): L.box('iron',(EX+s*.082,y,.39),(.016,.05,.60),key='kstan'); rivets(L,[(EX+s*.09,y,z) for z in(.21,.40,.58)],(s,0,0),.013,'brass')
    blocks_(L,'bone',EX-.10,EX+.10,-.5,.5,.68,.76,3,1,.006,.014); blocks_(L,'darkstone',EX-.10,EX+.10,-.5,.5,.02,.12,2,1,.006,.012)
    if L.lod<2:
        q=rnd('kb')
        for i in range(2): L.skull((EX+.105,-.18+.36*i,.50),.062,(1,0,0),tilt=q.uniform(-.1,.1),minl=1)
def kerb_post(L):
    L.box('timber',(EX,0,.55),(.13,.13,1.20),bev=.012,key='kpost')
    if L.lod<3:
        for z in(.20,.70,1.06): L.box('iron',(EX,0,z),(.145,.145,.05),bev=.004,key='kpb')
        L.box('bone',(EX,0,1.17),(.18,.18,.05),bev=.012,key='kpc'); L.skull((EX,0,1.28),.085,(1,0,0),minl=0)
    L.beam('iron',(EX,0,1.09),(EX+.50,0,1.09),.022,.022,key='kpa'); pennant(L,(EX+.29,-.0,1.08),.40,.46,(0,-1,0))
    if L.lod<2: tag(L,(EX,-.068,.88),(0,-1,0),.08)
def foot(L):
    """the toe, 5 x 2, up the ramp is -y; a lip a barricade can stand on"""
    ss_=lambda t:t*t*(3-2*t); zf=lambda y:.03+(RT-.042)*ss_(float(np.clip((.95-y)/1.15,0,1)))
    bed(L,'foap',-2.5,2.5,-1.,1.,zf,bottom=0.,n=((26,12),(12,6),(4,4),(2,2)),amp=.018); bed(L,'fobk',-2.46,2.46,.52,.93,lambda y:.36,bottom=0.,n=((20,3),(9,2),(1,1),(1,1)),amp=.012)
    for j in range(5 if L.lod<3 else 1):       # coffins end to end hold the lip
        if L.lod==3: L.box('timber',(0,.94,.23),(5,.24,.44),key='fcf',dens=.5); break
        x=-2+j; L.box(('timber','ink','plank','timber','ink')[j],(x,.94,.20),(.985,.24,.38),bev=.012,key='fcof%d'%j,grain='u'); L.box(('timber','ink','plank','timber','ink')[j],(x,.94,.41),(.995,.28,.045),bev=.010,key='flid%d'%j,grain='u')
        if L.lod<2:
            for d in(-.32,.32): L.box('iron',(x+d,.94,.225),(.045,.254,.42),key='fcb')
            L.lathe('brass',(x,1.061,.23),[(.05,0),(.05,.008),(.02,.02),(.001,.022)],10,axis=(0,1,0),key='fcboss')
    for s in(-1,1):
        if L.lod<3: edge(L,(s*2.38,.45,.22),(s*2.38,-.28,.32),.034); edge(L,(s*2.38,-.26,.325),(s*2.38,-.98,.33),.034)
    if L.lod<3:
        for i,y in enumerate((.1,-.35,-.8)): tread(L,-2.25,2.25,y,zf(y)-.024)
def head(L):
    bed(L,'hebed',-2.5,2.5,-.30,.75,lambda y:RT-.012,n=((28,7),(13,4),(4,1),(1,1)))
    if L.lod<2:
        for k in range(4): L.box('plank' if k!=2 else 'ink',(0,-.36-.115*k,RT-.020),(4.94,.108,.05),bev=.006,key='help%d'%k,grain='u',dens=.8)
        L.box('earth',(0,-.53,.16),(4.9,.46,.14),key='heund',dens=.4)
    else: L.box('plank',(0,-.535,.20),(4.94,.47,.21),key='helf',grain='u',dens=.5)
    L.box('timber',(0,-.80,.215),(5,.23,.40),bev=.02,key='sill',grain='u',dens=.8)
    if L.lod<3:
        for k in range(5): L.box('iron',(-2+k,-.80,.217),(.07,.245,.415),key='sillb'); 
        for y in(.45,.02): tread(L,-2.30,2.30,y,RT-.036)
        for s in(-1,1): edge(L,(s*2.38,-.30,RT+.03),(s*2.38,.75,RT+.03),.034)
    for s in(-1,1):     # standards outside the lane
        x=s*2.56; L.beam('timber',(x,-.62,0),(x,-.62,1.15),.06,.06,key='hpole'); L.lod<3 and L.skull((x,-.62,1.22),.07,(0,-1,0),minl=1); L.beam('iron',(x,-.62,1.10),(x+s*.40,-.62,1.10),.02,.02,key='harm'); pennant(L,(x+s*.23,-.62,1.09),.34,.42,(0,-1,0))
def buttress(L):
    if L.lod==3: return L.box('timber',(0,0,-.26),(.92,.92,.64),key='buf',dens=.5)
    for li,z in enumerate((-.50,-.34,-.18,-.02)):
        for i,o in enumerate((-.34,0.,.34)):
            if L.lod==2 and i==1: continue
            a,b=((-.46,o,z),(.46,o,z)) if li%2==0 else ((o,-.46,z),(o,.46,z))
            if i==1 or li==3: L.femur(a,b,.036)
            else: L.beam('timber',a,b,.15,.15,key='bulog')
    L.box('timber',(0,0,.095),(.96,.16,.12),key='buhd')
    for s in(-1,1):
        for q in(-1,1): L.beam('iron',(s*.40,q*.47,-.60),(s*.25,q*.08,.10),.05,.03,key='buprop')
    if L.lod<2: L.box('iron',(0,0,.095),(.06,.17,.13),key='bust')
def row(L,hurt=False):
    ramp_deck(L,'broken' if hurt else 'a')
    for a in(0,PI):
        with L.at((0,0,0),a): 
            if not(hurt and a): kerb(L)
            kerb_post(L)
for a in('a','b','broken','burnt'): P('earth-ramp','deck-'+a,ramp_deck,a)
for n_,f in(('footing',footing),('frame',frame),('kerb',kerb),('kerb-post',kerb_post),('foot',foot),('head',head),('buttress',buttress)): P('earth-ramp',n_,f)
P('earth-ramp','final',row); P('earth-ramp','pieces',row)
# ================================================================== bone stakes
def stakes(L,kind='a',upto=5,hurt=False):
    """sharpened long bones over an iron-tied rail, points to both sides; men walk through"""
    r=rnd('stakes'+kind)
    for i in range(5):
        y=-.4+.2*i+.03*(r.random()-.5); s=1 if (i+(kind=='b'))%2==0 else -1; q=r.random(3)
        if i>=upto: continue
        a=V(-s*.15,y-.02,-.12); d=nrm(V(s*(.34+.08*q[0]),.10*(q[1]-.5),.62)); l=.70+.07*q[2]
        if hurt and i in(1,3):
            L.tube('bone',[a,a+d*.36,a+d*.40],[.042,.034,.015],7,key='stub',cap=True); spike(L,V(s*.10,y+.05,.035),V(s*.22,y+.32,.03),.032); continue
        spike(L,a,a+d*l,.043,'bone',.02,(0,1,0))
        if L.lod<2: L.lathe('earth',(a[0]+d[0]*.13,y,0),[(.10,-.02),(.075,.02),(.036,.045)],8,key='heap',cap=True)
        if upto==5: collar(L,a+d*.44,.046,.05,d); 
    if upto==5:
        z=.30
        if hurt: L.beam('timber',(0,-.5,z),(0,.12,z-.10),.05,.05,key='sbarh')
        else: L.box('timber',(0,0,z),(.05,1,.05),bev=.005,key='sbar'); pennant(L,(.03,.24,z+.01),.10,.18); L.lod<2 and tag(L,(-.028,-.1,z-.05),(-1,0,0),.06)
P('stakes','b',stakes,'b'); P('stakes','s1',stakes,'a',2); P('stakes','s2',stakes,'a',4); P('stakes','final',stakes); P('stakes','damaged',stakes,'a',5,True); P('stakes','pieces',stakes)
# ================================================================== coffin barricade
def cof(L,x,z,m,s=1,lid=True,w=.27,h=.27,open_=False):
    """a coffin lying along the line, 1 long: six-sided, iron-strapped, brass plate"""
    g=[(-.5,.60),(.22,1.),(.5,.62)]      # half width along y
    if L.lod==3: L.box(m,(x,0,z+h/2),(w,1,h),key='coff'+m); return
    for z0,z1,e in(((0,h-.035,0),(h-.035,h,.012)) if not open_ else ((0,h-.035,0),)):
        o=[(y*(1+0*e),s_*k*(w/2+e-.012)) for y,k in g for s_ in(1,)]; pts=[(p[1],p[0]) for p in o]+[(-p[1],p[0]) for p in o[::-1]]; n=len(pts); H=z1-z0
        for i in range(n):
            a,b=pts[i],pts[(i+1)%n]; A_,B_=V(x+b[0],b[1],z+z0),V(x+a[0],a[1],z+z0); A_,B_=B_,A_; q=np.linalg.norm(B_-A_); nn=nrm(np.cross(B_-A_,UP))
            if nn@(V((a[0]+b[0])/2,(a[1]+b[1])/2,0)-V(0,.0,0))<0: A_,B_=B_,A_; nn=-nn
            L.quad(L.A('cs%s%d%d%d'%(m,i%3,H*100,q*20),q,H,m,edge=True,grain='u'),A_,B_-A_,V(0,0,H),nn)
        for zz,up in((z1,1),(z0,0)):
            q=[V(x+a[0],a[1],z+zz) for a in pts]; c=L.A('ct%s%d'%(m,up),1.,w+.03,m,edge=True,grain='u'); ar=sum(pts[i][0]*pts[(i+1)%n][1]-pts[(i+1)%n][0]*pts[i][1] for i in range(n))
            if (ar>0)!=bool(up): q=q[::-1]
            t=[(p[1]+.5,(p[0]-x)+w/2+.015) for p in q]
            for i in range(1,n-1): L.add(c,[[q[0],q[i],q[i+1]]],UP*(1 if up else -1),[[t[0],t[i],t[i+1]]])
    if L.lod<2:
        for y,k in((-.32,.78),(.22,1.0)): L.box('iron',(x,y,z+h/2),(w*k+.012,.045,h+.014),key='cb%d'%(k*50))
        L.lathe('brass',(x+s*(w*.43+.002),-.05,z+h*.45),[(.034,0),(.034,.008),(.012,.018),(.001,.02)],9,axis=(s,0,0),key='cboss')
def barricade(L,kind='a',upto=3,hurt=False):
    """waist-high cover, .55 thick, .68 tall, closed from end to end"""
    if kind=='a':
        for l in range(min(upto,2)):
            for s in(-1,1):
                if hurt and(l,s)==(1,1): continue
                with L.whole((s*.137,0,.14+.27*l)): cof(L,s*.137,.005+l*.272,(('timber','ink'),('ink','timber'))[l][(s+1)//2],s)
        if upto>1: L.box('earth',(0,0,.26),(.14,.985,.50),key='bheart')
        if upto>2:
            if hurt:
                with L.at((.30,.05,.02),M=ry(1.1)@rz(.1)): cof(L,0,0,'timber',1)
            else:
                with L.whole((0,0,.6)): cof(L,-.03,.549,'timber',-1,w=.30,h=.14)
    else:
        L.box('darkstone',(0,0,.06),(.50,1,.13),bev=.015,key='bbase')
        for i,(y,h) in enumerate(((-.36,.60),(-.07,.68),(.21,.62),(.42,.66))[:4 if upto>1 else 2]):       # gravestones in front of crates of ledgers
            w=(.27,.29,.25,.155)[i]
            if hurt and i==1: h=.34
            if L.lod==3: L.box('stone',(.21,y,h/2),(.075,w,h),key='grvf%d'%i); continue
            with L.whole((.2,y,h/2)):
                g=rect(-w/2,0,w,h-w*.35).union(sg.Point(0,h-w*.42).buffer(w/2*.97,6)) if not(hurt and i==1) else sg.Polygon([(-w/2,0),(w/2,0),(w/2,h),(0,h-.09),(-w/2,h-.02)]); L.panel('grv%d%d'%(i,hurt and i==1),(.245,y,.05),(0,1,0),nrm((-.06,0,1)),g,.075,('stone','darkstone','bone','stone')[i],back='stone',rim='stone',wh=(w,h),far=False,uo=.0)
                if L.lod<2 and not(hurt and i==1): L.skull((.245-.022*1.2,y,.42),.05,(1,0,0),minl=1)
        for i,(y,s,m) in enumerate(((-.27,.44,'plank'),(.21,.50,'timber'))):
            if hurt and i==0: L.box('rawwood',(-.1,y,.16),(.36,.42,.10),rot=ry(.2),key='bbrk'); continue
            L.box(m,(-.06,y,.12+.24),(.36,s,.50),bev=.01,key='bcr%d'%i,grain='u')
            if L.lod<2:
                for z in(.17,.56): L.box('iron',(-.06,y,z),(.374,s+.012,.045),key='bcb%d'%i)
        L.box('earth',(.03,0,.28),(.22,.99,.52),key='bfill'); 
        if upto>2 and not hurt: L.box('ink',(-.07,0,.63),(.34,1,.045),bev=.008,key='blid',grain='u')
    if upto>2:
        for y in(-.42,.42) if kind=='a' else (-.42,):
            for s in(-1,1) if kind=='a' else (-1,):
                if hurt and y>0 and s>0: continue
                L.femur((s*.283,y,-.12),(s*.268,y,.66),.019,minl=1)
        if kind=='a':
            if L.lod<2:
                for y in(-.42,.42) if not hurt else (): L.tube('rope',[(-.27,y,.55),(-.2,y,.70),(.15,y,.70),(.27,y,.55)],.008,5,key='btie')
            for s in(-1,1):
                if hurt and s>0: continue
                pennant(L,(s*(.285),.06,.55),.42,.36,(s,0,0))
        else: pennant(L,(-.245,.21,.57),.34,.34,(-1,0,0))
    if hurt and L.lod<2:
        r=rnd('sp')
        for i in range(6): L.femur((.25+r.uniform(-.1,.2),r.uniform(-.4,.4),.03),(.3+r.uniform(-.1,.2),r.uniform(-.4,.4),.05),.012,minl=1)
P('barricade','b',barricade,'b'); P('barricade','s1',barricade,'a',1); P('barricade','s2',barricade,'a',2); P('barricade','b-damaged',barricade,'b',3,True); P('barricade','final',barricade); P('barricade','damaged',barricade,'a',3,True); P('barricade','pieces',barricade)

SIZE={'bridge':4096,'weir':4096,'earth-ramp':4096,'stakes':1024,'barricade':2048}
WL={'bridge':-.02,'weir':-.45}
SEEDS={'bridge':[(-.3,-.3,.28),(.3,-.3,.28),(-.3,.3,.28),(.3,.3,.28),(.56,-.3,.6),(.56,.3,.5),(0,-.1,-.3),(0,.15,-.3)],
 'weir':[(x,y,z) for x in(-.5,0,.5) for y in(-.25,.25) for z in(-1.1,-.3,.4)]+[(-.6,0,1.2),(.6,0,1.2),(0,-.3,1),(0,.3,1)],
 'earth-ramp':[(x,0,.2) for x in(-1.9,-.7,.7,1.9)]+[(s*2.56,y,.4) for s in(-1,1) for y in(-.3,.3)]+[(s*2.56,0,1.1) for s in(-1,1)],
 'stakes':[(0,y,.3) for y in(-.4,-.2,0,.2,.4)],'barricade':[(s*.137,0,.14+.27*l) for s in(-1,1) for l in(0,1)]+[(0,0,.62)]}
def make(k,out):
    kit.WATER=WL.get(k); kit.GROUND=-60. if k in('bridge','weir') else -.002; F=dict(K[k]); names=[n for n,_ in K[k]]
    fn=lambda L:F[L.look](L)
    return build(k,fn,looks=names,size=SIZE[k],seeds=SEEDS[k],out=f'{out}/{k}',foot=[5,1] if k=='earth-ramp' else [1,1],name='Concord '+k)
if __name__=='__main__':
    for k in sys.argv[2:] or list(K): make(k,sys.argv[1])
