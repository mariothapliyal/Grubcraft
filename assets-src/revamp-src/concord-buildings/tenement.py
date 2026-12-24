"""Tenement (housing, 3 x 3): three floors, bell gable, washing lines, awning, stoop, hoist."""
from parts import *
B=(-1.1,1.1,-1.0,1.3); ZE,RH,GR=3.0,1.0,1.15; F0=.42; W=B[1]-B[0]; D=B[3]-B[2]
HOLES=[((1.0,-.9,2.75),.95),((.55,.2,3.9),.62),((-1.2,.75,1.0),.5)]
def draw(L):
    setup(L,HOLES,.45,1.55); K=L.look; site=K in('s1','s2','s3')
    plinth(L,2.94,2.94)
    wf=[dict(s=1.1,z=F0,w=.56,h=1.0,kind='door')]+[dict(s=s,z=z,w=.3,h=h,glow=g,skull=k,sh=sh) for s,z,h,g,k,sh in((.36,.78,.46,'amber',0,0),(1.84,.78,.46,'amber',0,0),(.4,1.52,.46,'amber',0,1),(1.8,1.52,.46,'amber',0,1),(.4,2.28,.5,'green',0,1),(1.1,2.28,.5,'green',1,0),(1.8,2.28,.5,'green',0,1))]
    with onwall(L,'f',B): wall(L,'front',W,rect(0,0,W,ZE),wf,uo=0)
    ws=lambda sd:[dict(s=s,z=z,w=.3,h=h,glow=g,sh=(i==1 and sd!='b')) for i,s in enumerate((.42,W/2 if sd=='b' else D/2,(W if sd=='b' else D)-.42)) for z,h,g in((.78,.46,'amber'),(1.52,.46,'amber'),(2.28,.5,'green'))]
    for sd,u in(('r',2.2),('b',4.5),('l',6.7)):
        with onwall(L,sd,B):
            w=wlen(sd,B); p=rect(0,0,w,ZE)
            if sd=='b': p=p.union(sg.Polygon([(0,ZE),(w,ZE),(w/2,ZE+RH)]))
            wall(L,'side'+sd,w,p,ws(sd),uo=u)
    quoins(L,B,.12,ZE-.05)
    for z in(1.36,2.12): band(L,B,z)
    band(L,B,ZE-.02,.12,.08); band(L,B,.30,.12,.05,'darkstone')
    floors(L,B,(1.3,2.06,2.98))
    # bell gable
    if K not in('s1','s2'):
        q=bell(W,ZE,GR); g=sg.Polygon([(0,ZE)]+q[1:-1]+[(W,ZE)])
        with onwall(L,'f',B):
            wall(L,'gable',W,g,[dict(s=1.1,z=ZE+.22,w=.32,h=.44,glow='green',sh=False)],mat='stucco',y=-.02,t=.2,wh=(W,ZE+GR)) if 0 else None
            H=rect(1.1-.16,.22,.32,.40); L.panel('gable',(0,-.02,ZE),(1,0,0),(0,0,1),sg.Polygon([(x,z-ZE) for x,z in g.exterior.coords]),.2,'stucco',wh=(W,GR),holes=H,rim='core',cut=L.cutf())
            window(L,(0,-.02,0),1.1,ZE+.22,.32,.40,'green',sh=False)
            outline(L,q,-.07,.20)
            if L.lod<2 and K in DONE and not L.gone((1.1,-.05,ZE+.85)): L.skull((1.1,-.09,ZE+.84),.10); [L.femur((1.1-.2*s,-.05,ZE+.72),(1.1+.2*s,-.05,ZE+.98),.018) for s in(-1,1)]
    part=(B[2]+.1,.35) if K=='s3' else None
    gable_roof(L,B,ZE,RH,front=-.1,part=part)
    chimney(L,.62,.95,ZE-.1,ZE+RH+.72); chimney(L,-.62,.95,ZE-.1,ZE+RH+.55)
    steps(L,0,B[2],.95,F0,3,.13)
    if K in DONE:
        finial(L,(0,B[2]+.06,ZE+GR+.05),.5,.11); [finial(L,(s*1.02,B[2]+.06,ZE+.22),.36,.075) for s in(-1,1)]
        awning(L,(0,B[2]),1.15,1.50,.42); [lamp_post(L,(s*.78,-1.3,.1),1.25) for s in(-1,1)]
        bracket_lamp(L,(.75,B[2],2.05),r=.26,green=True); bracket_lamp(L,(-.75,B[2],2.05),r=.26)
        hoist(L,(.36,B[2]-.02,ZE+.20),.5,.75)
        for s in(-1,1):
            x=s*B[1]
            for k,z in enumerate((2.02,2.80)):
                y0,y1=-.75,1.05
                for y in(y0,y1):
                    if L.lod<3 and not L.gone((x,y,z)): L.tube('iron',[(x,y,z),(x+s*.30,y,z+.02)],.014,5,key='wpeg')
                laundry(L,(x+s*.29,y0,z),(x+s*.29,y1,z),5,.34,seed=k*3+s)
        if L.lod<2: L.tube('copper',[(B[1]+.05,B[3]-.12,ZE-.05),(B[1]+.05,B[3]-.12,.15)],.035,7,key='downpipe') if K=='final' else None
        crate(L,(1.28,.95,.11),.3,.2); barrel(L,(-1.27,1.1,.11)); barrel(L,(-1.29,.78,.11),.11,.3)
    if K=='damaged': rubble(L,(1.15,-1.0,.05),.75,.55,70,1); rubble(L,(-1.3,.75,.05),.42,.25,26,2); rubble(L,(.4,.1,2.1),.6,.3,24,3,beams=3)
    if K=='s2': frame_posts(L,B,1.3,ZE)
    if site:
        if K!='s1': scaffold(L,B,(1.25,2.2) if K=='s2' else (1.25,2.2,2.95)); ladder(L,(.72,-1.42,.1),(.72,-1.26,1.35))
        desk(L,(-1.15,-1.25,.11),.15) if K=='s1' else None
        for i,(x,y,a) in enumerate(((1.28,-.5,.1),(1.28,.0,.05),(-1.28,.7,1.6)) if K=='s1' else ((1.2,-1.32,.05),)): pile(L,'brick',(x,y,.11),(2,3,4) if K=='s1' else (2,1,3),a=a,seed=i)
        if K=='s1': coffin(L,(-1.28,-.2,.11)); coffin(L,(-1.28,-.2,.345),.08); crate(L,(1.26,.62,.11),.34,.2); crate(L,(1.28,1.05,.11),.28,-.2); planks(L,(.1,.2,.12),1.2,6,.3); planks(L,(.2,-1.28,.11),.9,5,.05); [pole(L,(sx*1.34,sy*1.34 if sy>0 else -1.24,.1),.95) for sx in(-1,1) for sy in(-1,1)]
SEEDS=[(x,y,z) for z in(.7,2.3) for x,y in((-1.1,-1),(1.1,-1),(1.1,1.2),(-1.1,1.2))]+[(0,-1,3.8),(.7,.5,3.7),(-.7,.6,3.7)]
if __name__=='__main__': build('tenement',draw,seeds=SEEDS,foot=(3,3),name='Tenement')
