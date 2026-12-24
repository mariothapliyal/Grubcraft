"""Counting House (main hall, 5 x 5): three-storey bell-gabled house of accounts between two stepped warehouses."""
from parts2 import *
C=(-1.15,1.15,-1.55,2.05); R_=(1.15,2.4,-1.35,1.95); L_=(-2.4,-1.15,-1.35,1.95); F0=.45; ZE,RH,GR=4.2,1.5,1.85
HOLES=[((1.1,-1.5,4.1),1.05),((2.3,.2,3.1),.85),((-2.4,-.9,1.2),.6),((-.6,.6,5.3),.6)]
def base(L,mainroof=True,porch=True):
    """the house itself; the Exchange and Grand Bourse are built round it"""
    K=L.look; w=2.3
    row=lambda S,z,h,g,sh:[A(s,z,.36,h,g,sh) for s in S]
    house(L,'main',C,ZE,RH,gr=GR,bands=(1.75,2.95),floorz=(1.70,2.90,4.15),chims=((.62,1.2,4.4,6.7),(-.62,1.5,4.4,6.4)) if mainroof else (),gwin=(w/2,4.55,.44,.62),roof=mainroof,quoin=(0,1,2,3),wins=dict(
        f=[A(w/2,F0,.62,1.15,kind='door')]+row((.42,1.88),.85,.62,'amber',False)+row((.42,w/2,1.88),2.02,.66,'amber',True)+row((.42,w/2,1.88),3.20,.68,'green',True),
        b=row((.42,w/2,1.88),.85,.62,'amber',False)+row((.42,w/2,1.88),2.02,.66,'amber',True)+row((.42,w/2,1.88),3.20,.68,'green',False),
        r=[A(s,3.32,.30,.55,'green') for s in(2.9,)],l=[A(s,3.32,.30,.55,'green') for s in(.7,)]) if L.lod<3 or True else {})
    if K not in('s1','s2') and mainroof and L.lod<2 and not L.gone((0,-1.6,5.5)): 
        with onwall(L,'f',C): window(L,(0,-.02,0),w/2,5.30,.22,.0001,None) if 0 else None
    for s,b in((1,R_),(-1,L_)):
        o=row((.55,1.65,2.75),.80,.60,'amber',True)+row((.55,1.65,2.75),2.00,.60,'amber',True)
        house(L,'ware',b,3.0,1.1,'brickdark','step',steps_=(3,.38,.18),bands=(1.62,),ukey='ware',eaves=(s,),emblem=False,floorz=(1.58,2.95),gwin=(.625,3.2,.26,.42),chims=((2.0,1.35,3.1,4.9),) if s>0 else (),
            wins=dict(f=[A(.625,.12,.62,1.2,kind='door2')]+row((.35,.90),2.0,.6,'green',False) if 0 else [A(.625,.12,.62,1.2,kind='door2'),A(.625,2.0,.36,.62,'amber',True)],b=row((.625,),.80,.6,'amber',True)+row((.625,),2.0,.6,'amber',True),**({'r':o} if s>0 else {'l':o})))
        if K in DONE and porch: awning(L,(s*1.775,-1.35),1.0,1.80,.5)
    if porch: steps(L,0,-1.55,1.1,F0,3,.15)
def draw(L):
    setup(L,HOLES,.5,1.75); L.fine=False; L.eco=True; K=L.look; plinth(L,4.94,4.94); base(L)
    if K in DONE:
        lamps(L,0,-2.18,.72,1.35); hoist(L,(0,-1.57,4.22),.6,.85); L.lod<2 and not L.gone((-.80,-1.55,2.6),.05) and L.tube('iron',[(-.80,-1.55,2.95),(-.80,-2.12,2.97)],.018,5,key='scarm'); scales(L,(-.80,-2.08,2.95),1.0)
        bracket_lamp(L,(1.02,-1.55,2.9),r=.3); bracket_lamp(L,(2.34,-1.35,1.70),r=.28,green=True); bracket_lamp(L,(-2.34,-1.35,1.70),r=.28,green=True)
        banner(L,(-1.28,-2.12,.1),2.3,.4,1.0); banner(L,(1.28,-2.12,.1),2.3,.4,1.0); lamp_post(L,(2.28,-2.28,.1),1.5); lamp_post(L,(-2.28,-2.28,.1),1.5)
        crate(L,(2.05,-1.78,.11),.38,.15); crate(L,(2.10,-1.75,.49),.28,.5); crate(L,(1.68,-2.05,.11),.30,-.2); barrel(L,(-1.72,-2.05,.11),.15,.4); barrel(L,(-2.08,-1.85,.11),.15,.4); coffin(L,(-2.05,-2.28,.11),PI/2); skulls(L,(.98,-2.28,.11),3,.07,.2)
    if K=='damaged': rubble(L,(1.15,-2.0,.05),.95,.62,84,1); rubble(L,(2.4,.2,.05),.55,.4,30,3); rubble(L,(-2.4,-.9,.05),.4,.25,16,5); rubble(L,(.4,-.6,2.95),.7,.35,24,4,beams=3)
    if K in('s2','s3'): scaffold(L,C,(1.5,) if K=='s2' else (1.5,2.75,3.95),sides='f',off=.26); scaffold(L,(-2.4,2.4,-1.35,1.95),(1.5,) if K=='s2' else (1.5,2.75),sides='rl',off=.22,gap=1.15)
    site(L,(2.35,2.35),[(-.7,-2.0,.3),(.75,-2.15,-.2),(-2.1,-1.6,1.5),(2.1,-1.6,.1)],[(-1.75,-2.2,1.4),(2.2,2.2,1.6)],[(1.7,-2.1,.2),(1.3,-2.2,-.1)],[(.2,-1.95,.05),(0,.4,.8)],(-1.2,-2.05,.3),((.62,-2.28,.1),(.62,-1.85,1.6)))
SEEDS=[(x,y,z) for z in(.8,2.4) for x in(-1.9,0,1.9) for y in(-1.4,1.7)]+[(0,-1.5,4.6),(-.6,1.0,4.6),(.6,1.0,4.6),(-1.8,.3,3.6),(1.8,.3,3.6)]
if __name__=='__main__': build('counting-house',draw,seeds=SEEDS,foot=(5,5),name='Counting House')
