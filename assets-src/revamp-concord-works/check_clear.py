"""check_clear.py MODELS_DIR: nothing may stand above a walkway inside its lane, and the walkway keeps its height"""
import sys,json,struct,numpy as np,glob,os
def load(f):
    b=open(f,'rb').read(); n=struct.unpack('<I',b[12:16])[0]; j=json.loads(b[20:20+n]); B=b[28+n:]; a=lambda i:(lambda c,v:np.frombuffer(B,{5126:'<f4',5125:'<u4',5123:'<u2'}[c['componentType']],c['count']*{'VEC3':3,'SCALAR':1}[c['type']],v.get('byteOffset',0)))(j['accessors'][i],j['bufferViews'][j['accessors'][i]['bufferView']])
    p=j['meshes'][0]['primitives'][0]; return a(p['attributes']['POSITION']).reshape(-1,3)[a(p['indices'])].reshape(-1,3,3)
def lane_top(T,hx,z):   # highest point of triangles strictly inside |x|<hx within the row, by sampling
    r=np.random.default_rng(1); m=0; q=r.random((40,2)); q=np.where(q.sum(1,keepdims=True)>1,1-q,q); P=T[:,None,0]+q[None,:,:1]*(T[:,None,1]-T[:,None,0])+q[None,:,1:]*(T[:,None,2]-T[:,None,0]); P=np.concatenate([P.reshape(-1,3),T.reshape(-1,3)]); P=P[(np.abs(P[:,0])<hx-1e-3)]; return P[:,1].max() if len(P) else None
bad=0
for k,hx,top,tol,skip in(('bridge',.5,.28,.004,()),('weir',.5,1.,.004,('stage',)),('earth-ramp',2.5,.30,.14,('head','foot'))):
    for f in sorted(glob.glob(f'{sys.argv[1]}/{k}/*_lod*.glb')):
        n=os.path.basename(f)
        if '_piece' in n or any(s in n for s in skip) or (k=='bridge' and 'stage1' in n): continue
        in_=lane_top(load(f),2.30 if k=='earth-ramp' else hx,0); t=top+(.022 if k=='earth-ramp' else tol)
        if in_ is not None and in_>t: bad+=1; print('TOO HIGH',n,round(float(in_),3))
        if any(s in n for s in('deck-a','weir_deck_','upstream_','downstream_','sluice_')) and in_<top-.012: bad+=1; print('TOO LOW',n,in_)
print('walkways clear' if not bad else f'{bad} problems')
