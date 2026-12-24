"""Gate of Debts (1 x 3, upgrade of the Iron Gate): dark stone piers lined with the names of debtors, a shallow arch
alternating bone and stone, and a wall walk at exactly 2.0 between spiked merlons. Doorway clear for |y| < 1.42 up to
1.80 at the sides and 1.89 in the middle. Its leaf hangs at x = -0.49."""
from iron_gate import *
HX=-.49; SP=1.80; RI=.09; D=.38
arch=lambda x:SP+RI*(1-(x/1.42)**2)
ltop=lambda y:1.78+.06*min(1,y/1.2)
def pier(L,s):
    b=(s*1.66-.24,s*1.66+.24,-D,D); w=.48
    if L.lod==3 and not L.dmg: L.box('slab',(s*1.66,0,1.0),(.48,2*D,1.9),key='pfar',skip='-z +z')
    else:
        for sd in 'frbl':
            with onwall(L,sd,b): W=wlen(sd,b); L.panel('gpier'+('f' if sd in 'fb' else 's'),(0,0,0),(1,0,0),(0,0,1),rect(0,0,W,1.94),.16,'slab',back='core' if K_(L) else None,rim='core',cut=L.cutf(),wh=(W,1.94))
    L.box('darkstone',(s*1.68,0,.08),(.52,2*D+.12,.36),bev=.03,skip='-z',key='pfoot'); 
    if L.lod<2:
        for sd in 'fb':
            with onwall(L,sd,b):
                for j,z in enumerate((.62,.98,1.34)):
                    c=(w/2,0,z)
                    if L.gone(c,.05): continue
                    with L.whole(c): L.box('bone',c,(.36,.05,.32),skip='+y',key='pnf',bev=.0); L.box('name%d'%((j*2+(s>0)+3*(sd=='b'))%6),V(*c)-V(0,.03,0),(.30,.02,.26),skip='+y -x +x -z',key='pname%d'%(j*2+(s>0)))
        for f in(-1,1): L.gone((s*1.66,f*D,1.2),.05) or [L.femur((s*1.66+k*.13,f*(D+.02),.28),(s*1.66+k*.13,f*(D+.02),1.74),.032,minl=1) for k in(-1,1)]
K_=lambda L:L.look in('pieces','damaged','s1')
def draw(L):
    L.capfar=True
    if L.look in('leaf','leaf_broken'): leaf(L,top=ltop,broken=L.look=='leaf_broken'); return
    K=L.look; setup(L,[((.1,1.1,2.1),.62),((.2,1.9,1.3),.40)],.42,1.5); n={0:14,1:8,2:4,3:2}[L.lod]; X=np.linspace(-1.42,1.42,n+1)
    with L.at((0,0,0),PI/2):
        paving(L,.96,3.8)
        with (L.as_('final') if K=='s3' else L.at((0,0,0))): 
            for s in(-1,1): pier(L,s)
            g=sg.Polygon([(x+1.9,arch(x)-SP) for x in X]+[(3.32,.14),(.48,.14)])
            cut=L.cutf()
            for a in(0,PI):
                with L.at((0,0,0),a): L.panel('gspan',(-1.9,-D,SP),(1,0,0),(0,0,1),g,.12,'darkstone',back='core' if K=='pieces' or K=='damaged' else None,cut=cut,wh=(3.8,.2),far=False)
            for p,q in zip(X[:-1],X[1:]):
                c=V((p+q)/2,0,arch((p+q)/2))
                if L.gone(c): continue
                L.quad(L.A('gsoff%d'%((q-p)*50),q-p,2*D,'core'),(q,-D,arch(q)),(0,2*D,0),(p-q,0,arch(p)-arch(q)))
                if K=='pieces' or K=='damaged': L.box('core',c+V(0,0,.09),(q-p,2*D-.06,.10),key='gfill%d'%((q-p)*50))
                if L.lod<2:
                    for f in(-1,1): L.box('bone' if int(round((p+1.42)/(q-p)))%2 else 'darkstone',c+V(0,f*(D+.02),.075),(q-p-.004,.09,.15),bev=.012,key='gvou%d'%((q-p)*50),nv=3)
            # deck, top at 2.0
            m=5 if L.lod<2 or L.dmg else 1
            for i in range(m):
                c=(-1.9+3.8*(i+.5)/m,0,1.965)
                L.gone(c) or L.box('stone',c,(3.8/m-.003,2*D+.10,.07),bev=.010,key='gdeck%d'%m)
        if K in DONE or K=='s3':
            for i in range(6):       # merlons on the outer edge, a rail on the inner
                x=-1.25+2.5*i/5
                if L.gone((x,-D,2.1)) or K=='s3' and i>2: continue
                L.box('darkstone',(x,-D+.04,2.12),(.27,.14,.26),bev=.018,skip='-z',key='gmer'); L.lod<2 and L.box('bone',(x,-D+.04,2.265),(.32,.19,.04),bev=.01,key='gmcp')
            K in DONE and railing(L,(-1.42,D-.02,2.0),(1.42,D-.02,2.0),.32,.28,'bone','iron')
        if K in DONE:
            for s in(-1,1):
                for y in(-D+.12,D-.12):
                    if L.gone((s*1.72,y,2.2),.03): continue
                    L.box('slab',(s*1.72,y,2.16),(.30,.26,.34),bev=.02,skip='-z',key='gtur'); L.lod<3 and L.box('bone',(s*1.72,y,2.35),(.36,.32,.06),bev=.012,key='gtcp')
                if not L.gone((s*1.72,-D+.12,2.4),.03): finial(L,(s*1.72,-D+.12,2.37),.46,.12)
                if not L.gone((s*1.72,D-.12,2.4),.03): L.lod<3 and L.tube('copper',[(s*1.72,D-.12,2.37),(s*1.72,D-.12,2.82),(s*1.72,D+.02,2.92),(s*1.72,D+.10,2.86)],.02,5,key='glamp'); lamp_head(L,(s*1.72,D+.10,2.86),True,1.1)
                for f in(-1,1): 
                    if not L.gone((s*1.66,f*D,1.8),.02): hang(L,(s*1.66+.17*f,f*(D+.09),1.90),(s*1.66-.17*f,f*(D+.09),1.90),.62); L.lod<3 and L.tube('iron',[(s*1.66-.2,f*(D+.09),1.91),(s*1.66+.2,f*(D+.09),1.91)],.014,5,key='gbar')
            for f in(-1,1):
                if not L.gone((0,f*D,2.0)): L.skull((0,f*(D+.10),1.99),.105,face=(0,f,0),minl=0)
                for s in(-1,1): L.lod<3 and not L.gone((s*.75,f*D,1.97)) and flat_team(L,(s*.72,f*(D+.055),1.965),(.85,.02,.06))
        if K=='s3':
            for s in(-1,1): [pole(L,(s*1.98,f*.5,.0),2.6) for f in(-1,1)]; L.lod<3 and L.box('rawwood',(s*2.0,0,1.52),(.18,1.05,.03),key='gbrd')
            pile(L,'stone',(.9,0,2.0),(2,2,2)); coffin(L,(1.25,.16,.04),PI/2)
        if K=='damaged' and L.lod<3: rubble(L,(1.67,-.52,.05),.09,.26,26,1,s=.11,beams=0,mats=('darkstone','core','bone')); rubble(L,(1.67,.52,.05),.09,.16,12,2,s=.11,beams=0,mats=('darkstone','core','bone'))
    if K=='s3': leaf(L,y0=-1.47,x=HX,top=ltop)
SEEDS=[(0,s*1.67,z) for s in(-1,1) for z in(.5,1.4,2.4)]+[(0,-.7,2.0),(0,.7,2.0)]
if __name__=='__main__': build('gate-of-debts',draw,looks=('final','s3','damaged','pieces','leaf','leaf_broken'),seeds=SEEDS,foot=(1,3),name='Gate of Debts')
