"""tiles.py: preview line-up of the Grave Bank and Burial Ditch joined up on a square grid. tiles.py OUT.png bank|ditch|moat"""
import sys,os,subprocess
O=os.environ.get('OUT','/home/user/out'); H=os.path.dirname(os.path.abspath(__file__))
OP=dict(straight='NS',corner='SE',tee='NSE',cross='NSEW',end='N',lone=''); STEP=dict(N=(0,1),E=(1,0),S=(0,-1),W=(-1,0)); R='NWSE'
def lay(cells,look):
    out=[]
    for c in cells:
        op={k for k,(a,b) in STEP.items() if (c[0]+a,c[1]+b) in cells}
        for s,o in OP.items():
            t=[r for r in range(4) if {R[(R.index(q)+r)%4] for q in o}==op]
            if t: out.append((s,c[0],c[1],t[0]*90,look.get(c)))
        assert out[-1][1:3]==tuple(c),c
    return out
def main(png,which):
    if which=='bank':
        cells=[(-3,1),(-3,0),(-3,-1),(-2,-1),(-1,-1),(-1,0),(-1,1),(0,-1),(1,-1),(1,-2),(1,0),(2,-1),(3,-1),(4,-1),(4,0),(-2,1)]; cells=[c for c in cells if c!=(-2,1)]+[(-5,-1),(5.5,1.),(5.5,0),(5.5,-1),(6.7,1),(6.7,0),(6.7,-1)]; look={(-3,0):'b',(0,-1):'b',(3,-1):'b',(5.5,0):'damaged'}; f='grave-bank'; cam='-.6,-10,6.5>1.0,-.4,.1@38'
    else:
        dry=[(-6,1),(-6,0),(-6,-1),(-5,-1),(-4,-1),(-4,0),(-4,1),(-4,-2),(-3,-1),(-2,-1),(-2,0),(-2,1),(-5,1.),(-3,1)]; dry=[c for c in dry if c not in((-5,1),(-3,1))]; wet=[(x+8,y) for x,y in dry]; cells=dry+[(0,-.5)]+wet+[(-.5+.5,1.2)]; look={(-5,-1):'causeway',(3,-1):'causeway',(-2,0):'damaged',(6,0):'damaged-full',**{c:'full' for c in wet if c not in((3,-1),(6,0))},(0,1.2):'full'}; f='burial-ditch'; cam='-.8,-10.5,8.5>0,-.45,-.2@32'
    if which=='moat':    # three lines side by side dry, two full, with a crossing: how a real moat is laid
        L_=[('end',-6.5,3,180,'')]; f='burial-ditch'; cam='-1.8,-10,8>-.2,-.1,-.2@34'; L_=[]
        for x0,n,w in((-5,3,''),(0,2,'-full'),(4,1,'')):
            for i in range(n):
                k='straight' if n==1 else 'side' if i in(0,n-1) else 'middle'; r=180 if i and i==n-1 else 0
                for y in(-2,-1,0,1,2):
                    q=k if k!='straight' else ''; g=k
                    if y==0 and w: q='causeway-side'
                    elif k!='straight': q=k+w
                    elif y==0: q='damaged'
                    if y in(-2,2):     # both ends closed, the far one turned half round
                        a=y>0; kd='end' if n==1 else 'middle-end' if 0<i<n-1 else 'side-end' if (i==0)!=a else 'side-end-b'; L_.append((kd,x0+i,y,180*a,kd+w)); continue
                    L_.append((g,x0+i,y,r,q))
        lst=L_
    else: lst=lay(cells,look)
    j=[];h=[]
    for s,x,y,r,l in lst:
        n='' if s=='straight' else s
        if which=='moat': n=l; l=None
        if l=='full': n=n+'-full' if n else 'full'
        elif l: n=l
        j.append('%s/%s/%s%s_lod0.glb@%g,%g,%g'%(O,f,f,'_'+n if n else '',x,y,r)); h.append('%s,%g,%g,%g'%(s,x,y,r))
    e=dict(os.environ); which!='bank' and e.update(HOLES=';'.join(h)); subprocess.run([sys.executable,H+'/render.py',png,'1500','800','20',';'.join(j),cam],env=e,check=True)
if __name__=='__main__': main(*sys.argv[1:])
