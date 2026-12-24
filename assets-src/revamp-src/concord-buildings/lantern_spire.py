"""Lantern Spire (production, 3 x 3): square brick base, eight-sided tower with a railed gallery and a great
corpse-green lantern under a copper spire."""
from parts2 import *
B=(-1.,1.,-1.,1.); AP=.80; Z0,Z1=1.78,3.70; w8=2*AP*math.tan(PI/8)
HOLES=[((.75,-.6,2.6),.62),((1.0,-.3,1.5),.6),((-1.0,.6,.9),.45)]
def lantern(L,z,r=.55,h=.80,green='green'):
    """glazed octagon with iron bars"""
    if L.look not in DONE: return
    with L.whole((0,0,z+h/2)):
        for k in range(8):
            w=2*r*math.tan(PI/8)
            with L.at((0,0,z),2*PI*k/8):
                L.quad(L.A('spireglass%d'%(r*100),w,h,'pane_'+green,noground=1,dens=1.3),(-w/2,-r,0),(w,0,0),(0,0,h))
                if L.lod<2: L.beam('iron',(-w/2,-r,0),(-w/2,-r,h),.045,.045,key='lnbar')
                if L.lod==0: L.beam('iron',(-w/2,-r-.005,h*.62),(w/2,-r-.005,h*.62),.025,.025,key='lnbr2'); L.femur((-w/2*.7,-r-.03,.10),(w/2*.7,-r-.03,.10),.018,minl=1)
def draw(L):
    setup(L,HOLES,.42,1.45); K=L.look; plinth(L,2.94,2.94)
    o=[A(.5,.72,.30,.58),A(1.5,.72,.30,.58)]
    tower(L,'base',B,0,1.7,'brick',dict(f=[A(1.,.30,.54,.95,kind='door'),A(.36,.72,.28,.52,sh=True),A(1.64,.72,.28,.52,sh=True)],r=o,l=o,b=o),bands=())
    if L.top>1.6: slab(L,'bslab',grow(B,.02),1.70,.06,'stone')
    band(L,B,1.68,.14,.12); steps(L,0,-1.,.8,.30,2,.16)
    if K!='s1' and K!='s2':
        octo(L,'shaft',AP,Z0-.08,Z1,'brickdark',{0:[A(w8/2,.55,.22,.62,'green',sh=False)],2:[A(w8/2,.55,.22,.62,'green',sh=False)],4:[A(w8/2,.55,.22,.62,'green',sh=False)],6:[A(w8/2,.55,.22,.62,'green',sh=False)]})
        ring(L,AP,Z0+.03,.14,.09,'darkstone'); ring(L,AP,Z0+.42,.07,.05); ring(L,AP,Z1-.62,.07,.05)
        if L.lod==0:   # bone ribs up the corners
            for k in range(8):
                t=2*PI*(k+.5)/8; R=AP/math.cos(PI/8); p=V(math.cos(t)*R,math.sin(t)*R,0)
                if not L.gone(p+V(0,0,Z0+.9),.05): L.box('bone',p+V(0,0,(Z0+Z1)/2),(.09,.09,Z1-Z0),rot=rz(t),key='octq',jv=.24)
        if L.lod<2:
            for k in range(8):
                with L.at((0,0,0),2*PI*k/8):
                    for x in(-.2,.2): L.gone((x,-AP,Z1),.05) or L.box('bone',(x,-AP-.10,Z1-.16),(.09,.22,.18),key='gcor',skip='+y')
        ring(L,AP+.27,Z1-.03,.08,.06,'darkstone'); ring(L,AP+.25,Z1+.06,.12,.10)
        g=sg.Polygon([(1.10/math.cos(PI/8)*math.cos(PI/8+k*PI/4)+1.2,1.10/math.cos(PI/8)*math.sin(PI/8+k*PI/4)+1.2) for k in range(8)]); L.panel('gdeck',(-1.2,-1.2,Z1+.12),(1,0,0),(0,1,0),g,.10,'stone',back='stone',far=False)
        R=1.08/math.cos(PI/8); C=[(R*math.cos(PI/8+k*PI/4),R*math.sin(PI/8+k*PI/4)) for k in range(8)]
        for k in range(8):
            a,b=C[k],C[(k+1)%8]
            if L.lod<3 and K!='s3': railing(L,(*a,Z1+.12),(*b,Z1+.12),.36,.28,'bone','iron')
    if K in DONE:
        ring(L,.60,Z1+.18,.14,.05,'copper',key='cagebase'); lantern(L,Z1+.24); ring(L,.60,Z1+1.09,.12,.06,'teamwood',key='cagetop')
        L.lathe('copper',(0,0,Z1+1.14),[(.92,-.02),(.86,.03),(.60,.28),(.36,.56),(.16,.86),(.05,1.05)],8,key='spire',lodseg=(1,1,1,.5)) if not L.gone((0,0,4.9)) else None
        if L.lod<2 or K=='pieces':
            for k in range(8): t=2*PI*k/8; L.lod<2 and L.tube('copper',[(math.cos(t)*r,math.sin(t)*r,Z1+1.15+z) for r,z in((.88,.02),(.62,.28),(.38,.56),(.18,.86),(.05,1.05))],.022,5,key='sprib')
            L.lathe('plank' if K!='pieces' else 'char',(0,0,Z1+1.13),[(.935 if K=='pieces' else .90,0),(.001,.004)],8,axis=(0,0,-1),key='spsof',dens=.4,lodseg=(1,1,1,1))
        L.lathe('brass',(0,0,Z1+2.14),[(.02,0),(.07,.04),(.07,.09),(.02,.13),(.008,.17),(.005,.45)],8,key='spfin')
        if L.lod<3:
            for k in(0,2,4,6):
                with L.at((0,0,0),2*PI*k/8):
                    if not L.gone((0,-1.15,Z1-.4),.05): hang(L,(-.17,-1.21,Z1+.0),(.17,-1.21,Z1+.0),.62)
        for x,y in((-1,-1),(1,-1),(1,1),(-1,1)): finial(L,(x*.92,y*.92,1.76),.34,.085,face=(x,y,0))
        awning(L,(0,-1.),.92,1.55,.40); lamps(L,0,-1.28,.60,1.1,True); banner(L,(-1.30,-1.02,.1),1.8,.3,.7); banner(L,(1.30,-1.02,.1),1.8,.3,.7)
        crate(L,(1.24,-.45,.11),.30,.2); crate(L,(1.24,-.45,.41),.22,.6); barrel(L,(-1.24,.5,.11)); barrel(L,(-1.25,.80,.11),.11,.30); coffin(L,(1.27,.55,.11),.02)
        bracket_lamp(L,(.98,-.90,2.0),out=(1,0,0),r=.3) if 0 else None
    if K=='damaged': rubble(L,(1.1,-.9,.05),.6,.48,60,1); rubble(L,(-1.25,.6,.05),.28,.2,20,2); rubble(L,(.6,-.4,1.72),.35,.2,16,5,beams=0)
    if K=='s2':
        for k in range(8):
            t=2*PI*(k+.5)/8; R=.78; L.beam('rawwood',(math.cos(t)*R,math.sin(t)*R,.4),(math.cos(t)*R,math.sin(t)*R,3.4),.08,.08,key='octpost',skip='-z')
            t2=t+PI/4
            for z in((1.8,2.6,3.4) if L.lod<3 else (3.4,)): L.beam('rawwood',(math.cos(t)*R,math.sin(t)*R,z),(math.cos(t2)*R,math.sin(t2)*R,z),.07,.07,key='octrail',skip='-z +z')
    if K in('s2','s3'): scaffold(L,B,(1.25,) if K=='s2' else (1.25,2.4,3.3),off=.22,gap=1.25)
    site(L,(1.35,1.35),[(-.5,-1.25,.1),(.5,-1.28,-.1),(1.25,.4,1.55)],[(-1.26,-.2,.03)],[(1.24,-.5,.2),(-1.25,.7,.1)],[(.1,.2,.4)],None,((.72,-1.40,.1),(.72,-1.22,1.35)))
SEEDS=[(x,y,z) for z in(.8,) for x in(-1,1) for y in(-1,1)]+[(x,y,2.6) for x,y in((-.6,-.6),(.6,-.6),(.6,.6),(-.6,.6))]+[(-.6,0,3.8),(.6,0,3.8),(0,0,4.8)]
if __name__=='__main__': build('lantern-spire',draw,seeds=SEEDS,foot=(3,3),name='Lantern Spire')
