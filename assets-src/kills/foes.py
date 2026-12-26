"""Riders brought down: the same three deaths for every rider, and who deals them."""
from riders import *
import stage
HUM=lambda n: not n.startswith('H_')
def tops(r): return [i for i in range(len(r.names)) if r.names[i] in r.jnames and HUM(r.names[i]) and r.par[i]>=0 and (r.names[r.par[i]].startswith('H_') or r.names[r.par[i]] not in r.jnames)]
class Horseman:
    """A rider rig whose rider can leave the saddle as one of the library's men."""
    def __init__(s,r,ms,m):
        s.r,s.ms,s.m=r,ms,m; s.map=[(r.ix[n],m.ix[n]) for n in r.ix if n in m.ix and HUM(n) and n in r.jnames and n in m.jnames]; s.t=tops(r); s.debt='H_Spine1' in r.ix; s.lance='Weapon' in r.ix
    def horse(s,rear,fall):
        """rear 0..1.04 through the rearing clip, fall 0..1 through its death."""
        r=s.r
        if s.debt:
            p=r.sample('Cav_Attack2',rear*.9); return mix(p,r.sample('Cav_Die',r.len('Cav_Die')*(.25+.75*fall)),float(smooth(fall*2.2))) if fall else p
        p=horse_from(r,s.ms,copy(r.idle),s.ms.sample('Ride_Rear',rear))
        return mix(p,horse_from(r,s.ms,copy(r.idle),s.ms.sample('Ride_Death',1.04*(.2+.8*fall))),float(smooth(fall*2.5))) if fall else p
    def thrown(s,pose,man,q,at,w):
        """Rider as `man` turned by q with his hips at `at`; w how far he has left the seat."""
        r=s.r; W0=r.fk(pose); out=copy(pose); mp=s.m
        for a,b in s.map:
            for c in range(3): out[c][a]=man[c][b]
        out=mix(pose,out,w,[a for a,_ in s.map if a not in s.t]); WM=mp.fk(man); R=qmat(np.asarray(q,float)); hip=WM[mp.ix['Hips'],:3,3]
        for i in s.t:
            n=r.names[i]
            if n not in mp.ix: continue
            M=WM[mp.ix[n]]; pt=R@(M[:3,3]-hip)+at; Q=qmul(q,matq(M[:3,:3])); q0=matq(W0[i,:3,:3])
            r.place(out,n,(1-w)*W0[i,:3,3]+w*pt,slerp(q0,Q,w))
        return out
    def weapon_low(s,p,w):
        """What he holds comes to lie on the ground."""
        r=s.r
        if not r.weapon or w<=0: return p
        W=r.fk(p); k=r.ix[r.weapon]; a,b=shiftpt(W,k,r.tipl),shiftpt(W,k,r.buttl); fl=r.floor()+.04; h=W[k,:3,3]
        d=(a-b)/np.linalg.norm(a-b); e=np.array([d[0],0,d[2]]); e=e/np.linalg.norm(e)*np.sqrt(max(0,1-min(.2,abs(d[1]))**2)); e[1]=np.clip(d[1],-.2,.2)
        lowest=lambda u: min((h+u*np.dot(a-h,d))[1],(h-u*np.dot(h-b,d))[1])
        if lowest(e)<fl: e=np.array([e[0],0,e[2]]); e/=np.linalg.norm(e)
        q=slerp(np.array([0,0,0,1.]),between(d,e),w); r.turn(p,r.weapon,q)
        if s.lance: W=r.fk(p); r.place(p,r.weapon,W[k,:3,3]*[1,1-w,1]+[0,w*(fl+.02),0]) # the lance falls from his hands
        return p
def death(hm,f,C,N,kind):
    r=hm.r; m=hm.m; fl=r.floor(); hit=float(curve([(C-1,0),(C+4,1,ease_out)],f))
    rear=float(curve([(C-2,0),(C+10,.42),(C+17,.62),(C+24,.62)],f)); fall=float(curve([(C+13,0),(C+34,1)],f,lin)); fall=fall if f>C+13 else 0
    p=hm.horse(rear if f>C-2 else 0,fall)
    if f<C-2: p=copy(r.idle)
    elif f<C+3: p=mix(r.idle,p,(f-C+2)/5)
    # struck in the saddle: thrust back, cut across, or spun by the lance
    L=C+5; T=C+20 # leaves the seat, lands
    lean={'Thrust':(-34,0,-10),'Cut':(-8,30,26),'Joust':(-38,14,38)}[kind]
    if f<=T: r.lean(p,lean[0]*hit,lean[1]*hit,lean[2]*hit); r.turn(p,'Neck',aa([1,0,0],24*hit*(1 if f<C+9 else -.4)))
    if f>L-2:
        w=float(curve([(L-2,0),(L+7,1)],f)); u=float(np.clip((f-L)/(T-L),0,1)); W=r.fk(r.idle); h0=W[r.ix['Hips'],:3,3]
        end={'Thrust':(-.85,-1.75),'Cut':(-1.35,-.35),'Joust':(-1.25,-1.45)}[kind]; yaw={'Thrust':-12,'Cut':-78,'Joust':-55}[kind]
        lie=m.src('K_Kanabo_Sweep_Killed',float(curve([(L,.7),(T-2,.95),(T,1.15),(T+10,1.4),(N,1.8)],f,lin))); fly=m.src('K_Maw_Toss_Killed',.8); man=mix(fly,lie,float(curve([(L+4,0),(T,1)],f)))
        for d,sg in (('L',1),('R',-1)): m.turn(man,'UpperArm.'+d,aa([0,0,1],sg*30*np.sin(np.pi*u)))
        q=qmul(aa([0,1,0],yaw*u),aa([1,0,0],-28*np.sin(np.pi*u))); man_y=m.body(man)[:,1].min(); hip=m.p(man,'Hips'); land=fl+hip[1]-man_y
        x=u*end[0]; z=h0[2]+u*(end[1]-h0[2]); up={'Thrust':.75,'Cut':.45,'Joust':.95}[kind]; y=(1-u)*h0[1]+u*land+4*up*u*(1-u) if f<T else land
        y+=.09*np.sin(np.pi*np.clip((f-T)/6,0,1)) if f>T else 0
        p=hm.thrown(p,man,q,np.array([x,y,z]),w); p=hm.weapon_low(p,float(curve([(T-7,0),(T+1,1)],f)))
    return p
CN=dict(Thrust=(16,72),Cut=(20,74),Joust=(20,76))
_h=None
def horsemen():
    global _h
    if not _h: R=RD(); _h={k:Horseman(v,R['mounted-samurai'],M()) for k,v in R.items()}
    return _h
def footman(k,clip,tc,kind,reach,hm,pitch,side,near,yaw=None,src=None):
    """A man on foot steps out of the horse's way and strikes up at the rider: his own killing blow, aimed higher."""
    C,N=CN[kind]; src=src or (lambda t: k.sample(clip,t)); L=k.len(clip) if clip in k.anims else k.lib[clip].len(clip); go=reach-near; yaw=np.degrees(np.arctan2(-side,near)) if yaw is None else yaw; k.idle=src(0)
    def K(f):
        t=float(curve([(0,0),(max(1,C-int(tc*30)),0),(C,tc),(min(N-14,C+int((L-tc)*30)),L)],f,lin)); p=src(t); a=float(curve([(1,0),(C-3,1),(C+16,1),(N-4,0)],f))
        q=step(k,p,f,1,C-2,1.6); q=step(k,q,f,C+18,N-3,-1.1) if 'Walk' in ''.join(k.anims) else q
        b=float(curve([(2,0),(C-2,1,ease_in),(C+8,1),(C+20,0)],f)); k.lean(q,-pitch*b)
        rigid(k,q,aa([0,1,0],yaw*a),move=np.array([side,0,go])*a)
        return end_(k,q,f,N)
    return Kill('Unhorse_'+kind,k,hm.r,N,C,reach,K=K,V=lambda f: death(hm,f,C,N,kind)).fill()
def end_(k,p,f,N):
    e=float(curve([(N-10,0),(N,1)],f)); return mix(p,k.idle,e) if e else p
def rider_kill(slug,hm):
    """Two horses pass shoulder to shoulder and only one rider stays up."""
    k=RD()[slug]; fl=k.floor(); C,N=CN['Joust']; lance=slug in('glass-striders','debt-collectors'); bow=slug=='yabusame'; reach=2.9 if lance or bow else 2.6; near=1.95 if lance else 2.3 if bow else 1.05; go=reach-near; side=.75 if not bow else .2
    # rider's chest, seen from here
    ch=np.array([0,1.32,reach+.02]); I=k.tip_at(k.idle); Id=k.fk(k.idle)[k.ix[k.weapon],:3,:3]@k.dirl
    def K(f):
        a=float(curve([(1,0),(C-1,1),(C+22,1),(N-4,0)],f)); mv=np.array([side,0,go])*a; w=float(curve([(6,0),(C,1),(C+8,1),(C+24,0)],f))
        if bow:
            p=k.sample('Ride_Shoot',float(curve([(0,0),(C,1.27),(C+18,1.88)],f,lin)))
            for i in range(len(k.names)):
                if k.names[i].startswith(('H_','UpperLeg','LowerLeg','Foot')) or k.names[i] in ('Root','Body'):
                    for c in range(3): p[c][i]=k.idle[c][i]
        else: p=copy(k.idle)
        p=step(k,p,f,1,C,2.0); p=step(k,p,f,C+21,N-3,-1.5)
        if bow:
            y=-48*a; rigid(k,p,aa([0,1,0],y),np.array([0,0,-.3]),mv); W=k.fk(p); s,b=W[k.ix['Wrist.R'],:3,3],W[k.ix['Wrist.L'],:3,3]
            for j,h in (('Abdomen',.4),('Torso',.6),('Torso',1)):
                W=k.fk(p); s,b=W[k.ix['Wrist.R'],:3,3],W[k.ix['Wrist.L'],:3,3]; k.turn(p,j,slerp(np.array([0,0,0,1.]),between(b-s,ch-s),h*w))
            return end_(k,p,f,N)
        if lance:
            k.lean(p,14*w,0,float(curve([(0,0),(9,14),(C,-20,ease_in),(C+6,-26),(C+24,0)],f)))
            key=[(0,I,Id),(9,(-.05,1.5,1.7),(.25,.1,1)),(C,ch-mv+[0,0,-.05],ch-mv-[-.35,1.05,.2],ease_in),(C+7,ch-mv+[.05,.12,.25],ch-mv-[-.35,1.0,.2]),(C+16,(-.35,2.1,1.2),(-.1,.8,1)),(C+28,I,Id)]
        else:
            k.lean(p,22*w,0,float(curve([(0,0),(9,34),(C,-22,ease_in),(C+5,-48),(C+22,0)],f)))
            key=[(0,I,Id),(9,(-.95,2.1,-.35),(-.5,.7,-.6)),(C,ch-mv,(-.75,.1,1),ease_in),(C+4,(.75,1.35,.95),(.95,.05,.6),lin),(C+13,(.9,1.0,.2),(.8,-.3,-.3)),(C+28,I,Id)]
        p=swing(k,p,f,key,curve([(0,0),(8,1),(C+15,1),(C+27,0)],f)); rigid(k,p,aa([0,1,0],float(curve([(0,0),(C-4,-9),(C+22,-6),(N-4,0)],f))),move=mv)
        return end_(k,p,f,N)
    return Kill('Joust',k,hm.r,N,C,reach,K=K,V=lambda f: death(hm,f,C,N,'Joust')).fill()
def killers():
    """name -> maker(victim horseman)"""
    def lib(slug,f): 
        r=stage.Actor(slug,None,None); q=Rig(slug,LIB+f); r.anims={**r.anims}; ex=q; r.lib={a:q for a in q.anims}; al=[(q.ix[n],r.ix[n]) for n in q.ix if n in r.jnames]
        def src(t,c=list(q.anims)[0]):
            p=q.sample(c,t); o=copy(r.rest)
            for c_ in range(3): o[c_][[b for _,b in al]]=p[c_][[a for a,_ in al]]
            return o
        return r,src
    def kat(hm): m=Man(); return footman(m,'K_Katana_Rising_Kill',.433,'Cut',2.7,hm,14,.72,1.22,src=lambda t: m.src('K_Katana_Rising_Kill',t))
    def yari(hm): m=Man(); return footman(m,'K_Spear_Thrust_Kill',.333,'Thrust',3.75,hm,16,.85,3.45,src=lambda t: m.src('K_Spear_Thrust_Kill',t))
    def pike(hm): r,s=lib('bone-pikes','foes/bone-pikes-kills.glb'); return footman(r,'K_Pike_Thrust_Kill',.433,'Thrust',4.3,hm,13,.95,4.1,src=s)
    def mil(hm): r,s=lib('grubfolk-militia','foes/grubfolk-militia-kills.glb'); return footman(r,'K_Militia_Spear_Kill',.367,'Thrust',2.95,hm,20,.8,2.55,src=s)
    return dict(kat=kat,yari=yari,pike=pike,mil=mil,**{s:(lambda hm,s=s: rider_kill(s,hm)) for s in ('mounted-samurai','yabusame','glass-striders','debt-collectors')})
if __name__=='__main__':
    import sys
    for a in sys.argv[1:]:
        kn,vn=a.split(':'); x=killers()[kn](horsemen()[vn]); x.report(); x.sheet(n=9,zoom=.95,path=f'f_{kn}_{vn}.png')
