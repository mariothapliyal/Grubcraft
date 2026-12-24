"""Waystation (outpost, 4 x 4): bell-gabled counting room between two low step-gabled stables, yard with a cart."""
from parts2 import *
M=(-.95,.95,-.3,1.85); R=(.95,1.9,-.55,1.85); W_=(-1.9,-.95,-.55,1.85); F0=.42
HOLES=[((.85,-.4,2.5),.85),((1.6,.3,2.2),.7),((-1.9,1.0,1.1),.5)]
def draw(L):
    setup(L,HOLES,.45,1.35); L.fine=False; K=L.look; plinth(L,3.94,3.94)
    house(L,'main',M,2.6,1.1,gr=1.25,bands=(1.55,),floorz=(1.5,2.56),chims=((.45,1.45,2.7,4.25),),gwin=(.95,2.78,.3,.42),quoin=(0,1,2,3),wins=dict(
        f=[A(.95,F0,.56,1.0,kind='door'),A(.3,.80,.28,.5),A(1.6,.80,.28,.5),A(.36,1.78,.32,.56,'green',True),A(1.54,1.78,.32,.56,'green',True)],
        b=[A(.5,.95,.32,.5,sh=True),A(1.4,.95,.32,.5,sh=True),A(.5,1.78,.32,.56,'green',True),A(1.4,1.78,.32,.56,'green',True)],
        r=[],l=[]))
    for s,b in((1,R),(-1,W_)):
        o=[A(q,.78,.32,.56,sh=True) for q in(.55,1.2,1.85)]
        house(L,'wing',b,1.8,.7,'brickdark','step',steps_=(2,.3,.15),bands=(1.42,),sides='frbl',ukey='wing',eaves=(s,),quoin=(0,1,2,3),chims=((1.5,1.4,1.9,3.2),) if s>0 else (),emblem=False,floorz=(1.76,),
            wins=dict(f=[A(.475,.12,.50,1.05,kind='door2')],b=[A(.475,.85,.30,.5)],**({'r':o} if s>0 else {'l':o})))
        if K in DONE: awning(L,(s*1.425,-.55),.84,1.62,.42); bracket_lamp(L,(s*1.80,-.55,1.36),r=.24,green=True,s=.85)
    steps(L,0,-.3,.95,F0,3,.13)
    if K in DONE:
        lamps(L,0,-.86,.66,1.15); hoist(L,(.0,-.32,2.62),.5,.62); scales(L,(-.72,-.82,1.72),.85); L.lod<2 and L.tube('iron',[(-.72,-.3,1.70),(-.72,-.84,1.72)],.016,5,key='scarm')
        cart(L,(1.28,-1.12,.11),.3); hitch(L,(-1.2,-1.55,.11),.95,.12); banner(L,(-1.78,-.98,.1),1.9); banner(L,(1.80,-.98,.1),1.9); lamp_post(L,(-1.78,-1.78,.1),1.7,True)
        crate(L,(-.42,-1.55,.11),.36,.2); crate(L,(-.40,-1.53,.47),.26,.6); crate(L,(.02,-1.62,.11),.30,-.3); barrel(L,(.40,-1.55,.11),.14,.38); barrel(L,(-1.78,-1.38,.11))
    if K=='damaged': rubble(L,(1.0,-1.0,.05),.8,.45,70,1); rubble(L,(1.8,.4,.05),.5,.35,30,3); rubble(L,(.4,.3,1.55),.6,.3,22,4,beams=3)
    if K in('s2','s3'): scaffold(L,M,(1.2,) if K=='s2' else (1.2,2.2),sides='f'); scaffold(L,(-1.9,1.9,-.3,1.85),(1.25,),sides='rl',off=.2)
    site(L,(1.85,1.85),[(-.45,-1.3,.3),(.5,-1.6,-.2),(-1.72,-1.0,1.5)],[(-1.4,-1.55,1.4)],[(1.55,-1.6,.2),(1.12,-1.7,-.1)],[(.3,-1.05,.05)],(1.2,-1.0,.3),((-.62,-1.05,.1),(-.62,-.62,1.3)))
SEEDS=[(x,y,z) for z in(.7,2.0) for x in(-1.5,0,1.5) for y in(-.4,1.4)]+[(0,-.3,3.3),(0,1.2,3.2)]
if __name__=='__main__': build('waystation',draw,seeds=SEEDS,foot=(4,4),name='Waystation')
