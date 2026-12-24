"""render.py OUT.png W H SAMPLES 'glb@x,y,rz;glb...' 'camx,camy,camz>tx,ty,tz@lens' ['r,g,b' team] : Cycles preview (Z up, front -Y).
Items are glb@x,y,turn[,z]. HOLES: 'x0,y0,x1,y1;..' cut out of the ground, GZ: ground height, WZ: a water surface at that height (environment)"""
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
    f,_,p=k.partition('@'); x,y,r,z0=([float(v) for v in (p or '0,0,0').split(',')]+[0])[:4]; ob=set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=f); nw=set(bpy.data.objects)-ob; e=bpy.data.objects.new('e',None); S.collection.objects.link(e); e.location=(x,y,z0); e.rotation_euler=(0,0,math.radians(r))
    for o in nw:
        if o.parent is None: o.parent=e
        if o.type=='MESH' and o.data.materials[0].name not in mats: mats[o.data.materials[0].name]=1; fix(o.data.materials[0],os.path.dirname(f))
H=[tuple(float(v) for v in h.split(',')) for h in os.environ.get('HOLES','').split(';') if h]
xs=sorted({-100.,100.}|{h[i] for h in H for i in (0,2)}); ys=sorted({-100.,100.}|{h[i] for h in H for i in (1,3)}); gz=float(os.environ.get('GZ','0')); V=[(x,y,gz) for y in ys for x in xs]; n=len(xs)
F=[(j*n+i,j*n+i+1,j*n+n+i+1,j*n+n+i) for j in range(len(ys)-1) for i in range(n-1) if not any(h[0]<(xs[i]+xs[i+1])/2<h[2] and h[1]<(ys[j]+ys[j+1])/2<h[3] for h in H)]
me=bpy.data.meshes.new('g'); me.from_pydata(V,[],F); g=bpy.data.objects.new('g',me); S.collection.objects.link(g); m=bpy.data.materials.new('g'); m.use_nodes=True; b=m.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value=(.13,.12,.085,1); b.inputs['Roughness'].default_value=.95; g.data.materials.append(m)
nt=m.node_tree; ns=nt.nodes.new('ShaderNodeTexNoise'); ns.inputs['Scale'].default_value=60; ns.inputs['Detail'].default_value=8; r=nt.nodes.new('ShaderNodeValToRGB'); r.color_ramp.elements[0].color=(.06,.06,.03,1); r.color_ramp.elements[1].color=(.17,.15,.10,1); nt.links.new(ns.outputs[0],r.inputs[0]); nt.links.new(r.outputs[0],b.inputs['Base Color'])
if 'WZ' in os.environ:
    bpy.ops.mesh.primitive_plane_add(size=200,location=(0,0,float(os.environ['WZ']))); q=bpy.context.object; m=bpy.data.materials.new('wa'); m.use_nodes=True; b=m.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value=(.02,.045,.045,1); b.inputs['Roughness'].default_value=.06; b.inputs['Alpha'].default_value=.80; nt=m.node_tree; ns=nt.nodes.new('ShaderNodeTexNoise'); ns.inputs['Scale'].default_value=500; bp=nt.nodes.new('ShaderNodeBump'); bp.inputs['Strength'].default_value=.12; nt.links.new(ns.outputs[0],bp.inputs['Height']); nt.links.new(bp.outputs[0],b.inputs['Normal']); q.data.materials.append(m)
w=bpy.data.worlds.new('w'); S.world=w; w.use_nodes=True; w.node_tree.nodes['Background'].inputs[0].default_value=(.52,.62,.78,1); w.node_tree.nodes['Background'].inputs[1].default_value=.55
s=bpy.data.lights.new('s','SUN'); s.energy=3.6; s.angle=.02; s.color=(1,.88,.72); so=bpy.data.objects.new('s',s); so.rotation_euler=(math.radians(52),0,math.radians(-38)); S.collection.objects.link(so)
c,_,q=a[5].partition('>'); t,_,L=q.partition('@'); c=mathutils.Vector([float(v) for v in c.split(',')]); t=mathutils.Vector([float(v) for v in t.split(',')]); cd=bpy.data.cameras.new('c'); cd.lens=float(L or 50); co=bpy.data.objects.new('c',cd); co.location=c; co.rotation_euler=(t-c).to_track_quat('-Z','Y').to_euler(); S.collection.objects.link(co); S.camera=co
S.render.engine='CYCLES'; S.cycles.samples=int(a[3]); S.cycles.use_denoising=True; S.cycles.max_bounces=4; S.render.resolution_x=int(a[1]); S.render.resolution_y=int(a[2]); S.view_settings.view_transform='AgX'; S.view_settings.look='AgX - Medium High Contrast'; S.view_settings.exposure=.5; S.render.filepath=a[0]; bpy.ops.render.render(write_still=True)
