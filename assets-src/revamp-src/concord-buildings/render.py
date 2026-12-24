"""render.py OUT.png W H SAMPLES 'glb@x,y,rz;glb...' 'camx,camy,camz>tx,ty,tz@lens' ['r,g,b' team] : Cycles preview (Z up, front -Y)"""
import bpy,sys,math,mathutils,os
a=sys.argv[1:]; bpy.ops.wm.read_factory_settings(use_empty=True); S=bpy.context.scene
team=tuple(float(x) for x in (a[6] if len(a)>6 else '.02,.06,.32').split(',')); mats={}
def fix(m,d):
    n=m.node_tree.nodes;l=m.node_tree.links; b=[x for x in n if x.type=='BSDF_PRINCIPLED'][0]; s=b.inputs['Base Color'].links[0].from_socket
    t=n.new('ShaderNodeTexImage'); t.image=bpy.data.images.load(d+'/team.png',check_existing=True); t.image.colorspace_settings.name='Non-Color'
    mul=n.new('ShaderNodeMix'); mul.data_type='RGBA'; mul.blend_type='MULTIPLY'; mul.inputs[0].default_value=1; l.new(s,mul.inputs[6]); mul.inputs[7].default_value=tuple(min(1,c*1.8) for c in team)+(1,)
    mx=n.new('ShaderNodeMix'); mx.data_type='RGBA'; l.new(t.outputs[0],mx.inputs[0]); l.new(s,mx.inputs[6]); l.new(mul.outputs[2],mx.inputs[7]); l.new(mx.outputs[2],b.inputs['Base Color'])
    if b.inputs['Emission Color'].links: b.inputs['Emission Strength'].default_value=2.2
for k in a[4].split(';'):
    f,_,p=k.partition('@'); x,y,r=[float(v) for v in (p or '0,0,0').split(',')]; ob=set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=f); nw=set(bpy.data.objects)-ob; e=bpy.data.objects.new('e',None); S.collection.objects.link(e); e.location=(x,y,0); e.rotation_euler=(0,0,math.radians(r))
    for o in nw:
        if o.parent is None: o.parent=e
        if o.type=='MESH' and o.data.materials[0].name not in mats: mats[o.data.materials[0].name]=1; fix(o.data.materials[0],os.path.dirname(f))
if os.environ.get('HOLES'):   # 'burial-ditch tile shape,x,y,turn;...': ground lowered where a ditch runs
    sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); av=sys.argv; sys.argv=['x']; import numpy as np, earthworks as E; sys.argv=av
    N=801; X,Y=np.meshgrid(np.linspace(-10,10,N),np.linspace(-10,10,N),indexing='ij'); Z=np.zeros_like(X)
    for h in os.environ['HOLES'].split(';'):
        k,x,y,r=h.split(','); x,y,r=float(x),float(y),math.radians(float(r)); u,v=X-x,Y-y; lx,ly=u*math.cos(r)+v*math.sin(r),-u*math.sin(r)+v*math.cos(r); Z[(np.abs(ly)<=.5001)&(np.abs(lx)<=.61)&(E.Tile(E.DITCH,k).d(lx,ly)<.565)]=-.75
    me=bpy.data.meshes.new('g'); i,j=[q.ravel() for q in np.meshgrid(np.arange(N-1),np.arange(N-1),indexing='ij')]; me.from_pydata(np.stack([X,Y,Z],-1).reshape(-1,3).tolist(),[],np.stack([i*N+j,(i+1)*N+j,(i+1)*N+j+1,i*N+j+1],1).tolist()); g=bpy.data.objects.new('g',me); S.collection.objects.link(g)
else: bpy.ops.mesh.primitive_plane_add(size=200); g=bpy.context.object
m=bpy.data.materials.new('g'); m.use_nodes=True; b=m.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value=(.13,.12,.085,1); b.inputs['Roughness'].default_value=.95; g.data.materials.append(m)
nt=m.node_tree; ns=nt.nodes.new('ShaderNodeTexNoise'); ns.inputs['Scale'].default_value=60; ns.inputs['Detail'].default_value=8; r=nt.nodes.new('ShaderNodeValToRGB'); r.color_ramp.elements[0].color=(.06,.06,.03,1); r.color_ramp.elements[1].color=(.17,.15,.10,1); nt.links.new(ns.outputs[0],r.inputs[0]); nt.links.new(r.outputs[0],b.inputs['Base Color'])
w=bpy.data.worlds.new('w'); S.world=w; w.use_nodes=True; w.node_tree.nodes['Background'].inputs[0].default_value=(.52,.62,.78,1); w.node_tree.nodes['Background'].inputs[1].default_value=.55
s=bpy.data.lights.new('s','SUN'); s.energy=3.6; s.angle=.02; s.color=(1,.88,.72); so=bpy.data.objects.new('s',s); so.rotation_euler=(math.radians(52),0,math.radians(-38)); S.collection.objects.link(so)
c,_,q=a[5].partition('>'); t,_,L=q.partition('@'); c=mathutils.Vector([float(v) for v in c.split(',')]); t=mathutils.Vector([float(v) for v in t.split(',')]); cd=bpy.data.cameras.new('c'); cd.lens=float(L or 50); co=bpy.data.objects.new('c',cd); co.location=c; co.rotation_euler=(t-c).to_track_quat('-Z','Y').to_euler(); S.collection.objects.link(co); S.camera=co
S.render.engine='CYCLES'; S.cycles.samples=int(a[3]); S.cycles.use_denoising=True; S.cycles.max_bounces=4; S.render.resolution_x=int(a[1]); S.render.resolution_y=int(a[2]); S.view_settings.view_transform='AgX'; S.view_settings.look='AgX - Medium High Contrast'; S.view_settings.exposure=.5; S.render.filepath=a[0]; bpy.ops.render.render(write_still=True)
