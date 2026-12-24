"""Carrion Concord walls, cut to the game's wall kit: 1 tile = 1 unit, wall line x = 0, a run exactly one tile long
along the model's z, posts standing on the joints, the outside facing +x.
  bone-fence      1.2 tall   thigh bones and ribs lashed on a stone kerb   runs A, B, C
  ossuary-wall    1.65 tall  stacked bone ends and rows of skulls           runs A, B
  mausoleum-wall  2.1 tall   dark ashlar with lamplit skull niches          runs A, B
Looks: <name> (run A), _run_b, _run_c, _half_run, _post, _end_post, _cracked, _battlements_lost, _partial_gap, _breach."""
import sys
from parts2 import *
RUNS=('final','run_b','run_c'); HURT=('cracked','battlements_lost','partial_gap','breach')
n1=lambda x,s=0:noise3(np.stack([np.asarray(x)*1.0,np.asarray(x)*0+s*3.1,np.asarray(x)*0],-1),2.,s+11)
def topline(kind,H,lost):
    """how high the wall still stands at world y"""
    if kind=='battlements_lost': return lambda W:lost+.10*n1(W[:,1]*1.6,3)-.02
    if kind=='partial_gap':
        def f(W): t=np.clip((np.abs(W[:,1]+.02)-.15)/.27,0,1); return .34*H+(H*1.25-.34*H)*t**1.1+.10*n1(W[:,1]*2.2,5)*(t<.95)
        return f
    if kind=='breach':
        def f(W): t=np.clip((np.abs(W[:,1])-.33)/.13,0,1); return .07+(H*.62-.07)*t+.08*n1(W[:,1]*2.6,7)*t
        return f
def crack(L,y,H,seed=2,sgn=1):
    """a branching split down the face at local y"""
    if L.lod>1: return
    q=rnd('crk',seed); m=9; z=np.linspace(H,0.06,m); x=np.cumsum(q.uniform(-.085,.085,m)); x-=x.mean(); wd=.030*np.sin(np.linspace(.35,2.9,m))+.008
    def rib(X,Z,Wd,k):
        for i in range(len(X)-1):
            a,b=V(X[i],y,Z[i]),V(X[i+1],y,Z[i+1]); ch=L.A('crack',.12,.4,'crackdark',dens=.4); w0,w1=Wd[i]/2,Wd[i+1]/2; q_=[b-V(w1,0,0),b+V(w1,0,0),a+V(w0,0,0),a-V(w0,0,0)]
            if sgn<0: q_=q_[::-1]
            L.add(ch,[[q_[0],q_[1],q_[2]],[q_[0],q_[2],q_[3]]][0:2],V(0,-sgn,0),[[(0,0),(.1,0),(.1,.1)],[(0,0),(.1,.1),(0,.1)]])
    rib(x,z,wd,0); j=4; rib(x[j]+np.array([0,.10,.17,.27]),z[j]+np.array([0,-.10,-.12,-.26]),np.array([.022,.018,.013,.004]),1); rib(x[2]+np.array([0,-.09,-.15,-.24]),z[2]+np.array([0,-.06,-.17,-.20]),np.array([.02,.016,.012,.004]),2)
def spill(L,n,mats,sd=1,r=.40,h=.10,wide=.75,bones=3):
    """what fell lies along both feet, inside the tile's own length"""
    q=rnd('sp',L.real or L.look,n); n=[n,int(n*.45),n//5,max(1,n//10)][L.lod]; k=[1,1.2,1.6,2.0][L.lod]
    for i in range(n):
        s=q.uniform(.6,1.35)*k; S=np.round(np.array([.15,.11,.09])*s/.03)*.03; x=q.uniform(-.40,.40); y=-(q.random()**.8)*wide*(1 if q.random()<.68 else -.8); z=max(.0,h*(1-abs(y)/wide)*q.uniform(.1,1.3))
        L.box(mats[int(q.random()**1.5*len(mats))],(x,y,z+.03),S,rot=rz(q.uniform(0,3))@rx(q.uniform(-.5,.5)),key='sp%d'%(i%5),nv=1,skip='')
    if L.lod<2:
        for i in range(bones): x=q.uniform(-.25,.25); y=-q.uniform(.3,wide); a=q.uniform(0,3); L.femur((x-.12*math.cos(a),y-.12*math.sin(a),.06),(x+.12*math.cos(a),y+.12*math.sin(a),.08),.026,minl=1)
        L.skull((q.uniform(-.3,.3),-wide*.8,.09),.085,face=(.4,-1,.2),minl=1)
def lash(L,x,y,z,r=.06):
    if L.lod==0: L.lathe('rope',(x,y,z-.035),[(r*.4,-.002),(r,0),(r*1.12,.02),(r*1.12,.05),(r,.07),(r*.4,.072)],7,key='lash')
# ---------------------------------------------------------------- level 1
k_=lambda L:L.real in('partial_gap','breach')
def fence(L,v,l=1.):
    """v: which run"""
    q=rnd('fence',v); g=L.gone
    n=2 if L.lod<2 else 1
    for i in range(n):
        L.box('darkstone',(-l/2+l*(i+.5)/n,0,.02),(l/n-.004,.30,.20),bev=.02,skip='-z',key='fkerb%d%d'%(l/n*50,i))
    F=lambda a,b,r,m=1:None if g((V(*a)+V(*b))/2,.02) else L.femur(a,b,r,minl=m)
    if L.lod==3:
        if v=='run_c': m=3 if L.topf else 1; [g((-l/2+l*(i+.5)/m,0,.4)) or L.box('bone',(-l/2+l*(i+.5)/m,0,.36),(l/m,.24,.50),key='fst%d'%(l/m*50),skip='-z') for i in range(m)]; [g((x,0,.68)) or L.box('bone',(x,0,.70),(.17,.2,.22),key='skfar',skip='-z') for x in((-.3,.3) if l>.7 else (0,))]; return
        m=3 if l>.7 else 2
        for i in range(m): x=-l/2+l*(i+.5)/m; g((x,0,.6)) or L.beam('bone',(x,0,.1),(x,0,1.08),.10,.10,key='fpk',skip='-z')
        m2=2 if k_(L) else 1
        for z in(.36,.84):
            for i in range(m2): w=l/m2; x=-l/2+w*(i+.5); g((x,0,z)) or L.box('bone',(x,-.08,z),(w-.03,.08,.08),key='frl%d'%(w*50))
        return
    if L.lod==2 and v=='run_c':
        for j in range(4):
            for i in range(2 if L.topf else 1): w=l/(2 if L.topf else 1); x=-l/2+w*(i+.5); z=.17+j*.105; g((x,0,z)) or L.box('bone',(x,0,z),(w-.03,.27-.03*j,.10),key='fst%d%d'%(j,w*50),skip='-z')
        for x in((-.33,0,.33) if l>.7 else (0,)): g((x,0,.68)) or L.box('bone',(x,0,.68),(.17,.2,.22),key='skfar',skip='-z')
        return
    if v=='run_c':      # stacked bones, skulls on top, rib spikes
        for j in range(4):
            z=.17+j*.105
            for s in(-1,1): F((-l/2+.03,s*(.075-.012*j),z),(l/2-.03,s*(.075-.012*j)+.01,z+.01),.047,1)
        if L.lod<3: [F((x,0,.10),(x,0,.62),.03,2) for x in(-l*.36,l*.36)]
        for x in((-.33,0,.33) if l>.7 else (0,)):
            if not g((x,0,.68)): L.skull((x,-.02,.70),.115,minl=1) if L.lod<3 else L.box('bone',(x,0,.68),(.17,.2,.22),key='skfar')
        for i in range(int(6*l)): x=-l/2+l*(i+.5)/int(6*l); rib(L,x,.08,.52,1.20+q.uniform(-.06,.04))
    else:
        n=int(round((9 if v!='run_b' else 7 if L.lod<2 else 5)*l)); 
        for i in range(n):
            x=-l/2+l*(i+.5)/n; h=1.08+q.uniform(-.08,.10)
            if v=='run_b': F((x,0,.08),(x+q.uniform(-.015,.015),0,h),.050)
            elif i%2==0: F((x,.0,.08),(x+q.uniform(-.02,.02),.0,h),.046)
            else: rib(L,x,.02,.08,1.18+q.uniform(-.05,.05))
        for z in(.36,.84): F((-l/2+.02,-.085,z),(l/2-.02,-.085,z+q.uniform(-.02,.02)),.036); z<.5 or v!='run_b' or F((-l/2+.02,.085,z),(l/2-.02,.085,z),.036)
        for z in(.36,.84):
            for i in range(0,n,2): x=-l/2+l*(i+.5)/n; g((x,0,z),.03) or lash(L,x,-.03,z,.062)
        if v=='run_b' and l>.7 and not g((0,-.1,.60),.05): L.skull((0,-.115,.61),.13,minl=0); [F((-.26*s,-.10,.46),(.26*s,-.09,.76),.027,1) for s in(-1,1)]
        elif L.lod<2 and l>.7 and not g((.22,-.1,.84),.03): L.skull((.22,-.12,.60),.085,minl=1)
def rib(L,x,y,z0,z1):
    """a rib set upright, curving outward to a point"""
    if L.gone((x,y,(z0+z1)/2),.02): return
    t=np.linspace(0,1,{0:6,1:4,2:2,3:2}[L.lod]); L.tube('bone',[(x,y-.11*k**2.2+.05*math.sin(k*PI),z0+(z1-z0)*k) for k in t],[.034*(1-.93*k**2.5)+.002 for k in t],6 if L.lod<2 else 7,key='ribup')
def fence_post(L,end):
    h=1.32 if not end else 1.52
    if L.lod<3: L.box('darkstone',(0,0,.05),(.36,.36,.28),bev=.03,skip='-z',key='pfoot')
    L.femur((0,0,.14),(0,0,h),.080,minl=0)
    if L.lod<2:
        for a in(.6,2.7,4.8): p=V(math.cos(a)*.10,math.sin(a)*.10,0); L.femur(p+V(0,0,.12),p*.8+V(0,0,h*.72),.036,minl=1)
        for z in(.42,.86): L.lathe('rope',(0,0,z),[(.06,-.002),(.135,0),(.15,.03),(.15,.08),(.135,.11),(.06,.112)],10,key='plash')
    L.skull((0,-.02,h+.10),.13) if L.lod<3 else L.box('bone',(0,0,h+.08),(.2,.22,.24),key='skfar')
    if end:
        L.lod<3 and L.tube('iron',[(0,.03,h-.1),(0,.03,h+.62)],.016,5,key='flagp'); hang(L,(.02,.03,h+.60),(.42,.03,h+.60),.42,key='flagc')
# ---------------------------------------------------------------- levels 2 and 3
def mass(L,key,l,t,z0,z1,mat,back,holes=None):
    """the solid body of a run"""
    cut=L.cutf()
    if L.lod==3: return far_mass(L,l,t,z0,z1,mat)
    L.panel(key,(-l/2,-t/2,z0),(1,0,0),(0,0,1),rect(0,0,l,z1-z0),t,mat,back=back,rim='core',holes=None,cut=cut,backdens=.8,uo=0)
def far_mass(L,l,t,z0,z1,mat):
    """furthest level: closed blocks, stepped where the wall is broken"""
    m=4 if L.topf else 1
    for i in range(m):
        x=-l/2+l*(i+.5)/m; h=z1
        if L.topf: h=min(z1,float(L.topf(np.array([[0,x,0]]))[0]))
        if h>z0+.05: L.box(mat,(x,0,(z0+h)/2),(l/m,t,h-z0),key='farm%d'%(l/m*50),skip='-z')
def course(L,key,mat,l,t,z,h,n=2,over=.03,bev=.018):
    n=n if L.lod<2 else 1
    for i in range(n):
        x=-l/2+l*(i+.5)/n
        if not L.gone((x,0,z+h/2),.0): L.box(mat,(x,0,z+h/2),(l/n-.004,t+2*over,h),bev=bev,key='%s%d_%d'%(key,l/n*50,i),skip='-z' if z<.05 else '')
def topping(L,l,t,z,h,mat,n=2,spike=True):
    """merlons along the front edge; the back stays clear to stand on"""
    n=max(1,round(n*l))
    for i in range(n):
        x=-l/2+l*(i+.5)/n; p=V(x,-t/2+.09,z+h/2)
        if L.gone(p+V(0,0,.0)): continue
        L.box(mat,p,(l/n*.56,.18,h),bev=.02,skip='-z',key='mer%d'%(h*100),nv=2)
        if L.lod<2: L.box('bone',p+V(0,0,h/2+.02),(l/n*.56+.05,.23,.045),bev=.012,key='mcap')
def pilaster(L,x,t,z0,z1,r=.05):
    if not L.gone((x,-t/2,(z0+z1)*.6),.02): L.femur((x,-t/2-.02,z0),(x,-t/2-.02,z1),r,minl=1)
def ossuary(L,v,l=1.):
    t=.50; H=1.34
    course(L,'ofoot','darkstone',l,t,-.10,.36,over=.05); mass(L,'oss'+(v if v in('run_b',) else '')+('h' if l<.7 else ''),l,t,.24,H,'ossa','ossa')
    S=(((.52,(-.34,0,.34)),(1.02,(-.17,.17))) if v!='run_b' else ((.78,(-.36,-.12,.12,.36)),)) if l>.7 else ((.78,(-.1,.12)),)
    for z,X in S:
        for x in X:
            if L.gone((x,-t/2,z+.06),.05): continue
            if L.lod<2: L.skull((x,-t/2-.03,z),.108,minl=1 if L.lod==0 or z>.9 else 2)
            elif L.lod==2: L.box('bone',(x,-t/2-.03,z),(.16,.10,.19),key='skfar',skip='+y')
    for z in((.30,H-.10) if v!='run_b' else (.30,.60,.97,H-.10)):       # iron straps
        if L.lod>2: break
        for y in(-1,1): m=3 if L.topf else 1; [L.gone((-l/2+l*(i+.5)/m,0,z),.03) or L.box('iron',(-l/2+l*(i+.5)/m,y*(t/2+.008),z),(l/m-.002,.024,.055),key='strp%d'%(l/m*50),skip='+y -y'.split()[0 if y<0 else 1]+' -x +x') for i in range(m)]
    if l>.7: pilaster(L,-.485 if 0 else .0,t,.27,H-.02) if v=='run_b' and 0 else None
    course(L,'ocop','bone',l,t,H,.09,over=.04); topping(L,l,t,H+.08,.21,'darkstone',2)
def niche(L,x,z,w,h,t,lit,green):
    if L.gone((x,-t/2,z+h*.7),.05): return
    d=.17
    if L.lod==2: L.box('bone',(x,-t/2,z+.10),(.13,.08,.17),key='skfar',skip='+y'); L.box('bone',(x,-t/2-.01,z+h+.03),(w+.12,.06,.07),key='nlint',skip='+y')
    if L.lod<2:
        L.quad(L.A('nbk%d'%(w*100),w,h,'darkstone',dens=.8),(x-w/2,-t/2+d,z),(w,0,0),(0,0,h)); [L.quad(L.A('nsd',d,h,'bone',dens=.7),(x+s*w/2,-t/2+(0 if s<0 else d),z),(0,d if s<0 else -d,0),(0,0,h)) for s in(-1,1)]; L.quad(L.A('nfl%d'%(w*100),w,d,'bone',dens=.7),(x-w/2,-t/2,z),(w,0,0),(0,d,0)); L.quad(L.A('nfl%d'%(w*100),w,d,'bone',dens=.7),(x-w/2,-t/2+d,z+h),(w,0,0),(0,-d,0))
        if L.topf: [L.box('core',(x+s*(w/2+.02),-t/2+d/2+.01,z+h/2),(.034,d-.02,h+.06),key='nbx') for s in(-1,1)]; L.box('core',(x,-t/2+d+.02,z+h/2),(w+.07,.034,h+.06),key='nbb'); L.box('core',(x,-t/2+d/2+.01,z+h+.02),(w+.07,d-.02,.034),key='nbt')
        L.skull((x-(.0 if not lit else .055),-t/2+.07,z+.095),.085,minl=1 if L.lod==0 else 2)
        if lit: g='green' if green else 'amber'; c=L.A('nlamp_'+g,.07,.12,'pane_'+g,noground=1,dens=1.5); [L.quad(c,V(x+.085,-t/2+.07,z+.02)+rz(k*PI/2)@V(-.035,-.035,0),rz(k*PI/2)@V(.07,0,0),(0,0,.12)) for k in range(4)]; L.lathe('copper',(x+.085,-t/2+.07,z+.14),[(.06,0),(.03,.03),(.005,.06)],4,key='nlcap',cap=True)
        L.box('bone',(x,-t/2-.02,z-.025),(w+.10,.09,.05),bev=.01,key='nsill'); L.box('bone',(x,-t/2-.02,z+h+.03),(w+.12,.08,.07),bev=.012,key='nlint')
        if L.lod==0: [L.box('bone',(x+s*(w/2+.025),-t/2-.01,z+h/2),(.05,.05,h),key='njam',skip='+y -z +z') for s in(-1,1)]
def mausoleum(L,v,l=1.):
    t=.58; H=1.72; hw=l>.7; X=((-.25,.25) if v!='run_b' else (-.33,0,.33)) if hw else (0,); w=.27 if v!='run_b' else .20; z,h=.92,.38
    course(L,'mfoot','darkstone',l,t,-.10,.42,over=.055); 
    cut=L.cutf(); hol=unary_union([rect(x+l/2-w/2,z-.30,w,h) for x in X]) if L.lod<2 else None
    # face with the niches cut through it, body behind
    k='mau'+(v if v=='run_b' else '')+('h' if not hw else '')
    if L.lod<2: hol=unary_union([rect(x+l/2-w/2,z-.30,w,h) for x in X if not L.gone((x,-t/2,z+h*.7),.05)] or [sg.Polygon()])
    if L.lod==3: far_mass(L,l,t,.30,H,'slab')
    else: L.panel(k,(-l/2,-t/2,.30),(1,0,0),(0,0,1),rect(0,0,l,H-.30),.18 if L.lod<2 else t,'slab',back=('core' if L.topf else None) if L.lod<2 else 'slab',rim='core',holes=hol,cut=cut,wh=(l,H-.30))
    if L.lod<2: L.panel(k+'b',(-l/2,-t/2+.175,.30),(1,0,0),(0,0,1),rect(0,0,l,H-.30),t-.175,'slab',back='slab',rim='core',cut=cut,wh=(l,H-.30),backdens=.8,far=False,dens=.5)
    for i,x in enumerate(X): niche(L,x,z,w,h,t,(i%2==0) or v!='run_b',i%2==1)
    if L.lod<2:
        for i in range(max(2,int(4*l))):      # name stones under the niches
            m=max(2,int(4*l)); x=-l/2+l*(i+.5)/m; c=(x,-t/2,.62)
            if not L.gone(c,.05): L.box('bone',c,(l/m-.05,.03,.24),skip='+y',key='nfr',bev=.0); L.quad(L.A('name%d'%i,l/m-.08,.20,'name%d'%i),(x-(l/m-.08)/2,-t/2-.018,.52),(l/m-.08,0,0),(0,0,.20))
        if L.lod==0: 
            for x in((0,) if v!='run_b' else (-.165,.165)) if hw else (): pilaster(L,x,t,.80,H-.06,.036)
    course(L,'mstr','bone',l,t,H-.04,.10,over=.05); 
    if L.lod<3: 
        m=3 if L.topf else 1
        [L.gone((-l/2+l*(i+.5)/m,0,1.47),.03) or L.box('iron',(-l/2+l*(i+.5)/m,-t/2-.006,1.47),(l/m-.002,.024,.05),key='strp%d'%(l/m*50),skip='+y -x +x') for i in range(m)]
    topping(L,l,t,H+.05,.27,'darkstone',2)
    if L.lod<2:
        for i in range(max(1,round(2*l))):
            x=-l/2+l*(i+.5)/max(1,round(2*l))
            if not L.gone((x,-t/2,H+.32)): L.lathe('iron',(x,-t/2+.09,H+.35),[(.03,0),(.014,.03),(.026,.06),(.001,.14)],5,key='mspk')
def pier(L,lv,end):
    r,H=(.36,1.62) if lv==2 else (.42,2.08); mat='ossa' if lv==2 else 'slab'; w=2*r*math.tan(PI/8)
    L.lathe('darkstone',(0,0,-.10),[(r+.10,0),(r+.10,.34),(r+.03,.42)],8,key='pbase%d'%lv,lodseg=(1,1,1,.75)); 
    if L.lod<3:
        for k in range(8):
            with L.at((0,0,.30),2*PI*k/8): L.quad(L.A('pface%d_%d'%(lv,k%2),w,H-.42,mat),(-w/2,-r,0),(w,0,0),(0,0,H-.42))
        L.lathe('bone',(0,0,H-.13),[(r+.02,0),(r+.09,.05),(r+.09,.12),(r+.01,.15)],8,key='pcap%d'%lv,lodseg=(1,1,1,1)); L.lathe('darkstone',(0,0,H+.01),[(r+.025,0),(r*.92,.07),(r*.45,.15),(.10,.17)],8,key='ptop%d'%lv,cap=True,lodseg=(1,1,1,1))
    else: L.lathe(mat,(0,0,.2),[(r+.03,0),(r+.03,H),(.05,H+.1)],6,key='pfar%d'%lv,lodseg=(1,1,1,1))
    L.skull((0,-.02,H+.33),.165) if L.lod<3 else L.box('bone',(0,0,H+.28),(.22,.26,.3),key='skfar')
    if L.lod<2:
        for a in range(4): t=a*PI/2+PI/4; p=V(math.cos(t),math.sin(t),0); L.femur(p*(r+.02)+V(0,0,.32),p*(r+.02)+V(0,0,H-.12),.048,minl=1)
        L.lathe('iron',(0,0,.80 if lv==2 else 1.05),[(r+.035,0),(r+.045,.01),(r+.045,.06),(r+.035,.07)],8,key='pband%d'%lv)
        if lv==3: L.skull((0,-r-.04,.78),.11,minl=1)
    if lv==3:
        L.lod<2 and L.tube('iron',[(0,-r-.02,1.66),(0,-r-.20,1.72),(0,-r-.24,1.66)],.018,5,key='plarm'); lamp_head(L,(0,-r-.24,1.66),False,1.15)
    if end:
        h=H+.50; L.lod<3 and L.tube('iron',[(0,.10,H),(0,.10,h+.75)],.020,6,key='flagp2'); hang(L,(.02,.10,h+.72),(.50,.10,h+.72),.55,key='flagc2')
WALLS={'bone-fence':(fence,1,1.2,.92,('run_b','run_c')),'ossuary-wall':(ossuary,2,1.65,1.36,('run_b',)),'mausoleum-wall':(mausoleum,3,2.1,1.72,('run_b',))}
def draw_wall(slug):
    fn,lv,H,lost,_=WALLS[slug]; mats={1:('bone','bone','darkstone'),2:('bone','darkstone','core'),3:('darkstone','slab','bone')}[lv]
    def draw(L):
        k=L.look; L.farall=True; L.capfar=True; L.eco=True
        if k in HURT:
            L.topf=topline(k,H,lost)
            if k=='cracked': L.topf=lambda W:H*1.3-.16*H*np.exp(-((W[:,1]-.04)/.10)**2)*2.2; L.dmg=[((.30 if lv>1 else .1,-.10,H*.62),.09),((.30 if lv>1 else .1,.16,H*.30),.07)] if lv>1 else [((0,.06,H*.6),.10)]
        with L.at((0,0,0),PI/2):
            with L.as_('final'):
                L.topf=L.topf
                if k in RUNS: fn(L,k)
                elif k=='half_run': fn(L,'final',.5)
                elif k in('post','end_post'): fence_post(L,k=='end_post') if lv==1 else pier(L,lv,k=='end_post')
                else:
                    fn(L,'final'); th={1:.15,2:.25,3:.29}[lv]
                    if k=='cracked' and lv>1: crack(L,-th-.006,lost-.05); crack(L,th+.006,lost-.05,3,-1); spill(L,8,mats,h=.02,wide=.5,bones=1)
                    elif k=='cracked': spill(L,4,mats,h=.02,wide=.35,bones=3)
                    else: spill(L,{'battlements_lost':14,'partial_gap':26,'breach':34}[k] if lv>1 else {'battlements_lost':3,'partial_gap':5,'breach':7}[k],mats,h={'breach':.10}.get(k,.12),wide=.62 if lv>1 else .45,bones=3 if lv>1 else {'battlements_lost':4,'partial_gap':6,'breach':8}[k])
    return draw
if __name__=='__main__':
    s=sys.argv.pop(1)
    build(s,draw_wall(s),looks=('final',)+WALLS[s][4]+('half_run','post','end_post')+HURT,size=2048,foot=(1,1),name={'bone-fence':'Bone Fence','ossuary-wall':'Ossuary Wall','mausoleum-wall':'Mausoleum Wall'}[s])
