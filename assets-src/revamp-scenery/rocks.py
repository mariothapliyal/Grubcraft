"""Rocks, old stump and fallen log from CC0 scans (Poly Haven): placed, graded per land, cut to four levels.
python rocks.py OUT [name...]"""
import bpy,sys,os,json,math,glob,cv2,numpy as np
from mathutils import Matrix,Euler,Vector
from glb import write
W=os.environ['SCN_WORK']; OUT=sys.argv[1]
# name: scan, parts [(object index, size along longest side, (x,y), sink, (rx,ry,rz) deg, (sx,sy,sz))], tris, texture size, look
R=dict(
 boulder=dict(src='namaqualand_boulder_03',parts=[(0,1.45,(0,0),.16,(0,0,20),(1,1,1.45))],tris=(1200,400,120,36),px=1024,grade=('#8f8b82',.8),lichen=.35),
 mossy_boulder=dict(src='namaqualand_boulder_04',parts=[(0,1.65,(0,0),.12,(0,0,-35),(1,1,1))],tris=(1200,400,120,36),px=1024,grade=('#77766c',.85),moss=.8),
 crag=dict(src='rock_moss_set_01',parts=[(3,1.75,(.05,.15),.25,(0,0,30),(1,.95,1.75)),(4,1.75,(-.72,-.05),.3,(0,18,100),(1,.8,1.35)),(0,1.5,(.72,-.2),.25,(8,-14,60),(.9,.8,1.25)),(2,1.05,(-.15,-.8),.2,(0,0,200),(1,1,.9)),(5,.8,(.75,-.95),.15,(0,0,280),(1,1,.9))],tris=(2600,850,250,64),px=2048,grade=('#8d8880',.75)),
 slab=dict(src='rock_moss_set_01',parts=[(1,1.7,(-.25,.1),.12,(5,4,80),(1,1,.72)),(5,1.0,(.72,-.38),.1,(-6,3,200),(1,1,.6))],tris=(1000,340,110,32),px=1024,grade=('#a39c8e',.75)),
 pebbles=dict(src='namaqualand_rocks_01',parts=[(0,.42,(-.05,.08),.05,(0,0,0),(1,1,1)),(1,.34,(.33,-.12),.03,(0,0,60),(1,1,1)),(2,.3,(-.36,-.15),.03,(0,0,140),(1,1,1)),(3,.26,(.12,-.36),.03,(0,0,10),(1,1,1)),(2,.2,(.3,.3),.02,(0,0,250),(1,1,1)),(0,.16,(-.3,.36),.02,(0,0,99),(1,1,1))],tris=(480,170,60,18),px=1024,grade=('#8c877d',.6)),
 scree=dict(src='rock_moss_set_02',parts=[(3,.52,(-.3,.3),.07,(0,0,15),(1,1,.75)),(0,.45,(.35,.18),.06,(0,0,80),(1,1,.75)),(5,.4,(.02,-.35),.05,(0,0,170),(1,1,.75)),(1,.36,(-.55,-.22),.04,(0,0,220),(1,1,.8)),(2,.34,(.6,-.38),.04,(0,0,300),(1,1,.8)),(6,.3,(.1,.62),.04,(0,0,40),(1,1,.75)),(4,.26,(-.12,.0),.03,(0,0,120),(1,1,.8)),(0,.22,(-.2,-.62),.03,(0,0,10),(1,1,.8))],tris=(800,280,96,32),px=1024,grade=('#88857d',.8)),
 stump=dict(src='tree_stump_01',parts=[(0,1.75,(0,0),.24,(0,0,0),(1,1,1.5))],tris=(1400,450,130,34),px=1024,grade=('#7a6a55',.35),moss=.3),
)
ph=lambda a:sorted(glob.glob(f'{W}/ph/{a}/*.gltf'))[0]
def srgb(h): h=h.lstrip('#'); return np.array([int(h[i:i+2],16) for i in(0,2,4)],np.float32)/255
def fbm(n,seed):
    r=np.random.default_rng(seed); f=np.zeros((n,n),np.float32)
    for c,w in((6,.4),(17,.3),(50,.2),(160,.1)): f+=w*cv2.resize(r.random((c,c)).astype(np.float32),(n,n),interpolation=cv2.INTER_CUBIC)
    return (f-f.mean())/f.std()
def build(name,s):
    bpy.ops.wm.read_factory_settings(use_empty=True); bpy.ops.import_scene.gltf(filepath=ph(s['src'])); src=[o for o in bpy.data.objects if o.type=='MESH']; objs=[]
    for i,size,(x,y),sink,rot,sc in s['parts']:
        o=src[i].copy(); o.data=src[i].data.copy(); bpy.context.scene.collection.objects.link(o); M=o.matrix_world.copy(); o.parent=None; me=o.data; me.transform(M); o.matrix_world=Matrix()
        v=np.array([q.co for q in me.vertices]); c=(v.max(0)+v.min(0))/2; k=size/(v.max(0)-v.min(0)).max(); me.transform(Matrix.Translation(-Vector(c))); me.transform(Matrix.Diagonal((k*sc[0],k*sc[1],k*sc[2],1))); me.transform(Euler([math.radians(q) for q in rot]).to_matrix().to_4x4())
        z=min(q.co.z for q in me.vertices); me.transform(Matrix.Translation((x,y,-z-sink))); objs.append(o)
    for o in src: bpy.data.objects.remove(o)
    bpy.ops.object.select_all(action='DESELECT')
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active=objs[0]; bpy.ops.object.join() if len(objs)>1 else None; o=bpy.context.view_layer.objects.active
    # nothing the ground hides
    import bmesh; bm=bmesh.new(); bm.from_mesh(o.data); bmesh.ops.delete(bm,geom=[f for f in bm.faces if max(v.co.z for v in f.verts)<-.10],context='FACES'); bm.to_mesh(o.data); bm.free()
    return o
def arrays(o):
    me=o.data; me.calc_loop_triangles(); L=np.array([t.loops[:] for t in me.loop_triangles]); vi=np.empty(len(me.loops),int); me.loops.foreach_get('vertex_index',vi); co=np.empty(len(me.vertices)*3); me.vertices.foreach_get('co',co); uv=np.empty(len(me.loops)*2); me.uv_layers[0].data.foreach_get('uv',uv); n=np.array([q.vector for q in me.corner_normals]); return co.reshape(-1,3)[vi],n,uv.reshape(-1,2),L
def occl(p,n):
    from mathutils.bvhtree import BVHTree
    return None
def main():
    for key in sys.argv[2:] or R:
        s=R[key]; nm=key.replace('_','-'); d=f'{OUT}/{nm}'; os.makedirs(d,exist_ok=True); o=build(nm,s); me=o.data
        for p in me.polygons: p.use_smooth=True
        src_n=sum(len(p.vertices)-2 for p in me.polygons); hi=arrays(o); tr=[]
        from mathutils.bvhtree import BVHTree
        tree=BVHTree.FromObject(o,bpy.context.evaluated_depsgraph_get()); r=np.random.default_rng(0); dirs=r.normal(0,1,(40,3)); dirs/=np.linalg.norm(dirs,axis=1,keepdims=True)
        for l,t in enumerate(s['tris']):
            q=o.copy(); q.data=me.copy(); bpy.context.scene.collection.objects.link(q); 
            m=q.modifiers.new('w','WELD'); m.merge_threshold=1e-5; m=q.modifiers.new('d','DECIMATE'); m.ratio=min(1,t/src_n); m.use_collapse_triangulate=True
            q.data=bpy.data.meshes.new_from_object(q.evaluated_get(bpy.context.evaluated_depsgraph_get())); q.modifiers.clear(); p,n,uv,L=arrays(q)
            K=np.round(np.concatenate([p,n,uv],1),4); _,ix,inv=np.unique(K,axis=0,return_index=True,return_inverse=True); inv=inv.ravel(); p,n,uv=p[ix],n[ix],uv[ix]; L=inv[L]
            ao=np.ones(len(p))
            for i in range(len(p)):
                h=0;c=0
                for w in dirs:
                    if w@n[i]<.1: continue
                    c+=1; z=p[i]+n[i]*.03; 
                    if tree.ray_cast(Vector(z),Vector(w),.8)[0] is not None or (w[2]<0 and z[2]+w[2]*.6<0): h+=1
                ao[i]=1-.75*h/max(c,1)
            tr.append(write(f'{d}/{nm}_lod{l}.glb',(p,n,np.stack([uv[:,0]%1.0000001,1-uv[:,1]],1),np.stack([ao,ao*0],1),L),'',nm))
        # texture work
        N=s['px']; T=lambda k:cv2.imread(glob.glob(f'{W}/ph/{s["src"]}/textures/*{k}*')[0]); rs=lambda i:cv2.resize(i,(N,N),interpolation=cv2.INTER_AREA).astype(np.float32)/255
        A,Nn,O=rs(T('diff')),rs(T('nor_gl')),(rs(T('arm')) if glob.glob(f'{W}/ph/{s["src"]}/textures/*arm*') else np.ones((N,N,3),np.float32)*[0,.85,1]); up=np.zeros((N,N),np.float32); hg=np.zeros((N,N),np.float32); p,n,uv,L=hi
        P=np.stack([uv[:,0]*N,(1-uv[:,1])*N],1)
        for f in L: c=(P[f]*16).astype(np.int32); cv2.fillConvexPoly(up,c,float(n[f,2].mean()),8,4); cv2.fillConvexPoly(hg,c,float(p[f,2].mean()),8,4)
        up=cv2.GaussianBlur(up,(0,0),N/500); g=A.mean(-1,keepdims=True); big=cv2.GaussianBlur(g[...,0],(0,0),N/8)[...,None]; col,mx=s['grade']; c=srgb(col)[::-1]
        A=A*(1-mx)+np.clip(c*(g/g.mean()*.7+.3*g/np.maximum(big,.05)),0,1)*mx; A=np.clip((A-A.mean())*1.12+A.mean(),0,1); f1,f2=fbm(N,1),fbm(N,2)
        if s.get('lichen'):
            k=(np.clip((f2-1.15)*3,0,1)*s['lichen'])[...,None]; A=A*(1-k)+srgb('#a9a88c')[::-1]*(.6+.6*g/g.mean()*.6)*k
        if s.get('moss'):
            M=cv2.imread(glob.glob(f'{W}/acg/Moss002/*Color*')[0]); M=cv2.resize(M,(N//2,N//2)).astype(np.float32)/255; M=np.tile(M,(2,2,1)); M=M/M.mean((0,1))*srgb('#4c5a28')[::-1]
            k=np.clip((up-.55+(f1*.22+f2*.1)+(s['moss']-.6))*3.2,0,1)[...,None]*.93; A=A*(1-k)+np.clip(M*(.75+.5*g/g.mean()*.5),0,1)*k; Nn=Nn*(1-.35*k)+np.array([1,.5,.5])*.35*k; O[...,1:2]=O[...,1:2]*(1-k)+.95*k
        k=np.clip((up-.42+f1*.16)*4,0,1)[...,None]; sn=A*(1-k)+np.array([.97,.93,.90])*(.88+.1*g/g.mean())*k
        O[...,0]=0; w=lambda f,i:cv2.imwrite(f'{d}/{f}.png',(np.clip(i,0,1)*255+.5).astype('uint8'))
        w('albedo',A);w('albedo_snow',sn);w('normal',Nn);w('orm',O);w('team',A*0)
        v=hi[0]; json.dump(dict(name=nm,family='rock',height=round(float(v[:,2].max()),2),radius=round(float(np.hypot(v[:,0],v[:,1]).max()),2),tris=tr,states=['summer','snow'],source=f'polyhaven.com/a/{s["src"]} (CC0)'),open(d+'/facts.json','w')); print(nm,v.min(0).round(2),v.max(0).round(2),tr,flush=True)
main()
