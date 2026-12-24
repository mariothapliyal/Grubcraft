"""Ten trees, grown from code on one shared 4K sheet. A tree is a trunk, limbs that reach for leaf masses,
and cards of scanned leaves over each mass. All four levels come from the same skeleton.
python trees.py OUT [name ...]"""
import sys,os,json,math,numpy as np
from glb import Mesh,write,U
from tree_atlas import CELLS,BARKS,N
ORDER=['oak-a','oak-b','birch','alder','willow','pine-a','pine-b','thicket-fir','crag-pine','snag']
def imp_cell(name,view):   # 512 cells, 8 a row, lower half of the sheet
    i=ORDER.index(name)*3+view; return (i%8)*512,2048+(i//8)*512
def rot(a,ax):
    ax=U(np.asarray(ax,float));K=np.array([[0,-ax[2],ax[1]],[ax[2],0,-ax[0]],[-ax[1],ax[0],0]]);return np.eye(3)+math.sin(a)*K+(1-math.cos(a))*K@K
def bez(a,b,c,d,n): t=np.linspace(0,1,n)[:,None]; return (1-t)**3*a+3*(1-t)**2*t*b+3*(1-t)*t*t*c+t**3*d

class Tree:
    def __init__(s,name,H,bark,seed): s.name,s.H,s.bark=name,H,bark; s.r=np.random.default_rng(seed); s.tubes=[]; s.cards=[]; s.cc=np.array([0,0,H*.65]); s.cr=np.array([1.3,1.3,H*.35])
    # ---- wood
    def tube(s,P,R,level,flare=0,lobes=5,cap=None): s.tubes.append(dict(P=np.asarray(P,float),R=np.asarray(R,float),level=level,flare=flare,lobes=lobes,cap=cap,off=s.r.random(),ph=s.r.uniform(0,6)))
    def emit_tube(s,m,T,sides,rings):
        P,R=T['P'],T['R']; q=np.linspace(0,len(P)-1,rings); 
        if T['flare']: q=(np.linspace(0,1,rings)**1.7)*(len(P)-1)
        I=lambda A:np.stack([np.interp(q,np.arange(len(A)),A[:,i]) for i in range(A.shape[1])],1); p=I(P); r=I(R[:,None])[:,0]
        d=U(np.gradient(p,axis=0)); ref=np.array([1.,0,0]) if abs(d[0][0])<.9 else np.array([0,1.,0]); L=np.concatenate([[0],np.cumsum(np.linalg.norm(np.diff(p,axis=0),axis=1))])
        x0,w=BARKS[s.bark]; th=np.linspace(0,2*np.pi,sides+1); V=[];Nn=[];T2=[];S=[];A=[]
        big=T['level']==0; frac=1 if big else min(1,max(.2,2*np.pi*r[0]/1.2*512/w))
        for i in range(rings):
            x=U(ref-d[i]*(ref@d[i])); y=np.cross(d[i],x); fl=T['flare']*math.exp(-max(p[i][2],-.05)/.16) if T['flare'] else 0
            lob=1+fl*(.55+.6*np.maximum(0,np.cos(th*T['lobes']/2+T['ph']))**1.0*(1 if T['flare'] else 0)) if fl>.01 else 1
            if big and sides>7: lob=lob*(1+.05*np.sin(3*th+L[i]*2+T['ph']))
            lob=np.broadcast_to(lob,th.shape).copy(); lob[-1]=lob[0]
            ring=np.cos(th)[:,None]*x+np.sin(th)[:,None]*y; V.append(p[i]+ring*(r[i]*lob)[:,None]); Nn.append(ring+d[i]*.0)
            u=np.linspace(0,1,sides+1); u=u if big else np.abs(((u*2+1)%2)-1)*frac
            vv=(p[i][2]+.3)/5.6 if big and T['flare'] else (T['off']*(1-min(.95,L[-1]/5.6))+L[i]/5.6)
            T2.append(np.stack([(x0+2+u*(w-4))/N,np.full(sides+1,1-(1-min(.998,max(.002,1-vv))*1)*0) if 0 else np.full(sides+1,min(.998,max(.002,1-vv))*.5)],1))
            z=p[i][2]; S.append(np.full(sides+1,s.sway(p[i])*(.5 if big else .7))); A.append(np.full(sides+1,s.ao(p[i],wood=True)*(.6 if z<.05 else 1)))
        k=sides+1; f=[]
        for i in range(rings-1):
            for j in range(sides): a=i*k+j; f+=[(a,a+1,a+k+1),(a,a+k+1,a+k)]
        V=np.concatenate(V)
        # smooth normals from the shape itself
        G=V.reshape(rings,k,3); du=np.roll(G[:,:-1],-1,1)-np.roll(G[:,:-1],1,1); du=np.concatenate([du,du[:,:1]],1); dv=np.gradient(G,axis=0); nn=U(np.cross(du,dv)+np.stack(Nn)*1e-6)
        m.add(V,nn.reshape(-1,3),np.concatenate(T2),np.concatenate(A),np.concatenate(S),f)
        if T['cap'] and sides>3:  # sawn or snapped end
            e=G[-1][:-1]; c=e.mean(0)+(d[-1]*r[-1]*(.5 if T['cap']=='snap' else 0)); x1,w1=BARKS['dead' if s.bark=='dead' else 'wood']; a=th[:-1]
            if T['cap']=='snap': uv=[((x1+128)/N,600/N)]+[((x1+8+240*((j*.37)%1))/N,(400+60*(j%2))/N) for j in range(sides)]
            else: uv=[((x1+131)/N,124/N)]+[((x1+128+118*math.cos(q))/N,(128+118*math.sin(q))/N) for q in a]
            m.add(np.vstack([c,e]),d[-1],uv,.95,s.sway(c)*.5,[(0,j+1,(j+1)%sides+1) for j in range(sides)])
    # ---- shading helpers
    def sway(s,p): return float(np.clip(p[2]/s.H,0,1)**1.6*.75)
    def ao(s,p,wood=False):
        q=(np.asarray(p)-s.cc)/s.cr; rad=np.linalg.norm(q); up=np.clip(q[2]*.5+.5,0,1)
        if wood and p[2]<s.cc[2]-s.cr[2]*.8: return 1.
        return float(np.clip(.30+.62*np.clip(rad,0,1.05)**1.6+.16*(up-.5),.25,1))
    # ---- leaves
    def card(s,p,d,n,size,cell,centre,droop=.25,aspect=1.,rank=None): s.cards.append(dict(p=np.asarray(p,float),d=U(np.asarray(d,float)),n=U(np.asarray(n,float)),size=size,cell=cell,c=np.asarray(centre,float),droop=droop,aspect=aspect,rank=s.r.random() if rank is None else rank))
    def emit_card(s,m,C,k,nl,nw,fold=.0):
        cx,cy,cw,ch=CELLS[C['cell']]; L=C['size']*k; W=L*cw/ch*C['aspect']; d=C['d']; n=U(C['n']-d*(C['n']@d)); x=np.cross(d,n)
        V=[];UV=[];Nn=[];S=[];A=[]
        long=ch>cw
        for i in range(nl+1):
            t=i/nl; b=-C['droop']*L*t*t
            if long: c=C['p']+d*L*.30*math.sin(min(1,t*1.6)*1.57)+np.array([0,0,-1.])*L*max(0,t-.06)*.98
            else: c=C['p']+d*L*t+np.array([0,0,b])
            for j in range(nw+1):
                u=j/nw; q=u-.5; off=-abs(q)*2*fold*W*(.6+.4*t); p=c+x*q*W+n*off
                V.append(p); UV.append(((2048+cx*512+3+u*(cw*512-6))/N,(cy*512+ch*512-3-t*(ch*512-6))/N))
                Nn.append(U(U(p-C['c'])*.65+U((p-s.cc)/s.cr)*.5+n*.25+np.array([0,0,.25]))); S.append(min(1,s.sway(p)+.25*t)); A.append(s.ao(p)*(.72+.28*min(1,t*1.6)))
        w=nw+1; f=[]
        for i in range(nl):
            for j in range(nw): a=i*w+j; f+=[(a,a+1,a+w+1),(a,a+w+1,a+w)]
        m.add(V,np.array(Nn),UV,np.array(A),np.array(S),f)
    # ---- growing
    def trunk(s,pts,r0,r1,flare=.9,cap=None,n=26,p=.8,lobes=5):
        pts=np.asarray(pts,float); t=np.linspace(0,1,n); k=np.linspace(0,1,len(pts)); from scipy.interpolate import CubicSpline
        s.tr=CubicSpline(k,pts)(t); s.trr=r0+(r1-r0)*t**p; s.tube(s.tr,s.trr,0,flare,lobes,cap)
    def limb_to(s,c,h,r0,lift=.45,level=1,frm=None):
        i=min(len(s.tr)-2,int(np.searchsorted(s.tr[:,2],h))); a=s.tr[i]; ra=s.trr[i]*.72; r=min(r0,ra); L=np.linalg.norm(c-a); out=U((c-a)*[1,1,.15]); wob=s.r.normal(0,.05*L,3)
        P=bez(a,a+out*L*.35+np.array([0,0,L*lift*.1])+wob,c-np.array([0,0,L*lift*.55])+wob*.6,c,10); s.tube(P,np.linspace(r,r*.35,10),level); return P,r
    def mass(s,c,rad,cells,ncards,size,limb=None,r0=.05,subs=5,up=.25,droop=.25,shell=.72,under=.25,aspect=1.):
        """One leaf mass: a limb to it, a few forks inside, cards over its skin pointing out."""
        c=np.asarray(c,float); rad=np.asarray(rad,float); 
        if limb is not None: P,r=s.limb_to(c-np.array([0,0,rad[2]*.25]),limb,r0)
        else: P,r=[c-rad*[0,0,.6]],r0*.6
        ga=2.39996; off=s.r.uniform(0,6.28)
        for i in range(subs):
            a=off+i*ga; z=s.r.uniform(-.25,.7); e=c+rad*np.array([math.cos(a)*math.sqrt(1-z*z),math.sin(a)*math.sqrt(1-z*z),z])*.72; b=P[-1] if i%2 else P[max(0,len(P)-4)]; L=np.linalg.norm(e-b)
            s.tube(bez(b,b+(P[-1]-P[max(0,len(P)-3)])*.6,e-np.array([0,0,L*.15]),e,6),np.linspace(r*.42,r*.12+.003,6),2)
        for i in range(ncards):
            z=1-(2-under*2)*(i+.5)/ncards*1.0; z=max(-1,z); a=off+i*ga; q=np.array([math.cos(a)*math.sqrt(max(0,1-z*z)),math.sin(a)*math.sqrt(max(0,1-z*z)),z]); q=U(q+s.r.normal(0,.16,3))
            d=U(q+np.array([0,0,up])+s.r.normal(0,.28,3)); n=U(np.cross(np.cross(d,[0,0,1.]+s.r.normal(0,.5,3)),d)+q*.5)
            if i%5<3:   # most cards lie on the skin like shingles, the rest stick out and break the outline
                t_=np.cross(q,s.r.normal(0,1,3)); d=U(U(t_)*.9+q*.45+np.array([0,0,up*.6])); n=U(q+s.r.normal(0,.25,3))
            sz=size*s.r.uniform(.85,1.2); p=c+rad*q*shell-d*sz*.45
            s.card(p,d,n,sz,cells[int(s.r.integers(len(cells)))],c-rad*[0,0,.3],droop,aspect,rank=0 if i<3 else ((i*.618)%1))
    def whorls(s,z0,z1,n,per,len0,len1,cells,pitch0,pitch1,droop=.25,jit=.12,curve_=1.,aspect=1.05,gap=0,inner=True):
        for i in range(n):
            t=i/(n-1); z=z0+(z1-z0)*t; L=len0+(len1-len0)*t**curve_; k=max(3,int(round(per*(1-.3*t)))); j0=int(np.searchsorted(s.tr[:,2],z)); c=s.tr[min(j0,len(s.tr)-1)]
            for j in range(k):
                if s.r.random()<gap: continue
                a=i*2.4+j*2*np.pi/k+s.r.normal(0,jit); pi=pitch0+(pitch1-pitch0)*t+s.r.normal(0,.06); h=np.array([math.cos(a),math.sin(a),0]); d=h*math.cos(pi)+np.array([0,0,math.sin(pi)]); n_=np.array([0,0,1.])*math.cos(pi)-h*math.sin(pi)
                l=L*s.r.uniform(.82,1.12); b=c+np.array([0,0,s.r.normal(0,.05)]); s.card(b+h*.02,d,n_+s.r.normal(0,.12,3),l,cells[int(s.r.integers(len(cells)))],c+np.array([0,0,-.2]),droop,aspect,rank=((j*.618+i*.31)%1))
                if inner and l>.55:
                    s.tube([b,b+d*l*.4-np.array([0,0,droop*l*.16]),b+d*l*.75-np.array([0,0,droop*l*.56])],[.012+.018*l,.01+.008*l,.004],2)
    # ---- levels
    def build(s,lod):
        m=Mesh()
        if lod==3: return s.pictures()
        for T in s.tubes:
            l=T['level']
            if lod==0: sd,rg=((16 if T['flare'] else 10),18) if l==0 else ((7,7) if l==1 else (4,4))
            elif lod==1:
                if l==2: continue
                sd,rg=(8,8) if l==0 else (4,4)
            else:
                if l==2 or (l==1 and T['R'][0]<s.big): continue
                sd,rg=(5,4) if l==0 else (3,2)
            s.emit_tube(m,T,sd,rg)
        keep,k=s.lods[lod]
        for C in s.cards:
            if C['rank']>=keep: continue
            lg=C['cell'].startswith('will'); whole=C['cell'].startswith('fir') or C['aspect']>1.04
            if lod==0: s.emit_card(m,C,k,4 if lg else 2,2 if (whole or s.fold) else 1,.16 if whole else .1)
            elif lod==1: s.emit_card(m,C,k,3 if lg else 2,1 if not whole else 1)
            else: s.emit_card(m,C,k,2 if lg else 1,1)
        return m
    lods={0:(1.01,1.),1:(.7,1.2),2:(.42,1.5)}; big=9.; fold=False
    def bounds(s):
        v=s.build(0).get()[0]; return v.min(0),v.max(0)
    def frame(s):
        """Square picture frame shared by the camera and the cards: half width of the side views, and of the top view."""
        a,b=s.bounds(); half=max(b[2]/2,abs(a[:2]).max(),abs(b[:2]).max())*1.02; top=max(abs(a[:2]).max(),abs(b[:2]).max())*1.02; return half,top,b[2]
    def pictures(s):
        m=Mesh(); half,top,H=s.frame(); g=2./N
        for view,(x,nr) in enumerate([((1,0,0),(0,-1,0)),((0,1,0),(1,0,0))]):
            X,Y=imp_cell(s.name,view); x=np.array(x,float); mid=H/2; w=top/half*1.0
            V=[x*w*half*a+np.array([0,0,mid+half*b]) for a,b in((-1,-1),(1,-1),(1,1),(-1,1))]; V=np.array(V); bot=(mid-half); 
            y0=max(0.,(0-bot)/(2*half)); y1=min(1.,(min(H,s.cc[2]+s.cr[2]*(s.topz-s.dome*.45) if s.name!='snag' else H)-bot)/(2*half)+.01)
            V[:2,2]=bot+2*half*y0; V[2:,2]=bot+2*half*y1; uu=lambda a:(X+256+a*w*254)/N; vv=lambda t:(Y+511-t*510)/N
            m.add(V,np.array(nr,float)*.45+np.array([0,0,.9]),[(uu(-1),vv(y0)),(uu(1),vv(y0)),(uu(1),vv(y1)),(uu(-1),vv(y1))],[.8,.8,1,1],[0,0,.75,.75],[(0,1,2),(0,2,3)])
        # the view from above, laid over the crown: a cone for conifers, a rounded cap for broad crowns
        X,Y=imp_cell(s.name,2); z0=s.cc[2]+s.cr[2]*s.topz; k,rs=(8,[(1.,s.dome)]) if s.dome>1.2 or s.name=='snag' else (6,[(.62,s.dome*.16),(1.,s.dome*1.25)]); V=[(0,0,z0)];UV=[((X+256)/N,(Y+256)/N)]
        for R,d in rs:
            for j in range(k):
                a,b=math.cos(j*2*math.pi/k)*.98*R,math.sin(j*2*math.pi/k)*.98*R; V.append((a*top,b*top,z0-s.cr[2]*d)); UV.append(((X+256+a*254)/N,(Y+256-b*254)/N))
        F=[(0,j+1,(j+1)%k+1) for j in range(k)]
        if len(rs)>1: F+=[g for j in range(k) for g in((1+j,1+k+j,1+k+(j+1)%k),(1+j,1+k+(j+1)%k,1+(j+1)%k))]
        V=np.array(V); m.add(V,V*[.6,.6,0]+[0,0,1.2],UV,1.,.7,F); return m
    topz=.72; dome=.9

def oak_a():
    t=Tree('oak-a',4.55,'oak',1); t.trunk([(0,0,-.25),(.03,0,.5),(.09,-.03,1.2),(.02,.05,2.0),(.05,.02,3.0)],.23,.09); t.cc=np.array([0,0,3.0]);t.cr=np.array([1.4,1.4,1.5]); O=['oak1','oak2']
    for c,r,h,n in [((0,0,3.85),(.72,.72,.55),2.6,30),((.78,.1,3.2),(.62,.6,.48),1.7,26),((-.72,.35,3.3),(.62,.62,.5),1.8,26),((.1,-.8,3.05),(.62,.58,.48),1.5,26),((-.15,.82,3.0),(.6,.58,.45),1.6,24),((-.72,-.45,2.6),(.52,.52,.4),1.35,20),((.72,-.55,2.5),(.48,.48,.36),1.3,18),((.65,.72,2.55),(.48,.46,.36),1.4,18)]: t.mass(c,r,O,n,.62,h,.085)
    return t
def oak_b():
    t=Tree('oak-b',4.5,'oak',2); t.trunk([(0,0,-.25),(-.05,.02,.5),(-.22,.04,1.1),(-.12,.0,1.8),(.12,-.05,2.6)],.27,.1,flare=1.1,lobes=6); t.cc=np.array([0,0,2.85]);t.cr=np.array([1.45,1.4,1.55]); O=['oak1','oak2']
    for c,r,h,n in [((.25,0,3.85),(.68,.62,.52),2.3,28),((.92,.1,3.15),(.56,.56,.42),1.8,24),((-.55,.3,3.45),(.55,.55,.42),1.9,22),((-1.0,-.1,2.45),(.45,.5,.32),1.1,18),((.35,-.82,2.85),(.56,.5,.4),1.6,22),((.3,.85,2.9),(.52,.5,.38),1.7,20),((-.35,-.75,3.1),(.45,.45,.34),1.6,16)]: t.mass(c,r,O,n,.6,h,.095)
    P,_=t.limb_to(np.array([-.75,-.55,1.75]),.95,.06); t.tubes[-1]['cap']='snap'; t.tubes[-1]['R'][:]=np.linspace(.07,.045,10)
    return t
def birch():
    t=Tree('birch',4.6,'birch',3); t.trunk([(0,0,-.25),(.03,.02,1),(-.04,0,2),(.03,.03,3.1),(.02,0,4.2)],.105,.02,flare=.7,lobes=4,p=1.); t.cc=np.array([0,0,3.1]);t.cr=np.array([1.0,1.0,1.6]); O=['birch1','birch2']; r=t.r
    for i in range(15):
        z=1.75+2.55*i/14; a=i*2.4; R=(.78-.62*(i/14)**1.6)*r.uniform(.8,1.1); c=np.array([math.cos(a)*R,math.sin(a)*R,z]); t.mass(c,(.38,.38,.34),O,10,.52,max(.9,z-.65*R-.2),.03,3,up=-.05,droop=.4)
    return t
def alder():
    t=Tree('alder',4.35,'willow',4); t.trunk([(0,0,-.25),(-.03,.02,1),(.03,-.02,2),(0,.03,3),(.02,0,4.0)],.12,.02,flare=.8,p=1.); t.cc=np.array([0,0,2.7]);t.cr=np.array([.85,.85,1.7]); O=['alder1','alder2']
    for i in range(14):
        z=1.35+2.7*i/13; a=i*2.4+.5; R=.52*math.sin(math.pi*min(1,.28+.72*(i/13)))**.7*t.r.uniform(.85,1.1) if i<13 else 0; c=np.array([math.cos(a)*R,math.sin(a)*R,z]); t.mass(c,(.4,.4,.34),O,12,.48,max(.7,z-.35),.035,3)
    return t
def willow():
    t=Tree('willow',4.0,'willow',5); t.trunk([(0,0,-.25),(.08,0,.5),(.14,.05,1.1),(-.02,.02,1.7),(.0,0,2.5)],.27,.12,flare=1.,lobes=6); t.cc=np.array([0,0,2.4]);t.cr=np.array([1.45,1.45,1.6]); W=['willow1','willow2']; r=t.r
    for i in range(9):
        a=i*2.4; R=.35+.55*(i%3)/2; e=np.array([math.cos(a)*R,math.sin(a)*R,3.45-.45*R+r.uniform(-.1,.1)]); t.limb_to(e,1.4+.1*i,.09)
        for j in range(12):
            b=a+r.uniform(-1.1,1.1); q=np.array([math.cos(b),math.sin(b),0]); p=e+np.array([r.normal(0,.22),r.normal(0,.22),r.uniform(-.1,.28)]); t.card(p,q+[0,0,.5],np.cross(np.cross(q,[0,0,1.]),q)+q*1.2,r.uniform(1.4,2.35)*(1.05-.2*(j%3)/2),W[j%2],e-[0,0,1.],0,1.15,rank=(i*12+j)*.618%1)
    for i in range(26):
        a=i*2.4; R=.75*math.sqrt(i/26); p=np.array([math.cos(a)*R,math.sin(a)*R,3.62-.3*R*R]); q=np.array([math.cos(a),math.sin(a),.25]); t.card(p-q*.2,q,[0,0,1],1.15,'willow1' if i%2 else 'willow2',[0,0,2.4],0,1.2,rank=0 if i<9 else .5)
    t.lods={0:(1.01,1.),1:(.7,1.12),2:(.36,1.35)}; t.topz=.62; t.dome=.75; return t
def pine_a():
    t=Tree('pine-a',5.6,'oak',6); t.trunk([(0,0,-.25),(.02,0,1.5),(-.03,.02,3),(.01,0,5.3)],.15,.015,flare=.7,p=1.); t.cc=np.array([0,0,3.0]);t.cr=np.array([1.3,1.3,2.5])
    t.whorls(1.25,5.25,15,8,1.28,.34,['pine1','pine2','pinepad'],-.12,.75,.22,curve_=.95,aspect=1.12); t.card((0,0,4.95),(0,.05,1),(0,-1,0),.68,'pine1',(0,0,4.4),0); t.card((0,0,4.95),(0,.05,1),(1,0,0),.68,'pine2',(0,0,4.4),0)
    for i in range(6): a=i*2.4; z=.65+.12*i; t.tube([(0,0,z),(math.cos(a)*.18,math.sin(a)*.18,z+.03),(math.cos(a)*.34,math.sin(a)*.34,z-.02)],[.02,.014,.006],2)
    t.lods={0:(1.01,1.),1:(.8,1.1),2:(.42,1.35)}; t.topz=.95; t.dome=1.6; return t
def pine_b():
    t=Tree('pine-b',6.1,'pine',7); t.trunk([(0,0,-.25),(.05,0,1.5),(-.06,.04,3),(.08,0,4.6),(.05,.0,5.7)],.16,.03,flare=.7,p=1.); t.cc=np.array([0,0,4.4]);t.cr=np.array([1.25,1.25,1.7])
    for c,r,h,n in [((.05,0,5.55),(.55,.55,.34),5.0,20),((.7,.1,4.9),(.52,.5,.26),4.2,17),((-.65,.3,5.0),(.52,.5,.26),4.3,17),((.05,-.75,4.55),(.52,.5,.26),3.9,17),((-.1,.8,4.35),(.5,.5,.25),3.8,16),((-.75,-.35,3.95),(.48,.46,.22),3.4,14),((.8,-.35,3.6),(.44,.44,.2),3.1,13),((.35,.65,3.35),(.38,.36,.18),3.0,10),((-.45,.35,2.75),(.32,.32,.15),2.5,8)]: t.mass(c,r,['pinepad','pine2','pine1'],n,.55,h,.05,3,up=.55,droop=.05,under=.42)
    t.topz=.3; return t
def thicket_fir():
    t=Tree('thicket-fir',6.55,'oak',8); t.trunk([(0,0,-.25),(0,0,2),(0,0,4),(0,0,6.3)],.17,.012,flare=.6,p=1.); t.cc=np.array([0,0,2.7]);t.cr=np.array([1.45,1.45,3.6])
    t.whorls(.28,6.0,26,9,1.42,.44,['fir1','fir2'],-.18,.55,.3,curve_=.9,aspect=1.1); t.card((0,0,5.85),(0,.03,1),(0,-1,0),.68,'fir1',(0,0,5),0,.7); t.card((0,0,5.85),(0,.03,1),(1,0,0),.68,'fir2',(0,0,5),0,.7)
    t.lods={0:(1.01,1.),1:(.8,1.1),2:(.4,1.35)}; t.topz=.95; t.dome=1.62; return t
def crag_pine():
    t=Tree('crag-pine',3.6,'pine',9); t.trunk([(0,0,-.25),(.02,0,.35),(.28,.03,1.0),(.3,-.02,1.7),(-.05,.03,2.4),(-.2,0,3.0)],.17,.05,flare=1.3,lobes=7,p=1.); t.cc=np.array([0,0,2.5]);t.cr=np.array([1.35,1.2,1.2])
    for c,r,h,n in [((-.35,0,3.3),(.7,.6,.22),2.8,24),((.6,.2,2.75),(.6,.5,.2),2.0,20),((-.95,.1,2.55),(.42,.45,.17),2.2,14),((.1,-.65,2.55),(.5,.4,.18),2.0,16),((.05,.7,2.45),(.48,.4,.17),1.9,14),((.95,-.1,1.95),(.36,.36,.14),1.5,10)]: t.mass(c,r,['pinepad','pine2'],n,.52,h,.06,3,up=.6,droop=.03,under=.45)
    for i in range(4): a=i*1.7+.4; d=np.array([math.cos(a),math.sin(a),0]); t.tube(bez(np.array([0,0,.14]),d*.25+[0,0,.12],d*.45+[0,0,.02],d*.62-np.array([0,0,.12]),7),np.linspace(.07,.025,7),1); t.tubes[-1]['off']=.03
    P,_=t.limb_to(np.array([.75,.35,1.35]),1.0,.04); t.tubes[-1]['cap']='snap'; return t
def snag():
    t=Tree('snag',3.2,'dead',10); t.trunk([(0,0,-.25),(-.03,.02,.6),(.06,0,1.3),(.0,.05,2.0),(.1,.03,2.55)],.21,.085,flare=1.,cap='snap',lobes=5); t.cc=np.array([0,0,1.6]);t.cr=np.array([4,4,4.]); r=t.r
    for i,(a,h,L,z) in enumerate([(.3,1.5,.95,3.05),(2.5,1.75,.85,2.95),(4.3,1.25,.9,2.2),(1.5,2.0,.6,2.75),(5.4,1.9,.55,2.5),(3.4,.9,.5,1.35)]):
        e=np.array([math.cos(a)*L,math.sin(a)*L,z]); P,q=t.limb_to(e,h,.07,.3); t.tubes[-1]['cap']='snap'
        for j in range(4):
            b=P[4+j]; d=U(P[5+j]-P[4+j]+r.normal(0,.6,3)+[0,0,.3]); l=r.uniform(.2,.42); t.tube(bez(b,b+d*l*.4,b+d*l*.7+r.normal(0,.04,3),b+d*l+[0,0,.06],5),np.linspace(.022,.006,5),2 if j%2 else 1)
            if j%2: t.card(b+d*l*.5,d,U(r.normal(0,1,3)),.5,'dead',P[0],0,rank=j*.2)
    t.lods={0:(1.01,1.),1:(.5,1.2),2:(.3,1.4)}; t.big=.05; t.topz=-.05; t.dome=.3; return t
ALL={'oak-a':oak_a,'oak-b':oak_b,'birch':birch,'alder':alder,'willow':willow,'pine-a':pine_a,'pine-b':pine_b,'thicket-fir':thicket_fir,'crag-pine':crag_pine,'snag':snag}

CUT=.42
def cut(P,R,z):
    i=int(np.searchsorted(P[:,2],z)); k=(z-P[i-1][2])/(P[i][2]-P[i-1][2]); return P[i-1]+(P[i]-P[i-1])*k,R[i-1]+(R[i]-R[i-1])*k,i
def felled(t,lod):
    """The tree on the ground: sawn stump at the origin, trunk and crushed crown lying behind it (away from the front)."""
    m=Mesh(); T=t.tubes[0]; c,r,i=cut(T['P'],T['R'],CUT); th=[(16,9),(8,5),(5,3),(4,2)][lod]
    st=dict(T,P=np.vstack([T['P'][:i],c]),R=np.append(T['R'][:i],r),cap='saw'); st['P'][0,2]=max(st['P'][0,2],-.25); w=Tree(t.name,t.H,t.bark,0); w.cr=np.array([9,9,9.]); w.emit_tube(m,st,*th)
    g=Mesh(); s=t; s.tubes[0]=dict(T,P=np.vstack([T['P'][i:]]),R=T['R'][i:],flare=0,cap=T['cap'])
    if lod==3:
        half,top,H=s.frame(); X,Y=imp_cell(s.name,0); w=top/half; q=lambda z:(Y+511-(z-(H/2-half))/(2*half)*510)/N; h=min(H*1.0,H/2+half)
        for V,nn in(([(-top,.1,.3),(top,.1,.3),(top,h-CUT,.45),(-top,h-CUT,.45)],(0,0,1)),([(.0,.1,-top*.12),(0,.1,top*.7),(0,h-CUT,top*.7),(0,h-CUT,-top*.12)],(.5,0,.9))):
            e=w if nn[0]==0 else w*.7; lo=-w if nn[0]==0 else -w*.12
            m.add(V,nn,[((X+256+lo*254)/N,q(CUT)),((X+256+e*254)/N,q(CUT)),((X+256+e*254)/N,q(h)),((X+256+lo*254)/N,q(h))],.8,.05,[(0,1,2),(0,2,3)])
        s.tubes[0]=T; return m
    l=min(lod,2); old=s.lods; k,sz=old[l]; s.lods={**old,l:(k*(.75 if lod<3 else .5),sz*(1.0 if lod<3 else 1.35))}; g=s.build(l); s.lods=old
    a=np.linspace(0,2*np.pi,9)[:-1]; d=U(T['P'][i+1]-T['P'][i]); x1=BARKS['wood'][0]; b=T['P'][i]+d*.015; k=T['R'][i]*.99   # sawn butt of the trunk
    g.add(np.vstack([b,b+np.stack([np.cos(a),np.sin(a),0*a],1)*k]),-d,[((x1+131)/N,124/N)]+[((x1+128+118*math.cos(q))/N,(128+118*math.sin(q))/N) for q in a],.95,0,[(0,(j+1)%8+1,j+1) for j in range(8)]); s.tubes[0]=T
    v,n,uv,col,f=g.get(); v=v-[c[0],c[1],CUT]; rnd=np.random.default_rng(1)
    # fall towards +y; what would be under the ground is pressed flat on it
    V=np.stack([v[:,0],v[:,2]+.12,-v[:,1]],1); Nn=np.stack([n[:,0],n[:,2],-n[:,1]],1); base=r*1.0; z=V[:,2]+base
    drop=-.0*V[:,1]; z=np.where(z<.35,.35*np.exp((z-.35)/.6)*np.where(z<.35,1,1),z); z=np.where(z<.02,.02,z); V[:,2]=z; V[:,0]*=1+.12*np.clip(.6-z,0,1); Nn[:,2]=np.abs(Nn[:,2])*.7+.3
    col=col.copy(); col[:,1]*=.15; m.add(V,Nn,uv,col[:,0]*np.clip(.55+z*.6,.5,1),col[:,1],f); return m
def cap_low(m,t): pass
def stump(t,lod):
    m=Mesh(); T=t.tubes[0]; c,r,i=cut(T['P'],T['R'],CUT); w=Tree(t.name,t.H,t.bark,0); w.cr=np.array([9,9,9.]); st=dict(T,P=np.vstack([T['P'][:i],c]),R=np.append(T['R'][:i],r),cap='saw'); w.emit_tube(m,st,*[(18,10),(10,6),(6,3),(4,2)][lod])
    k=[18,10,6,4][lod]; e=m.v[0][:k]; m.add(e,[0,0,-1],m.t[0][:k],.45,0,[(0,b+1,b) for b in range(1,k-1)])   # closed foot
    return m
def logs(name,lod):
    """Lying timber on the tree sheet: a fallen trunk, the stacked pile (front to the wall) and the loose heap."""
    m=Mesh(); w=Tree(name,3,'oak',4); w.ao=lambda p,wood=False:float(np.clip(.45+1.0*p[2],.45,1)); w.sway=lambda p:0; r=w.r
    def log(a,b,rad,bark,cap='saw',lv=1,off=.05):
        w.bark=bark; P=np.linspace(a,b,6)+np.pad(r.normal(0,rad*.05,(4,3)),((1,1),(0,0))); sd=[(10,6),(7,3),(5,2),(4,2)][lod]
        for Q,R in((P,np.linspace(rad,rad*.9,6)),): 
            T=dict(P=Q,R=R,level=lv,flare=0,lobes=5,cap=cap,off=off,ph=0); w.emit_tube(m,T,*sd)
            if 1:   # the other sawn end
                T2=dict(T,P=np.array([Q[0]+(Q[1]-Q[0])*.02,Q[0]]),R=np.array([rad,rad]),cap=cap); w.emit_tube(m,T2,sd[0] if lod<3 else 4,2)
    if name=='fallen-log':
        log(np.array([-1.35,.05,.2]),np.array([1.35,-.06,.17]),.235,'oak','snap',0,.02)
        if lod<3:
            for a,b,q in(((-.5,0,.36),(-.72,-.25,.66),.06),((.35,.05,.32),(.62,.36,.52),.055),((.8,-.05,.3),(.95,-.42,.34),.045))[:3 if lod<2 else 1]: log(np.array(a),np.array(b),q,'oak','snap')
    elif name=='log-pile':
        for c,k in enumerate((4,3,2,1)):
            for i in range(k): x=r.uniform(-.05,.05); log(np.array([-.85+x,(i-(k-1)/2)*.235,.115+c*.2]),np.array([.85+x,(i-(k-1)/2)*.235+r.normal(0,.01),.115+c*.2]),.115,('oak','pine','oak')[(i+c)%3])
        if lod<2:
            for x in(-.6,.6):
                for y in(-.5,.5): log(np.array([x,y,-.1]),np.array([x,y*1.04,.68]),.035,'dead')
    else:
        for x,y,z,a,t in((-.1,-.3,.12,.1,0),(.05,.0,.12,-.12,.0),(-.05,.32,.12,.05,0),(.0,-.14,.32,.35,.03),(.1,.18,.32,-.3,-.02),(-.02,.03,.5,.8,.02),(.35,-.55,.12,.5,0),(-.55,.55,.12,-.6,0)):
            d=np.array([math.cos(a),math.sin(a),t])*.62; c=np.array([x,y,z]); log(c-d,c+d,.115,'pine' if x>0 else 'oak')
    return m
def main(out,names):
    facts={}
    for nm in [n for n in(names or ORDER) if n in ALL]:
        t=ALL[nm](); d=f'{out}/{nm}'; os.makedirs(d,exist_ok=True); tr=[write(f'{d}/{nm}_lod{l}.glb',t.build(l),'../_trees/',nm,True) for l in range(4)]
        fe=[write(f'{d}/{nm}_felled_lod{l}.glb',felled(t,l),'../_trees/',nm+'_felled',True) for l in range(4)]
        a,b=t.bounds(); f=dict(name=nm,family='tree',height=round(float(b[2]),2),radius=round(float(np.hypot(*np.abs(np.stack([a,b]))[:,:2].max(0)))/1.2,2),tris=tr,felled_tris=fe,textures='../_trees/',states=['spring','summer','autumn','winter','snow','charred']); json.dump(f,open(d+'/facts.json','w')); print(nm,f['height'],[round(float(q),2) for q in(*a[:2],*b[:2])],tr,fe,flush=True)
    for nm,src in(('stump-broad','oak-a'),('stump-conifer','pine-b')):
        if names and nm not in names: continue
        t=ALL[src](); d=f'{out}/{nm}'; os.makedirs(d,exist_ok=True); tr=[write(f'{d}/{nm}_lod{l}.glb',stump(t,l),'../_trees/',nm,True) for l in range(4)]; json.dump(dict(name=nm,family='prop',tris=tr,textures='../_trees/'),open(d+'/facts.json','w')); print(nm,tr)
    for nm in('fallen-log','log-pile','log-heap'):
        if names and nm not in names: continue
        d=f'{out}/{nm}'; os.makedirs(d,exist_ok=True); tr=[write(f'{d}/{nm}_lod{l}.glb',logs(nm,l),'../_trees/',nm,True) for l in range(4)]; json.dump(dict(name=nm,family='rock',tris=tr,textures='../_trees/'),open(d+'/facts.json','w')); print(nm,tr)
if __name__=='__main__': main(sys.argv[1],sys.argv[2:])
