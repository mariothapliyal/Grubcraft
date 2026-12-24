"""Exchange (5 x 5, upgrade of the Counting House): bone colonnade with a copper terrace across the front, great
gilt scales over the door, and a bone clock turret and belfry on the ridge."""
from counting_house import *
import counting_house as CH
HOLES2=[((1.5,-2.0,2.6),.95),((.9,-1.4,4.4),.8),((2.3,.6,3.1),.8),((-2.4,-.9,1.2),.6)]
CX=(-2.15,-1.3,-.45,.45,1.3,2.15); CY=-2.18; ZT=2.98
def colonnade(L):
    K=L.look
    for i,x in enumerate(CX):
        if K=='s3' and i>3: L.beam('rawwood',(x,CY,.1),(x,CY,2.7),.09,.09,key='ppost'); continue
        column(L,(x,CY,.10),2.60,.125)
    B=(-2.34,2.34,-2.36,-1.36)
    beamstone(L,(-2.32,CY,2.80),(2.32,CY,2.80),.30,.22,n=6 if L.lod<2 else 1); [beamstone(L,(s*2.18,CY+.15,2.80),(s*2.18,-1.38,2.80),.26,.22) for s in(-1,1)]
    if K in DONE and L.lod<3:
        for i in range(5):
            x=(CX[i]+CX[i+1])/2
            if not L.gone((x,CY,2.8),.05): flat_team(L,(x,CY-.155,2.80),(.60,.025,.12))
            if i!=2 and L.lod<2 and not L.gone((x,CY,2.5),.05): L.tube('iron',[(x,CY,2.70),(x,CY,2.52)],.01,4,key='lchain'); lamp_head(L,(x,CY,2.55),i%2==1)
    if K=='s3': L.lod<3 and [L.box('plank',(-1.7+.42*i,-1.88,2.94),(.36,1.02,.04),key='tplk%d'%(i%3),rot=rz(.03*(i%3-1))) for i in range(6)]
    else:
        L.panel('terr',(B[0],B[2],ZT),(1,0,0),(0,1,0),sg.box(0,0,B[1]-B[0],B[3]-B[2]),.07,'copper',back='plank',rim='copper',far=False,cut=L.cutf() if L.dmg else None,sheet=(.42,.6))
        railing(L,(-2.28,-2.30,ZT),(2.28,-2.30,ZT),.36,.21); [railing(L,(s*2.28,-2.30,ZT),(s*2.28,-1.42,ZT),.36,.22) for s in(-1,1)]
        for x in(-2.28,2.28): finial(L,(x,-2.30,ZT+.40),.34,.085)
    L.box('darkstone',(0,-2.02,.155),(4.72,.86,.11),bev=.02,skip='-z',key='colfloor'); L.box('darkstone',(0,-2.50,.08),(1.6,.16,.16),bev=.02,skip='-z +y',key='colstep')
def front(L):
    if L.look in DONE:
        if not L.gone((0,-1.95,ZT+.5)): scales(L,(0,-2.02,ZT),1.05,post=.80); L.lod>2 or L.box('darkstone',(0,-2.02,ZT+.04),(.42,.36,.10),bev=.015,key='scfoot')
        lamps(L,0,-2.42,1.0,1.1) if 0 else None
        crate(L,(2.12,-1.62,.21),.30,.15); barrel(L,(-2.12,-1.62,.21),.14,.36); coffin(L,(-1.72,-1.80,.21),PI/2+.1)
def turret(L):
    K=L.look; y=.35; z=ZE+RH-.30; b=(-.42,.42,y-.42,y+.42)
    if L.gone((0,y,z+.6)): return
    if K=='s3':
        for sx in(-1,1):
            for sy in(-1,1): L.beam('rawwood',(sx*.36,y+sy*.36,z-.2),(sx*.36,y+sy*.36,z+1.0),.07,.07,key='tpost')
        [L.beam('rawwood',(-.4,y+s*.36,z+1.0),(.4,y+s*.36,z+1.0),.07,.07,key='tbeam') for s in(-1,1)]; [L.beam('rawwood',(s*.36,y-.4,z+1.0),(s*.36,y+.4,z+1.0),.07,.07,key='tbeam') for s in(-1,1)]; return
    with L.whole((0,y,z+.7)):
        for sd in 'frbl':
            with onwall(L,sd,b):
                with L.at((0,0,z)): L.panel('turret',(0,0,0),(1,0,0),(0,0,1),rect(0,0,.84,.92),.1,'bone',back=None,far=False,joints=.21)
                if L.lod<3:   # clock
                    L.lathe('brass',(.42,-.0,z+.62),[(.25,0),(.255,.03),(.22,.04)],16,axis=(0,-1,0),key='clkr'); L.lathe('pane_amber',(.42,-.028,z+.62),[(.215,0),(.001,.004)],16,axis=(0,-1,0),key='clkf')
                    if L.lod<2: L.beam('iron',(.42,-.045,z+.62),(.42,-.045,z+.80),.022,.012,key='hand'); L.beam('iron',(.42,-.045,z+.62),(.53,-.045,z+.66),.022,.012,key='hand2')
        band(L,b,z+.93,.10,.08); L.lod==0 and quoins(L,b,z+.32,z+.90,'darkstone',.19)
        for sx in(-1,1):
            for sy in(-1,1): L.lod<3 and L.lathe('bone',(sx*.27,y+sy*.27,z+.98),[(.05,0),(.032,.05),(.036,.36),(.055,.42)],7,key='bfp')
        L.box('bone',(0,y,z+1.44),(.76,.76,.09),bev=.014,key='bftop'); bellm(L,(0,y,z+1.06),.17)
        L.lathe('copper',(0,y,z+1.48),[(.50,0),(.47,.04),(.34,.18),(.20,.36),(.05,.50),(.01,.60)],8,key='bfroof',lodseg=(1,1,1,.5)); L.lathe('brass',(0,y,z+2.02),[(.01,0),(.05,.04),(.05,.08),(.01,.12),(.005,.42)],7,key='bffin')
        L.lod<3 and hang(L,(0,y,z+2.42),(.42,y+.05,z+2.42),.20,fork=False,key='flag')
def goods(L):
    if L.look=='s3': scaffold(L,(-2.2,2.2,-1.9,0),(1.35,),sides='f',off=.42,gap=1.4); crate(L,(1.9,-1.75,.21),.34,.2); coffin(L,(-1.9,-1.75,.21),PI/2); crate(L,(1.35,-1.72,.21),.28,.5); pile(L,'brick',(.9,-1.8,.21),(3,2,3)); ladder(L,(.95,-2.62,.05),(.95,-2.28,2.75))
def draw(L):
    setup(L,HOLES2,.5,1.75); L.fine=False; L.eco=True; plinth(L,4.94,4.94)
    if L.look=='s3':
        with L.as_('final'): base(L,porch=False); bracket_lamp(L,(1.02,-1.55,3.95),r=.3)
    else: base(L,porch=False); bracket_lamp(L,(1.02,-1.55,3.95),r=.3); bracket_lamp(L,(-1.02,-1.55,3.95),r=.3,green=True)
    colonnade(L); front(L); turret(L); goods(L)
    if L.look=='damaged': rubble(L,(1.55,-2.1,.12),.85,.6,84,1,mats=('bone','brick','copper','core')); rubble(L,(2.4,.5,.05),.5,.35,26,3); rubble(L,(-2.4,-.9,.05),.4,.25,14,5)
SEEDS2=SEEDS+[(-1.7,-2.2,2.0),(0,-2.2,2.0),(1.7,-2.2,2.0),(0,.35,6.2)]
if __name__=='__main__': build('exchange',draw,looks=('final','s3','damaged','pieces'),seeds=SEEDS2,foot=(5,5),name='Exchange')
