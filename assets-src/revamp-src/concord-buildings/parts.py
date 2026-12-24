"""Carrion Concord parts: dark-brick merchant houses trimmed with old bone, green copper roofs, team-colour
shutters and cloth, amber windows for the living and corpse-green ones for the dead."""
import math, numpy as np, shapely.geometry as sg
from shapely.ops import unary_union
from kit import *
PI=math.pi; DONE=('final','damaged','pieces')
def rect(x,z,w,h): return sg.box(x,z,x+w,z+h)
def rz(a): c,s=math.cos(a),math.sin(a); return np.array([[c,-s,0],[s,c,0],[0,0,1.]])
def rx(a): c,s=math.cos(a),math.sin(a); return np.array([[1,0,0],[0,c,-s],[0,s,c.real]])
def ry(a): c,s=math.cos(a),math.sin(a); return np.array([[c,0,s],[0,1,0],[-s,0,c]])
def onwall(L,side,b):
    """draw in a wall's own frame: x along the wall from its left end, outside is -Y. b=(x0,x1,y0,y1)"""
    x0,x1,y0,y1=b; o,a={'f':((x0,y0,0),0),'r':((x1,y0,0),PI/2),'b':((x1,y1,0),PI),'l':((x0,y1,0),-PI/2)}[side]; return L.at(o,a)
def wlen(side,b): return b[1]-b[0] if side in 'fb' else b[3]-b[2]
# ---------------------------------------------------------------- walls and openings
def wall(L,key,w,poly,wins=(),mat='brick',t=.16,uo=0,o=(0,0,0),y=0,wh=None,back='plaster',**k):
    """wins: dicts(s centre, z, w, h, glow, sh shutters, skull)"""
    H=unary_union([rect(a['s']-a['w']/2,a['z'],a['w'],a['h']) for a in wins]) if wins else None
    L.panel(key,V(*o)+V(0,y,0),(1,0,0),(0,0,1),poly,t,mat,back=back,wh=wh or (w,poly.bounds[3]),holes=H,uo=uo,cut=L.cutf(),rim='core',**k)
    for a in wins: window(L,V(*o)+V(0,y,0),**a)
def window(L,o,s,z,w,h,glow='amber',sh=True,skull=False,sill=True,mull=True,kind='window'):
    c=V(*o)+V(s,0,z+h/2)
    if L.gone(c,.12) or L.gone(c+V(0,0,h/2)): return
    if kind=='door': return door(L,o,s,z,w,h)
    if kind=='door2': return door(L,o,s,z,w,h,plain=True)
    with L.whole(c):
        if L.look in('s1','s2'): glow=None
        if L.lod<2:
            if glow:
                g=glow if L.look!='s3' else 'dark'; k=zlib.crc32(repr((round(s,2),round(z,2))).encode())%3
                L.quad(L.A(f'pane_{g}{k}_{w:.2f}{h:.2f}',w,h,'pane_'+g,noground=1),c+V(-w/2,.085,-h/2),(w,0,0),(0,0,h)); f=.028
                if L.look=='pieces': L.box('char',c+V(0,.115,0),(w,.05,h),key='pback%d'%(h*100),dens=.3)
                elif L.look!='final': L.quad(L.A('paneback',.3,.5,'char',dens=.3),c+V(w/2,.087,-h/2),(-w,0,0),(0,0,h))
                if L.lod==0 and L.look!='s3':
                    for x in(-1,1) if not L.eco else(): L.box('ink',c+V(x*(w/2-f/2),.065,0),(f,.045,h),skip='+y',key='winj%d'%(h*100))
                    for q in(-1,1) if not L.eco else(): L.box('ink',c+V(0,.065,q*(h/2-f/2)),(w,.045,f),skip='+y -x +x',key='winr%d'%(w*100))
                    if mull: L.box('ink',c+V(0,.06,0),(f,.04,h),skip='+y',key='winj%d'%(h*100)); L.box('ink',c+V(0,.062,h*.14),(w,.035,f),skip='+y -x +x',key='winr%d'%(w*100))
            b=.012
            if sill and (L.lod==0 or s==0 or True): L.box('bone',c+V(0,-.035,-h/2-.03),(w+.17,.13,.06),skip='+y'+' -x +x'*(L.eco and L.lod==1))
            L.box('bone',c+V(0,-.02,h/2+.05),(w+.15,.075,.10),skip='+y'+' -x +x'*(L.eco and L.lod==1))
            if L.lod==0:
                for x in(-1,1): L.box('bone',c+V(x*(w/2+.022),-.008,0),(.045,.04,h),skip='+y -z +z')
                L.eco or L.box('bone',c+V(0,-.035,h/2+.055),(.09,.10,.13),skip='+y')
        if skull and L.lod<3: L.skull(c+V(0,-.07,h/2+.19),.085,minl=1)
        if sh and L.look in DONE and (L.lod<2 or (L.lod==2 and L.look=='final')):
            for x in(-1,1):
                a=.0 if (round(s*7+z*5)+x)%5 else .22
                R=rz(a*x); W=min(w*.52,.2); p=c+V(x*(w/2+.045),-.03,-.0); q=p+R@V(x*W/2,0,0)
                L.box('teamwood',q,(W,.03,h*.98),rot=R,skip=['','+y -z +z' if L.eco else '+y','+y -z +z -x +x'][L.lod],key='shut%d%d'%(W*100,h*100))
                if L.lod==0:
                    for zz in(-.3,.3): L.box('iron',q+V(0,-.018,h*zz),(W*.96,.008,.03),rot=R,skip='+y -z -x +x +z',key='strap%d'%(W*100))
def door(L,o,s,z,w,h,fan=.2,glow='amber',plain=False):
    """double door, bone surround, lit fanlight, skull above. The whole opening is w x (h+fan)"""
    c=V(*o)+V(s,0,z); hh=h-fan
    with L.whole(c+V(0,0,h/2)):
        if L.lod<2:
            if L.look in DONE:
                for x in(-1,1):
                    q=c+V(x*w/4,.07,hh/2); L.box('ink',q,(w/2-.008,.04,hh),bev=.006,skip='+y',key='doorleaf%d'%(w*100))
                    if L.lod==0 and not plain:
                        for zz,k in((.27,.40),(.74,.36)): L.box('ink',q+V(0,-.024,hh*(zz-.5)),(w/2-.11,.018,hh*k),bev=.008,skip='+y',key='doorpan%d'%(w*100*k))
                        for zz in(.08,.5,.93): L.box('iron',q+V(0,-.024,hh*(zz-.5)),(w/2-.03,.008,.032),skip='+y -z',key='dstrap')
                        L.lathe('brass',q+V(-x*(w/4-.05),-.03,-.02),[(.0,-.03),(.02,-.02),(.022,0),(.0,.03)],6,axis=(0,-1,0),key='knob')
            else: L.quad(L.A('dooropen',w,hh,'char'),c+V(-w/2,.10,0),(w,0,0),(0,0,hh)); L.quad(L.A('dooropen',w,hh,'char'),c+V(w/2,.102,0),(-w,0,0),(0,0,h))
            g=glow if L.look in DONE else 'dark'; L.quad(L.A('fan_'+g,w,fan,'pane_'+g,noground=1),c+V(-w/2,.08,hh),(w,0,0),(0,0,fan)); L.box('char',c+V(0,.12,h/2),(w,.07,h),key='dback',dens=.3) if L.look=='pieces' else L.look!='final' and L.quad(L.A('dooropen',w,hh,'char'),c+V(w/2,.115,0),(-w,0,0),(0,0,h)); L.box('bone',c+V(0,.0,hh),(w,.10,.05),bev=.01,skip='+y -x +x')
        if L.lod<3:
            for x in(-1,1): L.box('bone',c+V(x*(w/2+.055),-.03,h/2),(.11,.12,h),bev=.015*(not plain),skip='+y -z'); 
            L.box('bone',c+V(0,-.05,h+.06),(w+.34,.17,.12),bev=.018,skip='+y')
            if L.lod<2:
                for x in(-1,1): L.box('bone',c+V(x*(w/2+.055),-.045,h-.03),(.15,.15,.07),bev=.012,skip='+y'); L.box('bone',c+V(x*(w/2+.055),-.045,.05),(.15,.15,.10),bev=.012,skip='+y')
            if not plain: L.skull(c+V(0,-.10,h+.24),.13,minl=int(L.eco))
            if L.lod<2 and not plain:
                for x in(-1,1): L.femur(c+V(-.30*x,-.05,h+.14),c+V(.30*x,-.03,h+.36),.024)
def band(L,b,z,h=.09,d=.06,mat='bone',sides='frbl',skip='',gaps={}):
    """string course round the house in lengths, so it breaks and wears in pieces. gaps: side -> [(s0,s1)] doorways"""
    x0,x1,y0,y1=b
    if L.lod==3 or L.lod==2 and h<.11: return
    for sd in sides:
        w=wlen(sd,b); S=[0]+[x for g in sorted(gaps.get(sd,())) for x in g]+[w]
        with onwall(L,sd,b):
            for a_,e_ in zip(S[::2],S[1::2]):
                W=e_-a_; n=max(1,round(W/(1.5 if L.eco and L.lod and not L.dmg and not L.cells else .75))) if L.lod<2 else 2 if L.dmg else 1
                for i in range(n):
                    c=(a_+W*(i+.5)/n,-d/2+.01,z)
                    if L.gone(c,.1): continue
                    with L.whole(c): L.box(mat,c,(W/n-.004,d+.02,h),bev=.014*L.fine,skip='+y'+(' -x +x' if L.lod else ''),key='%sband%d_%d'%(mat,W/n*100,h*100),nv=4)
    for x,y in((x0,y0),(x1,y0),(x1,y1),(x0,y1)):
        if not L.gone((x,y,z),.1) and L.lod<2: L.box(mat,(x,y,z),(d*2+.02,d*2+.02,h*1.0+.002),bev=.014*L.fine)
def quoins(L,b,z0,z1,mat='bone',h=.2,corners=(0,1,2,3)):
    """long and short corner blocks"""
    if L.lod>1: return
    x0,x1,y0,y1=b; C=[(x0,y0,1,1),(x1,y0,-1,1),(x1,y1,-1,-1),(x0,y1,1,-1)]; n=int((z1-z0)/h)
    for j in corners:
        x,y,a,c=C[j]
        if L.lod==1:
            m=max(1,round((z1-z0)/.7)); e=.022; hh=(z1-z0)/m
            for i in range(m):
                q=(x+a*(.1-e),y+c*(.1-e),z0+(i+.5)*hh)
                if not L.gone(q,.12): L.box(mat,q,(.2,.2,hh),key='quoinfar%s%d'%(mat,hh*50),jv=h,skip='-z' if i else '',nv=1)
            continue
        for i in range(n):
            p,q=(.25,.15) if (i+j)%2 else (.15,.25); e=.022; m=(x+a*(p/2-e),y+c*(q/2-e),z0+(i+.5)*h); sk='-z' if L.eco else ''
            if L.gone(m,.05): continue
            with L.whole(m): L.box(mat,m,(p,q,h-.012),bev=.016*L.fine,key='quoin%d%s'%((i+j)%2,mat),nv=4,skip=sk)
def outline(L,pts,y0,y1,w=.07,mat='bone',o=(0,0,0),key='cope'):
    """a coping laid along the top of a gable: pts in (x,z)"""
    P=[V(p[0],0,p[1])+V(*o) for p in pts]
    if L.lod>=2: 
        g=sg.LineString(pts).simplify(.06 if L.lod==2 else .25); P=[V(p[0],0,p[1])+V(*o) for p in g.coords]
    P=np.array(P); d=np.diff(P,axis=0); d/=np.linalg.norm(d,axis=1)[:,None]; n=np.stack([-d[:,2],0*d[:,0],d[:,0]],1); n0=np.r_[n[:1],n]; n1=np.r_[n,n[-1:]]; mt=n0+n1; mt/=np.linalg.norm(mt,axis=1)[:,None]; mt/=np.maximum((mt*n0).sum(1),.55)[:,None]; T=P+mt*w; a0=V(0,y0,0); a1=V(0,y1,0)
    LL_=np.r_[0,np.cumsum(np.linalg.norm(np.diff(P,axis=0),axis=1))]; tot=LL_[-1]; dp=y1-y0
    ct=L.A(key+'T%d'%(tot*20),tot,dp,mat,joints=.22); cf=L.A(key+'F%d'%(tot*20),tot,w,mat,joints=.22,edge=True)
    ok=[not L.gone((P[i]+P[i+1])/2,.08) for i in range(len(P)-1)]
    for i in range(len(P)-1):
        if not ok[i]: continue
        l0,l1=LL_[i],LL_[i+1]; q=lambda c,A,B,C,D,N0,N1,h:L.add(c,[[A,B,C],[A,C,D]],[[N0,N1,N1],[N0,N1,N0]],[[(l0,0),(l1,0),(l1,h)],[(l0,0),(l1,h),(l0,h)]])
        with L.whole((P[i]+P[i+1])/2):
            na,nb=(nrm(mt[i]),nrm(mt[i+1])) if mt[i]@n[i]>.9 and mt[i+1]@n[i]>.9 else (n[i],n[i])
            q(ct,T[i]+a0,T[i+1]+a0,T[i+1]+a1,T[i]+a1,na,nb,dp); q(cf,P[i]+a0,P[i+1]+a0,T[i+1]+a0,T[i]+a0,V(0,-1,0),V(0,-1,0),w); c=L.A(key+'B%d'%(tot*20),tot,w,mat,dens=.4)
            L.add(c,[[P[i+1]+a1,P[i]+a1,T[i]+a1],[P[i+1]+a1,T[i]+a1,T[i+1]+a1]],V(0,1,0),[[(l1,0),(l0,0),(l0,w)],[(l1,0),(l0,w),(l1,w)]])
            c=L.A(key+'U%d'%(tot*20),tot,dp,mat,dens=.4); L.add(c,[[P[i+1]+a0,P[i]+a0,P[i]+a1],[P[i+1]+a0,P[i]+a1,P[i+1]+a1]],-n[i],[[(l1,0),(l0,0),(l0,dp)],[(l1,0),(l0,dp),(l1,dp)]])
            for e,s_,o_ in((i,-1,i==0 or not ok[i-1]),(i+1,1,i==len(P)-2 or not ok[i+1])):
                if o_ or L.look=='pieces':
                    f=[P[e]+a0,P[e]+a1,T[e]+a1,T[e]+a0][::s_]; t=[(0,0),(dp,0),(dp,w),(0,w)][::s_]; L.add(L.A(key+'E',dp,w,mat),[[f[0],f[1],f[2]],[f[0],f[2],f[3]]],d[i]*s_,[[t[0],t[1],t[2]],[t[0],t[2],t[3]]])
def bell(w,ze,h,n=7):
    """half-round Dutch bell gable outline from left to right"""
    q=[(0,0),(0,.14)]; q+=[(.10*w+.13*w*(1-math.cos(a)),.14+.36*h*math.sin(a)*1.) for a in np.linspace(0,PI/2,n)]; x1,z1=q[-1]; q+=[(x1+.02*w,z1+.10*h)]
    x2=x1+.02*w; r=w/2-x2; q+=[(x2+r*(1-math.cos(a)),z1+.10*h+(h-z1-.10*h)*math.sin(a)) for a in np.linspace(.12,PI/2,n)]
    return [(x,ze+z) for x,z in q]+[(w-x,ze+z) for x,z in q[::-1][1:]]
# ---------------------------------------------------------------- roofs
def gable_roof(L,b,ze,rh,over=.12,key='roof',front=.0,backo=.12,part=None,mat='copper',bay=.34,trim=True,ridge=True,rafters=True,gut=True,eaves=(-1,1)):
    """ridge runs front to back. b walls, over: eaves. part: (y0,y1) share of the roof laid so far"""
    x0,x1,y0,y1=b; w=(x1-x0)/2; xm=(x0+x1)/2; sl=math.hypot(w,rh); d=V(w,0,rh)/sl; W=(y1+backo)-(y0-front); Sx=sl+over
    if rafters and L.look in('s2','s3','damaged','pieces') and L.lod<(2 if L.dmg else 3):
        n=max(3,round((y1-y0)/(.42 if L.lod<2 else .85))); m='char' if L.look in('damaged','pieces') else 'rawwood'
        for i in range(n):
            y=y0+.2+(y1-y0-.4)*i/(n-1)
            if L.dmg and any(abs(y-c[1])<r*.35 and c[2]>ze for c,r in L.dmg) and i%2: continue
            if L.dmg and not any(abs(y-c[1])<r*1.5 and x0-r<c[0]<x1+r and c[2]+r>ze for c,r in L.dmg): continue
            for s in(-1,1): L.beam(m,(xm-s*w,y,ze-.06),(xm,y,ze+rh-.08),.07,.09)
        L.beam(m,(xm,y0+.1,ze+rh-.10),(xm,y1-.1,ze+rh-.10),.08,.12)
    if L.look=='s2' or L.look=='s1': return
    for s in(-1,1):
        # sheet frame: u runs along the eave, v up the slope
        u=V(0,1,0) if s>0 else V(0,-1,0); v=V(-s*w,0,rh)/sl; n=np.cross(u,v); o=V(xm+s*w,y0-front if s>0 else y1+backo,ze)-v*over+n*.05
        g=sg.box(0,0,W,Sx)
        if part: a,c=part; a,c=(a-y0+front,c-y0+front) if s>0 else (y1+backo-c,y1+backo-a); g=g.intersection(sg.box(a,-1,c,9)) 
        L.panel(key+('R' if s>0 else 'L'),o,u,v,g,.05,mat,back='plank',rim=mat,wh=(W,Sx),cut=hole_cut(L.dmg,*((.17,.24) if L.lod<1 else (.34,.48))) if L.dmg else None,sheet=(bay,.62))
        if L.lod<2:
            nb=int(W/bay)
            for i in range(0,nb+1,2 if L.eco and L.lod else 1):
                x=min(W-.012,max(.012,i*bay)); ps=2 if L.cells else 1
                if part and not g.buffer(.02).contains(sg.Point(x,.5)): continue
                k=4 if L.cells or any(L.gone(o+u*x+v*Sx*(q+.5)/4,.12) for q in range(4)) else 1
                for q in range(k):
                    a,b_=o+u*x+v*Sx*q/k,o+u*x+v*Sx*(q+1)/k
                    if L.gone((a+b_)/2,.12): continue
                    L.beam(mat,a+n*.018,b_+n*.018,.026,.045,roll=n,skip='-y -z',key='seam%d'%(Sx/k*50))
        if trim and s in eaves and L.look in DONE and L.lod<3:       # team-colour eave board and copper gutter
            k=max(1,round(W/.8)) if L.lod<2 or L.dmg else 1
            for i in range(k):
                c=o+u*W*(i+.5)/k-V(0,0,.05)
                if L.gone(c,.1): continue
                with L.whole(c):
                    L.box('teamwood',c+V(-s*.02,0,-.03),(.035,W/k-.004,.13),bev=.008,key='eave%d'%(W/k*100))
                    if gut and L.lod<2: L.tube('copper',[c+V(s*.05,-W/k/2,0),c+V(s*.05,W/k/2,0)],.045,8,key='gutter%d'%(W/k*100))
    if ridge:
        k=max(1,round(W/.5)) if L.lod<2 or L.dmg or part else 1; y=y0-front
        for i in range(k):
            a=V(xm,y+W*i/k,ze+rh+.06); c=a+V(0,W/k,0)
            if part and not(part[0]<(a[1]+c[1])/2<part[1]): continue
            if L.gone((a+c)/2,.1): continue
            if L.lod<3: L.tube('copper',[a,a+V(0,.03,0),c-V(0,.0,0)],[.075,.06,.055],8,key='ridge',cap=L.lod==0 and i in(0,k-1))
def chimney(L,x,y,z0,z1,w=.36,d=.36,cowl=True,mat='brick'):
    if L.look in('s1','s2') : return
    c=(x,y,(z0+z1)/2)
    if L.gone((x,y,z1),.0): return
    top=z1 if L.look!='s3' else z0+(z1-z0)*.6
    with L.whole((x,y,z1)):
        L.box(mat,(x,y,(z0+top)/2),(w,d,top-z0),key=f'chim{mat}{round((z1-z0)*20)}{L.look=="s3"}',skip='-z -y +y' if 0 else '-z')
        if L.look=='s3': return
        if L.lod<3: L.box('bone',(x,y,z1+.04),(w+.13,d+.13,.09),bev=.016); L.box('bone',(x,y,z1-.10),(w+.06,d+.06,.05),bev=.012,skip='-z')
        if cowl and L.lod<3:
            if L.lod<2:
                for a in(-1,1):
                    for q in(-1,1): L.beam('iron',(x+a*w*.36,y+q*d*.36,z1+.08),(x+a*w*.36,y+q*d*.36,z1+.26),.022,.022,key='cowlleg')
            for s in(-1,1):
                a=math.atan2(.12,w/2+.05); R=ry(-s*a) if s<0 else ry(a); L.box('copper',(x+s*(w/4+.025),y,z1+.30),(w/2+.07,d+.12,.02),rot=ry(s*a),key='cowl%d'%(w*50))
def finial(L,p,h=.4,r=.085,face=(0,-1,0)):
    """bone baluster carrying a skull, copper spike on top"""
    if L.gone(p,.05) or L.look in('s1','s2'): return
    p=V(*p)
    with L.whole(p):
        if L.lod==1 and L.eco or L.lod==2: L.lathe('bone',p,[(r*.8,0),(r*.4,h*.2),(r*.5,h*.4)],6,key='balusf%d'%(r*1000))
        elif L.lod<3: L.lathe('bone',p,[(r*.8,0),(r*.8,.03),(r*.35,.05),(r*.5,h*.22),(r*.3,h*.36),(r*.55,h*.40)],8,key='balus%d'%(r*1000))
        if L.lod<2: L.skull(p+V(0,0,h*.40+r*1.2),r,face,minl=1+int(r<(.095 if L.eco else .08)))
        elif L.lod==2: L.box('bone',p+V(0,0,h*.4+r),(r*1.5,r*1.6,r*2),key='skfar')
        if L.lod<3: L.lathe('copper',p+V(0,0,h*.40+r*2.3),[(.012,0),(.02,.02),(.001,h*.45)],5,key='spike')
# ---------------------------------------------------------------- street furniture
def lamp_head(L,p,green=False,s=1.,hang=True):
    """iron lantern with four lit panes. p: top hook"""
    p=V(*p); g='green' if green else 'amber'; a=.075*s; h=.19*s; z=p[2]-.10*s
    if L.gone(p,.05): return
    with L.whole(p):
        if L.lod<2: L.lathe('copper',(p[0],p[1],z-.01),[(a*1.6,0),(a*1.5,.012),(a*.5,.06*s),(a*.2,.075*s),(.004,.11*s)],8 if L.lod==0 else 4,key='lcap',cap=False); L.box('iron',(p[0],p[1],z-h-.015),(a*2.3,a*2.3,.025),key='lbase',bev=.005)
        c=L.A('lamp_'+g,a*2,h,'pane_'+g,noground=1,dens=1.5)
        for i in range(4):
            R=rz(i*PI/2); L.quad(c,V(p[0],p[1],z-h)+R@V(-a,-a,0),R@V(a*2,0,0),(0,0,h))
            if L.lod==0: L.beam('iron',V(p[0],p[1],z-h)+R@V(-a,-a,0),V(p[0],p[1],z)+R@V(-a,-a,0),.016,.016,key='lbar')
        if L.lod==2: L.box('iron',(p[0],p[1],z+.02),(a*2.6,a*2.6,.05),key='lcapfar')
def lamp_post(L,p,h=1.35,green=False):
    p=V(*p)
    if L.look not in DONE: return
    with L.whole(p+V(0,0,h/2)):
        if L.gone(p+V(0,0,.3)): return
        if L.lod==3: L.beam('iron',p,p+V(0,0,h),.05,.05,key='lampfar')
        else:
            L.lathe('iron',p,[(.075,0),(.075,.05),(.04,.09),(.045,.16),(.024,.2),(.022,h-.14),(.04,h-.12),(.02,h-.09)],8,key='lampp%d'%(h*20)); 
            if L.lod<2: L.skull(p+V(0,-.03,.30),.05,minl=2)
        lamp_head(L,p+V(0,0,h+.16),green)
def bracket_lamp(L,p,out=(0,-1,0),r=.3,green=False,s=1.):
    """scrolled iron bracket from a wall point p, lantern hanging from its end"""
    p,o=V(*p),nrm(out)
    if L.gone(p,.1) or L.look not in DONE: return
    with L.whole(p):
        if L.lod<3: L.tube('iron',[p,p+o*r*.6+V(0,0,.03),p+o*r+V(0,0,0)],.014,6,key='brk%d'%(r*50))
        if L.lod<2: L.tube('iron',[p-V(0,0,.22),p+o*r*.25-V(0,0,.17),p+o*r*.55-V(0,0,.06),p+o*r*.62+V(0,0,.02)],.010,5,key='brk2%d'%(r*50)); L.box('iron',p-V(0,0,.1)+o*.01,(.05,.05,.34),key='brkpl')
        lamp_head(L,p+o*r,green,s)
def sheet(L,mat,Q,key,**k):
    Q=np.asarray(Q); w=np.linalg.norm(np.diff(Q[0],axis=0),axis=1).sum(); h=np.linalg.norm(np.diff(Q[:,0],axis=0),axis=1).sum(); L.grid(L.A(key,w,h,mat,noground=1,dens=k.pop('dens',.8),**k),Q,double=True)
def awning(L,c,w,z,d=.5,drop=.26,mat='team'):
    """cloth awning over a door: c=(x,y wall), sagging between iron arms, scalloped front"""
    x,y=c
    if L.look not in DONE or L.gone((x,y-.2,z),.1): return
    n,m={0:(17,6),1:(9,4),2:(3,2),3:(2,2)}[L.lod]; U,W=np.meshgrid(np.linspace(0,1,n),np.linspace(0,1,m))
    with L.whole((x,y-.2,z)):
        zz=z-drop*(1-W)-.05*np.sin(U*PI*3)**2*np.sin((1-W)*PI); Q=np.stack([x-w/2+w*U,y-d*(1-W)-.01,zz],-1); sheet(L,mat,Q,'awn%d'%(w*20))
        U,W=np.meshgrid(np.linspace(0,1,n),np.linspace(0,1,3 if L.lod<2 else 2)); hh=.13+.035*np.cos(U*PI*12); Q=np.stack([x-w/2+w*U,y-d-.01-.018*np.sin(U*31+1)*(1-W),z-drop-hh*(1-W)-.05*np.sin(U*PI*3)**2*0],-1); sheet(L,mat,Q,'awv%d'%(w*20))
        if L.lod<3:
            for s in(-1,1): L.tube('iron',[(x+s*w/2*.98,y,z-drop-.25),(x+s*w/2*.98,y-d,z-drop-.01)],.012,5,key='awarm')
            L.tube('iron',[(x-w/2,y-d,z-drop-.01),(x+w/2,y-d,z-drop-.01)],.012,5,key='awbar')
def laundry(L,a,b,n,drop=.36,seed=1,wd=.24):
    """washing on a sagging line from a to b"""
    a,b=V(*a),V(*b); r=rnd('l',seed)
    if L.look not in DONE: return
    f=lambda t:a+(b-a)*t-V(0,0,.09*math.sin(t*PI)); d=nrm(b-a); sd=np.cross(d,UP)
    if L.gone(f(.5),.1): return
    if L.lod<2: L.tube('rope',[f(t) for t in np.linspace(0,1,7)],.008,4,key='line')
    Ln=np.linalg.norm(b-a)
    for i in range(n):
        t=(i+.5)/n; w=wd*r.uniform(.8,1.1); h=drop*r.uniform(.75,1.15); m=['team','cloth'][i%2]; nn,mm={0:(7,5),1:(4,3),2:(2,2),3:(2,2)}[L.lod]; U,W=np.meshgrid(np.linspace(-.5,.5,nn),np.linspace(0,1,mm)); p=np.array([[f(t+u*w/Ln) for u in U[0]]]*mm)
        ph=r.uniform(0,6); wob=(1-W)**.8*(.028*np.sin(U*13+ph)+.035*math.sin(ph)); taper=1-.12*(1-W)*r.uniform(0,1); Q=p+sd*wob[...,None]-V(0,0,1)*((1-W)*h)[...,None]; Q=Q+d*((U*w*(taper-1))[...,None])
        if L.gone(Q.mean((0,1)),.05): continue
        with L.whole(Q.mean((0,1))): sheet(L,m,Q,'wash%s%d'%(m,i%4))
def crate(L,p,s=.32,a=0,mat='plank',tag=True):
    p=V(*p); R=rz(a)
    with L.whole(p):
        if L.lod>=2: L.box(mat,p+V(0,0,s/2),(s,s,s),rot=R,key='crate%d'%(s*50),nv=2); return
        L.box(mat,p+V(0,0,s/2),(s*.94,s*.94,s*.96),rot=R,key='crate%d'%(s*50),nv=2,skip='-z')
        if L.lod==0:
            e=s*.09
            for i in range(4):
                Q=R@rz(i*PI/2)
                for z in(e/2,s-e/2): L.box('timber',p+Q@V(0,-s/2+.004,0)+V(0,0,z),(s,.026,e),rot=Q,key='crslat',skip='+y')
                L.box('timber',p+Q@V(-s/2+e/2,-s/2+.002,s/2),(e,.03,s),rot=Q,key='crpost',skip='+y')
            if tag: L.box('paper',p+R@V(.02,-s/2-.012,s*.5),(s*.3,.004,s*.38),rot=R@ry(.12),key='tag',skip='+y'); L.lathe('wax',p+R@V(.02,-s/2-.013,s*.40),[(.022,0),(.018,.008)],7,axis=R@V(0,-1,0),cap=True,key='seal')
def coffin(L,p,a=0,l=.95,tilt=0):
    p=V(*p); R=rz(a); w=.32; h=.2
    with L.whole(p):
        g=sg.Polygon([(-.10,0),(.10,0),(.17,.68*l),(.10,l),(-.10,l),(-.17,.68*l)])
        with L.at(p,M=R):
            for z,sc,t in((h,1,h),(h+.035,1.08,.035)):
                q=sg.Polygon([(x*sc+.2,(y-l/2)*(1+.02*(sc>1))+l/2) for x,y in g.exterior.coords]); L.panel('coffin%d'%(z*100),(-.2,-l/2,z),(1,0,0),(0,1,0),q,t,'timber',back=None,rim='timber',wh=(.42,l*1.03),far=False)
def barrel(L,p,r=.13,h=.36):
    with L.whole(p):
        L.lathe('timber',p,[(r*.82,0),(r*.97,h*.25),(r,h*.5),(r*.97,h*.75),(r*.82,h)],12,key='barrel',cap=True)
        if L.lod<1:
            for z in(.1,.3,.7,.9): q=r*(.82+.18*math.sin(z*PI)); L.lathe('iron',V(*p)+V(0,0,h*z-.012),[(q+.006,0),(q+.008,.024)],12,key='hoop')
def hoist(L,p,l=.55,drop=.6,load=True):
    """roof beam with pulley, rope and a crate"""
    p=V(*p)
    if L.look not in DONE or L.gone(p,.1): return
    with L.whole(p):
        L.beam('timber',p+V(0,.2,0),p-V(0,l,0),.08,.10,bev=.01,key='hoist'); e=p-V(0,l-.08,0)
        if L.lod<2: L.lathe('iron',e+V(-.03,0,-.10),[(.02,0),(.055,.012),(.045,.03),(.055,.048),(.02,.06)],10,axis=(1,0,0),key='pulley',cap=True); L.tube('rope',[e-V(0,0,.1),e-V(0,0,drop)],.011,4,key='hrope')
        if load: crate(L,e-V(0,0,drop+.26),.25,.3)
def steps(L,x,y,w,z,n=3,d=.2,mat='stone'):
    """stoop up to height z against wall line y"""
    for i in range(n):
        h=z*(n-i)/n; dd=d*(i+1)
        L.box(mat,(x,y-dd/2,h/2-.05),(w+.12*i,dd,h+.1),bev=.02,skip='-z +y',key='step%d_%d'%(i,w*50),nv=1)
def plinth(L,w,d,h=.12,mat='cobble',kerb='darkstone',deep=.4):
    """yard the building stands on: cobbles inside a worn kerb, going down below ground"""
    e=.13
    if L.look=='pieces':
        L.cur=len(L.cells.s); L.box(mat,(0,0,(h-deep)/2),(w,d,h+deep),key='yardfar',dens=.3); L.cur=None; return
    if L.lod>=3: L.box(mat,(0,0,(h-deep)/2),(w,d,h+deep),key='yardfar',skip='-z',dens=.3); return
    L.quad(L.A('yard',w,d,mat),(-w/2,-d/2,h-.012),(w,0,0),(0,d,0))
    for sd,W,D in(('f',w,d),('b',w,d),('l',d,w),('r',d,w)):
        a={'f':0,'b':PI,'l':-PI/2,'r':PI/2}[sd]; n=max(2,round(W/.6)) if L.lod<2 else 1
        with L.at((0,0,0),a):
            r=rnd(sd,w)
            for i in range(n):
                l=W/n; L.box(kerb,(-W/2+l*(i+.5),-D/2+e/2,(h-deep)/2+r.uniform(-.008,.008)),(l-.006,e,h+deep),bev=.018*L.fine,skip='-z',key='kerb%d'%(l*50),nv=4)
# ---------------------------------------------------------------- building site
def pole(L,p,h):
    """scaffold pole of long bones lashed end to end"""
    p=V(*p); n=max(1,round(h/.95))
    if L.lod>=2: L.beam('bone',p,p+V(0,0,h),.055,.055,key='polefar',dens=.4); return
    for i in range(n):
        a=p+V(0,0,h*i/n); L.femur(a,a+V(0,0,h/n),.030,nv=2,minl=1)
        if i and L.lod==0: L.lathe('iron',a-V(0,0,.05),[(.047,0),(.05,.10)],7,key='collar')
def scaffold(L,b,levels,sides='flrb',off=.24,gap=.95,deck=True,skipdoor=None):
    """bone poles, iron ledgers and plank decks round walls b"""
    x0,x1,y0,y1=b; H=levels[-1]+.55; B=(x0-off,x1+off,y0-off,y1+off)
    for sd in sides:
        W=wlen(sd,B); n=max(2,round(W/gap))
        with onwall(L,sd,B):
            for i in range(n+1):
                if L.lod<3 or i in(0,n): pole(L,(W*i/n,0,.05),H)
            for z in levels:
                if L.lod<3: L.beam('iron',(-.08,0,z),(W+.08,0,z),.03,.03,key='ledger%d'%(W*5)); 
                if L.lod<2:
                    for i in range(n+1): L.beam('iron',(W*i/n,-.05,z+.02),(W*i/n,off-.02,z+.02),.025,.025,key='putlog')
                if deck and L.lod<3:
                    for q in range(2 if L.lod<2 else 1):
                        for i in range(max(1,round(W/1.3)) if L.lod<2 else 1):
                            k=max(1,round(W/1.3)) if L.lod<2 else 1; L.box('plank',(W*(i+.5)/k,.045+.105*q,z+.045+.004*((i+q)%2)),(W/k+.04,.10 if L.lod<2 else .2,.022),key='deck%d'%(W/k*20),nv=3,skip='' ,grain='u')
            if L.lod==0:
                for i in range(0,n,2): L.beam('iron',(W*i/n,-.03,.1),(W*(i+1)/n,-.03,levels[0]),.014,.014,key='sbrace')
def ladder(L,a,b,w=.26):
    a,b=V(*a),V(*b); z=nrm(b-a); x=nrm(np.cross(z,V(z[0],z[1],0)+1e-6)) if abs(z[2])<.999 else V(1,0,0); l=np.linalg.norm(b-a)
    for s in(-1,1): L.tube('bone',[a+x*s*w/2,b+x*s*w/2],.02,6,key='ladrail')
    if L.lod<2:
        for i in range(int(l/.2)): p=a+z*(.12+i*.2); L.tube('bone',[p-x*w/2,p+x*w/2],.012,5,key='rung')
def pile(L,mat,c,n=(3,2,3),s=(.2,.1,.07),a=0,key='bp',seed=0):
    """a neat stack of bricks or blocks"""
    r=rnd('p',seed,*c); R=rz(a)
    if L.lod>=2: L.box(mat,V(*c)+V(0,0,n[2]*s[2]/2),(n[0]*s[0],n[1]*s[1],n[2]*s[2]),rot=R,key=key+'far%d'%(n[0]*n[1])); return
    for k in range(n[2]):
        for i in range(n[0]):
            for j in range(n[1]):
                if k==n[2]-1 and r.random()<.35: continue
                L.box(mat,V(*c)+R@V((i-(n[0]-1)/2)*s[0]*1.04,(j-(n[1]-1)/2)*s[1]*1.06,(k+.5)*s[2])+r.uniform(-.008,.008,3)*[1,1,0],s,rot=R@rz(r.uniform(-.06,.06)),key=key,nv=5,jit=.18)
def planks(L,c,l=1.,n=5,a=0,mat='plank'):
    r=rnd('pl',*c)
    for i in range(n if L.lod<2 else 1): L.box(mat,V(*c)+rz(a)@V(r.uniform(-.05,.05),(i%2)*.13-.06,.02+.032*(i//2)) if L.lod<2 else V(*c)+V(0,0,.04),(l,.12,.028) if L.lod<2 else (l,.25,.08),rot=rz(a+r.uniform(-.04,.04)),key='pln%d'%(l*20),nv=4,grain='u')
def desk(L,p,a=0):
    """the clerk's site desk: ledger, tag and lantern"""
    with L.at(p,a):
        with L.whole((0,0,.3)):
            L.box('timber',(0,0,.40),(.5,.3,.035),bev=.006,key='desk')
            if L.lod<2:
                for x in(-1,1):
                    for y in(-1,1): L.beam('timber',(x*.21,y*.11,0),(x*.21,y*.11,.39),.03,.03,key='dleg')
                L.box('paper',(-.07,-.02,.43),(.2,.16,.025),rot=rz(.2),key='ledgerbook'); lamp_head(L,(.17,.05,.70),s=.9)
def rubble(L,c,r,h,n=60,seed=0,mats=('brick','core','bone'),beams=4,s=.17):
    """a heap of what fell"""
    q=rnd('r',seed,*c); n=int(n*(.75 if L.eco else 1)); n=[n,n//2,n//8,max(3,n//16)][L.lod]; k=[1,1.25,1.8,2.6][L.lod]
    for i in range(n):
        a=q.uniform(0,2*PI); d=r*q.random()**.6; z=max(0,h*(1-d/r))*q.uniform(.35,1.); m=mats[min(len(mats)-1,int(q.random()**1.7*len(mats)))]; S=np.array([.22,.13,.10])*q.uniform(.6,1.5)*s/.17*k
        w=q.uniform(-1,1,3)*[.7,.7,3]; R=rz(w[2])@rx(w[0])@ry(w[1]); S=np.round(S/.04)*.04+.02
        L.box(m,V(*c)+V(d*math.cos(a),d*math.sin(a),z+.02),S,rot=R,bev=.012 if L.lod==0 and i%2 else 0,key='rub%s%d'%(m,i%6),nv=1,jit=.2)
    for i in range(beams if L.lod<2 else 0):
        a=q.uniform(0,2*PI); l=q.uniform(.6,1.2); p=V(*c)+V(math.cos(a)*r*.3,math.sin(a)*r*.3,h*.55); d=nrm(V(math.cos(a+q.uniform(-1,1)),math.sin(a),q.uniform(-.1,.6))); L.beam('char',p-d*l*.4,p+d*l*.6,.08,.09,key='rubbeam')
def mound(L,c,r,h,key='mound',mat='earth'):
    n={0:14,1:9,2:6,3:4}[L.lod]; a=np.linspace(0,2*PI,n+1); T=np.linspace(0,1,4 if L.lod<2 else 2); q=rnd(key); w=1+.16*np.sin(a*3+1)+.1*np.sin(a*5+2)
    Q=np.array([[V(*c)+V(math.cos(x)*r*k*(1-t),math.sin(x)*r*k*(1-t),h*math.sin(t*PI/2)-.03*(t==0)) for x,k in zip(a,w)] for t in T]); L.grid(L.A(key,2*r,r,mat),Q)
def floors(L,b,zs,mat='plank'):
    """plank floors, seen when the walls are open"""
    x0,x1,y0,y1=b
    if L.look in('final','s1') or L.lod>(1 if L.eco else 2): return
    for i,z in enumerate(zs):
        if z>L.top+.05: continue
        L.panel('floor%d'%(x1*100),(x0+.05,y0+.05,z),(1,0,0),(0,1,0),sg.box(0,0,x1-x0-.1,y1-y0-.1),.05,mat,back=mat,rim=mat,far=False,cut=hole_cut(L.dmg,.5,.11) if L.dmg else None,dens=.6)
        if L.lod<(1 if L.eco else 2):
            for j in range(1,5):
                y=y0+(y1-y0)*j/5
                if L.gone(((x0+x1)/2,y,z),-.2): continue
                L.beam('char' if L.look=='damaged' else 'timber',(x0+.1,y,z-.09),(x1-.1,y,z-.09),.07,.09,key='joist%d'%(x1*100-x0*100))
def frame_posts(L,b,z0,z1,n=(3,3),mat='rawwood'):
    """raw timber frame standing above half-built walls"""
    x0,x1,y0,y1=[v+d for v,d in zip(b,(.09,-.09,.09,-.09))]
    for sd in 'frbl' if L.lod<3 else 'fb':
        B=(x0,x1,y0,y1); W=wlen(sd,B); k=n[0] if sd in 'fb' else n[1]
        with onwall(L,sd,B):
            for i in range(k if L.lod<3 else 1): L.beam(mat,(W*i/k,0,z0),(W*i/k,0,z1),.08,.08,key='fpost')
            L.beam(mat,(0,0,z1),(W,0,z1),.09,.09,key='fplate%d'%(W*10))
            if L.lod<2: L.beam(mat,(.05,0,z1-.45),(.42,0,z1-.04),.05,.05,key='fbrace'); L.beam(mat,(W-.05,0,z1-.45),(W-.42,0,z1-.04),.05,.05,key='fbrace')
def setup(L,holes,s1=.4,s2=1.5):
    """what is missing in this look"""
    if L.look=='damaged': L.dmg=holes
    L.top={'s1':s1,'s2':s2}.get(L.look,99)
