"""Ossuary (production, 4 x 4): long dark crypt hall under a steep copper roof, bone-columned porch, skulls set in
the stepped gable, leaning bone buttresses down both flanks, a kiln chimney with a corpse-green light."""
from parts2 import *
B=(-1.6,1.6,-.9,1.85); W=3.2; ZE,RH=2.1,1.5
HOLES=[((1.3,-.5,2.9),.95),((1.6,1.2,1.2),.55),((-1.7,.4,1.9),.5)]
def draw(L):
    setup(L,HOLES,.45,1.4); L.fine=False; L.eco=True; K=L.look; plinth(L,3.94,3.94)
    G=[A(s,.72,.28,.95,'green') for s in(.45,1.075,1.70,2.325)]
    house(L,'hall',B,ZE,RH,'brickdark','step',steps_=(4,.36,.2),bands=(1.85,),emblem=False,floorz=(),chims=((1.1,1.35,2.5,4.4,.44,.44,False),(-1.1,1.4,2.5,4.15)),quoin=(0,1,2,3),wins=dict(
        f=[A(1.6,.30,.80,1.25,kind='door'),A(.42,.75,.28,.90,'green'),A(2.78,.75,.28,.90,'green')],r=G,l=G,b=[A(s,.72,.30,.95,'green') for s in(.6,1.6,2.6)]))
    if K in DONE and L.lod<3:
        for z,X in((ZE+.24,(-1.15,-.58,0,.58,1.15)),(ZE+.62,(-.72,0,.72)),(ZE+1.0,(-.36,.36)),(ZE+1.40,(0,))):
            for x in X:
                if L.gone((x,-.95,z),.05): continue
                if L.lod<2: L.box('darkstone',(x,-.945,z-.135),(.26,.12,.045),key='skshelf',skip='+y'); L.skull((x,-.985,z),.115,minl=0 if L.lod==0 and x==0 else 1)
                else: L.box('bone',(x,-.96,z),(.17,.1,.2),key='skfar',skip='+y')
    # kiln light in the tall chimney
    if K in DONE and not L.gone((1.1,1.35,4.4)): lamp_head(L,(1.1,1.35,4.95),True,2.0)
    # porch
    if L.top>.3 and not(K=='s1'):
        L.box('darkstone',(0,-1.32,.15),(2.2,.86,.30),bev=.02,skip='-z',key='pfloor'); steps(L,0,-1.75,1.2,.2,1,.16)
    if K in DONE or K=='s3':
        for x in(-.95,.95): column(L,(x,-1.62,.30),1.72,.135)
        beamstone(L,(-1.15,-1.62,2.10),(1.15,-1.62,2.10),.22,.17); [beamstone(L,(x,-1.51,2.10),(x,-.95,2.10),.18,.17) for x in(-1.03,1.03)]
        if not L.gone((0,-1.6,2.4),.1):
            P=[(-1.15,0),(1.15,0),(0,.46)]
            with L.at((0,-1.70,2.185)): L.panel('pped',(0,0,0),(1,0,0),(0,0,1),sg.Polygon([(-1.2,0),(1.2,0),(0,.50)]) if 0 else sg.Polygon([(0,0),(2.3,0),(1.15,.46)]),.14,'stucco',far=False) if 0 else None
            with L.at((-1.15,-1.70,2.185)): L.panel('pped',(0,0,0),(1,0,0),(0,0,1),sg.Polygon([(0,0),(2.3,0),(1.15,.46)]),.14,'stucco',cut=L.cutf())
            if K in DONE and L.lod<3: L.skull((0,-1.75,2.39),.12,minl=int(L.lod>0)); L.lod<2 and [L.femur((-.34*s,-1.72,2.27),(.34*s,-1.72,2.42),.022) for s in(-1,1)]
        if K in DONE: gable_roof(L,(-1.12,1.12,-1.66,-.92),2.20,.46,over=.14,key='proof',front=.12,backo=.0,bay=.3)
    # leaning bone buttresses
    for sx in(-1,1):
        for y in(-.33,.45,1.24):
            if K in('s1','s2') or L.gone((sx*1.75,y,1.1),.05): continue
            with L.whole((sx*1.8,y,.9)):
                L.box('darkstone',(sx*1.88,y,.16),(.20,.24,.32),bev=.016,skip='-z',key='butft'); L.lod<3 and L.femur((sx*1.90,y,.30),(sx*1.66,y,2.02),.05,minl=1); L.lod==0 and L.lathe('iron',(sx*1.84,y,.72),[(.066,0),(.066,.06)],8,axis=(-sx*.137,0,.99),key='butb')
    if K in DONE:
        for x,y,a in((-1.48,-1.42,PI/2+.05),(1.50,-1.40,PI/2-.08)): coffin(L,(x,y,.11),a+PI/2); coffin(L,(x+.02,y,.345),a+PI/2+.12)
        skulls(L,(-1.72,-.72,.11),3,.075,.5); skulls(L,(1.74,-.74,.11),3,.075,-.5)
        banner(L,(-1.22,-1.84,.1),1.9); banner(L,(1.22,-1.84,.1),1.9); lamp_post(L,(-1.84,-1.84,.1),1.7,True); lamp_post(L,(1.84,-1.84,.1),1.7,True); bracket_lamp(L,(-.62,-.9,1.78),r=.24,green=True); bracket_lamp(L,(.62,-.9,1.78),r=.24,green=True)
    if K=='damaged': rubble(L,(1.45,-1.0,.05),.7,.5,60,1); rubble(L,(1.75,1.2,.05),.45,.3,26,2); rubble(L,(.6,.1,.1),.7,.35,20,4,beams=4)
    if K in('s2','s3'): scaffold(L,B,(1.25,) if K=='s2' else (1.25,2.15),sides='lr',off=.2); K=='s3' and scaffold(L,B,(2.15,),sides='f',off=.2,deck=True)
    site(L,(1.85,1.85),[(-.5,-1.5,.3),(.4,-1.6,-.2),(-1.3,-1.2,1.5)],[(-1.45,-1.6,1.5)],[(1.5,-1.5,.2),(1.1,-1.7,.5)],[(.5,.4,.8)],(1.4,-1.15,.3),((-1.15,-1.45,.1),(-1.15,-1.12,1.35)))
SEEDS=[(x,y,z) for z in(.6,1.9) for x in(-1.4,1.4) for y in(-.8,.5,1.7)]+[(0,-1.5,1.2),(0,1.8,1.0),(0,-.9,3.2),(-.7,.9,3.0),(.7,.9,3.0)]
if __name__=='__main__': build('ossuary',draw,seeds=SEEDS,foot=(4,4),name='Ossuary')
