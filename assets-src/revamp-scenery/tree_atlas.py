"""The one 4K texture set every tree uses. Left top: bark columns. Right top: leaf cards.
Lower half: pictures of the whole trees for the farthest level (written by impostors.py)."""
import sys,os,cv2,math,numpy as np
from cards import *

N=4096
CELLS=dict(oak1=(0,0,1,1),oak2=(1,0,1,1),birch1=(2,0,1,1),birch2=(3,0,1,1),alder1=(0,1,1,1),alder2=(1,1,1,1),pine1=(2,1,1,1),pine2=(3,1,1,1),
  fir1=(0,2,1,1),fir2=(1,2,1,1),willow1=(2,2,1,2),willow2=(3,2,1,2),dead=(0,3,1,1),pinepad=(1,3,1,1))
BARKS=dict(oak=(0,512),pine=(512,512),birch=(1024,256),willow=(1280,256),dead=(1536,256),wood=(1792,256))

def leaves():
    oak=leafset('LeafSet016'); oval=leafset('LeafSet024'); hz=leafset('LeafSet014'); wil=leafset('LeafSet013'); fir=leafset('LeafSet019',rot=1)
    b=['#8a4a1c','#a8621f','#b9812a','#6f3a1a']; brown=lambda ls:[tint(l,srgb('#1d1713'),1.) for l in ls[:2]]
    L={}
    L['oak']=dict(spring=sum_leaves(oak,['#8ea43f','#7c9a3a'],.75),summer=sum_leaves(oak,['#4f6d2a','#5b7a2e','#43602a'],.85),autumn=sum_leaves(oak,b,.92),charred=brown(oak))
    L['birch']=dict(spring=sum_leaves(hz,['#9db84c','#8fae48'],.7),summer=sum_leaves(hz,['#6c8f38','#789a3e','#5d8034'],.8),autumn=sum_leaves(hz,['#d9a82a','#c98f20','#e0bb45'],.9),charred=brown(hz))
    L['alder']=dict(spring=sum_leaves(oval,['#6f9440','#7a9d44'],.7),summer=sum_leaves(oval,['#33552a','#3d6130','#2c4a28'],.8),autumn=sum_leaves(oval,['#7d7a2e','#9a8431','#5f6a2d'],.85),charred=brown(oval))
    L['willow']=dict(spring=sum_leaves(wil,['#a3b355','#93a84c'],.75),summer=sum_leaves(wil,['#6f8748','#7d9452','#607a42'],.85),autumn=sum_leaves(wil,['#c4a53a','#a8923a','#d0b44c'],.9),charred=brown(wil))
    f=lambda c:sum_leaves(fir,c,.75); fs=f(['#3a5c38','#456a40','#325034'])
    L['fir']=dict(spring=f(['#3d6138','#48703c','#2f5032']),summer=fs,autumn=f(['#3d5a36','#48623a','#345032']),winter=f(['#365440','#405c48','#304c38']),snow=fs,charred=brown(fir))
    def P(c,s0=0): return [tuft_leaf(c,seed=s0+i) for i in range(5)]
    ps=P(['#647f46','#738c50','#50703c','#84925a'])
    L['pine']=dict(spring=P(['#6d8c48','#7c9a50','#557542']),summer=ps,autumn=P(['#6a7c42','#80844c','#596a3a','#9a8248']),winter=P(['#5a7046','#667c4c','#4b623c']),snow=ps,charred=[tuft_leaf(['#1c1612','#2a1f17'],n=26)])
    return L

def fir_layout(seed,w=512,h=512):
    """A flat fir bough: fans of scanned sprays either side of the stem, drooping at the tips."""
    r=np.random.default_rng(seed); main=curve((w*.5,h*.985),0,h*.55,r.uniform(-.12,.12),14); st=[(main,5,2)]; lv=[]
    for i in range(15):
        t=.02+.96*i/14; p=main[min(14,int(t*14))]
        for sd in(-1,1): lv.append((p[0],p[1],sd*(1.2-.75*t+r.uniform(-.12,.12)),(1.18-.45*t)*r.uniform(.85,1.1),r.random(),int(r.integers(1e6))))
    lv.append((main[-1][0],main[-1][1],0,1.05,.5,1)); return st,lv
def willow_layout(seed,w=512,h=1024):
    """Hanging whips. The card's foot (bottom) is where it hangs from, so v runs down the whip."""
    r=np.random.default_rng(seed); st=[]; lv=[]
    for i in range(7):
        x=w*(.14+.12*i)+r.uniform(-12,12); L=h*r.uniform(.68,.95); c=curve((w*.5+(x-w*.5)*.35,h*.99),(x-w*.5)/w*.9,L,-(x-w*.5)/w*1.3,24); st.append((c,2.6,1.))
        for j in range(34):
            u=.05+.95*j/33; k=min(24,int(u*24)); q=c[k]; lv.append((q[0],q[1],(1 if j%2 else -1)*r.uniform(.25,.6),r.uniform(.8,1.15),r.random(),int(r.integers(1e6))))
    r.shuffle(lv); return st,[tuple([*l[:5],int(l[5])]) for l in lv]
def pad_layout(seed,w=512,h=512):
    r=np.random.default_rng(seed); st,lv=branch(w,h,seed,1.25,11,6,.45); return st,lv

def card_table(L):
    B=branch
    return dict(
     oak1=(512,512,B(512,512,11,twigs=13,leaves=11),L['oak'],.115,'#5a4c3e',{}), oak2=(512,512,B(512,512,12,1.1,12,11,.46),L['oak'],.12,'#5a4c3e',{}),
     birch1=(512,512,B(512,512,13,.75,12,11,.42,.35),L['birch'],.085,'#4a3a30',{}), birch2=(512,512,B(512,512,14,.95,13,11,.44,.4),L['birch'],.088,'#4a3a30',{}),
     alder1=(512,512,B(512,512,15,.8,12,10,.4),L['alder'],.10,'#4b4038',{}), alder2=(512,512,B(512,512,16,1.,12,10,.44),L['alder'],.105,'#4b4038',{}),
     pine1=(512,512,B(512,512,17,.75,8,5,.36),L['pine'],.21,'#6a4a34',{}), pine2=(512,512,B(512,512,18,1.,9,5,.42),L['pine'],.2,'#6a4a34',{}),
     pinepad=(512,512,pad_layout(19),L['pine'],.17,'#5e4636',{}),
     fir1=(512,512,fir_layout(20),L['fir'],.40,'#4c3a2c',{}), fir2=(512,512,fir_layout(21),L['fir'],.36,'#4c3a2c',{}),
     willow1=(512,1024,willow_layout(22),L['willow'],.075,'#8a7a48',{}), willow2=(512,1024,willow_layout(23),L['willow'],.07,'#8a7a48',{}),
     dead=(512,512,B(512,512,24,.9,8,5,.42),{},.13,'#8a7f72',{}))

def noise(h,w,cy,cx,r):   # wraps in x
    q=r.random((cy+3,cx)).astype(np.float32); q=np.hstack([q,q,q]); q=cv2.resize(q,(w*3,h),interpolation=cv2.INTER_CUBIC); return q[:,w:2*w]
def tex(name,k): 
    f=glob.glob(f'{S}/acg/{name}/*{k}*'); return cv2.imread(f[0])[...,::-1].astype(np.float32)/255 if f else None
def column(name,w,rep,h=2048):
    """One bark column: the scan once round the trunk, repeated upwards."""
    out=[]
    for k in('Color','NormalGL','Roughness','AmbientOcclusion','Displacement'):
        t=tex(name,k); 
        if t is None: out.append(None); continue
        t=cv2.resize(t,(w,-(-h//rep)),interpolation=cv2.INTER_AREA); out.append(np.vstack([t]*rep)[:h])
    c,n,ro,ao,d=out
    if ao is None: ao=np.clip(.45+.9*d,0,1)
    return c,n*2-1,ro[...,:1],ao[...,:1]
def relief(hgt,k):
    gx=(np.roll(hgt,-1,1)-np.roll(hgt,1,1))*k; gy=(np.roll(hgt,-1,0)-np.roll(hgt,1,0))*k
    n=np.stack([-gx,gy,np.ones_like(gx)],-1); return n/np.linalg.norm(n,axis=-1,keepdims=True)

def barks():
    r=np.random.default_rng(5); C={}
    yy=np.linspace(1,0,2048,dtype=np.float32)[:,None,None]   # 1 at the top of the picture = top of trunk
    def macro(w): return (.55*noise(2048,w,9,3,r)+.45*noise(2048,w,34,8,r))[...,None]
    def moss(c,n,ro,w,top,amt,col='#59692c'):
        m=tex('Moss002','Color'); m=np.vstack([cv2.resize(m,(w,1024))]*2); m=m/m.mean((0,1))*srgb(col)
        k=np.clip((top-yy)*3+(macro(w)-.5)*3.2*amt,0,1)*amt; return c*(1-k)+np.clip(m,0,1)*k,n*(1-.5*k)+np.array([0,0,1])*.5*k,ro*(1-k)+.95*k
    c,n,ro,ao=column('Bark001',512,4); c=c*srgb('#d8c4ab')*(.72+.55*macro(512)); c,n,ro=moss(c,n,ro,512,.16,.75); C['oak']=(c,n,ro,ao)
    c,n,ro,ao=column('Bark014',512,3); up=np.clip((yy-.35)*2.2,0,1); c=c*(.7+.6*macro(512)); g=c.mean(-1,keepdims=True); c=(c*(1-up)+g*srgb('#c98a62')*1.7*up); C['pine']=(np.clip(c,0,1),n,ro,ao)
    # birch: scanned smooth bark bleached, with painted lenticels and black splits
    c,n,ro,ao=column('Bark010',256,6); g=c.mean(-1,keepdims=True); g=g/g.mean(); w=256
    c=np.clip(srgb('#d9d4c8')*(.8+.25*g)*(.86+.28*macro(w)),0,1); hg=np.ones((2048,w),np.float32)
    for i in range(520):
        x,y=r.integers(w),r.integers(2048); L=int(r.integers(5,38)); T=int(r.integers(1,4)); 
        for dx in(-w,0,w): cv2.ellipse(hg,(int(x+dx),int(y)),(L,T),0,0,360,float(r.uniform(.25,.7)),-1,cv2.LINE_AA)
    for i in range(13):
        x,y=r.integers(w),int(2047-2047*r.random()**1.7); 
        for dx in(-w,0,w):
            if dx==-w: th=np.linspace(0,6.28,16)[:-1]; P0=np.stack([x+np.cos(th)*r.uniform(12,30)*r.uniform(.6,1.2,15),y+np.sin(th)*r.uniform(5,14)*r.uniform(.4,1.4,15)],1).astype(np.int32)
            cv2.fillPoly(hg,[P0+np.array([dx,0],np.int32)],.15,cv2.LINE_AA)
    base=np.clip((.10-yy[...,0])*9+(noise(2048,w,60,8,r)-.5)*1.6,0,1); hg=hg*(1-.8*base)
    H=hg[...,None]; c=c*H+srgb('#28221e')*(1-H)*(.7+.6*macro(w)); n=n*.6+relief(hg,1.6)*.6; C['birch']=(c,n,ro*.8,ao*(.6+.4*H))
    c,n,ro,ao=column('Bark013',256,5); g=c.mean(-1,keepdims=True); c=(.45*c+.55*g*srgb('#cdbb9c')*1.1); g2=c.mean(-1,keepdims=True); c=(g2+(c-g2)*.45)*.85*(.7+.55*macro(256)); c,n,ro=moss(c,n,ro,256,.2,.5); C['willow']=(c,n,ro,ao)
    c,n,ro,ao=column('Bark015',256,3); g=c.mean(-1,keepdims=True); c=np.clip(g*srgb('#d6ccbd')*1.35*(.7+.55*macro(256)),0,1); C['dead']=(c,n,ro,ao)
    # wood: top 256 square = cut end with rings; below, split pale wood
    c,n,ro,ao=column('Bark015',256,4); g=c.mean(-1,keepdims=True); c=np.clip(srgb('#c79a62')*(.55+1.0*g/g.mean()*.45),0,1)
    y,x=np.mgrid[0:256,0:256].astype(np.float32); q=np.hypot(x-131,y-124); w8=cv2.resize(r.random((7,7)).astype(np.float32),(256,256),interpolation=cv2.INTER_CUBIC)
    ring=.5+.5*np.sin((q+w8*16)*.62); an=np.arctan2(y-124,x-131); crack=np.clip(1-np.abs(np.sin(an*2.5+w8*2))*q*.10,0,1)*np.clip(q/30,0,1)
    e=(srgb('#caa06a')*(.72+.3*ring[...,None])*(1.05-.0022*q[...,None])); e=e*(1-.65*crack[...,None]); rim=np.clip((q-112)/8,0,1)[...,None]; e=e*(1-rim)+srgb('#4a3a2c')*rim
    c[:256]=e; n[:256]=relief(ring*.3-crack,1.2); C['wood']=(c,n,ro,ao)
    return C

def main():
    OUT=sys.argv[1]; os.makedirs(OUT,exist_ok=True)
    alb={s:np.zeros((N,N,4),np.float32) for s in STATES}; nrm=np.zeros((N,N,3),np.float32); nrm[...,2]=1; orm=np.ones((N,N,3),np.float32)*[1,.8,0]
    for k,(c,n,ro,ao) in barks().items():
        x,w=BARKS[k]; R=np.s_[0:2048,x:x+w]; nrm[R]=n; orm[R]=np.concatenate([ao,ro,ro*0],-1)
        for s in STATES:
            q=c
            if s=='charred':
                g=c.mean(-1,keepdims=True); rr=np.random.default_rng(3); m=noise(2048,w,50,8,rr)[...,None]; q=g/g.mean()*srgb('#211c19')*(.6+.8*m); q=q+np.clip((m-.72)*4,0,1)*srgb('#6a6560')*.5*np.clip(g/g.mean()-.7,0,1)
            if s=='snow':
                rr=np.random.default_rng(4); m=.75*np.clip((noise(2048,w,170,22,rr)[...,None]*.7+.3*noise(2048,w,40,6,rr)[...,None]+.35*ao-.92)*5,0,1)*np.clip((np.cos(np.linspace(0,2*np.pi,w))[None,:,None]+.3),0,1); q=c*.9*(1-m)+np.array([.88,.92,.96])*m
            alb[s][R]=np.dstack([np.clip(q,0,1),np.ones((2048,w,1),np.float32)])
    L=leaves()
    for name,(w,h,lay,lv,size,bk,kw) in card_table(L).items():
        cx,cy,cw,ch=CELLS[name]; x,y=2048+cx*512,cy*512; R=np.s_[y:y+h,x:x+w]
        for s in STATES:
            rgb,n,a=paint(w,h,lay,lv,size,bk,s,7+cx+cy*4,**kw); m=np.zeros_like(a); m[4:-1,4:-4]=1; a=a*m
            alb[s][R]=np.dstack([rgb,a])
            if s==('summer' if name!='dead' else 'winter'): nrm[R]=n; orm[R]=np.dstack([np.clip(.55+.5*cv2.GaussianBlur(rgb.mean(-1),(0,0),6)/max(.05,rgb.mean()),0,1),np.full_like(a,.72),a*0])
        print(name,flush=True)
    nrm/=np.maximum(np.linalg.norm(nrm,axis=-1,keepdims=True),1e-4)
    w8=lambda f,q:cv2.imwrite(f'{OUT}/{f}.png',(np.clip(q,0,1)*255+.5).astype('uint8')[...,[2,1,0]+([3] if q.shape[2]==4 else [])],[cv2.IMWRITE_PNG_COMPRESSION,4])
    for s in STATES: w8('albedo_'+s,alb[s])
    w8('normal',nrm*.5+.5); w8('orm',orm)
if __name__=='__main__': main()
