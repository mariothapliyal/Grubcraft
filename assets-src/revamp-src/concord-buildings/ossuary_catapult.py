"""Ossuary Catapult (2 x 2, upgrade of the Corpse Catapult): a storey of skull niches lifts the catapult higher."""
from corpse_catapult import *
H2=.70; B2=(-H2,H2,-H2,H2); Z0=ZP; ZS=3.42; ZP2=3.57
HOLES2=[((.7,-.7,3.1),.62),((-.8,.6,1.1),.4),((.8,-.8,1.8),.4)]
def draw(L):
    setup(L,HOLES2,.45,1.2); L.fine=False; L.eco=True; K=L.look; plinth(L,1.96,1.96)
    if K=='s3':
        with L.as_('final'): lower(L); [bracket_lamp(L,(s*.50,-HW,1.62),r=.22,green=True) for s in(-1,1)]
    else: lower(L); [bracket_lamp(L,(s*.50,-HW,1.62),r=.22,green=True) for s in(-1,1)]
    w=2*H2; NI=[(x,z) for z in(.30,.70) for x in(w*(i+.5)/5 for i in range(5))]
    for sd in 'frbl':
        with onwall(L,sd,B2):
            with L.at((0,0,Z0-.02)):
                H=unary_union([rect(x-.09,z,.18,.24) for x,z in NI]); L.panel('nich'+('f' if sd=='f' else 's'),(0,0,0),(1,0,0),(0,0,1),rect(0,0,w,ZS-Z0+.02),.14,'brickdark',back='plaster',holes=H if L.lod<2 else None,rim='core',cut=L.cutf(),wh=(w,ZS-Z0+.02))
                if L.lod<2:
                    for x,z in NI:
                        if L.gone((x,0,z+.12),.06): continue
                        with L.whole((x,0,z+.12)): 
                            L.quad(L.A('nichebk',.18,.24,'char'),(x-.09,.11,z),(.18,0,0),(0,0,.24)); K=='pieces' and L.box('char',(x,.125,z+.12),(.24,.03,.30),key='nichebox'); K!='final' and L.quad(L.A('nichebk',.18,.24,'char'),(x+.09,.115,z),(-.18,0,0),(0,0,.24)); L.skull((x,.0,z+.10),.080,minl=2 if L.lod==0 else 3)
                            (L.lod==0 or K=='pieces') and L.box('bone',(x,-.02,z-.015),(.22,.06,.03),skip='+y',key='nsill')
    quoins(L,B2,Z0+.18,ZS-.06,h=.2); band(L,B2,Z0+.10,.16,.07,'darkstone'); band(L,B2,Z0+.60,.06,.035,'iron'); band(L,B2,Z0+1.05,.08,.05)
    corbels(L,B2,ZS-.02,3,d=.2,h=.26); band(L,B2,ZS,.16,.22); slab(L,'uslab',grow(B2,.27),ZP2,.13,'stone'); merlons(L,grow(B2,.26),ZP2-.02,(0,0),skulls=True); rails(L,grow(B2,.15),ZP2)
    if K in DONE:
        machine(L,ZP2); cage(L,(-.30,0,ZP2)); L.lod<3 and not L.gone((.2,-H2,ZS)) and flat_team(L,(0,-H2-.235,ZS),(1.3,.03,.12)); shroud(L,(.93,.15,.22),.62,.11,PI/2); crate(L,(-.92,-.35,.11),.22,.1)
    if K=='damaged': rubble(L,(.82,-.82,.05),.52,.45,44,1); rubble(L,(-.90,.6,.05),.24,.2,14,2)
    if K=='s3':
        with L.at((0,0,ZP-.05)): scaffold(L,(-.66,.66,-.66,.66),(.95,),off=.20,gap=.85)
        L.lod<3 and L.femur((-.5,.2,ZP2+.09),(.7,-.4,ZP2+.09),.075); pile(L,'stone',(-.2,-.4,ZP2),(2,2,2)); crate(L,(-.35,-.93,.11),.26,.2); coffin(L,(-.92,.1,.11),.03); pile(L,'brick',(.90,-.1,.11),(3,2,3),a=1.55)
SEEDS2=[(x,y,z) for z in(.5,1.6) for x in(-.7,.7) for y in(-.7,.7)]+[(x,y,2.9) for x in(-.6,.6) for y in(-.6,.6)]+[(0,0,3.6),(0,0,4.5)]
if __name__=='__main__': build('ossuary-catapult',draw,looks=('final','s3','damaged','pieces'),seeds=SEEDS2,foot=(2,2),name='Ossuary Catapult')
