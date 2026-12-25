"""Staging: men, riders and beasts in one scene (killer at the origin facing +Z,
victim `reach` in front facing back), weapons that go where they are told, falls."""
from kk import *
from tips import tip
LIB=os.environ.get('KK_LIBRARY',os.path.expanduser('~/shared/grubcraft/fight-library'))+'/'
EM=['ember-men-moves-2','ember-men-victims-2','ember-men-victims-3','ember-men-victims-4','ember-men-victims-5','oni-kanabo-1','ember-men-katana-3','ember-men-reactions-1']
def shiftpt(W,k,p): return (W[k]@np.append(p,1))[:3]
def ik2(r, pose, a, b, end, target, pole=None, soft=.998):
    """Two-bone IK; end = (joint or None for b, local point)."""
    ej, el = end; W=r.fk(pose); ia,ib,ie=r.ix[a],r.ix[b],r.ix[ej or b]
    A,B,C=W[ia,:3,3],W[ib,:3,3],shiftpt(W,ie,el); t=np.asarray(target,float)
    l1=np.linalg.norm(B-A); l2=np.linalg.norm(C-B); d=t-A; D=np.clip(np.linalg.norm(d),abs(l1-l2)*1.02+1e-4,(l1+l2)*soft); u=d/np.linalg.norm(d)
    bend=(np.asarray(pole,float)-A) if pole is not None else (B-A); side=bend-(bend@u)*u
    if np.linalg.norm(side)<1e-3: side=np.cross(u,[1,0,0])
    side/=np.linalg.norm(side); x=(l1*l1-l2*l2+D*D)/(2*D); h=np.sqrt(max(0,l1*l1-x*x)); B2=A+u*x+side*h
    r.turn(pose,a,between(B-A,B2-A),W); W=r.fk(pose); B3=W[ib,:3,3]; C3=shiftpt(W,ie,el)
    r.turn(pose,b,between(C3-B3,A+u*D-B3),W); return pose
def rigid(r, pose, q=(0,0,0,1), pivot=(0,0,0), move=(0,0,0)):
    """Move the whole skeleton: turn by q about pivot, then move."""
    q=np.asarray(q,float); R=qmat(q); pv=np.asarray(pivot,float)
    tops=[i for i in range(len(r.names)) if r.par[i]>=0 and r.par[r.par[i]]<0 and r.names[i] in r.jnames]
    W=r.fk(pose)
    for i in tops:
        P=W[r.par[i]]; p=R@(W[i,:3,3]-pv)+pv+move; Q=qmul(q,matq(W[i,:3,:3]))
        pose[0][i]=np.linalg.solve(P,np.append(p,1))[:3]; pose[1][i]=qnorm(qmul(qinv(matq(P[:3,:3])),Q))
    return pose
def turns(r,pose,joints,deg,axis):
    for j,k in joints.items(): r.turn(pose,j,aa(axis,deg*k))
    return pose
SP={'Abdomen':.35,'Torso':.35,'Chest':.3}
class Actor(Rig):
    def __init__(s, slug, idle=None, weapon=None, hands=None, path=None):
        super().__init__(slug,path); s.idle_name=idle or next((a for a in s.anims if 'Idle' in a),None)
        s.idle=s.sample(s.idle_name,0) if s.idle_name else copy(s.rest)
        s.rider='H_Head' in s.ix; s.man='Foot.L' in s.ix and not s.rider
        W=s.fk(s.idle); s.ankle={}
        if 'LowerLeg.L' in s.ix:
            for d in 'LR': s.ankle[d]=np.linalg.solve(W[s.ix['LowerLeg.'+d]],np.append(W[s.ix['Foot.'+d],:3,3],1))[:3]
        s.weapon=weapon
        if weapon:
            t=tip(s,weapon,0); s.tipl,s.buttl=t; s.dirl=(s.tipl-s.buttl)/np.linalg.norm(s.tipl-s.buttl)
            s.rel={h:np.linalg.solve(W[s.ix[weapon]],W[s.ix['Wrist.'+h]]) for h in (hands or 'R')}
    def arm(s,pose,side,pos,q=None,pole=None):
        w='Wrist.'+side
        ik2(s,pose,'UpperArm.'+side,'LowerArm.'+side,(w,[0,0,0]),pos,pole)
        if q is not None: s.place(pose,w,None,q)
        return pose
    def legs(s,pose,poles=True):
        for _ in range(5): # hips come down when a stride is longer than the legs
            W=s.fk(pose); low=0
            for d in 'LR':
                u,k=(W[s.ix[j+d],:3,3] for j in ('UpperLeg.','LowerLeg.')); a=shiftpt(W,s.ix['LowerLeg.'+d],s.ankle[d]); L=(np.linalg.norm(k-u)+np.linalg.norm(a-k))*.985; r=u-W[s.ix['Foot.'+d],:3,3]; h=np.hypot(r[0],r[2])
                low=max(low,r[1]-np.sqrt(max(L*L-h*h,.04)))
            if low<.003: break
            s.shift(pose,'Body',(0,-low,0))
        for d in 'LR':
            W=s.fk(pose); f=W[s.ix['Foot.'+d],:3,3]; k=W[s.ix['LowerLeg.'+d],:3,3]
            ik2(s,pose,'UpperLeg.'+d,'LowerLeg.'+d,(None,s.ankle[d]),f,None)
        return pose
    def wield(s,pose,at,direction,roll=0,where='tip',grips=None):
        """Weapon's tip (or its joint, where='hold') at `at`, pointing along direction."""
        W=s.fk(pose); k=s.ix[s.weapon]; Q=matq(W[k,:3,:3]); d=np.asarray(direction,float); d=d/np.linalg.norm(d)
        Q=qmul(between(qmat(Q)@s.dirl,d),Q); Q=qmul(aa(d,roll),Q) if roll else Q
        R=qmat(Q); pos=np.asarray(at,float)-(R@s.tipl if where=='tip' else 0); M=np.eye(4); M[:3,:3]=R; M[:3,3]=pos
        if not s.weapon.startswith('Wrist'): s.place(pose,s.weapon,pos,Q)
        for h,rel in s.rel.items():
            if grips and h not in grips: continue
            G=M@rel; s.arm(pose,h,G[:3,3],matq(G[:3,:3]))
        for _ in range(6): # a grip out of reach: the weapon comes to the hands, never leaves them
            W=s.fk(pose); hs=[h for h in s.rel if not grips or h in grips]
            gap=np.mean([W[s.ix['Wrist.'+h],:3,3]-(M@s.rel[h])[:3,3] for h in hs],0)
            if np.linalg.norm(gap)<.004: break
            M[:3,3]+=gap*1.1
            for h in hs: G=M@s.rel[h]; s.arm(pose,h,G[:3,3],matq(G[:3,:3]))
        pos=M[:3,3]
        if not s.weapon.startswith('Wrist'): s.place(pose,s.weapon,pos,Q)
        return pose
    def tip_at(s,pose): W=s.fk(pose); return shiftpt(W,s.ix[s.weapon],s.tipl)
    def lean(s,pose,fwd=0,side=0,twist=0,j=SP):
        if twist: turns(s,pose,j,twist,[0,1,0])
        if fwd: turns(s,pose,j,fwd,[1,0,0])
        if side: turns(s,pose,j,side,[0,0,1])
        return pose
class Man(Actor):
    """The victims' man: the Ember men's 62-joint rig, with every clip of the library."""
    def __init__(s, fixed=True):
        super().__init__('katana-samurai','Idle_Sword'); s.lib={}
        for f in EM:
            p=LIB+'ember-men/'+f+('-fixed' if fixed else '')+'.glb'; r=Rig('katana-samurai',p)
            r.map=[(i,s.ix[n]) for n,i in r.ix.items() if n in s.jnames]
            for a in r.anims: s.lib[a]=r
    def src(s,clip,t):
        r=s.lib[clip]; p=r.sample(clip,max(0,t)); q=copy(s.rest)
        a=[x for x,_ in r.map]; b=[y for _,y in r.map]
        for c in range(3): q[c][b]=p[c][a]
        return q
    def body(s,pose,lod=2):
        """Vertices without the hands' and what they hold."""
        V,F,J,W,ib=s.mesh(lod); h=[s.ix[n] for n in s.ix if n.startswith(('Wrist','Index','Middle','Ring','Pinky','Thumb'))]
        m=(W*np.isin(J,h)).sum(1)<.3; return s.verts(pose,lod)[m]
    def ground(s,pose,down=False,air=0):
        """Lift him out of the floor (and set him down on it)."""
        y=s.body(pose)[:,1].min()-air
        if y<0 or down: rigid(s,pose,move=(0,-y,0))
        return pose
def step(r,p,f,a,b,rate=1.0,clip=None,ease=4,sync=True):
    """Legs walk (rate below 0: backwards) from frame a to b."""
    if not a<f<b: return p
    clip=clip or next(c for c in r.anims if c.endswith('Walk') or c=='Walk'); w=float(min(1,(f-a)/ease,(b-f)/ease)); L=r.len(clip)
    q=r.sample(clip,((f-a)/30*rate)%L); keep=[i for n,i in r.ix.items() if n in LEGS or n.startswith(('H_Back','H_Front','H_IK','H_FF','H_HU','H_HL','H_HC','H_HH','H_FU','H_FL','H_FC','H_FH'))]
    if r.rider: keep=[i for i in keep if r.names[i] not in ('H_Back',) and r.names[i] not in LEGS]
    return mix(p,q,w,keep)
LEGS=('UpperLeg.L','UpperLeg.R','LowerLeg.L','LowerLeg.R','Foot.L','Foot.R')
def unit(v): v=np.asarray(v,float); return v/np.linalg.norm(v)
def swing(k,p,f,keys,w,ease=smooth,where='tip',grips=None):
    """Weapon along keys [(frame, tip, direction[, ease])] in the killer's own space, blended by w."""
    w=float(w)
    if w<=0: return p
    at=curve([(a[0],a[1])+tuple(a[3:4]) for a in keys],f,ease)
    d=keys[0][2]
    for a,b in zip(keys,keys[1:]):
        if a[0]<=f: 
            e=(b[3] if len(b)>3 else ease)(min(1,(f-a[0])/(b[0]-a[0]))); q=between(unit(a[2]),unit(b[2])); d=qmat(slerp(np.array([0,0,0,1.]),q,float(e)))@unit(a[2])
    q=k.wield(copy(p),at,d,where=where,grips=grips); return mix(p,q,w)
def drop(f,f0,h,v=0,g=11.0):
    """Height f-f0 frames after letting go at height h with upward speed v."""
    t=(f-f0)/30; return max(0,h+v*t-.5*g*t*t)
def hooves(r,p):
    """A horse's hooves are bones apart from its legs: keep each at the end of its own."""
    if 'H_IKBackLeg.L' not in r.ix: return p
    if not hasattr(r,'hoof'):
        W=r.fk(r.idle); r.hoof={b:(a,np.linalg.solve(W[r.ix[a]],np.append(W[r.ix[b],:3,3],1))[:3]) for d in 'LR' for a,b in (('H_BackLowerLeg.'+d,'H_IKBackLeg.'+d),('H_FrontLowerLeg.'+d,'H_IKFrontLeg.'+d))}
    W=r.fk(p); at={b:shiftpt(W,r.ix[a],l) for b,(a,l) in r.hoof.items()}
    for b,x in at.items(): r.place(p,b,x)
    return p
class Kill:
    def __init__(s,name,killer,victim,n,contact,reach,size=1.0,K=None,V=None):
        s.name,s.k,s.v,s.n,s.c,s.reach,s.size,s.K,s.V=name,killer,victim,n,contact,reach,size,K,V
    def fill(s):
        s.kp=[hooves(s.k,s.K(f)) for f in range(s.n+1)]; s.vp=[hooves(s.v,s.V(f)) for f in range(s.n+1)]; return s
    def vs(s,p): """victim space to scene (killer units, floor at 0)"""; p=(np.asarray(p)-[0,s.v.floor(),0])*s.size; return p*[-1,1,-1]+[0,0,s.reach]
    def ks(s,p): return np.asarray(p)-[0,s.k.floor(),0]
    def sv(s,p): return ((np.asarray(p)-[0,0,s.reach])*[-1,1,-1])/s.size+[0,s.v.floor(),0]
    def sk(s,p): return np.asarray(p)+[0,s.k.floor(),0]
    def frame(s,f,cam='q',size=(330,250),zoom=1.0,lod=2):
        kv=s.ks(s.k.verts(s.kp[f],lod)); vv=s.vs(s.v.verts(s.vp[f],lod))
        im=draw([(kv,s.k.mesh(lod)[1],(210,150,80)),(vv,s.v.mesh(lod)[1],(80,80,215))],cam,size,62*zoom,(0,1.1,s.reach*.6))
        return label(im,f'{s.name} f{f}'+(' HIT' if f==s.c else ''))
    def sheet(s,cams=('side','q2'),n=12,zoom=1.0,path=None):
        fs=sorted(set(np.linspace(0,s.n,n).round().astype(int))-{0}|{0,s.c}); fs=fs[:n+1]
        ims=[]
        for c in cams: ims+=[s.frame(f,c,zoom=zoom) for f in fs]
        sheet(ims,path or f'out_{s.name}.png',len(fs))
    def report(s):
        from scipy.spatial import cKDTree
        fl=min(s.ks(s.k.verts(p))[:,1].min() for p in s.kp); vf=min(s.vs(s.v.verts(p))[:,1].min() for p in s.vp)
        e=max(np.abs(s.kp[0][1]-s.k.idle[1]).max(),np.abs(s.kp[-1][1]-s.k.idle[1]).max())
        out=f'{s.name}: {s.n/30:.2f}s hit {s.c/30:.3f} reach {s.reach} size {s.size}; low killer {fl:.2f} victim {vf:.2f}; ends-idle {e:.3f}'
        # quickest joint turn, to find pops
        for w,ps in (('killer',s.kp),('victim',s.vp)):
            R=np.stack([p[1] for p in ps]); T=np.stack([p[0] for p in ps]); d=np.degrees(2*np.arccos(np.clip(np.abs((R[1:]*R[:-1]).sum(-1)),0,1)))
            r=s.k if w=='killer' else s.v; f,j=np.unravel_index(d.argmax(),d.shape); out+=f'; {w} max {d.max():.0f}deg/f {r.names[j]}@{f}'
            m=np.linalg.norm(T[1:]-T[:-1],axis=-1); f,j=np.unravel_index(m.argmax(),m.shape); out+=f' {m.max():.2f}m {r.names[j]}@{f}'
        print(out)
