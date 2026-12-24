"""Vault of Names (heroes, 3 x 3): squat dark strongroom, walls lined with carved name stones, bone-columned
portico, eight-sided drum and a ribbed copper dome."""
from parts2 import *
B=(-1.2,1.2,-1.05,1.25); cy=.10; ZE=2.3; AP=.90; w8=2*AP*math.tan(PI/8); Dz=2.95
HOLES=[((1.1,-.8,2.2),.72),((.55,-.4,3.4),.55),((-1.2,.8,1.0),.45)]
def draw(L):
    setup(L,HOLES,.45,1.4); K=L.look; plinth(L,2.94,2.94)
    for sd,wn in(('f',[A(1.2,.30,.74,1.35,kind='door')]),('r',[]),('b',[]),('l',[])):
        with onwall(L,sd,B): w=wlen(sd,B); wall(L,'body'+('s' if sd in 'rl' else sd),w,rect(0,0,w,ZE),wn,mat='slab',t=.2,uo='frbl'.index(sd)*1.3)
        if sd!='f' and L.lod<2:       # name stones
            with onwall(L,sd,B):
                n=6
                for i in range(n):
                    for j,z in enumerate((.82,1.27,1.72)):
                        c=(w*(i+.5)/n,0,z+.0)
                        if L.gone(c,.08): continue
                        k=(i*3+j*5)%6
                        with L.whole(c): L.box('bone',c,(w/n-.09,.05,.36),bev=.012,skip='+y',key='namefr%d'%(k%3)); L.box('name%d'%k,V(*c)-V(0,.03,0),(w/n-.16,.02,.29),skip='+y -x +x -z',key='name%d'%k)
                        if L.lod==0 and K in DONE and (i+j*2)%5==0: L.lathe('wax',V(*c)+V(.09,-.045,-.08),[(.026,0),(.02,.012)],8,axis=(0,-1,0),cap=True,key='seal')
    quoins(L,B,.60,ZE-.10,'darkstone'); band(L,B,.45,.10,.06,gaps=dict(f=[(.72,1.68)])); band(L,B,2.02,.07,.05); band(L,B,ZE,.18,.14); band(L,B,.16,.32,.10,'darkstone',gaps=dict(f=[(.7,1.7)]))
    if L.top>ZE: slab(L,'vslab',grow(B,.02),ZE+.06,.1,'stone')
    if K not in('s1','s2'):
        g={k:[A(w8/2,.17,.24,.36,'green')] for k in(0,2,4,6)}
        octo(L,'drum',AP,ZE+.05,Dz,'darkstone',g,c=(0,cy)); ring(L,AP,Dz-.02,.12,.09,c=(0,cy)); ring(L,AP,ZE+.12,.10,.06,c=(0,cy))
    if K in DONE:
        if not L.gone((0,cy,Dz+.6)): dome(L,(0,cy,Dz+.02),.96,.92,24,8,ribmat='copper')
        L.lathe('brass',(0,cy,Dz+.90),[(.10,0),(.12,.04),(.05,.08),(.09,.14),(.03,.20)],9,key='domecap'); finial(L,(0,cy,Dz+1.06),.36,.085)
        for x in(B[0]+.06,B[1]-.06):
            for y in(B[2]+.06,B[3]-.06): finial(L,(x,y,ZE+.08),.34,.08,face=(x,y,0))
    if K=='s3' and L.lod<3:
        for k in range(8):
            t=2*PI*(k+.5)/8; L.tube('rawwood',[(math.cos(t)*.92*math.cos(a),cy+math.sin(t)*.92*math.cos(a),Dz+.9*math.sin(a)) for a in np.linspace(0,PI/2*.98,6)],.045,5,key='domerib')
    # portico
    if L.top>.3 and K!='s1': L.box('darkstone',(0,-1.27,.15),(2.5,.50,.30),bev=.02,skip='-z +y',key='pfloor'); steps(L,0,-1.52,1.1,.2,1,.14)
    if K in DONE or K=='s3':
        for x in(-1.10,-.68,.68,1.10): column(L,(x,-1.36,.30),1.72,.105)
        beamstone(L,(-1.28,-1.36,2.12),(1.28,-1.36,2.12),.30,.20)
        if not L.gone((0,-1.4,2.5)):
            with L.at((-1.30,-1.50,2.22)): L.panel('ped',(0,0,0),(1,0,0),(0,0,1),sg.Polygon([(0,0),(2.6,0),(1.3,.56)]),.46,'darkstone',back='darkstone',cut=L.cutf())
            with L.at((-1.30,-1.50,2.22)): outline(L,[(0,.0),(1.3,.56),(2.6,.0)],-.05,.48,w=.07,key='pedcope')
            if K in DONE: L.lod<3 and L.skull((0,-1.56,2.50),.15); L.lod<2 and [L.femur((-.46*s,-1.52,2.32),(.46*s,-1.52,2.50),.026) for s in(-1,1)]; L.lod<3 and flat_team(L,(0,-1.525,2.12),(1.5,.03,.11))
    if K in DONE:
        for x in(-.89,.89):
            if not L.gone((x,-1.36,1.6)): L.lod<3 and L.tube('iron',[(x-.17,-1.36,1.95),(x+.17,-1.36,1.95)],.012,5,key='vbar'); hang(L,(x-.14,-1.37,1.95),(x+.14,-1.37,1.95),.85)
        for x in(-1.38,1.38):   # braziers of green fire
            with L.whole((x,-1.0,.5)):
                L.lathe('iron',(x,-1.02,.1),[(.09,0),(.03,.05),(.025,.55),(.05,.6),(.13,.72),(.14,.78)],9,key='braz',cap=True)
                L.lod<3 and L.lathe('pane_green',(x,-1.02,.86),[(.10,0),(.115,.07),(.06,.18),(.005,.30)],7,key='fire')
        coffin(L,(-1.33,.35,.11),.03); coffin(L,(-1.33,.35,.345),.10); crate(L,(1.33,.9,.11),.26,.2); skulls(L,(1.33,-.2,.11),3,.07,1.4); lamp_post(L,(1.35,.35,.1),1.2,True)
    if K=='damaged': rubble(L,(1.15,-1.0,.05),.55,.5,54,1,mats=('darkstone','core','bone')); rubble(L,(-1.32,.8,.05),.28,.22,20,2,mats=('darkstone','core','bone')); rubble(L,(.3,-.2,.1),.6,.4,26,3,mats=('darkstone','copper','bone'),beams=2)
    if K=='s2': [L.beam('rawwood',(x,-1.36,.1),(x,-1.36,2.1),.08,.08,key='ppost') for x in(-1.1,-.68,.68,1.1)]; frame_posts(L,B,1.2,ZE)
    if K in('s2','s3'): scaffold(L,B,(1.2,) if K=='s2' else (1.2,2.2),sides='rlb' if K=='s2' else 'rl',off=.2)
    site(L,(1.35,1.35),[(-.8,-1.3,.1),(.8,-1.3,-.1),(1.33,.3,1.55)],[(-1.33,.2,.03)],[(1.33,-.6,.2),(1.33,.9,.1)],[(.1,.2,.4)],None,((.95,-1.75,.0),(.95,-1.25,1.9)) if 0 else None)
SEEDS=[(x,y,z) for z in(.6,1.7) for x in(-1.1,1.1) for y in(-1.0,1.2)]+[(0,-1.4,2.4),(-.8,.1,2.7),(.8,.1,2.7),(0,.1,3.7),(0,1.2,1.2)]
if __name__=='__main__': build('vault-of-names',draw,seeds=SEEDS,foot=(3,3),name='Vault of Names')
