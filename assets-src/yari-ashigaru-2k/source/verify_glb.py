import json,struct,sys,numpy as np
def load(p):
    d=open(p,'rb').read(); n=struct.unpack_from('<I',d,12)[0]; g=json.loads(d[20:20+n]); return d,g,20+n+8
def acc(d,g,off,i):
    a=g['accessors'][i]; bv=g['bufferViews'][a['bufferView']]
    comp={5126:np.float32,5123:np.uint16,5121:np.uint8,5125:np.uint32}[a['componentType']]
    nn={'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4,'MAT4':16}[a['type']]
    st=off+bv.get('byteOffset',0)+a.get('byteOffset',0); stride=bv.get('byteStride',0); isz=np.dtype(comp).itemsize*nn
    if stride and stride!=isz:
        raw=np.frombuffer(d,np.uint8,a['count']*stride,st).reshape(a['count'],stride)[:,:isz]; return np.frombuffer(raw.tobytes(),comp).reshape(a['count'],nn)
    return np.frombuffer(d,comp,a['count']*nn,st).reshape(a['count'],nn)
a_d,a_g,a_o=load(sys.argv[1]); b_d,b_g,b_o=load(sys.argv[2])
def names(g): return [g['nodes'][j]['name'] for j in g['skins'][0]['joints']]
print('joints same names/order:',names(a_g)==names(b_g), len(names(a_g)), len(names(b_g)))
ia=acc(a_d,a_g,a_o,a_g['skins'][0]['inverseBindMatrices']); ib=acc(b_d,b_g,b_o,b_g['skins'][0]['inverseBindMatrices'])
print('inverse bind max diff:',float(np.abs(ia-ib).max()))
def nodeinfo(g): return {n['name']:(n.get('translation'),n.get('rotation'),n.get('scale'),n.get('children')) for n in g['nodes'] if 'mesh' not in n}
na,nb=nodeinfo(a_g),nodeinfo(b_g); mx=0
for k in na:
    for t in range(3):
        x=na[k][t]; y=nb.get(k,(None,)*4)[t]
        if x is None and y is None: continue
        mx=max(mx,float(np.abs(np.array(x if x else [0])-np.array(y if y else [0])).max()))
print('bone rest transform max diff:',mx, 'missing',[k for k in na if k not in nb])
print('children same:',all(na[k][3]==nb[k][3] for k in na))
print('anims:',len(a_g['animations']),len(b_g['animations']),sorted(x['name'] for x in a_g['animations'])==sorted(x['name'] for x in b_g['animations']))
for lab,g,d,o in (('old',a_g,a_d,a_o),('new',b_g,b_d,b_o)):
    p=g['meshes'][0]['primitives'][0]; at=p['attributes']
    P=acc(d,g,o,at['POSITION']); W=acc(d,g,o,at['WEIGHTS_0']).astype(float)
    if g['accessors'][at['WEIGHTS_0']]['componentType']!=5126: W/= {5121:255.,5123:65535.}[g['accessors'][at['WEIGHTS_0']]['componentType']]
    print(lab,'meshes',len(g['meshes']),g['meshes'][0]['name'],'mats',[m['name'] for m in g['materials']],'prims',len(g['meshes'][0]['primitives']),'tris',g['accessors'][p['indices']]['count']//3,'verts',len(P),'attrs',sorted(at),'wsum',float(W.sum(1).min()),float(W.sum(1).max()),'maxinf',int((W>1e-4).sum(1).max()),'bounds',P.min(0).round(3),P.max(0).round(3), 'imgs',len(g.get('images',[])))
