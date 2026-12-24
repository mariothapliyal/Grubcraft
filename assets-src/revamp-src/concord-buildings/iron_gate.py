"""Iron Gate (1 x 3, opens for units; passage along X, wall line along Y): bundled-femur posts under a femur-topped iron
lintel. The doorway is clear for |y| < 1.42 below 1.84. The door leaf is its own model, hinged at its origin and lying
along +Y, the same on both faces; the game hangs it at x = -0.27."""
from parts2 import *
PX=1.70; PH=1.98; UL=1.84; HX=-.27; LEN=1.465
def leaf(L,y0=0.,x=0.,turn=1,z0=.10,top=lambda y:1.80,broken=False,arch=False):
    """drawn in world axes: y along the leaf"""
    q=rnd('leaf',broken); n=9
    P=lambda y,z,dx=0.:V(x+dx,y0+turn*y,z)
    for k in range(n):
        y=.10+k*(LEN-.20)/(n-1); t=top(y)
        if L.lod==3 and k%2: continue
        if broken and k in(3,4,5): 
            a=q.uniform(.45,.75); L.tube('iron',[P(y,z0),P(y,a*.7),P(y+q.uniform(-.05,.05),a,q.uniform(-.14,.14))],[.022,.022,.012],{0:6,1:5}.get(L.lod,4),key='lbar',cap=True); continue
        L.tube('iron',[P(y,z0),P(y,t-.12)],.022,{0:6,1:5}.get(L.lod,4) if L.lod<3 else 3,key='lbar')
        L.lathe('copper',P(y,t-.14),[(.012,0),(.042,.03),(.001,.14)],5 if L.lod<2 else 3,key='lspear')
        if L.lod==0: L.lathe('iron',P(y,1.22),[(.022,0),(.04,.02),(.04,.05),(.022,.07)],6,key='lcol')
    Z=(z0+.07,.86,1.44) if L.lod<3 else (z0+.07,1.44)
    for i,z in enumerate(Z):
        if broken and i==1: 
            for a,b in((.02,.42),(1.12,LEN)): L.box('iron',P((a+b)/2,z),(.075,b-a,.075),key='lrb%d'%(a*9),bev=.01)
        elif broken and i==2: L.beam('iron',P(.03,z),P(.62,z-.03),.075,.075,key='lrb7'); L.beam('iron',P(.95,z-.05),P(LEN-.02,z),.075,.075,key='lrb8')
        else: L.box('iron',P(LEN/2,z),(.075,LEN-.004,.075),key='lrail',bev=.01)
    for y in(.035,LEN-.035): t=top(y)-.16; L.box('iron',P(y,(z0+t)/2),(.085,.07,t-z0),key='lst%d'%(t*50),bev=.01)
    if L.lod<2:
        for s in(-1,1):
            if not broken:   # skull boss and crossed femurs in the middle, brass lock at the free edge
                L.skull(P(LEN/2,1.15,s*.055),.115,face=(s,0,0),minl=0); [L.femur(P(LEN/2-.26*k,.98,s*.035),P(LEN/2+.26*k,1.32,s*.035),.026,minl=1) for k in(-1,1)]
            L.box('brass',P(LEN-.16,.90,s*.045),(.02,.20,.26),key='llock',bev=.006); L.lathe('ink',P(LEN-.16,.92,s*.055),[(.022,0),(.02,.004)],8,axis=(s,0,0),cap=True,key='lkey')
            for z in(Z[0],Z[-1]):
                for y in((.25,.55,.90,1.2) if L.lod==0 else ()): broken and z>1 or L.lathe('brass',P(y,z,s*.036),[(.026,0),(.018,.016),(.001,.022)],7,axis=(s,0,0),key='lstud')
        for z in(.42,1.30): L.lathe('iron',P(.0,z-.06),[(.052,0),(.052,.12)],8,key='lhin',cap=True)
def paving(L,w=.92,l=3.7,z=.04):
    """flush threshold: slabs you can march over"""
    if L.look=='pieces': return
    if L.lod==3: L.box('stone',(0,0,z/2-.2),(l,w,z+.4),key='gpfar',skip='-z'); return
    n=7 if L.lod<2 else 3
    for i in range(n): L.box('stone' if i%3 else 'darkstone',(-l/2+l*(i+.5)/n,0,z/2-.2),(l/n-.006,w,z+.4),bev=.014,skip='-z',key='gpav%d'%(i%3))
def post(L,s,h):
    x=s*PX; F=lambda a,b,r,m=1: None if L.gone((V(*a)+V(*b))/2,.02) else L.femur(a,b,r,minl=m)
    L.box('darkstone',(x,0,.09),(.46,.52,.32),bev=.03,skip='-z',key='gfoot'); L.lod<3 and not L.gone((x,0,.3)) and L.box('stone',(x,0,.29),(.38,.42,.10),bev=.02,skip='-z',key='gfoot2')
    if L.look=='s1': return
    if L.lod<3:
        F((x,0,.30),(x,0,h),.064,0)
        for a in range(4): t=a*PI/2+PI/4; p=V(x+math.cos(t)*.105,math.sin(t)*.125,0); F(p+V(0,0,.32),p+V(0,0,h-.04),.046,1)
    else: L.box('bone',(x,0,(h+.3)/2),(.32,.34,h-.3),key='gpfar',skip='-z +z')
    if L.lod<2:
        for z in(.52,1.10,1.62): L.gone((x,0,z),.05) or L.lathe('iron',(x,0,z),[(.09,-.002),(.205,0),(.218,.012),(.218,.075),(.205,.087),(.09,.089)],10,key='gband')
    if L.gone((x,0,h),.02): return
    L.box('bone',(x,0,h-.01),(.46,.48,.10),bev=.02,key='gcap')
SEEDS=[(0,s*1.67,z) for s in(-1,1) for z in(.5,1.4,2.3)]+[(0,-.6,2.0),(0,.6,2.0)]
def draw(L):
    L.capfar=True
    if L.look in('leaf','leaf_broken'): leaf(L,broken=L.look=='leaf_broken'); return
    K=L.look; setup(L,[((0,1.2,2.2),.75),((0,1.9,1.4),.35)],.42,1.5)
    with L.at((0,0,0),PI/2):
        paving(L)
        for s in(-1,1):
            post(L,s,PH)
            for x in((1.84,) if K!='s1' else ()): L.gone((s*x,0,.7),.05) or L.femur((s*x,0,.0),(s*x,0,1.22),.028,minl=1)
        if K not in('s1','s2'):
            n=4 if L.lod<2 or L.dmg or L.cells else 1
            for i in range(n):
                c=(-1.80+3.6*(i+.5)/n,0,UL+.075+.01)
                if not L.gone(c): L.box('iron',c,(3.6/n-.002,.26,.15),bev=.012,key='glin%d'%n)
            if L.lod<3:
                for y,r in((-.075,.055),(.075,.055)): [L.gone((s*.92,y,UL+.2)) or L.femur((s*.02,y,UL+.215),(s*1.86,y,UL+.215),r,minl=0) for s in(-1,1)]
                for x in(-1.1,-.36,.36,1.1): L.gone((x,0,UL+.2)) or L.lod>1 or L.box('iron',(x,0,UL+.16),(.07,.30,.24),key='gstr',bev=.008)
            else: L.box('bone',(0,0,UL+.22),(3.7,.24,.12),key='gfem')
        if K in DONE:
            if L.lod<3:
                for f in(-1,1): [L.gone((x,0,UL+.08)) or flat_team(L,(x,f*.142,UL+.085),(.60,.03,.085)) for x in(-.73,0,.73)]
            if not L.gone((0,0,2.3)): 
                L.skull((0,-.05,2.30),.19,minl=0); L.lod<2 and [L.femur((-.42*k,.05,2.12),(.42*k,.05,2.62),.045) for k in(-1,1)]
            for s in(-1,1):
                x=s*PX
                if L.gone((x,0,2.2),.02): continue
                finial(L,(x,0,PH+.04),.42,.115); 
                for f in(-1,1): hang(L,(x-.13*-f,f*.25,1.86),(x+.13*-f,f*.25,1.86),1.05); L.lod<3 and L.tube('iron',[(x-.17,f*.25,1.87),(x+.17,f*.25,1.87)],.014,5,key='gbar')
                f=-1 if s>0 else 1; L.lod<3 and L.tube('iron',[(x,f*.2,PH-.02),(x,f*.42,PH+.04)],.016,5,key='garm'); lamp_head(L,(x+s*.0,f*.42,PH+.03),False,1.05)
                L.lod<2 and L.box('paper',(x-s*.21,-.20,1.2),(.10,.008,.16),key='tag')
            if L.lod<2:       # chains along the lintel, never lower than 1.87
                for f in(-1,1):
                    for s in(-1,1):
                        if L.gone((s*.7,f*.1,1.95)): continue
                        t=np.linspace(0,1,8 if L.lod==0 else 5); L.tube('iron',[(s*(.12+1.2*u),f*.165,2.0-.11*math.sin(u*PI)) for u in t],.014,4,key='gchn')
        if K=='s2' or K=='s3':
            for s in(-1,1):
                for f in(-1,1): pole(L,(s*1.42 if 0 else s*1.95,f*.42,.0),2.3 if K=='s2' else 2.1); 
                L.lod<3 and L.beam('iron',(s*1.95,-.5,1.5),(s*1.95,.5,1.5),.03,.03,key='gled'); L.lod<3 and L.box('rawwood',(s*1.95,0,1.54),(.16,.9,.03),key='gbrd')
        if K=='s1': [pole(L,(s*1.9,f*.4,.0),.8) for s in(-1,1) for f in(-1,1)]; pile(L,'brick',(1.2,.1,.04),(3,2,2)); coffin(L,(-1.1,.05,.04),PI/2)
        if K=='s2': coffin(L,(1.15,.18,.04),PI/2)
        if K=='damaged' and L.lod<3: rubble(L,(1.67,-.36,.05),.09,.2,20,1,mats=('bone','iron','bone'),s=.10,beams=0); L.lod<2 and [L.femur((1.50,-.46,.09),(1.88,-.38,.12),.035), L.femur((1.50,.36,.08),(1.88,.42,.08),.035)]
    if K=='s3': leaf(L,y0=-1.47,x=HX)
if __name__=='__main__': build('iron-gate',draw,looks=('final','s1','s2','s3','damaged','pieces','leaf','leaf_broken'),seeds=SEEDS,foot=(1,3),name='Iron Gate')
