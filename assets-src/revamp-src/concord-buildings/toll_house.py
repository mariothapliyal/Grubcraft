"""Toll House (2 x 2, upgrade of the Tollgate): a brick counting loft with a copper roof and bell turret over the arch."""
from tollgate import *
Hb=(-.62,.62,-.52,.52); Z0=ZP; ZW=4.18; RH=.82
HOLES2=[((.6,-.5,4.2),.55),((1.0,-.5,2.6),.45),((-1.0,.3,1.4),.38)]
def loft(L):
    K=L.look; w=1.24; d=1.04
    W=dict(f=[A(.62,Z0+.34,.46,.42)],b=[A(.35,Z0+.34,.22,.42,'green'),A(.89,Z0+.34,.22,.42,'green')],r=[A(.52,Z0+.34,.22,.46,'green')],l=[A(.52,Z0+.34,.22,.46,'green')])
    tower(L,'loft',Hb,Z0-.02,ZW,'brick',W,foot=False,t=.12); band(L,Hb,Z0+.07,.14,.05,'darkstone'); band(L,Hb,ZW,.12,.09)
    for sd in 'fb':
        with onwall(L,sd,Hb): L.panel('lgab',(0,0,ZW),(1,0,0),(0,0,1),sg.Polygon([(0,0),(w,0),(w/2,RH)]),.12,'stucco',cut=L.cutf()); outline(L,[(-.10,ZW-.05),(w/2,ZW+RH+.08),(w+.10,ZW-.05)],-.09,.14,key='lcope') if sd=='f' else None
    gable_roof(L,Hb,ZW,RH,over=.14,key='lroof',front=-.06,part=(Hb[2]+.06,.1) if K=='s3' else None,bay=.3)
    if K in DONE:
        if not L.gone((0,-.52,ZW+.35),.05): L.lod<3 and L.skull((0,-.57,ZW+.34),.12,minl=1); L.lod<2 and [L.femur((-.24*s,-.55,ZW+.20),(.24*s,-.55,ZW+.46),.02) for s in(-1,1)]
        L.lod<3 and not L.gone((.2,-.5,ZW)) and flat_team(L,(0,-.52-.10,ZW),(.9,.03,.10)); scales(L,(0,-.60,Z0+1.0),.01) if 0 else None
        z=ZW+RH-.02; b=(0,.05)
        if not L.gone((0,.05,z+.3)):
            with L.whole((0,.05,z+.4)):
                L.box('bone',(0,.05,z+.06),(.44,.44,.14),bev=.012,key='lbb'); L.lod<3 and [L.lathe('bone',(x*.15,.05+y*.15,z+.12),[(.04,0),(.026,.04),(.03,.3),(.042,.36)],7,key='bcp') for x in(-1,1) for y in(-1,1)]; L.box('bone',(0,.05,z+.50),(.44,.44,.06),bev=.01,key='lbt'); bellm(L,(0,.05,z+.22),.12); L.lathe('copper',(0,.05,z+.52),[(.36,0),(.33,.03),(.17,.15),(.05,.32),(.01,.40)],8,key='lbr',lodseg=(1,1,1,.5)); finial(L,(0,.05,z+.86),.30,.07)
def draw(L):
    setup(L,HOLES2,.42,1.5); K=L.look; plinth(L,1.96,1.96)
    if K=='s3':
        with L.as_('final'): lower(L); barrier(L); strongbox(L); [bracket_lamp(L,(s*.38,-Y,1.75),r=.24,s=.85) for s in(-1,1)]
    else: lower(L); barrier(L); strongbox(L); [bracket_lamp(L,(s*.38,-Y,1.75),r=.24,s=.85) for s in(-1,1)]
    loft(L)
    if K in DONE:
        for s in(-1,1): crossbow(L,(s*.84,-.22,ZP),-.5*s,.9); L.gone((s*.65,Y,2.7),.02) or hang(L,(s*.65+.16,Y+.12,2.72),(s*.65-.16,Y+.12,2.72),.9)
        for s in(-1,1): L.gone((s*.65,-Y,2.7),.02) or hang(L,(s*.65-.15,-Y-.14,2.92),(s*.65+.15,-Y-.14,2.92),.62)
    if K=='s3':
        with L.at((0,0,ZP-.05)): scaffold(L,Hb,(.75,),off=.12,gap=1.1,sides='rlb')
        crate(L,(-.45,-.92,.11),.24,.2); pile(L,'brick',(-.2,.88,.11),(3,2,3)); coffin(L,(.45,.86,.11),PI/2)
    if K=='damaged': rubble(L,(.92,-.70,.05),.45,.45,50,1); rubble(L,(-1.02,.45,.05),.24,.2,14,2)
SEEDS2=SEEDS+[(-.5,0,3.8),(.5,0,3.8),(0,0,5.2)]
if __name__=='__main__': build('toll-house',draw,looks=('final','s3','damaged','pieces'),seeds=SEEDS2,foot=(2,2),name='Toll House')
