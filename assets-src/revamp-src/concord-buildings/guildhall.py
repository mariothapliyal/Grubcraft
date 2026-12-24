"""Guildhall (production, 4 x 4): bell-gabled hall between a drill hall and a stable, training yard in front."""
from parts2 import *
C=(-1.0,1.0,-.9,1.85); D_=(-1.9,-1.0,-.6,1.85); S=(1.0,1.9,-.6,1.85); F0=.42
HOLES=[((-.95,-.9,2.6),.85),((-1.7,.3,2.2),.7),((1.9,.9,1.2),.5)]
def draw(L):
    setup(L,HOLES,.45,1.35); L.fine=False; K=L.look; plinth(L,3.94,3.94)
    house(L,'hall',C,2.7,1.2,gr=1.15,bands=(1.55,),floorz=(1.5,2.66),chims=((.5,1.4,2.8,4.4),),gwin=(1.0,2.88,.3,.42),wins=dict(
        f=[A(1.0,F0,.56,1.0,kind='door'),A(.3,.80,.28,.5),A(1.7,.80,.28,.5),A(.42,1.80,.32,.6,sh=True),A(1.58,1.80,.32,.6,sh=True)],
        b=[A(.5,.90,.32,.56,sh=True),A(1.5,.90,.32,.56,sh=True),A(.5,1.80,.32,.6,'green',True),A(1.5,1.80,.32,.6,'green',True)]))
    for s,b in((1,S),(-1,D_)):
        o=[A(q,.78,.32,.6,sh=True) for q in(.55,1.22,1.89)]
        house(L,'side',b,2.0,.8,'brickdark','step',steps_=(2,.31,.15),bands=(1.55,),ukey='side',eaves=(s,),chims=((-1.5,1.45,2.1,3.5),) if s<0 else (),emblem=False,floorz=(1.96,),
            wins=dict(f=[A(.45,.12,.52,1.05,kind='door2')] if s>0 else [A(.45,.12,.52,1.05,kind='door2')],b=[A(.45,.85,.30,.56)],**({'r':o} if s>0 else {'l':o})))
    steps(L,0,-.9,.95,F0,2,.16)
    if K in DONE:
        awning(L,(1.45,-.6),.84,1.68,.42); lamps(L,0,-1.32,.66,1.15); hoist(L,(0,-.92,2.70),.45,.6)
        if not L.gone((-1.45,-.6,1.75),.05): hang(L,(-1.68,-.68,1.86),(-1.22,-.68,1.86),.62); L.lod<3 and L.tube('iron',[(-1.74,-.665,1.86),(-1.16,-.665,1.86)],.014,5,key='dbar')
        banner(L,(-.92,-1.62,.1),2.0); banner(L,(.92,-1.62,.1),2.0); dummy(L,(-1.55,-1.60,.11),.3); dummy(L,(-.25,-1.72,.11),-.25); rack(L,(-1.45,-1.02,.11),.12); hitch(L,(1.45,-1.45,.11),.85,-.1); lamp_post(L,(1.82,-1.82,.1),1.7)
        with L.whole((1.6,-1.05,.2)): L.box('rope',(1.66,-1.08,.24),(.46,.30,.26),rot=rz(.2),key='hay',bev=.03); L.box('rope',(1.70,-1.06,.49),(.42,.28,.24),rot=rz(-.1),key='hay2',bev=.03)
        barrel(L,(.62,-1.75,.11),.14,.38); crate(L,(.36,-1.76,.11),.26,.3)
    if K=='damaged': rubble(L,(-.95,-1.3,.05),.75,.45,70,1); rubble(L,(1.9,.9,.05),.42,.28,24,3); rubble(L,(-.5,-.2,1.55),.6,.3,22,4,beams=3)
    if K in('s2','s3'): scaffold(L,C,(1.2,) if K=='s2' else (1.2,2.25),sides='f'); scaffold(L,(-1.9,1.9,-.6,1.85),(1.25,),sides='rl',off=.2)
    site(L,(1.85,1.85),[(-.5,-1.4,.3),(.5,-1.65,-.2),(1.6,-1.0,1.5)],[(-1.4,-1.55,1.4)],[(1.55,-1.6,.2),(1.15,-1.7,-.1)],[(.2,-1.35,.05)],(1.2,-1.1,.3),((-.62,-1.62,.1),(-.62,-1.24,1.3)))
SEEDS=[(x,y,z) for z in(.7,2.1) for x in(-1.5,0,1.5) for y in(-.7,1.4)]+[(0,-.9,3.4),(0,1.0,3.3)]
if __name__=='__main__': build('guildhall',draw,seeds=SEEDS,foot=(4,4),name='Guildhall')
