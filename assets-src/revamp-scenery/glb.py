"""Small numpy mesh kit and glb writer (textures stay outside, by relative path)."""
import numpy as np,json,struct
U=lambda v:v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
class Mesh:
    """Z up, front -Y while building; written Y up, front +Z. Colour = occlusion rgb, sway alpha."""
    def __init__(s): s.v=[];s.n=[];s.t=[];s.c=[];s.f=[];s.k=0
    def add(s,v,n,uv,ao,sway,f):
        v=np.asarray(v,np.float64).reshape(-1,3);m=len(v);s.v.append(v);s.n.append(U(np.broadcast_to(np.asarray(n,float),(m,3))));s.t.append(np.asarray(uv,float).reshape(-1,2))
        s.c.append(np.stack([np.broadcast_to(ao,m),np.broadcast_to(sway,m)],-1).astype(float));s.f.append(np.asarray(f,int).reshape(-1,3)+s.k);s.k+=m
    def get(s): return [np.concatenate(q) for q in(s.v,s.n,s.t,s.c,s.f)]
    @property
    def tris(s): return sum(len(f) for f in s.f)
def tangents(v,n,t,f):
    e1,e2=v[f[:,1]]-v[f[:,0]],v[f[:,2]]-v[f[:,0]]; d1,d2=t[f[:,1]]-t[f[:,0]],t[f[:,2]]-t[f[:,0]]
    det=d1[:,0]*d2[:,1]-d2[:,0]*d1[:,1]; r=np.where(abs(det)>1e-12,1/np.where(det==0,1,det),0)[:,None]
    T=(e1*d2[:,1:]-e2*d1[:,1:])*r; B=(e2*d1[:,:1]-e1*d2[:,:1])*r; w=np.linalg.norm(np.cross(e1,e2),axis=1,keepdims=True); T,B=U(T)*w,U(B)*w
    TT=np.zeros_like(v);BB=np.zeros_like(v)
    for i in range(3): np.add.at(TT,f[:,i],T);np.add.at(BB,f[:,i],B)
    alt=np.cross(n,[0,0,1.]);alt=np.where(np.linalg.norm(alt,axis=1,keepdims=True)<1e-3,[1,0,0],alt)
    q=TT-n*(TT*n).sum(1,keepdims=True); q=np.where(np.linalg.norm(q,axis=1,keepdims=True)<1e-9,alt,q); q=U(q)
    return np.concatenate([q,np.where((np.cross(n,q)*BB).sum(1)<0,1.,-1.)[:,None]*-1*-1],1)
def write(path,mesh,tex,name,mask=False,emissive=False):
    v,n,t,c,f=mesh.get() if isinstance(mesh,Mesh) else mesh
    a=np.linalg.norm(np.cross(v[f[:,1]]-v[f[:,0]],v[f[:,2]]-v[f[:,0]]),axis=1); f=f[a>1e-10]
    yup=lambda q:np.stack([q[:,0],q[:,2],-q[:,1]],1); v,n=yup(v),yup(n); n=U(n)
    tg=tangents(v,n,np.stack([t[:,0],1-t[:,1]],1),f)   # v up for OpenGL normals
    t=np.clip(t,0,1); col=np.clip(np.concatenate([np.repeat(c[:,:1],3,1),c[:,1:]],1),0,1)
    blobs=[];views=[];acc=[]
    def put(arr,ct,ty,tgt,mm=False,norm=False):
        b=arr.tobytes();b+=b'\0'*(-len(b)%4);views.append(dict(buffer=0,byteOffset=sum(map(len,blobs)),byteLength=arr.nbytes,target=tgt));blobs.append(b)
        d=dict(bufferView=len(views)-1,componentType=ct,count=len(arr),type=ty)
        if mm:d.update(min=arr.min(0).tolist(),max=arr.max(0).tolist())
        if norm:d['normalized']=True
        acc.append(d);return len(acc)-1
    A=dict(POSITION=put(v.astype('<f4'),5126,'VEC3',34962,True),NORMAL=put(n.astype('<f4'),5126,'VEC3',34962),TANGENT=put(tg.astype('<f4'),5126,'VEC4',34962),
        TEXCOORD_0=put(t.astype('<f4'),5126,'VEC2',34962),COLOR_0=put((col*65535+.5).astype('<u2'),5123,'VEC4',34962,norm=True))
    ix=put(f.astype('<u4').reshape(-1),5125,'SCALAR',34963)
    im=['albedo','normal','orm']+(['emissive'] if emissive else [])
    mat=dict(name=name,doubleSided=bool(mask),pbrMetallicRoughness=dict(baseColorTexture=dict(index=0),metallicRoughnessTexture=dict(index=2)),normalTexture=dict(index=1),occlusionTexture=dict(index=2))
    if mask: mat.update(alphaMode='MASK',alphaCutoff=.4)
    if emissive: mat.update(emissiveTexture=dict(index=3),emissiveFactor=[1,1,1])
    J=dict(asset=dict(version='2.0',generator='grubcraft revamp-scenery'),scene=0,scenes=[dict(nodes=[0])],nodes=[dict(mesh=0,name=name)],
        meshes=[dict(name=name,primitives=[dict(attributes=A,indices=ix,material=0)])],materials=[mat],images=[dict(uri=f'{tex}{i}.png') for i in im],
        samplers=[dict(magFilter=9729,minFilter=9987)],textures=[dict(source=i,sampler=0) for i in range(len(im))],accessors=acc,bufferViews=views,buffers=[dict(byteLength=sum(map(len,blobs)))])
    j=json.dumps(J,separators=(',',':')).encode();j+=b' '*(-len(j)%4);b=b''.join(blobs)
    open(path,'wb').write(struct.pack('<III',0x46546C67,2,28+len(j)+len(b))+struct.pack('<II',len(j),0x4E4F534A)+j+struct.pack('<II',len(b),0x004E4942)+b)
    return len(f)
