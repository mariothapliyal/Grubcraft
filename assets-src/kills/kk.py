"""Matched-kill toolkit: glTF rigs in numpy. Y up, a model faces +Z.
Quaternions are x y z w. A pose is (T, R, S): arrays over the glb's nodes."""
import json, struct, numpy as np, os
M = os.environ.get('KK_MODELS', os.path.expanduser('~/m'))
FPS = 30
def qmul(a, b):
    a, b = np.asarray(a, float), np.asarray(b, float)
    x1,y1,z1,w1 = np.moveaxis(a,-1,0); x2,y2,z2,w2 = np.moveaxis(b,-1,0)
    return np.stack([w1*x2+x1*w2+y1*z2-z1*y2, w1*y2-x1*z2+y1*w2+z1*x2,
                     w1*z2+x1*y2-y1*x2+z1*w2, w1*w2-x1*x2-y1*y2-z1*z2], -1)
def qinv(q): return np.asarray(q)*[-1,-1,-1,1]
def qnorm(q): return q/np.linalg.norm(q, axis=-1, keepdims=True)
def aa(axis, deg):
    axis = np.asarray(axis, float); axis = axis/np.linalg.norm(axis); h = np.radians(deg)/2
    return np.append(axis*np.sin(h), np.cos(h))
def between(a, b):
    a = a/np.linalg.norm(a); b = b/np.linalg.norm(b); d = a@b
    if d < -0.99999:
        o = np.cross(a, [1,0,0]); o = o if np.linalg.norm(o) > .1 else np.cross(a, [0,1,0])
        return aa(o, 180)
    return qnorm(np.append(np.cross(a, b), 1+d))
def slerp(a, b, t):
    a, b = np.asarray(a, float), np.asarray(b, float); t = np.asarray(t, float)
    d = (a*b).sum(-1, keepdims=True); b = np.where(d < 0, -b, b); d = np.clip(np.abs(d), 0, 1)
    th = np.arccos(d); s = np.sin(th); t = np.broadcast_to(t, d.shape) if t.ndim else t
    small = s < 1e-5
    ss = np.where(small, 1, s)
    return qnorm(np.where(small, a+(b-a)*t, np.sin((1-t)*th)/ss*a+np.sin(t*th)/ss*b))
def qmat(q):
    x,y,z,w = np.moveaxis(np.asarray(q, float),-1,0)
    return np.stack([np.stack([1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],-1),
                     np.stack([2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],-1),
                     np.stack([2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)],-1)],-2)
def matq(m):
    m = m/np.linalg.norm(m, axis=0); t = np.trace(m)
    if t > 0: s = 2*np.sqrt(t+1); q = [(m[2,1]-m[1,2])/s,(m[0,2]-m[2,0])/s,(m[1,0]-m[0,1])/s,s/4]
    else:
        i = int(np.argmax(np.diag(m))); j=(i+1)%3; k=(i+2)%3
        s = 2*np.sqrt(max(1e-12, 1+m[i,i]-m[j,j]-m[k,k])); q=[0]*4
        q[i]=s/4; q[j]=(m[j,i]+m[i,j])/s; q[k]=(m[k,i]+m[i,k])/s; q[3]=(m[k,j]-m[j,k])/s
    return qnorm(np.array(q))
CT = {5120:'i1',5121:'u1',5122:'<i2',5123:'<u2',5125:'<u4',5126:'<f4'}
NC = {'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4,'MAT4':16}
class Glb:
    def __init__(s, path):
        b = open(path,'rb').read(); n = struct.unpack('<I', b[12:16])[0]
        s.path = path; s.j = json.loads(b[20:20+n]); s.b = b[28+n:]
    def acc(s, i):
        a = s.j['accessors'][i]; v = s.j['bufferViews'][a['bufferView']]
        c = NC[a['type']]; dt = np.dtype(CT[a['componentType']]); st = v.get('byteStride', 0) or c*dt.itemsize
        o = v.get('byteOffset',0)+a.get('byteOffset',0)
        raw = np.frombuffer(s.b, 'u1', st*(a['count']-1)+c*dt.itemsize, o)
        idx = np.arange(a['count'])[:,None]*st+np.arange(c*dt.itemsize)
        r = raw[idx].copy().view(dt).reshape(a['count'], c)
        if a.get('normalized'): r = np.maximum(r.astype(float)/np.iinfo(dt).max, -1)
        return r.astype(float) if dt.kind=='f' else r
class Rig:
    def __init__(s, slug, path=None):
        s.slug = slug; g = s.g = Glb(path or f'{M}/{slug}_lod0.glb'); j = g.j; nd = j['nodes']; n = len(nd)
        s.names = [x.get('name', f'n{i}') for i,x in enumerate(nd)]; s.ix = {a:i for i,a in enumerate(s.names)}
        s.par = [-1]*n
        for i,x in enumerate(nd):
            for c in x.get('children', []): s.par[c] = i
        s.order = []
        def go(i):
            s.order.append(i)
            for c in nd[i].get('children', []): go(c)
        for i in range(n):
            if s.par[i] < 0: go(i)
        s.rest = (np.array([x.get('translation',[0,0,0]) for x in nd], float),
                  np.array([x.get('rotation',[0,0,0,1]) for x in nd], float),
                  np.array([x.get('scale',[1,1,1]) for x in nd], float))
        s.anims = {}
        for a in j.get('animations', []): s.anims[a['name']] = a
        s.jt = j['skins'][0]['joints'] if j.get('skins') else []
        s.jnames = {s.names[i] for i in s.jt}
        s._mesh = {}
        s.scale = 1.0
    def len(s, name):
        a = s.anims[name]; return max(s.g.j['accessors'][x['input']]['max'][0] for x in a['samplers'])
    def sample(s, name, t):
        T,R,S = [x.copy() for x in s.rest]
        a = s.anims[name]
        if not hasattr(s,'_c'): s._c = {}
        if name not in s._c:
            s._c[name] = [(c['target']['node'], c['target']['path'], s.g.acc(a['samplers'][c['sampler']]['input'])[:,0],
                           s.g.acc(a['samplers'][c['sampler']]['output']), a['samplers'][c['sampler']].get('interpolation')) for c in a['channels'] if 'node' in c['target']]
        for node, path, ts, v, mode in s._c[name]:
            if path == 'weights': continue
            if mode == 'CUBICSPLINE': v = v[1::3]
            k = int(np.clip(np.searchsorted(ts, t, 'right')-1, 0, len(ts)-1)); k2 = min(k+1, len(ts)-1)
            f = 0 if k2==k else np.clip((t-ts[k])/(ts[k2]-ts[k]), 0, 1)
            if mode == 'STEP': f = 0
            if path == 'rotation': R[node] = slerp(qnorm(v[k]), qnorm(v[k2]), f)
            elif path == 'translation': T[node] = v[k]*(1-f)+v[k2]*f
            else: S[node] = v[k]*(1-f)+v[k2]*f
        return (T,R,S)
    def fk(s, pose):
        T,R,S = pose; n = len(T); W = np.zeros((n,4,4)); L = np.zeros((n,4,4))
        L[:,:3,:3] = qmat(R)*S[:,None,:]; L[:,:3,3] = T; L[:,3,3] = 1
        for i in s.order: W[i] = L[i] if s.par[i] < 0 else W[s.par[i]]@L[i]
        return W
    def p(s, pose, name, W=None): return (s.fk(pose) if W is None else W)[s.ix[name],:3,3]
    # --- posing in model space
    def turn(s, pose, name, q, W=None):
        """Turn joint `name` by model-space quaternion q about its own place."""
        i = s.ix[name]; W = s.fk(pose) if W is None else W
        pq = matq(W[s.par[i],:3,:3]) if s.par[i]>=0 else np.array([0,0,0,1.])
        pose[1][i] = qnorm(qmul(qmul(qmul(qinv(pq), q), pq), pose[1][i])); return pose
    def shift(s, pose, name, d):
        """Move joint `name` by model-space d."""
        i = s.ix[name]; W = s.fk(pose); P = W[s.par[i],:3,:3] if s.par[i]>=0 else np.eye(3)
        pose[0][i] = pose[0][i]+np.linalg.solve(P, np.asarray(d, float)); return pose
    def place(s, pose, name, pos=None, q=None):
        """Put joint at model-space position and rotation."""
        i = s.ix[name]; W = s.fk(pose); P = W[s.par[i]] if s.par[i]>=0 else np.eye(4)
        if pos is not None: pose[0][i] = np.linalg.solve(P, np.append(pos,1))[:3]
        if q is not None: pose[1][i] = qnorm(qmul(qinv(matq(P[:3,:3])), q))
        return pose
    def ik(s, pose, chain, target, pole=None, soft=.995):
        """Two-bone IK: chain (upper, lower, end); end reaches model-space target."""
        a,b,c = chain; W = s.fk(pose); A,B,C = [W[s.ix[x],:3,3] for x in chain]
        t = np.asarray(target, float); l1 = np.linalg.norm(B-A); l2 = np.linalg.norm(C-B)
        d = t-A; D = min(np.linalg.norm(d), (l1+l2)*soft); D = max(D, abs(l1-l2)*1.02+1e-4); u = d/np.linalg.norm(d)
        bend = (np.asarray(pole, float)-A) if pole is not None else (B-A)
        side = bend-(bend@u)*u
        if np.linalg.norm(side) < 1e-4: side = np.cross(u,[1,0,0])
        side /= np.linalg.norm(side)
        x = (l1*l1-l2*l2+D*D)/(2*D); h = np.sqrt(max(0,l1*l1-x*x)); B2 = A+u*x+side*h
        s.turn(pose, a, between(B-A, B2-A), W); W = s.fk(pose)
        B3,C3 = W[s.ix[b],:3,3], W[s.ix[c],:3,3]
        s.turn(pose, b, between(C3-B3, A+u*D-B3), W); return pose
    # --- mesh
    def mesh(s, lod=2):
        if lod in s._mesh: return s._mesh[lod]
        g = Glb(f'{M}/{s.slug}_lod{lod}.glb') if lod else s.g; j = g.j; V=[];F=[];J=[];Wt=[];N=0; ib=None
        nm = [x.get('name') for x in j['nodes']]
        for ni,x in enumerate(j['nodes']):
            if 'mesh' not in x: continue
            sk = j['skins'][x['skin']] if 'skin' in x else None
            for pr in j['meshes'][x['mesh']]['primitives']:
                v = g.acc(pr['attributes']['POSITION']); f = g.acc(pr['indices'])[:,0].astype(int).reshape(-1,3)
                if sk is not None:
                    jj = g.acc(pr['attributes']['JOINTS_0']).astype(int); ww = g.acc(pr['attributes']['WEIGHTS_0']).astype(float)
                    remap = np.array([s.ix[nm[k]] for k in sk['joints']]); jj = remap[jj]
                    if ib is None: ib = np.tile(np.eye(4),(len(s.names),1,1))
                    ib[remap] = g.acc(sk['inverseBindMatrices']).reshape(-1,4,4).transpose(0,2,1)
                else: continue
                V.append(v);F.append(f+N);J.append(jj);Wt.append(ww/ww.sum(1,keepdims=True));N+=len(v)
        s._mesh[lod] = (np.concatenate(V),np.concatenate(F),np.concatenate(J),np.concatenate(Wt),ib)
        return s._mesh[lod]
    def verts(s, pose, lod=2):
        V,F,J,Wt,ib = s.mesh(lod); K = s.fk(pose)@ib
        h = np.concatenate([V,np.ones((len(V),1))],1); out = np.zeros((len(V),3))
        for k in range(J.shape[1]): out += Wt[:,k:k+1]*np.einsum('nij,nj->ni', K[J[:,k]][:,:3], h)
        return out
    def floor(s):
        if not hasattr(s,'_fl'): s._fl = s.verts(s.rest, 2)[:,1].min()
        return s._fl
def copy(p): return tuple(x.copy() for x in p)
def mix(a, b, t, only=None):
    out = copy(a); idx = slice(None) if only is None else only
    out[0][idx] = a[0][idx]*(1-t)+b[0][idx]*t; out[2][idx] = a[2][idx]*(1-t)+b[2][idx]*t
    out[1][idx] = slerp(a[1][idx], b[1][idx], t); return out
def smooth(x): x = np.clip(x,0,1); return x*x*(3-2*x)
def ease_in(x): x = np.clip(x,0,1); return x*x
def ease_out(x): x = np.clip(x,0,1); return 1-(1-x)**2
def lin(x): return np.clip(x,0,1)
def curve(keys, f, ease=smooth):
    """keys: [(frame, value[, ease])], value a number or array."""
    if f <= keys[0][0]: return np.asarray(keys[0][1], float)
    for a,b in zip(keys, keys[1:]):
        if f <= b[0]:
            e = b[2] if len(b)>2 else ease; t = e((f-a[0])/(b[0]-a[0]))
            return np.asarray(a[1],float)*(1-t)+np.asarray(b[1],float)*t
    return np.asarray(keys[-1][1], float)
def poses(keys, f, ease=smooth):
    """keys: [(frame, pose[, ease])]"""
    if f <= keys[0][0]: return copy(keys[0][1])
    for a,b in zip(keys, keys[1:]):
        if f <= b[0]:
            e = b[2] if len(b)>2 else ease; return mix(a[1], b[1], float(e((f-a[0])/(b[0]-a[0]))))
    return copy(keys[-1][1])
# --- writing a library glb: nodes, no meshes
def write(rig, path, clips):
    """clips: {name: [pose per frame]} at FPS."""
    j = {'asset':{'version':'2.0','generator':'grubcraft kill toolkit'},'nodes':[], 'scenes':[{'nodes':[]}],'scene':0,
         'animations':[],'accessors':[],'bufferViews':[],'buffers':[{}]}
    keep = [i for i in range(len(rig.names)) if 'mesh' not in rig.g.j['nodes'][i]]; mp = {i:k for k,i in enumerate(keep)}
    for i in keep:
        x = {k:v for k,v in rig.g.j['nodes'][i].items() if k in ('name','translation','rotation','scale')}
        ch = [mp[c] for c in rig.g.j['nodes'][i].get('children',[]) if c in mp]
        if ch: x['children'] = ch
        j['nodes'].append(x)
        if rig.par[i] < 0: j['scenes'][0]['nodes'].append(mp[i])
    buf = bytearray()
    def acc(a, ty, mm=False):
        a = np.ascontiguousarray(a, '<f4'); j['bufferViews'].append({'buffer':0,'byteOffset':len(buf),'byteLength':a.nbytes})
        r = {'bufferView':len(j['bufferViews'])-1,'componentType':5126,'count':len(a),'type':ty}
        if mm: r['min']=[float(a.min())]; r['max']=[float(a.max())]
        buf.extend(a.tobytes()); j['accessors'].append(r); return len(j['accessors'])-1
    for name, fr in clips.items():
        t = acc(np.arange(len(fr))/FPS,'SCALAR',True); an = {'name':name,'channels':[],'samplers':[]}
        for i in keep:
            if rig.names[i] not in rig.jnames: continue
            for k,path_ in ((0,'translation'),(1,'rotation'),(2,'scale')):
                v = np.stack([p[k][i] for p in fr])
                if k == 1:
                    for a in range(1,len(v)):
                        if v[a]@v[a-1] < 0: v[a] = -v[a]
                if k == 2 and np.allclose(v, rig.rest[2][i], atol=1e-5): continue
                an['samplers'].append({'input':t,'interpolation':'LINEAR','output':acc(v,'VEC4' if k==1 else 'VEC3')})
                an['channels'].append({'sampler':len(an['samplers'])-1,'target':{'node':mp[i],'path':path_}})
        j['animations'].append(an)
    j['buffers'][0]['byteLength'] = len(buf); js = json.dumps(j,separators=(',',':')).encode(); js += b' '*(-len(js)%4)
    while len(buf)%4: buf.append(0)
    with open(path,'wb') as f:
        f.write(struct.pack('<4sII',b'glTF',2,28+len(js)+len(buf))+struct.pack('<I4s',len(js),b'JSON')+js+struct.pack('<I4s',len(buf),b'BIN\0')+buf)
# --- pictures
import cv2
def draw(parts, cam, size=(420,340), ppu=70, centre=(0,1.2,1.0)):
    """parts: [(verts, faces, bgr)] in scene space; cam 'side','front','top','q'."""
    w,h = size; img = np.full((h,w,3), 235, np.uint8)
    yaw, pitch = {'side':(-90,8),'q':(-50,20),'q2':(-130,20),'top':(-90,80),'front':(180,10)}[cam]
    Rm = qmat(qmul(aa([1,0,0],pitch), aa([0,1,0],-yaw-180)))
    P=[];C=[];D=[]
    fl = np.array([[-4,0,-4],[4,0,-4],[4,0,6],[-4,0,6]],float)
    v = (fl-centre)@Rm.T; cv2.fillPoly(img,[np.int32(np.stack([w/2+v[:,0]*ppu,h/2-v[:,1]*ppu],1))],(205,215,210))
    L = np.array([.35,.8,.45]); L/=np.linalg.norm(L)
    for V,F,col in parts:
        v = (V-centre)@Rm.T; a,b,c = [v[F[:,k]] for k in range(3)]
        n = np.cross(b-a,c-a); ln = np.linalg.norm(n,axis=1)+1e-12
        ok = n[:,2] > 0; n = (n/ln[:,None])[ok]; tri = np.stack([a,b,c],1)[ok]
        sh = .45+.55*np.clip(n@L,0,1); P.append(tri); D.append(tri[:,:,2].mean(1)); C.append(np.clip(np.outer(sh,col),0,255))
    P=np.concatenate(P);C=np.concatenate(C);D=np.concatenate(D); xy=np.int32(np.stack([w/2+P[:,:,0]*ppu,h/2-P[:,:,1]*ppu],-1)*16)
    for k in np.argsort(D): cv2.fillConvexPoly(img, xy[k], C[k].tolist(), shift=4)
    return img
def sheet(rows, path, cols=6):
    ims = [x for x in rows]; h,w = ims[0].shape[:2]; n = -(-len(ims)//cols)
    out = np.full((n*h,cols*w,3),255,np.uint8)
    for k,i in enumerate(ims): out[k//cols*h:(k//cols+1)*h, k%cols*w:(k%cols+1)*w] = i
    cv2.imwrite(path,out)
def label(im, t): cv2.putText(im,t,(6,18),0,.5,(0,0,180),1,cv2.LINE_AA); return im
