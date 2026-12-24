"""scenes.py MODELS_DIR OUT_DIR [bridge bend weir ramp field]: assembled previews, pieces laid as the game lays them"""
import sys,os,subprocess,math
D,O=sys.argv[1:3]; H=os.path.dirname(os.path.abspath(__file__)); lod=os.environ.get('LOD','0'); W,Hh,N=os.environ.get('RES','1500,850,40').split(',')
def go(n,items,cam,**e):
    s=';'.join('%s/%s_lod%s.glb@%s'%(D,('%s/%s'%(k,k+('_'+p if p else ''))),lod,','.join('%.4f'%v for v in a)) for k,p,*a in items)
    subprocess.run([sys.executable,H+'/render.py',f'{O}/{n}.png',W,Hh,N,s,cam,'.02,.06,.32'],env=dict(os.environ,**e),stdout=subprocess.DEVNULL,check=True)
def bridge():
    I=[]; lv=lambda y:1 if y<2 else 2 if y<4 else 3      # the three levels side by side, two lanes wide
    for y in range(-3,7):
        l=1 if y<1 else 2 if y<4 else 3
        for x in(0,1):
            d='deck-'+('broken' if (x,y)==(1,-1) else 'abca'[(x*2+y*3)%4]); I.append(('bridge',d,x,y,0)); I+=[('bridge','stringer',x-.3,y,0),('bridge','stringer',x+.3,y,0)]
            if y==-3: I.append(('bridge','abutment',x,y,0,.1))
            elif y%2==0 or y==6: I.append(('bridge',f'pier-l{l}-mid',x,y,0,.10-.10+.0))
        if l==3 and y%2==0: I.append(('bridge','cutwater-mid',1.5,y,0))
        for x,r in((1,0),(0,180)):
            I.append(('bridge','rail' if (y+x)%3 else 'rail-rope',x,y,r)); I.append(('bridge','lantern-post' if y%4==0 else 'rail-post',x,y-.5 if r==0 else y-.5,r))
    go('bridge',I,'5.4,-4.6,2.9>.7,1.2,-.1@36',GZ='-1.1',WZ='-.02'); 
def bend():
    I=[]; n=9; R=4.5
    for i in range(n):       # today's bent bridge: the same lane tiles turned a little each step
        a=i/(R+1)
        for lane in(0,1):
            r=R+lane; x=-R+r*math.cos(a); y=r*math.sin(a)-2; t=math.degrees(a); I.append(('bridge','deck-'+'abc'[(i+lane)%3],x,y,t)); I.append(('bridge','rail',x,y,t+(0 if lane else 180))); I.append(('bridge','lantern-post' if i%4==0 else 'rail-post',x,y,t+(0 if lane else 180)))
            if i%2==0: I.append(('bridge','pier-l3-mid',x,y,t)); lane and I.append(('bridge','cutwater-mid',x+.5*math.cos(a),y+.5*math.sin(a),t))
    go('bend',I,'6.2,-5.2,4.2>-.4,.4,0@38',GZ='-1.1',WZ='-.02')
def weir():
    I=[]
    for y in range(-3,4):
        for k,(x,p,r) in enumerate(((-1,'upstream',180),(0,'deck',0),(1,'sluice' if y==0 else 'downstream',0))): I.append(('weir',p+('-damaged' if y==2 and p!='sluice' else ''),x,y,r))
    go('weir',I,'5.6,-4.4,3.0>.6,-.1,.1@38',GZ='-1.5',WZ='-.75'); go('weir-top',I,'-5.2,-3.6,3.6>-.2,0,.6@40',GZ='-1.5',WZ='.35')
def ramp():
    I=[('earth-ramp','foot',0,2.6-0,0),]
    for i,p in enumerate(('deck-a','deck-b','deck-a','deck-broken')): I.append(('earth-ramp',p,0,1.1-i,0)); I+= [('earth-ramp','kerb',0,1.1-i,r) for r in(0,180)]; i%2==0 and I.extend(('earth-ramp','kerb-post',0,1.1-i,r) for r in(0,180))
    I.append(('earth-ramp','head',0,-3.15,0)); I+=[('earth-ramp','frame',0+0,4.6,0)] if 0 else []
    go('ramp',I,'6.2,6.4,4.4>0,-.6,.2@38'); go('ramp-parts',[('earth-ramp','footing',0,0,0),('earth-ramp','frame',0,1.6,0),('earth-ramp','deck-burnt',0,3.2,0),('earth-ramp','buttress',4,.5,0,.6)],'5.2,7.,3.8>.6,1.5,.1@40')
def field():
    I=[('stakes','' if y%2 else 'b',-1.6,y*1.,0) for y in range(-2,3)]+[('barricade','' if y%3 else 'b',.8,y*1.,0) for y in range(-2,2)]+[('barricade','damaged',.8,2,0),('stakes','damaged',-1.6,3,0)]
    go('field',I,'4.2,-3.6,2.0>-.2,.2,.2@40')
os.makedirs(O,exist_ok=True)
for k in sys.argv[3:] or('bridge','bend','weir','ramp','field'): globals()[k]()
