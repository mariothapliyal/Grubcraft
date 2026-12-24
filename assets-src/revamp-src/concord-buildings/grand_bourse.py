"""Grand Bourse (5 x 5, last upgrade of the Counting House): the Exchange crowned with an eight-sided drum and a
great bone-ribbed copper dome, a green lantern on top, team banners down the colonnade."""
from exchange import *
from exchange import colonnade
from lantern_spire import lantern
DY=.28; AP=1.0; w8=2*AP*math.tan(PI/8); DZ0,DZ1=4.34,5.22
HOLES3=[((1.5,-2.0,2.6),.95),((.8,-.55,5.3),.85),((2.3,.6,3.1),.8),((-2.4,-.9,1.2),.6)]
def crown(L):
    K=L.look; D=(-1.27,1.27,-1.60,2.17)
    slab(L,'deck',D,ZE+.12,.14,'stone'); band(L,D,ZE+.05,.18,.05)
    if K in DONE:
        for a,b in(((-1.22,-1.15),(-1.22,2.12)),((-1.22,2.12),(1.22,2.12)),((1.22,2.12),(1.22,-1.15))): railing(L,(*a,ZE+.12),(*b,ZE+.12),.34,.24)
        for x in(-1.2,1.2): finial(L,(x,2.1,ZE+.45),.34,.085,face=(0,1,0))
    for k in range(8):
        if K=='s3' and k in(3,4,5): continue
        with L.at((0,DY,DZ0),2*PI*k/8):
            with L.at((-w8/2,-AP,0)):
                O=sg.Point(w8/2,.47).buffer(.21,3); wall(L,'drum',w8,rect(0,0,w8,DZ1-DZ0).difference(O) if L.lod<2 or K in('damaged','pieces') and L.lod<2 else rect(0,0,w8,DZ1-DZ0),(),mat='brickdark',t=.12,wh=(w8,DZ1-DZ0))
                if L.lod<2 and not L.gone((w8/2,0,.47),.1):
                    with L.whole((w8/2,0,.47)):
                        L.lathe('pane_green' if K!='s3' else 'char',(w8/2,.05,.47),[(.22,0),(.001,.004)],12,axis=(0,-1,0),key='ocu%d'%(K=='s3')); K!='final' and L.lathe('char',(w8/2,.055,.47),[(.22,0),(.001,.004)],12,axis=(0,1,0),key='ocub')
                        a=np.linspace(0,2*PI,13 if L.lod==0 else 9); L.tube('bone',[(w8/2+.225*math.cos(t),-.01,.47+.225*math.sin(t)) for t in a],.035,5 if L.lod==0 else 4,key='ocur',closed=True)
                        if L.lod==0: L.box('ink',(w8/2,.03,.47),(.03,.03,.42),key='ocb'); L.box('ink',(w8/2,.03,.47),(.42,.03,.03),key='ocb2')
    for k in range(8):
        if K=='s3' and k in(3,4): continue
        t=2*PI*(k+.5)/8-PI/2; R=AP/math.cos(PI/8); p=V(math.cos(t)*R,DY+math.sin(t)*R,(DZ0+DZ1)/2)
        if L.lod<3 and not L.gone(p,.05): L.box('bone',p,(.14,.18,DZ1-DZ0),rot=rz(t),key='pilas',bev=.014,jv=.22)
    ring(L,AP,DZ0+.05,.12,.10,'darkstone',c=(0,DY)); 
    if K in DONE:
        ring(L,AP,DZ1+.04,.14,.16,c=(0,DY),key='dcor'); ring(L,AP+.02,DZ1-.10,.08,.06,'teamwood',c=(0,DY),key='dteam')
        if not L.gone((0,DY,DZ1+.9)):
            dome(L,(0,DY,DZ1+.10),1.10,1.12,28,8,ribmat='bone')
            with L.at((0,DY,0)): ring(L,.30,DZ1+1.20,.10,.05,key='lbase'); lantern(L,DZ1+1.24,.24,.36); L.lathe('copper',(0,0,DZ1+1.60),[(.40,-.01),(.37,.02),(.22,.14),(.08,.30),(.01,.42)],8,key='lroof'); L.lathe('brass',(0,0,DZ1+1.98),[(.01,0),(.045,.03),(.045,.07),(.01,.10),(.004,.40)],7,key='lfin')
    if K=='s3':
        for k in range(8):
            t=2*PI*(k+.5)/8; L.tube('rawwood',[(math.cos(t)*1.05*math.cos(a),DY+math.sin(t)*1.05*math.cos(a),DZ1+.05+1.1*math.sin(a)) for a in np.linspace(0,PI/2*.98,6)],.05,5,key='domerib')
        with L.at((0,0,ZE+.05)): scaffold(L,(-1.0,1.0,DY-1.0,DY+1.0),(.55,),sides='rl',off=.16,gap=1.1)
def draw(L):
    setup(L,HOLES3,.5,1.75); L.fine=False; L.eco=True; plinth(L,4.94,4.94); K=L.look
    if K=='s3':
        with L.as_('final'): base(L,False,False); 
    else: base(L,False,False)
    if K=='s3':
        with L.as_('final'): colonnade(L); front(L)
        crate(L,(1.35,-1.72,.21),.30,.5); pile(L,'brick',(.9,-1.8,.21),(3,2,3)); ladder(L,(1.95,-2.72,.05),(1.95,-2.36,3.0)); pile(L,'brick',(.75,-1.32,ZE+.12),(2,2,2)); planks(L,(0,-1.2,ZE+.12),.9,4)
    else: colonnade(L); front(L)
    crown(L)
    if K in DONE:
        for i in(0,1,3,4):
            x=(CX[i]+CX[i+1])/2
            if not L.gone((x,CY,2.2),.05): hang(L,(x-.18,CY-.20,2.68),(x+.18,CY-.20,2.68),1.05)
    if K=='damaged': rubble(L,(1.55,-2.1,.12),.85,.6,62,1,mats=('bone','brick','copper','core')); rubble(L,(2.4,.5,.05),.5,.35,18,3); rubble(L,(.7,-.7,ZE+.12),.45,.3,16,6,mats=('brickdark','copper','bone'),beams=2)
SEEDS3=[s for s in SEEDS if s[2]<3.7]+[(0,-1.5,4.7),(0,1.8,4.2),(-1.7,-2.2,2.0),(0,-2.2,2.0),(1.7,-2.2,2.0),(-.8,DY,5.0),(.8,DY,5.0),(0,DY,6.6)]
if __name__=='__main__': build('grand-bourse',draw,looks=('final','s3','damaged','pieces'),seeds=SEEDS3,foot=(5,5),name='Grand Bourse')
