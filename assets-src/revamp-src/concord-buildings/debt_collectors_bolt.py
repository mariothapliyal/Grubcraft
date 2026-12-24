"""Debt Collector's Bolt (2 x 2, upgrade of the Collector's Bolt): a second brick storey lifts the thrower higher."""
from collectors_bolt import *
H2=.64; B2=(-H2,H2,-H2,H2); Z0=ZP; ZS=4.80; ZP2=4.95
HOLES2=[((.65,-.6,4.4),.68),((-.75,.6,1.4),.42),((.8,-.75,2.7),.42)]
def draw(L):
    setup(L,HOLES2,.45,1.6); K=L.look; plinth(L,1.96,1.96)
    def low(): lower(L); merlons(L,grow(B,.17),ZP-.02,(2,2),s=(.2,.13,.22),front=True); [bracket_lamp(L,(s*.52,-HW,1.42),r=.22) for s in(-1,1)]
    if K=='s3':
        with L.as_('final'): low()
    else: low()
    o=[slit(H2,Z0+.62,.55,k=True)]
    tower(L,'upper',B2,Z0-.02,ZS,'brickdark',{k:o for k in 'frbl'},foot=False,qz=Z0+.12)
    band(L,B2,Z0+.10,.16,.07,'darkstone'); band(L,B2,Z0+1.32,.07,.05)
    corbels(L,B2,ZS-.02,3,d=.2); band(L,B2,ZS,.16,.20); slab(L,'uslab',grow(B2,.24),ZP2,.13,'stone'); merlons(L,grow(B2,.23),ZP2-.02,(2,2),front=False)
    if K in DONE:
        thrower(L,ZP2); coinbox(L,(-.46,.48,ZP2),.3)
        with L.at((0,0,0)): dress(L,ZP2)
        if L.lod<3 and not L.gone((.2,-H2,ZS)): flat_team(L,(0,-H2-.21,ZS),(1.3,.03,.12))
        for s in(-1,1): L.gone((s*.5,-.95,2.6)) or hang(L,(s*.52-.15,-HW-.20,ZT+.0),(s*.52+.15,-HW-.20,ZT+.0),.72)
        scales(L,(0,-H2-.24,Z0+.50),.6) if 0 else None
    if K=='damaged': rubble(L,(.80,-.80,.05),.52,.5,56,1); rubble(L,(-.90,.6,.05),.24,.2,14,2); rubble(L,(.55,-.80,ZP),.2,.2,10,4,beams=1)
    if K=='s3':
        with L.at((0,0,ZP-.05)): scaffold(L,(-.62,.62,-.62,.62),(.95,1.75),off=.20,gap=.85)
        pile(L,'stone',(0,0,ZP2),(2,2,2)); L.lod<3 and L.femur((-.3,.35,ZP2+.06),(.5,.4,ZP2+.06),.05); crate(L,(-.35,-.93,.11),.26,.2); coffin(L,(-.92,.1,.11),.03); pile(L,'brick',(.90,-.1,.11),(3,2,3),a=1.55)
SEEDS2=[(x,y,z) for z in(.7,2.1) for x in(-.7,.7) for y in(-.7,.7)]+[(x,y,4.0) for x in(-.6,.6) for y in(-.6,.6)]+[(0,.6,5.4),(0,-.1,5.7)]
if __name__=='__main__': build('debt-collectors-bolt',draw,looks=('final','s3','damaged','pieces'),seeds=SEEDS2,foot=(2,2),name="Debt Collector's Bolt")
