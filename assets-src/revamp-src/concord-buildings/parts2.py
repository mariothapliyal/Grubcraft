"""More Carrion Concord parts: whole houses, step gables, towers, domes, columns, yard goods, engines."""
from parts import *
def A(s,z,w=.3,h=.6,glow='amber',sh=False,skull=False,**k): return dict(s=s,z=z,w=w,h=h,glow=glow,sh=sh,skull=skull,**k)
def stepg(w,ze,n=2,sh=.3,tw=.16):
    """step gable outline"""
    q=[(0,ze)]; dx=(w/2-tw)/n
    for i in range(n+1): q+=[(dx*i,ze+sh*(i+1)),(dx*(i+1) if i<n else w/2+tw,ze+sh*(i+1))]
    q+=[(w-x,z) for x,z in q[1:-2][::-1]]+[(w,ze)]; return q
def house(L,key,b,ze,rh,mat='brick',gable='bell',gr=1.1,steps_=(2,.3,.16),wins={},bands=(),sides='frbl',eaves=(-1,1),gwin=None,emblem=True,base=True,quoin=(0,1,2,3),cornice=True,floorz=(),chims=(),fins=True,roof=True,s3part=True,ukey=None):
    """a gabled house, ridge front to back. wins: side -> list of openings"""
    W=b[1]-b[0]; K=L.look; uk=ukey or key
    for i,sd in enumerate(sides):
        with onwall(L,sd,b):
            w=wlen(sd,b); p=rect(0,0,w,ze)
            if sd=='b': p=p.union(sg.Polygon([(0,ze),(w,ze),(w/2,ze+rh)]))
            wall(L,uk+('s' if sd in 'rl' and ukey else sd),w,p,wins.get(sd,()),mat=mat,uo='frbl'.index(sd)*2.3)
    if quoin: quoins(L,b,.12,ze-.05,corners=quoin)
    G=lambda z:{sd:[(a['s']-a['w']/2-.11,a['s']+a['w']/2+.11) for a in v if a.get('kind') and a['z']-.06<z<a['z']+a['h']+.15] for sd,v in wins.items()}
    for z in bands: band(L,b,z,sides=sides,gaps=G(z))
    if cornice: band(L,b,ze-.02,.12,.08,sides=sides)
    if base: band(L,b,.30,.12,.05,'darkstone',sides=sides,gaps=G(.3))
    if floorz: floors(L,b,floorz)
    if K not in('s1','s2'):
        gh=gr if gable=='bell' else steps_[1]*(steps_[0]+1); q=bell(W,ze,gr) if gable=='bell' else stepg(W,ze,*steps_)
        g=sg.Polygon([(0,ze)]+q[1:-1]+[(W,ze)]); H=None
        with onwall(L,'f',b):
            if gwin: gs,gz,gw_,gh_=gwin; H=rect(gs-gw_/2,gz-ze,gw_,gh_)
            L.panel(uk+'gab',(0,-.02,ze),(1,0,0),(0,0,1),sg.Polygon([(x,z-ze) for x,z in g.exterior.coords]),.2,'stucco',wh=(W,gh),holes=H,rim='core',cut=L.cutf())
            if gwin: window(L,(0,-.02,0),gs,gz,gw_,gh_,'green',sh=False)
            outline(L,q,-.07,.20,key='cope' if gable=='bell' else 'copes')
            if emblem and gable=='bell' and L.lod<2 and K in DONE and not L.gone((W/2,-.05,ze+gr-.3)): L.skull((W/2,-.09,ze+gr-.31),.10,minl=int(L.eco)); [L.femur((W/2-.2*s,-.05,ze+gr-.43),(W/2+.2*s,-.05,ze+gr-.17),.018) for s in(-1,1)]
        if fins and K in DONE:
            x=(b[0]+b[1])/2; finial(L,(x,b[2]+.06,ze+gh+.05),.44,.10 if gable=='bell' else .07)
            if gable=='bell': [finial(L,(x+s*(W/2-.08),b[2]+.06,ze+.22),.34,.07) for s in(-1,1)]
    if roof: gable_roof(L,b,ze,rh,key='roof'+uk,front=-.1,part=(b[2]+.1,(b[2]+b[3])/2+.1) if K=='s3' and s3part else None,eaves=eaves)
    for c in chims: chimney(L,*c)
    if K=='s2': frame_posts(L,b,min(1.2,ze-.5),ze)
def octo(L,key,ap,z0,z1,mat='brickdark',wins={},n=8,c=(0,0),t=.12):
    """eight-sided storey; wins: face number -> openings (0 front, 2 right, 4 back, 6 left)"""
    w=2*ap*math.tan(PI/n)
    for k in range(n):
        with L.at((c[0],c[1],z0),2*PI*k/n):
            with L.at((-w/2,-ap,0)): wall(L,key+('w' if k in wins else ''),w,rect(0,0,w,z1-z0),wins.get(k,()),mat=mat,t=t,uo=0)
def ring(L,ap,z,h,d,mat='bone',n=8,c=(0,0),key='ring'):
    """moulding round an n-sided storey"""
    if L.lod==3 or L.lod==2 and h<.11: return
    r=(ap+d/2)*2*math.tan(PI/n)
    for k in range(n):
        with L.at((c[0],c[1],z),2*PI*k/n):
            if not L.gone((0,-ap,0),.08): L.box(mat,(0,-ap-d/2+.02,0),(r+.012,d+.04,h),bev=.012,skip='+y'+(' -x +x' if L.lod else ''),key='%s%d'%(key,r*50))
def dome(L,c,r,h,seg=24,ribs=8,mat='copper',key='dome',ribmat='copper'):
    if L.look in('s1','s2') or L.look=='s3': return
    a=np.linspace(0,PI/2,{0:9,1:6,2:4,3:3}[L.lod]); L.tube(mat,[V(*c)+V(0,0,h*math.sin(x)) for x in a],[max(.03,r*math.cos(x)) for x in a],seg,key=key,lodseg=(1,.67,.42,.33))
    if L.lod<3:
        for k in range(ribs):
            t=2*PI*(k+.5)/ribs; L.tube(ribmat,[V(*c)+V(math.cos(t)*r*1.01*math.cos(x),math.sin(t)*r*1.01*math.cos(x),h*1.01*math.sin(x)) for x in a[:-1]]+[V(*c)+V(0,0,h*1.01)],.028 if ribmat=='copper' else .04,5,key=key+'rib')
def slab(L,key,b,z,t=.12,mat='stone',**k): L.panel(key,(b[0],b[2],z),(1,0,0),(0,1,0),sg.box(0,0,b[1]-b[0],b[3]-b[2]),t,mat,back=mat,rim=mat,far=False,cut=L.cutf() if L.dmg else None,**k) if L.top>z-.05 else None
def grow(b,d): return (b[0]-d,b[1]+d,b[2]-d,b[3]+d)
def merlons(L,b,z,n=(3,3),s=(.22,.14,.28),mat='stone',front=True,corner=.24,skulls=False):
    if L.top<z: return
    x0,x1,y0,y1=b
    for x,sx in((x0,1),(x1,-1)):
        for y,sy in((y0,1),(y1,-1)):
            p=V(x+sx*corner/2,y+sy*corner/2,z+s[2]*.6)
            if L.gone(p): continue
            with L.whole(p):
                L.box(mat,p,(corner,corner,s[2]*1.2),bev=.02,skip='-z',key='mcor')
                if skulls and L.look in DONE and L.lod<3: L.skull(p+V(0,0,s[2]*.6+.10),.095,face=(-sx,-sy,0),minl=1) if L.lod<2 else L.box('bone',p+V(0,0,s[2]*.6+.08),(.15,.15,.17),key='skfar')
    if L.lod>2: return
    for sd in 'frbl':
        if sd=='f' and not front: continue
        W=wlen(sd,b); k=n[0] if sd in 'fb' else n[1]
        with onwall(L,sd,b):
            for i in range(k):
                p=V(corner+(W-2*corner)*(i+.5)/k,s[1]/2,z+s[2]/2)
                if not L.gone(p): L.box(mat,p,s,bev=.018,skip='-z',key='merl')
def column(L,p,h,r=.12,key='col'):
    """bone column on a stone foot with a carved capital"""
    p=V(*p)
    if L.look in('s1','s2') or L.gone(p+V(0,0,h*.5),.05): return
    with L.whole(p+V(0,0,h/2)):
        if L.lod==3: L.beam('bone',p,p+V(0,0,h),r*1.7,r*1.7,key=key+'far'); return
        L.box('darkstone',p+V(0,0,.05),(r*2.9,r*2.9,.10),bev=.014,skip='-z',key=key+'ft'); L.box('bone',p+V(0,0,h-.05),(r*2.9,r*2.9,.10),bev=.014,key=key+'cp')
        q=[(r*1.35,.1),(r*1.35,.15),(r*1.05,.2),(r*.95,h*.35),(r*.82,h-.32),(r*1.0,h-.30),(r*.85,h-.26),(r*1.3,h-.1)]; L.lathe('bone',p,q if L.lod<1 or L.lod<2 and not L.eco else [(r*1.2,.1),(r*.95,.24),(r*.82,h-.3),(r*1.2,h-.1)] if L.lod<2 else [(r*1.1,.1),(r*.85,h-.1)],12,key=key)
def beamstone(L,a,b,w,h,mat='bone',n=None,key='arch'):
    """a lintel in lengths from a to b"""
    a,b=V(*a),V(*b); l=np.linalg.norm(b-a); n=n or (max(1,round(l/.7)) if L.lod<2 else 1)
    for i in range(n):
        p,q=a+(b-a)*i/n,a+(b-a)*(i+1)/n
        if L.gone((p+q)/2,.05): continue
        d=q-p; ax=abs(d[0])>abs(d[1]); L.box(mat,(p+q)/2,(l/n-.004,w,h) if ax else (w,l/n-.004,h),bev=.014,key='%s%d%d'%(key,l/n*50,h*100))
def banner(L,p,h=1.9,w=.34,hh=.8,rot=0,skull=True,free=True):
    """team cloth on an iron pole"""
    if L.look not in DONE or L.gone(V(*p)+V(0,0,h*.5),.05): return
    with L.at(p,rot):
        with L.whole((0,0,h/2)):
            if free:
                L.beam('iron',(0,0,0),(0,0,h),.035,.035,key='bpole') if L.lod>1 else L.tube('iron',[(0,0,0),(0,0,h)],.022,7,key='bpole%d'%(h*10))
                if L.lod<2 and skull: L.skull((0,-.01,h+.05),.06,minl=1)
            if L.lod<3: L.tube('iron',[(-w/2-.05,-.03,h-.1),(w/2+.05,-.03,h-.1)],.013,5,key='bbar')
            hang(L,(-w/2,-.045,h-.1),(w/2,-.045,h-.1),hh)
def hang(L,a,b,hh,mat='team',key='hang',fork=True):
    """a cloth hanging straight from a to b with a swallowtail"""
    a,b=V(*a),V(*b); n,m={0:(9,7),1:(5,4),2:(3,2),3:(3,2)}[L.lod]; U,W=np.meshgrid(np.linspace(0,1,n),np.linspace(0,1,m)); sd=nrm(np.cross(b-a,UP)); t=1-W
    d=hh*(1-.2*(1-abs(2*U-1))*fork)*t; Q=a+(b-a)*U[...,None]-UP*d[...,None]+sd*(.022*np.sin(U*7+t*3)*t)[...,None]; sheet(L,mat,Q,'%s%d%d'%(key,np.linalg.norm(b-a)*50,hh*20))
def flat_team(L,c,size,rot=None,key='tw'): L.box('teamwood',c,size,rot=rot,bev=.01,key=key+'%d%d'%(size[0]*50,size[2]*50))
def scales(L,p,s=1.,rot=0,post=0):
    """the Concord's gilt scales; p = hanging point, or foot when post>0"""
    if L.look not in DONE or L.lod>2 or L.gone(p,.05): return
    with L.at(p,rot,sc=s):
        with L.whole((0,0,0)):
            if post:
                L.lathe('brass',(0,0,0),[(.16,0),(.16,.05),(.05,.1),(.035,post*.5),(.05,post*.55),(.03,post)],10,key='scpost'); o=V(0,0,post)
            else: o=V(0,0,-.12); L.tube('brass',[(0,0,0),o],.012,5,key='schook')
            L.lathe('brass',o-V(0,0,.05),[(.01,0),(.04,.03),(.04,.07),(.01,.10)],8,key='scball'); L.beam('brass',o+V(-.3,0,.02),o+V(.3,0,-.02),.03,.045,key='scbeam')
            for x in(-1,1):
                q=o+V(x*.28,0,-x*.02)
                if L.lod<2:
                    for k in range(3): t=k*2.09+.5; L.tube('brass',[q,q+V(.11*math.cos(t),.11*math.sin(t),-.26)],.006,3,key='scch')
                L.lathe('brass',q-V(0,0,.31),[(.02,0),(.09,.015),(.125,.05)],10,key='scpan',cap=True); L.lathe('brass',q-V(0,0,.262),[(.118,0),(.002,.002)],10,key='scin')
def bellm(L,p,r=.14):
    if L.look in DONE and L.lod<3 and not L.gone(p,.05): L.lathe('brass',p,[(r,0),(r*.95,r*.18),(r*.68,r*.5),(r*.58,r*1.1),(r*.35,r*1.4),(r*.02,r*1.5)],14,key='bell%d'%(r*100)); L.lod<2 and L.lathe('iron',V(*p)-V(0,0,.05),[(.02,0),(.035,.03),(.01,.12)],6,key='clap')
def wheel(L,c,r,rot=0,w=.05):
    with L.at(c,rot):
        a=np.linspace(0,2*PI,{0:17,1:11,2:8,3:6}[L.lod]); 
        if L.lod>=2: L.lathe('timber',(-w/2,0,0),[(r,0),(r,w)],8,axis=(1,0,0),key='whfar',cap=True); return
        for i in range(len(a)-1): L.beam('timber',(0,math.cos(a[i])*r*.93,math.sin(a[i])*r*.93),(0,math.cos(a[i+1])*r*.93,math.sin(a[i+1])*r*.93),w,r*.16,roll=(0,math.cos((a[i]+a[i+1])/2),math.sin((a[i]+a[i+1])/2)),key='felly')
        for k in range(8 if L.lod==0 else 4): t=k*2*PI/(8 if L.lod==0 else 4); L.beam('timber',(0,0,0),(0,math.cos(t)*r*.9,math.sin(t)*r*.9),.03,.035,key='spoke')
        L.lathe('iron',(-w*.8,0,0),[(r*.1,0),(r*.17,.01),(r*.17,w*1.5),(r*.1,w*1.6)],8,axis=(1,0,0),key='hub',cap=True)
def cart(L,p,rot=0):
    """covered merchant's cart with its shafts on the ground"""
    if L.look not in DONE or L.gone(V(*p)+V(0,0,.4)): return
    with L.at(p,rot):
        with L.whole((0,0,.4)):
            for x in(-1,1): L.lod<3 and wheel(L,(x*.36,.1,.27),.27)
            L.box('plank',(0,.05,.36),(.56,1.0,.05),key='cbed',grain='u'); [L.lod<3 and L.box('timber',(x*.27,.05,.46),(.035,1.0,.2),key='cside') for x in(-1,1)]; L.lod<3 and L.box('timber',(0,.54,.46),(.56,.035,.2),key='cend')
            if L.lod<3: [L.beam('timber',(x*.2,-.4,.36),(x*.16,-1.02,.06),.045,.045,key='cshaft') for x in(-1,1)]; L.beam('iron',(-.36,.1,.27),(.36,.1,.27),.035,.035,key='caxle')
            n,m={0:(9,9),1:(6,5),2:(4,3),3:(3,2)}[L.lod]; U,W=np.meshgrid(np.linspace(0,PI,n),np.linspace(0,1,m)); Q=np.stack([.29*np.cos(U)*1.0,.50-W*.72,.50+.33*np.sin(U)**.8+.03*np.sin(W*PI*4)*np.sin(U)],-1); sheet(L,'team',Q,'ctilt'); L.quad(L.A('ctend',.5,.3,'cloth',noground=1),(.26,.49,.48),(-.52,0,0),(0,0,.24)); L.quad(L.A('ctdk',.5,.3,'char'),(-.26,-.2,.48),(.52,0,0),(0,0,.24))
            crate(L,(0,-.32,.385),.24,.1)
def hitch(L,p,l=1.,rot=0):
    if L.look not in DONE: return
    with L.at(p,rot):
        with L.whole((0,0,.3)):
            [L.beam('timber',(x*l/2,0,-.05),(x*l/2,0,.62),.07,.07,key='hpost') for x in(-1,1)]; L.femur((-l/2-.1,0,.56),(l/2+.1,0,.56),.03,minl=1)
def dummy(L,p,rot=0):
    if L.look not in DONE or L.lod>2: return
    with L.at(p,rot):
        with L.whole((0,0,.7)):
            L.beam('timber',(0,0,0),(0,0,1.35),.07,.07,key='dpost'); L.beam('timber',(-.36,0,1.08),(.36,0,1.08),.055,.055,key='darm'); L.lathe('cloth',(0,0,.62),[(.07,0),(.15,.08),(.16,.3),(.13,.45),(.06,.5)],8,key='dbody',cap=True); L.box('teamwood',(0,-.165,.92),(.2,.03,.24),key='dshld'); L.skull((0,-.01,1.42),.10,minl=1) if L.lod<2 else None
def rack(L,p,rot=0):
    """weapon rack: spears and shields"""
    if L.look not in DONE or L.lod>2: return
    with L.at(p,rot):
        with L.whole((0,0,.5)):
            [L.beam('timber',(x*.45,0,0),(x*.45,0,.85),.06,.06,key='rpost') for x in(-1,1)]; [L.beam('timber',(-.5,0,z),(.5,0,z),.05,.05,key='rbar') for z in(.35,.78)]
            for k in range(5):
                x=-.36+k*.18; L.tube('timber',[(x,-.05,.05),(x,.02,1.2)],.012,4,key='spshaft'); L.lathe('iron',(x,.02,1.18),[(.012,0),(.03,.05),(.001,.17)],4,key='sphead')
            for x in(-.24,.24): L.lathe('teamwood',(x,-.09,.5),[(.16,0),(.15,.02),(.05,.045),(.04,.07),(.001,.08)],12,axis=(0,-1,0),key='shld')
def skulls(L,p,n=3,r=.075,rot=0):
    """neat heap of skulls"""
    if L.look not in('final','damaged') or L.gone(p,.1): return
    with L.at(p,rot):
        with L.whole((0,0,.1)):
            if L.lod>=2: L.lathe('bone',(0,0,0),[(r*n*.9,0),(r*.6,r*n*1.4)],5,key='skheap'); return
            q=rnd('sk',*p)
            for k in range(n):
                m=n-k
                for i in range(m):
                    for j in range(max(1,m-1)): 
                        if (0<i<m-1) and 0<j<m-2: continue
                        L.skull(((i-(m-1)/2)*r*1.9,(j-(max(1,m-1)-1)/2)*r*2,r*.95+k*r*1.55),r,face=(q.uniform(-.5,.5),-1,0),minl=2 if k<n-1 else 1)
def shroud(L,p,l=.6,r=.12,rot=0,tilt=0):
    """a wrapped body"""
    M=rz(rot)@ry(tilt)@ry(PI/2)
    with L.at(p,M=M):
        L.lathe('cloth',(0,0,-l/2),[(r*.35,0),(r*.6,l*.04),(r*.55,l*.12),(r*.95,l*.3),(r,l*.55),(r*.62,l*.72),(r*.6,l*.78),(r*.75,l*.88),(r*.35,l)],9,key='shroud',cap=True)
        if L.lod<1:
            for z,k in((.12,.58),(.35,1.),(.55,1.02),(.73,.65)): L.lathe('rope',(0,0,-l/2+l*z),[(r*k+.004,0),(r*k+.006,.02)],9,key='shband')
def crossbow(L,p,rot=0,s=1.):
    if L.look not in DONE or L.gone(p,.05) or L.lod>2: return
    with L.at(p,rot,sc=s):
        with L.whole((0,0,.2)):
            L.lathe('darkstone',(0,0,0),[(.12,0),(.10,.05),(.04,.08),(.04,.28)],7,key='cbped'); L.beam('timber',(0,.36,.33),(0,-.42,.33),.07,.08,key='cbstock')
            for x in(-1,1): L.femur((x*.02,-.30,.36),(x*.42,-.14,.36),.026,minl=1); L.tube('rope',[(x*.42,-.14,.36),(0,.16,.385)],.007,3,key='cbstr')
            L.tube('bone',[(0,.16,.39),(0,-.5,.39)],.012,4,key='cbolt'); L.lathe('iron',(0,-.5,.39),[(.03,0),(.001,.12)],4,axis=(0,-1,0),key='cbhead')
def tower(L,key,b,z0,z1,mat='brickdark',wins={},t=.16,bands=(),q=True,qz=None,foot=True):
    """four-sided storey"""
    for sd in 'frbl':
        with onwall(L,sd,b):
            with L.at((0,0,z0)): w=wlen(sd,b); wall(L,key+sd,w,rect(0,0,w,z1-z0),[dict(a,z=a['z']-z0) for a in wins.get(sd,())],mat=mat,t=t,uo='frbl'.index(sd)*1.7)
    if q: quoins(L,b,qz or z0+.02,z1-.05,h=.22)
    if foot:
        for i,(d,za,zb) in enumerate(((.13,.0,.24),(.07,.24,.60))):
            for sd in 'frbl':
                w=wlen(sd,b); D=[a for a in wins.get(sd,()) if a.get('kind')=='door']; 
                with onwall(L,sd,b):
                    segs=[(-d,w+d)] if not D else [(-d,D[0]['s']-D[0]['w']/2-.11),(D[0]['s']+D[0]['w']/2+.11,w+d)]
                    for a,c in segs:
                        m=max(1,round((c-a)/.55)) if L.lod<2 else 1
                        for j in range(m):
                            p=(a+(c-a)*(j+.5)/m,-d/2+.02,(za+zb)/2)
                            if not L.gone(p,.03): L.box('stone',p,((c-a)/m-.005,d+.04,zb-za),bev=.02,skip='+y -z',key='tfoot%d_%d'%(i,(c-a)/m*40),nv=3)
    for z in bands: band(L,b,z,gaps={sd:[(a['s']-a['w']/2-.11,a['s']+a['w']/2+.11) for a in v if a.get('kind') and a['z']-.06<z<a['z']+a['h']+.15] for sd,v in wins.items()})
def corbels(L,b,z,n=3,h=.36,d=.16,mat='bone'):
    if L.lod>1 or L.top<z: return
    for sd in 'frbl':
        W=wlen(sd,b)
        with onwall(L,sd,b):
            for i in range(n):
                x=W*(i+.5)/n
                if L.gone((x,0,z),.03): continue
                with L.whole((x,0,z)): L.box(mat,(x,-d*.35,z-h*.72),(.10,d*.7,h*.45),bev=.012,skip='+y',key='corbl'); L.box(mat,(x,-d/2,z-h*.25),(.12,d,h*.5),bev=.012,skip='+y',key='corbu')
def railing(L,a,b,h=.34,gap=.24,mat='bone',top='bone'):
    gap*=1.25 if L.eco else 1
    a,b=V(*a),V(*b); l=np.linalg.norm(b-a); n=max(2,round(l/gap))
    if L.look in('s1','s2'): return
    if L.lod==0:
        for i in range(n+1):
            p=a+(b-a)*i/n
            if not L.gone(p,.03): L.lathe(mat,p,*(([(.04,0),(.022,.05),(.042,h*.4),(.022,h-.02)],4) if L.eco else ([(.035,0),(.02,.04),(.042,h*.35),(.02,h*.7),(.035,h-.02)],6)),key='rail%d'%(h*50))
    elif L.lod<3:
        for i in range(0,n+1,2 if L.lod==1 else 5): p=a+(b-a)*i/n; L.gone(p,.03) or L.beam(mat,p,p+V(0,0,h),.05,.05,key='railfar',skip='-z +z')
    m=max(1,round(l/.8)) if L.lod<2 else 1
    for i in range(m):
        p,q=a+(b-a)*i/m,a+(b-a)*(i+1)/m
        if not L.gone((p+q)/2,.05): L.beam(top,p+V(0,0,h+.02),q+V(0,0,h+.02),.09,.06,key='railtop%d'%(l/m*20))
def site(L,poles=None,piles=(),coffins=(),crates=(),boards=(),desk_=None,lad=None):
    """builders' goods. spots are (x,y,turn)"""
    K=L.look
    if K not in('s1','s2','s3'): return
    z=.11
    if K=='s1' and poles:
        for sx in(-1,1):
            for sy in(-1,1): pole(L,(sx*poles[0],sy*poles[1],.1),.95)
    for i,(x,y,a) in enumerate(piles if K=='s1' else piles[:1]): pile(L,'brick',(x,y,z),(2,3,4) if i%2 else (3,2,3),a=a,seed=i)
    for x,y,a in coffins: coffin(L,(x,y,z),a); K=='s1' and coffin(L,(x,y,z+.235),a+.08)
    for x,y,a in crates: crate(L,(x,y,z),.34,a)
    if K!='s3':
        for x,y,a in boards: planks(L,(x,y,z),1.1,6,a)
    if desk_ and K=='s1': desk(L,(desk_[0],desk_[1],z),desk_[2])
    if lad and K in('s2','s3'): ladder(L,*lad)
def lamps(L,x,y,spread=.7,h=1.2,green=False): [lamp_post(L,(x+s*spread,y,.1),h,green) for s in(-1,1)]
