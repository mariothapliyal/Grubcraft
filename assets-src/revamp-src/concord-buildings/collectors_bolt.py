"""Collector's Bolt (bolt tower, 2 x 2): quoined dark-brick tower with a gilt coin on its front and a great bone
bolt thrower on top. draw_low and thrower are used again by the Debt Collector's Bolt."""
from parts2 import *
HW=.78; B=(-HW,HW,-HW,HW); ZT=3.0; ZP=3.15
HOLES=[((.75,-.7,2.6),.72),((-.75,.6,1.4),.42)]
def slit(s,z,h=.6,g='green',k=False): return A(s,z,.20,h,g,False,k)
def thrower(L,z):
    K=L.look
    if K not in DONE or L.gone((0,0,z+.6)): return
    with L.at((0,0,z)):
        with L.whole((0,0,.6)):
            L.lathe('darkstone',(0,0,0),[(.36,0),(.35,.07),(.30,.10)],12,key='tped',cap=True); L.lathe('bone',(0,0,0),[(.18,.09),(.13,.16),(.09,.36),(.13,.52),(.16,.56)],10,key='tcol'); L.lathe('iron',(0,0,.54),[(.17,0),(.17,.07)],10,key='tring',cap=True)
            L.beam('timber',(0,.68,.68),(0,-.84,.68),.15,.14,bev=.015,key='tstock'); L.lod<3 and L.beam('iron',(0,.62,.756),(0,-.84,.756),.05,.02,key='trail')
            if L.lod<2:
                for y in(.42,-.02,-.46): L.box('iron',(0,y,.68),(.17,.05,.16),key='tstrap')
                for s in(-1,1): L.beam('iron',(s*.09,-.18,.62),(s*.12,-.46,.92),.05,.05,key='tcheek')
            n=(0,.34,.83)
            for s in(-1,1):
                a,b,c=(s*.08,-.46,.80),(s*.56,-.50,.83),(s*.98,-.20,.85); L.femur(a,b,.052,minl=0); L.femur(b,c,.045,minl=0)
                if L.lod<2: L.lathe('iron',V(*b)-V(.0,.0,.07),[(.078,0),(.078,.14)],8,key='tjoint',cap=True)
                L.lod<3 and L.tube('rope',[c,n],.013,5,key='tstring')
            L.tube('bone',[(0,.34,.83),(0,-.95,.83)],.034,7,key='tbolt'); L.lathe('copper',(0,-.93,.83),[(.03,0),(.075,.03),(.05,.14),(.002,.30)],6,axis=(0,-1,0),key='thead')
            if L.lod<2:
                L.box('paper',(0,.26,.87),(.012,.2,.12),key='tfl'); L.box('paper',(0,.26,.83),(.12,.2,.012),key='tfl2'); L.box('paper',(.03,-.30,.60),(.10,.01,.15),key='tag'); L.lathe('wax',(.03,-.305,.655),[(.026,0),(.02,.01)],8,axis=(0,-1,0),cap=True,key='seal'); L.tube('rope',[(0,-.3,.80),(.03,-.3,.67)],.007,3,key='tgs')
                L.lathe('iron',(-.20,.60,.82),[(.075,0),(.075,.05),(.05,.06),(.05,.34),(.075,.35),(.075,.40)],9,axis=(1,0,0),key='twinch',cap=True); [L.beam('bone',(s*.22,.6,.82),(s*.28,.66,1.04),.035,.035,key='tcrank') for s in(-1,1)]
def coinbox(L,p,rot=0):
    if L.look not in DONE or L.gone(p) or L.lod>2: return
    with L.at(p,rot):
        with L.whole((0,0,.2)):
            L.box('timber',(0,0,.15),(.46,.32,.30),bev=.012,key='chest'); 
            if L.lod<2: [L.box('iron',(x,0,.15),(.05,.34,.31),key='chstr') for x in(-.16,.16)]; L.box('brass',(0,-.17,.2),(.07,.02,.09),key='chlk'); L.lathe('brass',(0,0,.30),[(.19,0),(.13,.06),(.02,.09)],9,key='coins')
            L.box('timber',(0,.20,.42),(.46,.04,.28),rot=rx(-.35),key='chlid')
def coin(L,y,z,r=.27):
    if L.gone((0,y,z),.1) or L.look in('s1','s2'): return
    with L.whole((0,y,z)): L.lathe('brass',(0,y+.01,z),[(r,0),(r,.05),(r*.86,.065),(r*.84,.04)],18,axis=(0,-1,0),key='coin',cap=True); L.lod<3 and L.skull((0,y-.09,z-.0),r*.55,minl=1)
def lower(L,wins=None,bandz=(1.72,)):
    w=2*HW; o=[slit(HW,.95,.62,k=True),slit(HW,2.12,.55)]
    tower(L,'shaft',B,0,ZT,'brickdark',dict(f=[A(HW,.12,.48,1.05,kind='door'),slit(.30,2.12,.55),slit(w-.30,2.12,.55)],r=o,l=o,b=o),bands=bandz,qz=.66)
    if L.top>ZT-.2: corbels(L,B,ZT-.02,3); band(L,B,ZT,.16,.16); slab(L,'tslab',grow(B,.18),ZP,.13,'stone')
    coin(L,-HW,1.80)
    if L.look in DONE and L.lod<3: flat_team(L,(0,-HW-.10,ZT-.30),(1.2,.03,.16)) if 0 else None
def sitegoods(L):
    site(L,(.86,.86),[(0,-.92,.1),(.90,-.1,1.55)],[(-.92,.1,.03)],[(.90,.5,.2)],[(0,.1,.3)],None,None)
def dress(L,z):
    """skull-capped bone columns with the team banner between them, lamps in front"""
    if L.look not in DONE: return
    x=HW+.05
    for s in(-1,1):
        if not L.gone((s*x,x,z+.8)): column(L,(s*x,x,z+.2),1.35,.075,key='bcol'); finial(L,(s*x,x,z+1.55),.36,.085,face=(s,-1,0))
        if not L.gone((s*x,-x,z+.6)):
            with L.whole((s*x,-x,z+.6)): L.lod<3 and L.tube('iron',[(s*x,-x,z+.3),(s*x,-x,z+.88)],.022,6,key='plp'); lamp_head(L,(s*x,-x,z+1.08),True)
    if not L.gone((0,x,z+1.3)): L.lod<3 and L.tube('iron',[(-x,x,z+1.42),(x,x,z+1.42)],.016,5,key='bnb'); hang(L,(-.52,x-.03,z+1.42),(.52,x-.03,z+1.42),.72)
def draw(L):
    setup(L,HOLES,.45,1.6); K=L.look; plinth(L,1.96,1.96); lower(L)
    merlons(L,grow(B,.17),ZP-.02,(2,2),front=False)
    if K in DONE:
        thrower(L,ZP); coinbox(L,(-.52,.52,ZP),.3); dress(L,ZP); bracket_lamp(L,(HW,-HW+.12,1.45),out=(1,0,0),r=.24) if 0 else None
        [bracket_lamp(L,(s*.52,-HW,1.42),r=.22) for s in(-1,1)]; flat_team(L,(0,-HW-.17,ZT-.0),(1.5,.03,.12)) if L.lod<3 and not L.gone((.3,-HW,ZT)) else None; scales(L,(HW+.26,-HW+.1,1.62),.55) if 0 else None
    if K=='damaged': rubble(L,(.80,-.80,.05),.52,.5,58,1); rubble(L,(-.90,.6,.05),.24,.2,16,2); rubble(L,(.3,-.1,ZP-.9),.3,.15,8,3,beams=2)
    if K=='s2': frame_posts(L,B,1.5,2.7)
    if K in('s2','s3'): scaffold(L,B,(1.35,) if K=='s2' else (1.35,2.55),off=.26,gap=.95)
    if K=='s3' and L.lod<3: pile(L,'stone',(0,0,ZP),(2,2,2)); L.femur((-.4,.4,ZP+.06),(.5,.5,ZP+.06),.05)
    if K in('s2','s3'): crate(L,(-.35,-.93,.11),.26,.2)
    sitegoods(L)
SEEDS=[(x,y,z) for z in(.6,1.9) for x in(-.7,.7) for y in(-.7,.7)]+[(-.5,-.5,3.0),(.5,-.5,3.0),(0,.6,3.0),(0,-.1,3.8)]
if __name__=='__main__': build('collectors-bolt',draw,seeds=SEEDS,foot=(2,2),name="Collector's Bolt")
