from stage import *
import riders
def ccd(r,pose,chain,end,target,it=24,stiff=()):
    t=np.asarray(target,float); ej,el=end
    for _ in range(it):
        for j in reversed(chain):
            W=r.fk(pose); e=shiftpt(W,r.ix[ej],el); a=W[r.ix[j],:3,3]
            if np.linalg.norm(e-t)<.004: return pose
            r.turn(pose,j,slerp(np.array([0,0,0,1.]),between(e-a,t-a),.7*dict(stiff).get(j,1)),W)
    return pose
def walk(f,a,b,d):
    """Steps from 0 to d over frames a..b: half a step, a whole one, half a one. Body, right foot, left foot, lifts."""
    t=(b-a)/3; c=lambda *k: float(curve(list(k),f)); L=d*c((a,0),(a+t,.5),(a+2*t,.5),(b,1)); R=d*c((a+t,0),(a+2*t,1)); up=lambda x: c((x,0),(x+t/2,.12),(x+t,0))
    return d*c((a,0),(a+t,.25),(a+2*t,.75),(b,1),lin) if 0 else (L+R)/2,R,L,up(a+t),up(a)+up(a+2*t)
def there(f,a,b,c,e,d):
    x=walk(f,a,b,d); y=walk(f,c,e,-d); return [p+q if i<3 else p+q for i,(p,q) in enumerate(zip(x,y))]
def lunge(k,p,body=(0,0,0),R=(0,0,0),L=(0,0,0),lift=(0,0)):
    k.shift(p,'Body',body); k.shift(p,'Foot.R',np.add(R,(0,lift[0],0))); k.shift(p,'Foot.L',np.add(L,(0,lift[1],0))); return k.legs(p)
def end(k,p,f,N,a=8,b=0):
    e=float(curve([(N-a,0),(N,1)],f)); return mix(p,k.idle,e) if e else p
def usurer():
    k=Actor('the-usurer','Usurer_Idle','Weapon','R'); m=riders.M(); N,C,reach=66,14,1.9
    path=[(0,k.tip_at(k.idle),k.fk(k.idle)[k.ix['Weapon'],:3,:3]@k.dirl),(8,(-.32,1.42,.95),(.1,-.02,1)),(C,(0,1.27,reach+.36),(.1,-.06,1),ease_in),(C+17,(0,1.2,reach+.4),(.1,-.1,1)),(C+22,(-.2,1.35,1.25),(-.05,.15,1)),(C+30,(-.75,.75,1.2),(-.7,-.75,.7)),(C+38,(-.14,1.48,1.32),(.05,.28,1))]
    def K(f):
        p=copy(k.idle); a=float(curve([(0,0),(8,-.28),(C,1,ease_in),(C+17,1),(C+30,0)],f)); up=float(curve([(8,0),(11,.14),(C,0)],f))
        lunge(k,p,(0,-.2*max(a,0),.52*a),(0,0,.62*max(a,0)),lift=(up,0))
        k.lean(p,14*max(a,0),0,float(curve([(0,0),(8,-16),(C,18,ease_in),(C+17,18),(C+28,0)],f)))
        p=swing(k,p,f,path,curve([(0,0),(5,1),(C+30,1),(C+42,0)],f))
        b=float(curve([(C+10,0),(C+16,1,ease_in),(C+21,.9),(C+30,0)],f)) # the buckler shoves him off the blade
        if b:
            q=copy(p); W=k.fk(q); G=np.linalg.solve(W[k.ix['Shield']],W[k.ix['Wrist.L']]); d=np.array([.05,.12,.42]); k.shift(q,'Shield',d); W=k.fk(q); T=W[k.ix['Shield']]@G; k.arm(q,'L',T[:3,3],matq(T[:3,:3])); p=mix(p,q,b)
        return end(k,p,f,N)
    x=Kill('Usurer_Lunge',k,m,N,C,reach,K=K)
    def V(f):
        p=m.src('K_Katana_Thrust_Killed',float(curve([(0,0),(C,.467),(C+4,.62),(C+17,.80),(C+34,1.72),(N,2.0)],f,lin)))
        s=float(curve([(C,0),(C+3,1,ease_out),(C+15,.8),(C+22,0)],f))
        if s:
            m.lean(p,-10*s); W=m.fk(p); c=W[m.ix['Torso'],:3,3]; q=copy(p); m.arm(q,'L',c+[.05,.02,.24],None,c+[.5,-.3,.1]); p=mix(p,q,s)
        z=float(curve([(C+14,0),(C+20,-.22,ease_out)],f)); rigid(m,p,move=(0,0,z)); return m.ground(p)
    x.V=V; return x.fill()
def two(slug,idle,weapon,hands): return Actor(slug,idle,weapon,hands)
def lying(m,p,j='Chest'): return m.p(p,j)
def undertaker():
    k=Actor('the-undertaker','Undertaker_Idle','Weapon','LR'); m=riders.M(); N,C,reach=86,14,1.6
    fall=lambda f: m.ground(m.src('K_Rider_Cut_Killed',float(curve([(0,0),(C,.4),(C+15,1.0),(N,1.8)],f,lin))))
    x=Kill('Undertaker_Dig',k,m,N,C,reach); D=C+27; ch=x.sk(x.vs(lying(m,fall(D),'Torso'))); c=np.array([ch[0],.16,ch[2]]); adv=max(0,c[2]-1.0)
    path=[(0,k.tip_at(k.idle),k.fk(k.idle)[k.ix['Weapon'],:3,:3]@k.dirl),(8,(-1.05,1.85,-.1),(-.7,.6,-.1)),(C,(.02,1.72,reach-.0),(.35,.3,1),ease_in),(C+4,(.85,1.6,1.2),(.9,.2,.6),lin),(C+13,(.35,2.3,1.0),(.2,.9,.5)),(C+20,(0,1.25,c[2]-.02),(0,-1,.42)),(D,c,(0,-1,.34),ease_in),(D+8,c+[0,.0,0],(0,-1,.38)),(D+14,c+[0,.3,-.1],(0,-.8,.75)),(D+24,(.05,1.7,1.3),(.1,.8,1))]
    def K(f):
        p=copy(k.idle); a=float(curve([(C+6,0),(C+19,1),(D+14,1),(D+30,0)],f)); s1=float(curve([(C+6,0),(C+10,.13),(C+13,0)],f)); s2=float(curve([(C+13,0),(C+17,.13),(C+20,0)],f)); dn=float(curve([(C+20,0),(D,1,ease_in),(D+8,1),(D+18,0)],f)); w=float(curve([(5,0),(C,1),(C+6,1),(C+14,0)],f))
        bz,fr,fl_,l1,l2=there(f,C+3,C+21,D+10,D+31,adv)
        lunge(k,p,(0,-.07*w-.2*dn,bz+.34*w),(0,0,fr+.5*w),(0,0,fl_),(l1+float(curve([(6,0),(10,.1),(C,0)],f)),l2))
        k.lean(p,12*w+30*dn+8*a,0,float(curve([(0,0),(8,-34),(C,20,ease_in),(C+4,36),(C+13,0)],f)))
        p=swing(k,p,f,path,curve([(0,0),(6,1),(D+22,1),(D+34,0)],f)); return end(k,p,f,N)
    x.K=K
    def V(f):
        p=fall(f); j=float(curve([(D-1,0),(D+1,1,ease_out),(D+10,.15),(D+14,.4),(D+20,0)],f))
        if j: m.lean(p,24*j); m.turn(p,'UpperLeg.L',aa([1,0,0],-26*j)); m.turn(p,'LowerLeg.L',aa([1,0,0],34*j)); m.turn(p,'UpperLeg.R',aa([1,0,0],-14*j))
        return m.ground(p)
    x.V=V; return x.fill()
def refractor():
    k=Actor('the-refractor','Idle_Sword','Wrist.R','R'); m=riders.M(); N,C,reach=84,15,1.95
    fall=lambda f: m.ground(m.src('K_Kanabo_Sweep_Killed',float(curve([(0,0),(C,.467),(C+15,1.15),(N,1.8)],f,lin))))
    x=Kill('Refractor_Sweep',k,m,N,C,reach); D=C+29; ch=lying(m,fall(D),'Torso'); c=x.sk(x.vs(ch)); c=np.array([c[0],.14,c[2]]); adv=max(0,c[2]-1.35)
    path=[(0,k.tip_at(k.idle),k.fk(k.idle)[k.ix['Wrist.R'],:3,:3]@k.dirl),(8,(-1.3,.55,.35),(-1,-.42,.45)),(C,(.1,.42,reach+.05),(.12,-.36,1),ease_in),(C+4,(1.25,.55,.75),(1,-.35,.6),lin),(C+13,(.6,2.3,.9),(.45,.9,.4)),(C+21,(.0,1.3,c[2]-.05),(0.05,-1,.42)),(D,c,(.05,-1,.42),ease_in),(D+10,c,(.05,-1,.36)),(D+18,(-.3,1.2,1.5),(-.2,-.4,1)),(D+28,(-.28,.1,-.9),(-.1,-1,-1))]
    path[-1]=(D+28,)+path[0][1:]
    def K(f):
        p=copy(k.idle); w=float(curve([(3,0),(C,1),(C+7,1),(C+15,0)],f)); a=float(curve([(C+8,0),(C+21,1),(D+10,1),(D+26,0)],f)); dn=float(curve([(C+21,0),(D,1,ease_in),(D+10,1),(D+20,0)],f))
        bz,fr,fl_,l1,l2=there(f,C+5,C+23,D+9,D+31,adv)
        lunge(k,p,(0,-.24*w-.16*dn,bz+.1*w),(0,0,fr),(0,0,fl_),(l1,l2))
        k.lean(p,24*w+26*dn+6*a,0,float(curve([(0,0),(8,-38),(C,14,ease_in),(C+4,40),(C+13,0)],f)))
        p=swing(k,p,f,path,curve([(0,0),(6,1),(D+20,1),(D+30,0)],f)); return end(k,p,f,N)
    x.K=K
    def V(f):
        p=fall(f); j=float(curve([(D-1,0),(D+1,1,ease_out),(D+14,0)],f))
        if j: m.lean(p,22*j); m.turn(p,'UpperLeg.R',aa([1,0,0],-28*j)); m.turn(p,'LowerLeg.R',aa([1,0,0],36*j))
        return m.ground(p)
    x.V=V; return x.fill()
def magnate():
    k=Actor('the-magnate','Magnate_Idle','Weapon','R'); m=riders.M(); N,C,reach=78,13,1.5; T=C+30
    fall=lambda f: m.src('F_Katana_Death_A',float(curve([(0,0),(C,.05),(C+8,.55),(C+20,1.3),(T,1.36),(T+12,1.75),(N,2.4)],f,lin)))
    x=Kill('Magnate_Cane',k,m,N,C,reach)
    h0=x.sk(x.vs(m.ground(m.src('F_Katana_Idle',0)) and m.p(m.ground(m.src('F_Katana_Idle',0)),'Head'))); h1=x.sk(x.vs(m.p(m.ground(fall(T-3)),'Head')))
    path=[(0,k.tip_at(k.idle),k.fk(k.idle)[k.ix['Weapon'],:3,:3]@k.dirl),(7,(-.75,.55,.25),(-.55,-.8,.1)),(C,h0+[.0,.1,.12],(.25,.55,1),ease_in),(C+5,(.5,2.3,.8),(.45,.9,.3),lin),(C+15,(-.35,1.9,.7),(-.1,.8,.5)),(T-6,h1+[0,.12,-.12],(.1,-.1,1)),(T-1,h1+[0,.12,-.1],(.1,-.1,1)),(T+4,h1+[0,.05,.32],(.1,-.15,1),ease_in),(T+14,(-.3,1.6,.6),(0,.9,.3))]
    def K(f):
        p=copy(k.idle); w=float(curve([(4,0),(C,1),(C+8,0)],f)); a=float(curve([(T-14,0),(T-6,.5),(T,.5),(T+4,1,ease_in),(T+10,.9),(T+22,0)],f)); s=lambda a,b: float(curve([(a,0),((a+b)/2,.1),(b,0)],f))
        lunge(k,p,(0,-.05*w-.08*a,.12*w+.3*a),(0,0,.4*float(curve([(T-14,0),(T-7,1),(T+12,1),(T+20,0)],f))),lift=(s(T-14,T-7)+s(T+12,T+20),0))
        k.lean(p,10*w+16*a,0,float(curve([(0,0),(7,-26),(C,18,ease_in),(C+5,26),(C+16,-6),(T,-4),(T+4,16),(T+18,0)],f)))
        p=swing(k,p,f,path,curve([(0,0),(5,1),(T+10,1),(T+24,0)],f)); return end(k,p,f,N)
    x.K=K
    def V(f):
        p=fall(f)
        j=float(curve([(C-1,0),(C+2,1,ease_out),(C+12,0)],f))
        if j: m.lean(p,-20*j,-10*j,30*j); m.turn(p,'Neck',aa([1,0,0],-35*j))
        g=float(curve([(C+16,0),(C+22,1),(T+1,1),(T+6,0)],f))
        if g: m.turn(p,'Neck',aa([1,0,0],20*g*(1-float(curve([(T-7,0),(T-4,1.6)],f)))))
        return m.ground(p,down=f>C+4)
    x.V=V; return x.fill()
def maestro():
    k=Actor('the-maestro','Idle_Sword','Wrist.R','R'); m=riders.M(); N,C,reach=80,13,1.5; B,U,D=C+9,C+21,C+31
    path=[(0,k.tip_at(k.idle),k.fk(k.idle)[k.ix['Wrist.R'],:3,:3]@k.dirl),(7,(-.75,2.0,.35),(-.6,.75,.3)),(C,(.05,1.42,reach-.12),(.45,-.1,1),ease_in),(C+4,(.7,1.15,.8),(1,-.1,.5),lin),(B,(-.05,1.3,reach-.12),(-.35,.05,1),ease_in),(B+4,(-.8,1.6,.7),(-1,.4,.5),lin),(U,(-.25,2.6,.6),(-.05,1,.12)),(D-4,(-.25,2.65,.55),(-.05,1,.05)),(D,(-.05,.75,1.0),(0,-.7,1),ease_in),(D+12,(-.4,.9,.8),(-.4,-.5,.8)),(D+24,k.tip_at(k.idle),k.fk(k.idle)[k.ix['Wrist.R'],:3,:3]@k.dirl)]
    def K(f):
        p=copy(k.idle); w=float(curve([(4,0),(C,1),(C+4,.6),(B,1),(B+8,0)],f)); up=float(curve([(B+4,0),(U,1),(D-4,1),(D,-.6,ease_in),(D+14,0)],f))
        lunge(k,p,(0,-.05*w-.12*max(0,-up),.16*w),(0,0,.0))
        k.lean(p,8*w-10*up,0,float(curve([(0,0),(7,-26),(C,16,ease_in),(C+4,30),(B,-6,ease_in),(B+4,-30),(U,0)],f)))
        L=float(curve([(4,0),(10,.6),(B+6,.6),(U,1),(D-4,1),(D,.5),(D+16,0)],f)) # the other hand beats time
        q=copy(p); W=k.fk(q); s=W[k.ix['Shoulder.L'],:3,3]; k.arm(q,'L',s+curve([(0,(.45,-.1,.3)),(C,(.55,.15,.25)),(B,(.3,-.15,.4)),(U,(.4,.62,.1)),(D-4,(.42,.66,.06)),(D,(.4,-.3,.4),ease_in),(N,(.4,-.3,.3))],f),None,s+[.6,-.4,-.2]); p=mix(p,q,L)
        p=swing(k,p,f,path,curve([(0,0),(5,1),(D+14,1),(D+24,0)],f)); return end(k,p,f,N)
    x=Kill('Maestro_Finale',k,m,N,C,reach,K=K); st=m.src('K_Katana_Cut_Killed',.4)
    def V(f):
        a=m.src('K_Katana_Cut_Killed',float(curve([(0,0),(C,.4),(C+5,.55),(B,.6),(U,.6)],f,lin)))
        fl=m.src('K_Blade_Thrust_Killed',float(curve([(D-3,.75),(D+13,1.35),(N,1.7)],f,lin)))
        s1=float(curve([(C-1,0),(C+2,1,ease_out),(B-1,.35),(B+2,0)],f)); s2=float(curve([(B-1,0),(B+2,1,ease_out),(U-3,.2),(U,0)],f)); up=float(curve([(B+4,0),(U,1),(D-3,1),(D,0)],f))
        p=mix(a,fl,float(curve([(D-4,0),(D+3,1)],f)))
        if s1 or s2: m.lean(p,-8*(s1+s2),0,-46*s1+46*s2)
        if up:
            q=copy(p); m.lean(q,-24); m.turn(q,'Neck',aa([1,0,0],-18)); W=m.fk(q)
            for h,sg in (('L',1),('R',-1)): s=W[m.ix['Shoulder.'+h],:3,3]; m.arm(q,h,s+[.42*sg,-.1,.05],None,s+[.5*sg,-.5,-.3])
            p=mix(p,q,up)
        rigid(m,p,aa([0,1,0],float(curve([(B+3,0),(D+2,360,lambda x: smooth(x))],f))),move=(0,0,0)); return m.ground(p,down=True,air=.22*up)
    x.V=V; return x.fill()
def onmyoji():
    k=Actor('onmyoji','Idle_Staff','Wrist.R','R'); m=riders.M(); N,C,reach=80,32,2.2
    I=k.tip_at(k.idle); Id=k.fk(k.idle)[k.ix['Wrist.R'],:3,:3]@k.dirl
    path=[(0,I,Id),(7,(-.2,1.05,.95),(.0,-.3,1)),(20,(-.25,2.35,.55),(0,1,.3)),(C-6,(-.25,2.42,.45),(0,1,.1)),(C,(-.1,.7,1.0),(0,-.75,1),ease_in),(C+16,(-.1,.8,.95),(0,-.6,1)),(C+30,I,Id)]
    def K(f):
        p=copy(k.idle); up=float(curve([(5,0),(20,1),(C-6,1),(C,-1,ease_in),(C+14,-.8),(C+30,0)],f)); dn=max(0,-up)
        lunge(k,p,(0,-.16*dn-.05*float(curve([(2,0),(8,1),(16,0)],f)),.08*dn)); k.lean(p,-10*max(up,0)+18*dn)
        q=copy(p); W=k.fk(q); s=W[k.ix['Shoulder.L'],:3,3]; k.arm(q,'L',s+curve([(0,(.15,-.3,.4)),(8,(.15,-.4,.45)),(20,(.2,.35,.4)),(C-6,(.2,.4,.38)),(C,(.15,-.5,.42),ease_in),(N,(.15,-.4,.4))],f),None,s+[.6,-.4,-.1]); p=mix(p,q,float(curve([(2,0),(9,1),(C+12,1),(C+28,0)],f)))
        p=swing(k,p,f,path,curve([(0,0),(6,1),(C+14,1),(C+30,0)],f)); return end(k,p,f,N)
    x=Kill('Onmyoji_Lift',k,m,N,C,reach,K=K); g0=m.src('K_Rider_Cut_Killed',0); air=m.src('K_Maw_Toss_Killed',.8)
    def V(f):
        lie=m.src('K_Kanabo_Sweep_Killed',float(curve([(C-3,.95),(C,1.15),(C+10,1.4),(N,1.8)],f,lin)))
        q=copy(air); W=m.fk(q)
        for h,sg in (('L',1),('R',-1)): s=W[m.ix['Shoulder.'+h],:3,3]; sw=.08*np.sin(f*.7+sg); m.arm(q,h,s+[.46*sg,.1+sw,-.12],None,s+[.5*sg,-.5,-.4])
        m.lean(q,-26); m.turn(q,'Neck',aa([1,0,0],-24)); m.turn(q,'LowerLeg.L',aa([1,0,0],16*np.sin(f*.6))); rigid(m,q,move=-m.p(q,'Hips')*[1,0,1]+[0,0,-.05])
        a=float(curve([(6,0),(16,1)],f)); p=mix(g0,q,a); p=mix(p,lie,float(curve([(C-6,0),(C,1)],f)))
        h=float(curve([(6,0),(22,1.25),(C-6,1.35),(C,0,ease_in),(C+3,.13,ease_out),(C+7,0,ease_in)],f))
        rigid(m,p,aa([0,1,0],float(curve([(8,0),(C-5,24),(C,0)],f)))); return m.ground(p,down=f>6,air=h)
    x.V=V; return x.fill()
def bell():
    k=Actor('the-hollow-bell','Idle_Sword','Wrist.R','R'); m=riders.M(); N,C,reach=84,22,1.7
    def K(f):
        p=copy(k.idle); y=float(curve([(0,0),(14,2.05),(C-4,2.1),(C,0,ease_in),(C+17,0),(C+29,1.35),(C+44,.0)],f)); z=float(curve([(3,0),(C-5,reach),(C+20,reach),(C+42,0)],f))
        toll=float(curve([(C,0),(C+1,1),(C+17,0)],f))*np.sin((f-C)*.75)*9 if f>C else 0; tl=float(curve([(0,0),(8,16),(C-5,-6),(C,0),(C+20,0),(C+30,-14),(C+44,0)],f))
        arms=float(curve([(2,0),(14,1),(C-4,1),(C,-.4,ease_in),(C+18,.6),(C+40,0)],f))
        q=copy(p); W=k.fk(q)
        for h,sg in (('L',1),('R',-1)): s=W[k.ix['Shoulder.'+h],:3,3]; k.arm(q,h,s+[.42*sg,.12+.35*max(arms,0),.12],None,s+[.6*sg,-.5,-.2])
        p=mix(p,q,abs(arms)*.9); rigid(k,p,qmul(aa([1,0,0],tl),aa([0,0,1],toll)),(0,1.2,0),(0,y,z)); return end(k,p,f,N,6)
    x=Kill('Bell_Toll',k,m,N,C,reach,K=K)
    def V(f): # caught under the bell on his knees, and left there when it lifts
        p=m.src('F_Katana_Death_A',float(curve([(0,0),(8,.12),(C-1,1.2),(C+22,1.3),(C+30,1.45),(C+42,1.9),(N,2.4)],f,lin)))
        s=float(curve([(5,0),(13,1),(C+18,1),(C+30,0)],f))
        if s:
            q=copy(p); m.turn(q,'Neck',aa([1,0,0],-24*float(curve([(C-1,1),(C+3,-1)],f)))); W=m.fk(q); h=W[m.ix['Head'],:3,3]
            m.arm(q,'L',h+[.12,.34,.12],None,h+[.6,-.1,.1]); m.arm(q,'R',h+[-.12,.34,.12],None,h+[-.6,-.1,.1])
            z=float(curve([(C-2,0),(C+1,1)],f))
            if z: # knocked down inside it: head bowed, arms to his sides
                r=copy(p); m.lean(r,6); m.turn(r,'Neck',aa([1,0,0],14)); W=m.fk(r)
                for d,sg in (('L',1),('R',-1)): t=W[m.ix['Shoulder.'+d],:3,3]; m.arm(r,d,t+[.05*sg,-.42,.16],None,t+[.2*sg,-.3,-.4])
                q=mix(q,r,z)
            p=mix(p,q,s)
        hw=float(curve([(C-2,.5),(C+1,.72)],f)); c=m.p(p,'Hips')*(1-hw)+m.p(p,'Head')*hw
        rigid(m,p,move=(-c*[1,0,1])*float(curve([(4,0),(16,1),(C+24,1),(C+40,.5)],f))); return rigid(m,m.ground(p,down=f>6),move=(0,-float(curve([(C-1,0),(C+1,.42),(C+13,.42),(C+20,0)],f)),0)) # the ground and the bell hide him
    x.V=V; return x.fill()
BS=.6061/.909
def fore(k,p,side,target): return ccd(k,p,[f'{side}1.coxa',f'{side}1.femur',f'{side}1.tibia',f'{side}1.tarsus'],(f'{side}1.tarsus',tip(k,f'{side}1.tarsus')[0]),target)
def queen():
    k=Actor('queen','Idle'); m=riders.M(); N,C,reach=82,14,1.45; G=C+34
    def grip(f): # where she holds his ribs, killer space
        return curve([(0,(0,1.15,.8)),(6,(0,1.45,.7)),(C,(0,.86,reach-.1),ease_in),(C+3,(0,.86,reach-.12)),(C+14,(0,1.32,1.05)),(C+28,(0,1.3,1.0)),(G-3,(.2,1.35,.95)),(G,(.55,1.25,1.05),ease_in),(G+8,(.45,1.2,.85)),(G+20,(0,1.15,.8))],f)
    def K(f):
        p=copy(k.idle); g=grip(f); b=float(curve([(0,0),(6,-.12),(C,.34,ease_in),(C+14,.05),(C+30,.05),(G+16,0)],f)); 
        pit=float(curve([(0,0),(6,-10),(C,14,ease_in),(C+14,-10),(G,-4),(G+18,0)],f)); bite=float(curve([(C+15,0),(C+18,1,ease_in),(C+30,1),(C+33,0)],f)); sh=np.sin((f-C-18)*1.1)*bite
        k.shift(p,'Thorax',(0,0,b)); k.turn(p,'Thorax',aa([1,0,0],pit)); planted(k,p); k.turn(p,'Head',aa([1,0,0],26*bite)); k.turn(p,'Head',aa([0,1,0],10*sh))
        op=float(curve([(C+6,0),(C+15,1),(C+18,-.2,ease_in),(C+32,0)],f)); 
        for d,sg in (('L',1),('R',-1)): k.turn(p,'Mand.'+d,aa([0,1,0],26*op*sg))
        w=float(curve([(0,0),(6,1),(G+4,1),(G+22,0)],f)); q=copy(p); wide=float(curve([(0,.05),(6,.42),(C,.14,ease_in),(G-1,.14),(G,.4),(G+22,.05)],f))
        fore(k,q,'L',g+[wide,0,0]); fore(k,q,'R',g+[-wide,0,0]); return end(k,mix(p,q,w),f,N)
    x=Kill('Queen_Embrace',k,m,N,C,reach,BS,K=K); limp=m.src('K_Maw_Toss_Killed',.8)
    def V(f):
        c0=m.p(m.src('K_Brood_Reap_Killed',.4),'Torso')
        if f<=C: return m.ground(m.src('K_Brood_Reap_Killed',f/C*.4))
        d=x.sv(x.ks(grip(min(f,G))))-x.sv(x.ks(grip(C)))
        base=mix(m.src('K_Brood_Reap_Killed',float(curve([(C,.4),(C+8,.6)],f,lin))),limp,float(curve([(C+3,0),(C+16,.85)],f))); tw=np.sin((f-C-18)*1.1)*float(curve([(C+16,0),(C+18,1),(C+30,1),(C+33,0)],f)); m.lean(base,-8*abs(tw),0,14*tw)
        off=c0-m.p(base,'Torso')+d
        if f<=G: return m.ground(rigid(m,base,move=off))
        fall=m.src('K_Brood_Bite_Killed',float(curve([(G,1.1),(G+10,1.4),(N,1.83)],f,lin))); p=mix(base,fall,float(curve([(G,0),(G+9,1)],f)))
        rigid(m,p,aa([0,1,0],float(curve([(G,0),(G+12,70,ease_out)],f))),m.p(p,'Hips'),off*float(curve([(G,1),(G+13,1.55,ease_out)],f))*[1,0,1]); return m.ground(p,down=True,air=drop(f,G,max(0,off[1]),1.5))
    x.V=V; return x.fill()
def planted(k,p,legs=('L2','L3','R2','R3')):
    """The walking legs keep their feet where the idle has them."""
    W=k.fk(k.idle)
    for l in legs:
        t=tip(k,l+'.tarsus')[0]; ccd(k,p,[l+'.coxa',l+'.femur',l+'.tibia'],(l+'.tarsus',t),shiftpt(W,k.ix[l+'.tarsus'],t),12)
    return p
def devourer():
    k=Actor('devourer','Idle'); m=riders.M(); N,C,reach=80,13,1.75; S=C+36; mt=[(k.fk(k.idle)[k.ix['Mand.'+d]]@np.append(tip(k,'Mand.'+d)[0],1))[:3] for d in 'LR']; jaw0=sum(mt)/2-[0,0,.12]
    jl=np.linalg.solve(k.fk(k.idle)[k.ix['Head']],np.append(jaw0,1))[:3]
    def K(f):
        p=copy(k.idle); b=float(curve([(0,0),(6,-.22),(C,.34,ease_in),(C+12,.05),(S-8,0),(S,.2,ease_in),(S+10,.15),(S+26,0)],f)); up=float(curve([(6,0),(C,-6,ease_in),(C+12,-34),(S-6,-40),(S,20,ease_in),(S+8,14),(S+26,0)],f)); sh=float(curve([(C+11,0),(C+14,1),(S-9,1),(S-6,0)],f))*np.sin((f-C-11)*.62)
        k.shift(p,'Thorax',(0,.06*max(0,-up/40),b)); k.turn(p,'Thorax',aa([1,0,0],up*.55)); k.turn(p,'Thorax',aa([0,1,0],16*sh)); planted(k,p,('L1','R1','L2','L3','R2','R3')); k.turn(p,'Head',aa([1,0,0],up*.5)); k.turn(p,'Head',aa([0,1,0],22*sh))
        op=float(curve([(0,0),(8,1),(C,.25,ease_in),(S+3,.25),(S+8,.9),(S+20,0)],f))
        for d,sg in (('L',1),('R',-1)): k.turn(p,'Mand.'+d,aa([0,1,0],30*op*sg))
        return end(k,p,f,N)
    x=Kill('Devourer_Shake',k,m,N,C,reach,BS,K=K); jaw=lambda f: shiftpt(k.fk(K(f)),k.ix['Head'],jl); J=[x.sv(x.ks(jaw(f))) for f in range(N+1)]; limp=m.src('K_Maw_Toss_Killed',.8)
    def V(f):
        h=m.src('K_Brood_Bite_Killed',float(curve([(0,0),(C,.4),(C+6,.5)],f,lin)))
        if f<=C: return m.ground(h)
        c0=m.p(m.src('K_Brood_Bite_Killed',.4),'Hips'); base=mix(h,limp,float(curve([(C+2,0),(C+12,.9)],f))); v=J[min(f+0,N)]-J[min(f,N)-2]; m.lean(base,-20*float(curve([(C+4,0),(C+14,1),(S-4,1),(S,0)],f)),float(np.clip(-v[0]*90,-35,35)))
        d=J[min(f,S+3)]-J[C]; off=c0-m.p(base,'Hips')+d
        if f<=S-3: return m.ground(rigid(m,base,move=off))
        lie=m.src('K_Kanabo_Sweep_Killed',float(curve([(S-3,.95),(S,1.15),(S+10,1.4),(N,1.8)],f,lin))); w=float(curve([(S-3,0),(S,1)],f)); lo=J[min(f,S)]-J[C]; o2=(c0-m.p(lie,'Hips')+lo)*[1,0,1]
        p=mix(rigid(m,base,move=off),rigid(m,lie,move=o2),w); return m.ground(p,down=f>=S)
    x.V=V; return x.fill()
def whisperer():
    k=Actor('whisperer','Idle'); m=riders.M(); N,C,reach=84,16,1.62; S=C+34
    def head(f): return x.sk(x.vs(m.p(x.V(f),'Head')))+[0,.17,-.06]
    def K(f):
        p=copy(k.idle); b=float(curve([(0,0),(7,-.08),(C,.26),(S,.26),(S+5,.1),(S+22,0)],f)); pit=float(curve([(0,0),(7,-6),(C,14),(S-4,18),(S+2,-8,ease_in),(S+22,0)],f)); tr=float(curve([(C,0),(C+5,1),(S-3,1),(S,0)],f))
        k.shift(p,'Thorax',(0,0,b)); k.turn(p,'Thorax',aa([1,0,0],pit)); planted(k,p); k.turn(p,'Head',aa([1,0,0],14*tr))
        for i,a in enumerate(('Ant.L1','Ant.R1','Ant.L2','Ant.R2')): k.turn(p,a,aa([1,0,0],tr*(16+7*np.sin(f*1.5+i))))
        w=float(curve([(0,0),(7,.6),(C,1),(S,1),(S+18,0)],f)); q=copy(p); rl=float(curve([(S-1,0),(S+4,1,ease_out)],f)); t=head(min(f,S)) if f>=C else curve([(0,(-.27,1.56,1.0)),(7,(-.3,1.75,.85)),(C,head(C))],f)
        fore(k,q,'R',np.asarray(t)*(1-rl)+rl*np.array([-.45,1.85,.75])); fore(k,q,'L',curve([(0,(.27,1.56,1.0)),(C,(.45,1.7,.95)),(S,(.5,1.85,.85)),(S+4,(.3,1.3,1.1)),(N,(.27,1.56,1.0))],f)); return end(k,mix(p,q,w),f,N)
    x=Kill('Whisper_Mind',k,m,N,C,reach,BS,K=K); g0=m.src('K_Rider_Cut_Killed',0)
    def V(f):
        tr=float(curve([(C,0),(C+5,1),(S-2,1),(S+1,0)],f)); p=copy(g0); fall=m.src('F_Death_Crumple',float(curve([(S-2,.35),(S+16,1.25),(N,1.8)],f,lin)))
        if tr:
            q=copy(p); j=1.6*np.sin(f*2.3); m.lean(q,-12+j,0,j); m.turn(q,'Neck',aa([1,0,0],-26)); W=m.fk(q)
            for h,sg in (('L',1),('R',-1)): s=W[m.ix['Shoulder.'+h],:3,3]; m.arm(q,h,s+[.3*sg,-.36+.015*np.sin(f*2.9+sg),-.05],None,s+[.6*sg,-.3,-.4])
            for d in 'LR': m.shift(q,'Foot.'+d,(0,0,-m.p(q,'Foot.'+d)[2]*.7))
            m.shift(q,'Body',(0,.06,0)); m.legs(q); p=mix(p,q,tr)
        p=mix(p,fall,float(curve([(S-2,0),(S+5,1)],f))); return m.ground(p,down=f>C+2,air=.1*tr)
    x.V=V; return x.fill()
ALL=dict(usurer=usurer,undertaker=undertaker,refractor=refractor,magnate=magnate,maestro=maestro,onmyoji=onmyoji,bell=bell,queen=queen,devourer=devourer,whisperer=whisperer)
if __name__=='__main__':
    import sys
    for a in sys.argv[1:]:
        x=ALL[a](); x.report(); x.sheet(n=9,zoom=1.15 if x.size==1 else 1.5,path=f'h_{a}.png')
        if x.k.weapon: print('  tip at hit',x.ks(x.k.tip_at(x.kp[x.c])).round(2))
