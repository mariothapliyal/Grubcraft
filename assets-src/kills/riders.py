from stage import *
man=None
def M():
    global man
    man=man or Man(); return man
_reg={}
RD=lambda: {'mounted-samurai':Actor('mounted-samurai','Ride_Idle','Wrist.R','R'),'yabusame':Actor('yabusame','Ride_Idle','Wrist.L','L'),
   'glass-striders':Actor('glass-striders','Ride_Idle','Wrist.R','R'),'debt-collectors':Actor('debt-collectors','Cav_Idle','Weapon','R')}
def horse_from(dst,src,pose_dst,pose_src):
    """The horse's joints of another rider on the same rig."""
    for n,i in src.ix.items():
        if n in dst.ix and (n.startswith('H_') or n in('Root','Body','UpperLeg.L','UpperLeg.R','LowerLeg.L','LowerLeg.R','Foot.L','Foot.R')):
            for c in range(3): pose_dst[c][dst.ix[n]]=pose_src[c][i]
    return pose_dst
def trample(k,ms):
    """The horse rears, comes down on him with both hooves, and again as he lies."""
    N,C,reach=72,20,2.2; m=M(); debt=k.slug=='debt-collectors'
    tm=[(0,0),(9,.33),(14,.6),(C,.80),(C+6,.98),(32,1.0),(36,.36),(41,.8),(46,1.04)] if not debt else [(0,0),(9,.36),(14,.62),(C,.86),(C+6,1.1),(32,1.12),(36,.36),(41,.9),(46,1.25)]
    fwd=[(0,0),(8,0),(C,.62),(C+7,.8),(32,1.0),(41,1.5),(47,1.5),(68,0)]
    def K(f):
        t=float(curve(tm,f,lin))
        if debt: p=k.sample('Cav_Attack2',t)
        else:
            q=ms.sample('Ride_Rear',t); p=horse_from(k,ms,copy(k.idle),q) if k is not ms else copy(q)
        if 32<=f<=46: # the second time not so high
            w=float(curve([(30,0),(36,.45),(46,.45)],f)); p=mix(p,k.idle,w)
        p=step(k,p,f,45,70,-1.5); p=step(k,p,f,24,35,1.5)
        rigid(k,p,move=(0,0,float(curve(fwd,f))))
        if not debt: k.lean(p,float(curve([(0,0),(C,16),(41,24),(60,0)],f)))
        e=float(curve([(0,1),(5,0),(62,0),(N,1)],f)); return mix(p,k.idle,e) if e else p
    kill=Kill('Rider_Trample',k,m,N,C,reach,K=K)
    vm=[(0,.0),(C,.433),(C+14,.95),(C+26,1.3),(N,1.8)]
    def V(f):
        p=m.src('K_Brood_Pin_Killed',float(curve(vm,f,lin)))
        s=float(curve([(3,0),(12,1),(C,1),(C+6,0)],f))
        if s:
            m.lean(p,-14*s); W=m.fk(p); h=W[m.ix['Head'],:3,3]; q=copy(p); m.arm(q,'L',h+[.12,.18,.42],None,h+[.5,-.2,.3]); p=mix(p,q,s)
        j=float(curve([(40,0),(43,1),(52,0)],f))
        if j:
            m.lean(p,22*j); m.turn(p,'UpperLeg.L',aa([1,0,0],-28*j)); m.turn(p,'UpperLeg.R',aa([1,0,0],-18*j)); m.turn(p,'LowerLeg.L',aa([1,0,0],30*j))
        return m.ground(p)
    kill.V=V; return kill.fill()
def sidecut(k):
    """The horse swings its forehand aside and the rider, leaning out of the
    saddle, cuts down at the man now beside him."""
    N,C,reach=66,18,2.15; m=M(); fl=k.floor(); hb=np.array([0,0,-.65])
    yaw=[(0,0),(12,44),(34,44),(58,0)]; adv=[(0,0),(15,.95),(34,.95),(60,0)]
    keys=[(0,(-.5,1.6,.3),(-.3,1,.2)),(9,(-.62,2.35,-.25),(-.25,.75,-.75)),(13,(-.5,2.45,.35),(-.2,.9,.1)),(C,(.02,1.62+fl,reach-.02),(.12,-.42,1),ease_in),(C+3,(.25,.75+fl,reach-.45),(.25,-.95,.5),lin),(C+8,(.35,.3+fl,.9),(.3,-1,-.3),ease_out),(C+20,(-.3,.9,.9),(-.2,.5,.8))]
    def K(f):
        p=copy(k.idle); p=step(k,p,f,0,16,1.6); p=step(k,p,f,34,60,-1.5)
        y=float(curve(yaw,f)); 
        rigid(k,p,aa([0,1,0],y),hb,(0,.02*abs(np.sin(f/15*np.pi*2)) if f<15 else 0,float(curve(adv,f))))
        g=float(curve([(0,0),(C-4,0),(C,1,ease_in),(C+9,1),(C+24,0)],f))
        # out of the saddle: aside to his right hand, and turned to his man
        R=qmat(aa([0,1,0],y)); W=float(curve([(0,0),(10,1),(C+16,1),(C+30,0)],f))
        turns(k,p,SP,-34*W+ -14*g,[0,1,0]); turns(k,p,{'Hips':.45,'Abdomen':.3,'Torso':.25},46*g,R@np.array([.55,0,.75]) if 0 else np.array([1,0,.28]))
        p=swing(k,p,f,keys,curve([(0,0),(8,1),(C+14,1),(C+28,0)],f))
        e=float(curve([(56,0),(N,1)],f)); return mix(p,k.idle,e) if e else p
    kill=Kill('Rider_Side_Cut',k,m,N,C,reach,K=K)
    def V(f):
        p=m.src('K_Katana_Kesa_Killed',float(curve([(0,0),(C,.4),(N,1.8)],f,lin)))
        rigid(m,p,aa([0,1,0],float(curve([(C,0),(C+16,-55,ease_out)],f)))); return m.ground(p)
    kill.V=V; return kill.fill()
def shot(k):
    """Drawn and loosed at arm's length from the saddle."""
    N,C,reach=70,27,2.7; m=M()
    tm=[(0,0),(14,.62),(22,1.0),(C-1,1.12),(C,1.2),(C+12,1.55),(N,1.88)]
    yaw=[(0,0),(15,-52),(C+14,-52),(C+34,0)]; hb=np.array([0,0,-.3])
    def K(f):
        p=k.sample('Ride_Shoot',float(curve(tm,f,lin)))
        for i in range(len(k.names)):
            if k.names[i].startswith(('H_','UpperLeg','LowerLeg','Foot')) or k.names[i] in ('Root','Body'):
                for c in range(3): p[c][i]=k.idle[c][i]
        p=step(k,p,f,0,17,1.5); p=step(k,p,f,C+13,C+35,-1.5); rigid(k,p,aa([0,1,0],float(curve(yaw,f))),hb)
        w=float(curve([(4,0),(16,1),(C+6,1),(C+24,0)],f))
        if w:
            W=k.fk(p); a,b=W[k.ix['Wrist.R'],:3,3],W[k.ix['Wrist.L'],:3,3]; t=np.array([0,1.3+k.floor(),reach-.1])
            q=slerp(np.array([0,0,0,1.]),between(b-a,t-a) if f<=C+30 else [0,0,0,1],w)
            for _ in range(3): q=q
            k.turn(p,'Abdomen',slerp(np.array([0,0,0,1.]),q,.5)); W=k.fk(p); a,b=W[k.ix['Wrist.R'],:3,3],W[k.ix['Wrist.L'],:3,3]; k.turn(p,'Torso',slerp(np.array([0,0,0,1.]),between(b-a,t-a),w)); W=k.fk(p); a,b=W[k.ix['Wrist.R'],:3,3],W[k.ix['Wrist.L'],:3,3]; k.turn(p,'Torso',slerp(np.array([0,0,0,1.]),between(b-a,t-a),w))
        kick=float(curve([(C,0),(C+2,1),(C+12,0)],f)); k.turn(p,'H_Neck1',aa([1,0,0],-9*kick))
        e=float(curve([(0,1),(6,0),(58,0),(N,1)],f)); return mix(p,k.idle,e) if e else p
    kill=Kill('Yabusame_Shot',k,m,N,C,reach,K=K)
    def V(f):
        p=m.src('K_Spear_Thrust_Killed',float(curve([(0,0),(C,.333),(C+3,.45),(N,1.87)],f,lin)))
        s=float(curve([(8,0),(18,1),(C,1),(C+4,0)],f))
        if s: m.lean(p,-10*s)
        g=float(curve([(C+3,0),(C+9,1),(C+20,1),(C+27,0)],f))
        if g:
            W=m.fk(p); c=W[m.ix['Chest'],:3,3]; q=copy(p); m.arm(q,'L',c+[.04,.0,.2],None,c+[.5,-.3,.1]); p=mix(p,q,g)
        return m.ground(p)
    kill.V=V; return kill.fill()
def gaff(k):
    """Lance under the ribs, up off his feet, and off the point over the
    horse's shoulder."""
    N,C,reach=70,16,2.5 if k.slug!='debt-collectors' else 2.7; m=M(); fl=k.floor(); R=C+17
    path=[(0,(-.45,1.75,1.35),(-.1,.45,1)),(9,(-.42,1.25+fl+.35,reach-1.0),(.05,.0,1)),(C,(-.02,1.22+fl,reach-.06),(.16,-.16,1),ease_in),(C+4,(-.02,1.25+fl,reach+.02),(.16,-.1,1)),
          (C+12,(-.25,2.05+fl,reach-.3),(-.02,.42,1)),(R,(-.95,2.0+fl,reach-.65),(-.5,.4,1)),(R+7,(-1.15,1.7+fl,reach-1.0),(-.6,.2,1))]
    def K(f):
        p=copy(k.idle); a=float(curve([(5,0),(C,1,ease_in),(C+4,1),(R+4,0)],f))
        turns(k,p,{'H_Neck1':.6,'H_Neck2':.4},14*a,[0,1,0])
        turns(k,p,SP,float(curve([(0,0),(9,22),(C,-20,ease_in),(C+4,-22),(R,8),(R+16,0)],f)),[0,1,0])
        k.lean(p,float(curve([(0,0),(9,-6),(C,26,ease_in),(C+12,-14),(R+16,0)],f)))
        p=swing(k,p,f,path,curve([(0,0),(8,1),(R+7,1),(R+22,0)],f))
        rigid(k,p,move=(0,0,float(curve([(6,0),(C,.12,ease_in),(R,.0)],f))))
        e=float(curve([(56,0),(N,1)],f)); return mix(p,k.idle,e) if e else p
    kill=Kill('Debt_Gaff' if k.slug=='debt-collectors' else 'Rider_Gaff',k,m,N,C,reach,K=K); tips=[k.tip_at(K(f)) for f in range(N+1)]
    limp=m.src('K_Maw_Toss_Killed',.8)
    def V(f):
        if f<=C: return m.ground(m.src('K_Walker_Fork_Killed',f/C*.467))
        d=kill.sv(kill.ks(tips[min(f,R)]))-kill.sv(kill.ks(tips[C]))
        hit=m.src('K_Walker_Fork_Killed',float(curve([(C,.467),(C+8,.72)],f,lin)))
        base=mix(hit,limp,float(curve([(C+3,0),(R,.8)],f)))
        c0=m.p(m.src('K_Walker_Fork_Killed',.467),'Torso'); g=lambda q,f: rigid(m,q,move=c0-m.p(q,'Torso')+d)
        if f<=R: return m.ground(g(base,f))
        off=c0-m.p(base,'Torso')+d; d=off
        t=float(curve([(R,1.0),(R+11,1.32),(N,1.8)],f,lin)); fall=m.src('K_Kanabo_Sweep_Killed',t)
        p=mix(base,fall,float(curve([(R,0),(R+9,1)],f))); h=drop(f,R,d[1]*.8,1.2)
        rigid(m,p,aa([0,1,0],float(curve([(R,0),(R+12,50,ease_out)],f))),(0,0,0),(d[0]*float(curve([(R,1),(R+12,1.25,ease_out)],f)),0,d[2]))
        return m.ground(p,down=True,air=h)
    kill.V=V; return kill.fill()
if __name__=='__main__':
    import sys; R=RD(); ms=R['mounted-samurai']
    for x in ([trample(k,ms) for k in (ms,)] if 'tr' in sys.argv else [])+([sidecut(ms)] if 'sc' in sys.argv else [])+([shot(R['yabusame'])] if 'sh' in sys.argv else [])+([gaff(R[a]) for a in ('glass-striders','debt-collectors')] if 'ga' in sys.argv else []):
        x.report(); x.sheet(n=9,zoom=1.15,path=f'o_{x.name}_{x.k.slug}.png')
        if x.k.weapon: print('  tip at hit', x.ks(x.k.tip_at(x.kp[x.c])).round(2))
