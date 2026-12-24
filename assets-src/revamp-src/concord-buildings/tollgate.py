"""Tollgate (defence, 2 x 2): two brick turrets joined by an arch over the toll lane, striped barrier, strongbox,
crossbows on the roofs."""
from parts2 import *
TW=.70; Y=.60; ZT=3.0; ZP=3.12; T_={-1:(-1.0,-.30,-Y,Y),1:(.30,1.0,-Y,Y)}
HOLES=[((.95,-.6,2.75),.62),((-1.0,.3,1.4),.38)]
def lower(L):
    K=L.look
    for s in(-1,1):
        b=T_[s]; o=[A(.6,.95,.22,.58),A(.6,2.02,.22,.52,'green')]
        tower(L,'tur',b,0,ZT,'brickdark',{'f':[A(.35,.80,.22,.62),A(.35,1.95,.24,.60,'green',skull=False)],'b':[A(.35,1.3,.22,.6,'green')],**({'r':o,'l':[]} if s>0 else {'l':o,'r':[]})},bands=(1.60,),foot=False,qz=.40)
        band(L,b,.26,.36,.05,'stone'); band(L,b,ZT,.14,.10)
        if L.top>ZT-.2: slab(L,'ttop',grow(b,.10),ZP,.12,'stone'); merlons(L,grow(b,.10),ZP-.02,(1,2),s=(.2,.13,.24),corner=.2)
        if K in DONE and L.lod<3 and not L.gone(((b[0]+b[1])/2,-Y,2.72),.05): flat_team(L,((b[0]+b[1])/2,-Y-.03,2.80),(.44,.03,.13))
    # the arch
    if L.top<2.5: return
    import contextlib
    with L.whole((0,0,2.7)) if K=='pieces' else contextlib.nullcontext():
        n={0:9,1:7,2:5,3:3}[L.lod]; a=np.linspace(PI,0,n); arc=[(.30*math.cos(t),1.98+.32*math.sin(t)) for t in a]; g=sg.Polygon([(x+.30,z-1.98) for x,z in arc]+[(.6,1.02),(0,1.02)])
        for y,M in((-Y+.06,1),(Y-.06,-1)):
            with L.at((-.30*M,y,1.98),0 if M>0 else PI): L.panel('archf',(0,0,0),(1,0,0),(0,0,1),g,.10,'darkstone',back='core' if K=='pieces' else None,cut=L.cutf(),wh=(.6,1.02))
        A0,A1=np.array(arc[:-1]),np.array(arc[1:])
        for p,q in zip(A0,A1):
            c=V((p[0]+q[0])/2,0,(p[1]+q[1])/2)
            if L.gone(c,.02): continue
            l=np.linalg.norm(q-p); L.quad(L.A('soffit',l,2*Y-.12,'core'),(q[0],-Y+.06,q[1]),(0,2*Y-.12,0),(p[0]-q[0],0,p[1]-q[1])) 
            if L.lod<2:
                d=nrm(V(c[0],0,c[2]-1.98)); t=nrm(V(q[0]-p[0],0,q[1]-p[1]))
                for y in(-Y+.03,Y-.03): L.box('bone',c+d*.055+V(0,y,0),(l*1.08,.08,.13),rot=np.stack([t,V(0,1,0),d],1),key='vous',nv=4) if t[0]!=9 else 0
        K=='pieces' and L.box('core',(0,0,2.68),(.58,2*Y-.24,.66),key='archc')
        K=='pieces' and [L.box('core',(x,0,2.2),(.04,2*Y-.15,.48),key='archj') for x in(-.285,.285)]
    L.gone((0,0,ZP),.02) or (slab(L,'atop',(-.22,.22,-Y-.02,Y+.02),ZP-.02,.12,'stone'))
    if K in DONE and L.lod<3 and not L.gone((0,-Y,2.62),.02): L.skull((0,-Y-.02,2.62),.14,minl=1)
def barrier(L):
    if L.look not in DONE: return
    with L.whole((0,-.84,.7)):
        L.beam('timber',(.52,-.84,.1),(.52,-.84,.86),.11,.11,key='bpst'); a=V(.66,-.84,.74); b=V(-.98,-.84,1.16); n=8 if L.lod<2 else 4
        for k in range(n): L.beam('teamwood' if k%2 else 'bone',a+(b-a)*k/n,a+(b-a)*(k+1)/n,.075,.065,key='bstr%d'%(k%2))
        L.box('iron',(.76,-.84,.68),(.16,.15,.20),bev=.01,key='bwt')
def strongbox(L):
    if L.look not in DONE: return
    with L.whole((-.66,-.86,.4)):
        L.box('timber',(-.66,-.84,.31),(.40,.26,.40),bev=.012,key='sbox'); L.lod<2 and [L.box('iron',(-.66+x,-.84,.31),(.05,.28,.42),key='sbs') for x in(-.13,.13)]; L.box('iron',(-.66,-.84,.53),(.44,.30,.05),key='sbt'); L.lod<2 and L.lathe('brass',(-.66,-.98,.36),[(.045,0),(.03,.015)],10,axis=(0,-1,0),cap=True,key='sbk')
def tops(L):
    for s in(-1,1): crossbow(L,(s*.65,-.02,ZP),-.12*s,1.0)
def draw(L):
    setup(L,HOLES,.42,1.5); K=L.look; plinth(L,1.96,1.96); lower(L); barrier(L); strongbox(L)
    if K in DONE:
        tops(L)
        if not L.gone((0,0,ZP+.3)):
            with L.whole((0,0,ZP+.3)): L.lod<3 and [L.lathe('bone',(x,0,ZP-.02),[(.045,0),(.03,.05),(.035,.42),(.05,.48)],7,key='bcp') for x in(-.2,.2)]; L.box('bone',(0,0,ZP+.50),(.56,.12,.08),bev=.012,key='bcb'); bellm(L,(0,0,ZP+.16),.15)
        for s in(-1,1): bracket_lamp(L,(s*.38,-Y,1.75),r=.24,s=.85); banner(L,(s*.92,.78,.1),1.7,.28,.6) if 0 else None
        for s in(-1,1): L.gone((s*.65,Y,2.7),.02) or hang(L,(s*.65+.16,Y+.12,2.72),(s*.65-.16,Y+.12,2.72),.9)
        L.lod<2 and L.box('paper',(.0,-Y+.0,.0),(.01,.01,.01),key='tag') if 0 else None
    if K=='damaged': rubble(L,(.92,-.70,.05),.45,.45,50,1); rubble(L,(-1.02,.45,.05),.24,.2,16,2)
    if K=='s2': [frame_posts(L,T_[s],1.4,2.7,n=(1,2)) for s in(-1,1)]
    if K in('s2','s3'): scaffold(L,(-1.0,1.0,-Y,Y),(1.4,) if K=='s2' else (1.4,2.6),off=.18,gap=1.1,sides='frbl' if K=='s2' else 'rlb'); crate(L,(-.6,-.90,.11),.24,.2)
    site(L,(.88,.88),[(.45,-.86,.1),(-.5,.86,.1)],[(.3,.86,PI/2)],[(-.55,-.88,.2)],[(0,.1,PI/2)],None,None)
SEEDS=[(x,y,z) for z in(.6,1.7) for x in(-.65,.65) for y in(-.5,.5)]+[(-.65,0,2.9),(.65,0,2.9),(0,0,2.7)]
if __name__=='__main__': build('tollgate',draw,seeds=SEEDS,foot=(2,2),name='Tollgate')
