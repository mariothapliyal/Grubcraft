"""Corpse Catapult (blast tower, 2 x 2): squat bone-quoined bastion carrying a rope-sprung catapult of femurs whose
iron basket is heaped with shrouded dead."""
from parts2 import *
from collectors_bolt import slit
HW=.80; B=(-HW,HW,-HW,HW); ZT=2.0; ZP=2.15; AR=math.radians(58)
HOLES=[((.8,-.75,1.75),.66),((-.8,.6,1.1),.4)]
def basket(L,c,r=.33,h=.44):
    c=V(*c)
    if L.lod>=2: L.lathe('iron',c,[(r*.8,0),(r,h)],7,key='bskfar',cap=True)
    else:
        L.lathe('iron',c-V(0,0,.02),[(r,0),(r,.03)],10,key='bskb',cap=True)
        for z in(.2,h): a=np.linspace(0,2*PI,11); L.tube('iron',[c+V(math.cos(t)*r*1.02,math.sin(t)*r*1.02,z) for t in a],.018,4,key='bskr',closed=True)
        for k in range(10): t=k*2*PI/10; L.beam('iron',c+V(math.cos(t)*r,math.sin(t)*r,0),c+V(math.cos(t)*r,math.sin(t)*r,h),.028,.012,key='bskv',roll=(math.cos(t),math.sin(t),0))
    if L.lod<3:
        for (x,y,z,a,q) in((0,.05,.16,.5,.2),(.05,-.05,.33,-.8,-.2),(-.03,0,.47,1.6,.1)): shroud(L,c+V(x,y,z),.62,.13,a,q)
        for x,y,z in((-.15,-.16,.5),(.16,-.12,.52),(.02,.12,.60)): L.skull(c+V(x,y,z),.09,face=(x*3,y*3-.3,0),minl=1)
def machine(L,z):
    if L.look not in DONE or L.gone((0,0,z+.6)): return
    P=V(0,.12,1.12)
    with L.at((0,0,z)):
        with L.whole((0,0,.8)):
            for s in(-1,1):
                L.beam('timber',(s*.60,.74,.09),(s*.60,-.70,.09),.15,.18,bev=.015,key='crail'); 
                if L.lod<2: [L.box('iron',(s*.60,y,.09),(.17,.05,.20),key='crst') for y in(.62,-.58)]
                L.femur((s*.60,.52,.16),(s*.57,P[1]+.03,P[2]),.068); L.femur((s*.60,-.48,.16),(s*.57,P[1]-.03,P[2]),.068); L.lathe('iron',(s*.49 if s>0 else -.71,P[1],P[2]),[(.13,0),(.14,.03),(.14,.19),(.13,.22)],10,axis=(1,0,0),key='chub',cap=True)
            for y in(.74,-.68): L.beam('timber',(-.60,y,.09),(.60,y,.09),.12,.14,key='ccross')
            L.lod<3 and L.beam('timber',(-.58,-.46,.56),(.58,-.46,.56),.08,.08,key='cbar')
            L.tube('rope',[(-.5,P[1],P[2]),(-.2,P[1],P[2]),(.2,P[1],P[2]),(.5,P[1],P[2])],[.13,.115,.115,.13],10,key='skein')
            if L.lod<2:
                for x in np.linspace(-.42,.42,9): L.lathe('rope',(x-.02,P[1],P[2]),[(.13,0),(.142,.02),(.13,.04)],10,axis=(1,0,0),key='skw')
                L.lathe('iron',(-.42,.66,.42),[(.06,0),(.06,.84)],8,axis=(1,0,0),key='cwin'); [L.beam('bone',(s*.44,.66,.42),(s*.5,.70,.70),.04,.04,key='ccrk') for s in(-1,1)]
            d=V(0,-math.cos(AR),math.sin(AR)); L.femur(P-d*.62,P+d*.1,.085); L.femur(P+d*.0,P+d*1.72,.075)
            if L.lod<2: [L.lathe('iron',P+d*q,[(.10,0),(.10,.07)],8,axis=d,key='cband') for q in(.45,.95,1.4)]; L.tube('rope',[P-d*.58,(0,.66,.46)],.02,5,key='crope')
            basket(L,P+d*1.74+V(0,-.08,.0))
def cage(L,p):
    """iron cage of ammunition"""
    if L.look not in DONE or L.gone(p,.1) or L.lod>2: return
    with L.at(p):
        with L.whole((0,0,.3)):
            for x in(-.24,.24):
                for y in(-.18,.18): L.beam('iron',(x,y,0),(x,y,.55),.035,.035,key='cgp')
            for z_ in(.03,.55):
                for s in(-1,1): L.beam('iron',(-.24,s*.18,z_),(.24,s*.18,z_),.03,.03,key='cgr'); L.beam('iron',(s*.24,-.18,z_),(s*.24,.18,z_),.03,.03,key='cgr2')
            shroud(L,(0,0,.14),.44,.11,0); shroud(L,(0,.0,.34),.42,.10,.2); L.lod<2 and L.box('paper',(.02,-.2,.42),(.11,.006,.15),key='tag')
def lower(L):
    w=2*HW; o=[slit(HW,.85,.62,k=True)]
    tower(L,'shaft',B,0,ZT,'brickdark',dict(f=[A(HW,.12,.52,1.05,kind='door'),slit(.28,1.02,.5),slit(w-.28,1.02,.5)],r=o,l=o,b=o),bands=(),qz=.66)
    if L.top>ZT-.2: corbels(L,B,ZT-.02,4); band(L,B,ZT,.16,.16); slab(L,'tslab',grow(B,.18),ZP,.13,'stone'); merlons(L,grow(B,.17),ZP-.02,(0,0),skulls=True)
    if L.look in DONE and L.lod<3: [L.gone((s*.52,-HW,ZT),.03) or flat_team(L,(s*.50,-HW-.165,ZT),(.60,.03,.12)) for s in(-1,1)]
def rails(L,b,z):
    if L.look in('s1','s2','s3') or L.lod>2: return
    for a,c in(((b[0],b[2]+.2),(b[0],b[3]-.2)),((b[1],b[2]+.2),(b[1],b[3]-.2)),((b[0]+.2,b[3]),(b[1]-.2,b[3]))):
        for h in((.14,.29) if L.lod<2 else (.29,)): L.gone((*c,z),.1) or L.gone((*a,z),.1) or L.tube('iron',[(*a,z+h),(*c,z+h)],.02,5,key='irail')
def draw(L):
    setup(L,HOLES,.45,1.2); K=L.look; plinth(L,1.96,1.96); lower(L); rails(L,grow(B,.06),ZP)
    if K in DONE: machine(L,ZP); cage(L,(-.30,.0,ZP)); [bracket_lamp(L,(s*.50,-HW,1.62),r=.22,green=True) for s in(-1,1)]; crate(L,(-.92,-.35,.11),.22,.1); shroud(L,(.93,.15,.22),.62,.11,PI/2)
    if K=='damaged': rubble(L,(.82,-.82,.05),.52,.45,56,1); rubble(L,(-.90,.6,.05),.24,.2,16,2)
    if K=='s2': frame_posts(L,B,1.1,1.85)
    if K in('s2','s3'): scaffold(L,B,(1.3,),off=.26,gap=.95); crate(L,(-.35,-.93,.11),.26,.2)
    if K=='s3' and L.lod<3: L.femur((-.5,.2,ZP+.09),(.7,-.4,ZP+.09),.075); pile(L,'stone',(-.2,-.4,ZP),(2,2,2)); planks(L,(.1,.45,ZP),1.,5)
    site(L,(.86,.86),[(0,-.92,.1),(.90,-.1,1.55)],[(-.92,.1,.03)],[(.90,.5,.2)],[(0,.1,.3)],None,None)
SEEDS=[(x,y,z) for z in(.5,1.6) for x in(-.7,.7) for y in(-.7,.7)]+[(0,0,2.1),(0,0,3.0)]
if __name__=='__main__': build('corpse-catapult',draw,seeds=SEEDS,foot=(2,2),name='Corpse Catapult')
