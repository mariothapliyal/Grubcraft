"""python lay.py TOOLS OUT unit: the men's halves for what each man holds, by lay_weapons.py (assets-src/units-hd/tools, branch claude/project-thread-hswuuu)."""
import sys,os
tools,out,u=sys.argv[1:4]; sys.argv=sys.argv[:1]; sys.path.insert(0,tools)
import lay_weapons as lw
import json,struct
class Bare(lw.Model):
    """A file of clips alone, with no mesh."""
    def __init__(s,path):
        b=open(path,'rb').read(); n=struct.unpack('<I',b[12:16])[0]; s.j=json.loads(b[20:20+n]); s.b=bytearray(b); s.base=28+n; s.path=path; N=s.j['nodes']; s.par={c:i for i,x in enumerate(N) for c in x.get('children',[])}; s.name=[x.get('name',str(i)) for i,x in enumerate(N)]; s.order=[]
        while len(s.order)<len(N): s.order+=[i for i in range(len(N)) if i not in s.order and (i not in s.par or s.par[i] in s.order)]
        s.clips={a['name']:a for a in s.j['animations']}
full,bare=lw.model,{}
def model(p):
    if 'victims-6' not in p: return full(p)
    if p not in bare: bare[p]=Bare(p)
    return bare[p]
lw.model=model
lw.E=out+'/ember-men/'; lw.SRC=['ember-men-victims-6']; lw.src=lambda f: lw.E+'ember-men-victims-6.glb'
J={'yumi':[('Wrist.L','weapon')],'pikes':[('Weapon','weapon')],'militia':[('Weapon','weapon'),('Shield','shield')],'wardens':[('Weapon','weapon'),('Shield','shield')]}
if u=='ember':
    old=os.path.exists; lw.ember()
else:
    lw.L=out+'/lay-'+u+'/'; os.makedirs(lw.L+'foes',exist_ok=True); lw.unit(u,J[u])
    n=os.path.basename(lw.BODY[u][0]); os.rename(f'{lw.L}foes/{n}-deaths-fixed.glb',f'{out}/foes/{n}-deaths-2-fixed.glb')
def beat(path):
    """lay_weapons.py rounds its times to four places, which can make a clip a frame longer than its killer's half: back on the 30ths."""
    import numpy as np
    b=bytearray(open(path,'rb').read()); n=struct.unpack('<I',b[12:16])[0]; j=json.loads(b[20:20+n]); base=28+n
    for i in {s['input'] for a in j['animations'] for s in a['samplers']}:
        a=j['accessors'][i]; v=j['bufferViews'][a['bufferView']]; o=base+v.get('byteOffset',0)+a.get('byteOffset',0); t=np.frombuffer(bytes(b[o:o+4*a['count']]),'<f4'); b[o:o+4*a['count']]=(np.round(t.astype(float)*30)/30).astype('<f4').tobytes()
    open(path,'wb').write(b)
beat(lw.E+'ember-men-victims-6-fixed.glb' if u=='ember' else f'{out}/foes/{n}-deaths-2-fixed.glb')
