"""Reliquary (economy, 2 x 2): tiny bone-trimmed chapel with a bell cote on its ridge and skulls by the step."""
from parts2 import *
B=(-.58,.58,-.5,.6); W=1.16; ZE,RH,GR=1.8,.85,.95
HOLES=[((.6,-.3,1.9),.55),((-.6,.5,.9),.3)]
def draw(L):
    setup(L,HOLES,.40,1.1); K=L.look; plinth(L,1.94,1.94)
    house(L,'chapel',B,ZE,RH,'brickdark','bell',gr=GR,bands=(1.45,),gwin=(.58,1.92,.24,.32),floorz=(),wins=dict(f=[A(.58,.26,.44,.92,kind='door')],r=[A(.55,.62,.30,.66,'green')],l=[A(.55,.62,.30,.66,'green')],b=[A(.58,.62,.30,.66,'green')]))
    steps(L,0,-.5,.72,.26,2,.14)
    if K in DONE or K=='s3':
        zr=ZE+RH+.05
        if not L.gone((0,0,zr+.2)):
            with L.whole((0,.05,zr+.3)):
                L.box('bone',(0,.05,zr+.03),(.42,.46,.08),bev=.012,key='bcb')
                if L.lod<3:
                    for x in(-.15,.15):
                        for y in(-.12,.22): L.lathe('bone',(x,y,zr+.07),[(.04,0),(.026,.04),(.03,.25),(.024,.42),(.042,.46)],7,key='bcp')
                L.box('bone',(0,.05,zr+.56),(.44,.48,.07),bev=.012,key='bct')
                if K in DONE: bellm(L,(0,.05,zr+.26),.12); L.lathe('copper',(0,.05,zr+.59),[(.36,0),(.33,.03),(.17,.13),(.06,.30),(.01,.36)],8,key='bcroof',cap=False); L.lod<2 and L.lathe('brass',(0,.05,zr+.93),[(.01,0),(.04,.03),(.04,.06),(.006,.09),(.004,.24)],7,key='bcfin')
    if K in DONE:
        skulls(L,(-.74,-.72,.11),4,.07,.5); skulls(L,(.76,-.70,.11),3,.075,-.5); [bracket_lamp(L,(s*.42,-.5,1.32),r=.24,green=True) for s in(-1,1)]; banner(L,(.84,-.28,.1),1.55,.28,.6); lamp_post(L,(-.86,.1,.1),1.0,True)
        if L.lod<2: [L.box('paper',(s*.33,-.515,.95),(.09,.006,.15),rot=ry(s*.15),key='tag',skip='+y') for s in(-1,1)]
        coffin(L,(-.80,.62,.11),.05,.62)
    if K=='damaged': rubble(L,(.65,-.45,.05),.42,.38,44,1); rubble(L,(-.75,.4,.05),.25,.16,14,2)
    if K in('s2','s3'): scaffold(L,B,(1.05,) if K=='s2' else (1.05,1.85),off=.2,gap=.7)
    site(L,(.86,.86),[(0,-.84,.1),(.8,-.1,1.5)],[(-.80,.0,.05)],[(.80,.35,.2)],[(0,.1,.3)],None,((.44,-.86,.1),(.44,-.70,1.15)))
SEEDS=[(x,y,z) for z in(.5,1.5) for x in(-.6,.6) for y in(-.5,.6)]+[(0,-.5,2.3),(0,.4,2.4),(0,0,3.1)]
if __name__=='__main__': build('reliquary',draw,seeds=SEEDS,foot=(2,2),name='Reliquary')
