from kk import *
def tip(r, joint, lod=2):
    V,F,J,W,ib = r.mesh(lod); k=r.ix[joint]; m=(W*(J==k)).sum(1)>.9
    if not m.any(): return None
    p=(np.c_[V[m],np.ones(m.sum())]@ib[k].T)[:,:3]; d=np.linalg.norm(p,axis=1); a=p[d.argmax()]
    u=a/np.linalg.norm(a); far=p@u; return a, p[far.argmin()]
if __name__=='__main__':
    np.set_printoptions(precision=2,suppress=True)
    for s,js,idle in [('mounted-samurai',['Wrist.R','Wrist.L'],'Ride_Idle'),('daimyo',['Wrist.R','Wrist.L'],'Ride_Idle'),('yabusame',['Wrist.R','Wrist.L','BowString'],'Ride_Idle'),('glass-striders',['Wrist.R'],'Ride_Idle'),('debt-collectors',['Weapon'],'Cav_Idle'),('onmyoji',['Wrist.R','Wrist.L'],'Idle_Staff'),('the-maestro',['Wrist.R','Wrist.L'],'Idle_Sword'),('the-refractor',['Wrist.R'],'Idle_Sword'),('the-hollow-bell',['Wrist.R'],'Idle_Sword'),('the-magnate',['Weapon'],'Magnate_Idle'),('the-undertaker',['Weapon'],'Undertaker_Idle'),('the-usurer',['Weapon','Shield'],'Usurer_Idle'),('katana-samurai',['Wrist.R'],'Idle_Sword'),('yari-ashigaru',['Wrist.R'],'Idle_Sword'),('bone-pikes',['Weapon'],None),('grubfolk-militia',['Weapon'],None)]:
        r=Rig(s); idle=idle or [a for a in r.anims if 'Idle' in a][0]; W=r.fk(r.sample(idle,0))
        for j in js:
            t=tip(r,j)
            if t is None: print(s,j,'none');continue
            f=lambda q:(W[r.ix[j]]@np.append(q,1))[:3]
            print(s,idle,j,'at',W[r.ix[j],:3,3],'tip',f(t[0]),'butt',f(t[1]),'local',t[0],t[1])
        for j in ('Head','Chest','Hips'): print('   ',j,W[r.ix[j],:3,3],end='')
        print()
    r=Rig('mounted-samurai')
    for t in np.arange(0,1.05,.1):
        W=r.fk(r.sample('Ride_Rear',t)); print(round(t,2),[W[r.ix[n],:3,3].round(2) for n in ('H_FrontLowerLeg.L','H_FrontLowerLeg.R','H_IKFrontLeg.L','H_Head')])
    for s in ('mounted-samurai','glass-striders','yabusame','daimyo'):
        q=Rig(s); print(s, max(np.abs(q.rest[0][q.ix[n]]-r.rest[0][r.ix[n]]).max() for n in r.ix if n.startswith('H_') and n in q.ix), max(min(np.abs(q.rest[1][q.ix[n]]-r.rest[1][r.ix[n]]).max(),np.abs(q.rest[1][q.ix[n]]+r.rest[1][r.ix[n]]).max()) for n in r.ix if n.startswith('H_') and n in q.ix), [r.names[k] for k in r.order if r.par[k]>=0 and r.par[r.par[k]]<0][:12] if s=='mounted-samurai' else '')
