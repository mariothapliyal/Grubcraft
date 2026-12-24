"""render.py OUT.png WIDTH glb[,albedo dir] views... ; Cycles CPU. TEAM=r,g,b  CLIP=name:frame  views: front back left right top q1 q2 q3 close:x,y,z,dist,az,el"""
import bpy,sys,os,math
from mathutils import Vector
a=sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else sys.argv[1:]
out,W,glb=a[0],int(a[1]),a[2]; views=a[3:]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=glb)
for o in list(bpy.data.objects):
    if o.name.startswith('Icosphere'): bpy.data.objects.remove(o)
sc=bpy.context.scene
if os.environ.get('LIFT'):
    for o in bpy.data.objects:
        if o.parent is None: o.location.z+=float(os.environ['LIFT'])
d=os.path.dirname(os.path.abspath(glb))
team=tuple(float(x) for x in os.environ.get('TEAM','0.02,0.07,0.42').split(','))
for m in bpy.data.materials:
    if not m.node_tree: continue
    nt=m.node_tree; bs=next((n for n in nt.nodes if n.type=='BSDF_PRINCIPLED'),None)
    if not bs or not os.path.exists(d+'/team.png'): continue
    im=nt.nodes.new('ShaderNodeTexImage'); im.image=bpy.data.images.load(d+'/team.png'); im.image.colorspace_settings.name='Non-Color'
    lk=bs.inputs['Base Color'].links
    if lk:
        src=lk[0].from_socket; mx=nt.nodes.new('ShaderNodeMix'); mx.data_type='RGBA'; tm=nt.nodes.new('ShaderNodeMix'); tm.data_type='RGBA'; tm.blend_type='MULTIPLY'; tm.inputs[0].default_value=1
        bw=nt.nodes.new('ShaderNodeRGBToBW'); nt.links.new(src,bw.inputs[0]); mul=nt.nodes.new('ShaderNodeMath'); mul.operation='MULTIPLY'; mul.inputs[1].default_value=1.25; nt.links.new(bw.outputs[0],mul.inputs[0])
        tm.inputs[6].default_value=team+(1,); nt.links.new(mul.outputs[0],tm.inputs[7])
        nt.links.new(im.outputs[0],mx.inputs[0]); nt.links.new(src,mx.inputs[6]); nt.links.new(tm.outputs[2],mx.inputs[7]); nt.links.new(mx.outputs[2],bs.inputs['Base Color'])
    m.use_backface_culling=False
arm=next((o for o in bpy.data.objects if o.type=='ARMATURE'),None)
clip=os.environ.get('CLIP')
if arm:
    if arm.animation_data:
        for t in arm.animation_data.nla_tracks: t.mute=True
        arm.animation_data.action=None
    if clip:
        n,f=clip.split(':'); act=bpy.data.actions.get(n) or next(x for x in bpy.data.actions if x.name.startswith(n)); arm.animation_data.action=act
        if act.slots: arm.animation_data.action_slot=act.slots[0]
        fr=act.frame_range; sc.frame_set(round(fr[0]+(fr[1]-fr[0])*float(f)))
dg=bpy.context.evaluated_depsgraph_get()
pts=[]
for o in bpy.data.objects:
    if o.type=='MESH':
        e=o.evaluated_get(dg); me=e.to_mesh(); s=max(1,len(me.vertices)//3000); pts+=[e.matrix_world@v.co for v in list(me.vertices)[::s]]
lo=Vector([min(p[i] for p in pts) for i in range(3)]); hi=Vector([max(p[i] for p in pts) for i in range(3)])
c=(lo+hi)/2; r=(hi-lo).length/2
bpy.ops.mesh.primitive_plane_add(size=200,location=(0,0,0)); g=bpy.context.object; gm=bpy.data.materials.new('g'); gm.use_nodes=True; gm.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value=(.16,.14,.10,1); gm.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value=1; g.data.materials.append(gm)
w=bpy.data.worlds.new('w'); sc.world=w; w.use_nodes=True; w.node_tree.nodes['Background'].inputs[0].default_value=(.50,.60,.75,1); w.node_tree.nodes['Background'].inputs[1].default_value=0.75
s=bpy.data.lights.new('s','SUN'); s.energy=3.6; s.angle=0.03; s.color=(1,.93,.82); so=bpy.data.objects.new('s',s); so.rotation_euler=(math.radians(48),0,math.radians(-38)); sc.collection.objects.link(so)
cam=bpy.data.cameras.new('c'); co=bpy.data.objects.new('c',cam); sc.collection.objects.link(co); sc.camera=co; cam.lens=55; cam.clip_end=500
sc.render.engine='CYCLES'; sc.cycles.samples=int(os.environ.get('SPP','32')); sc.cycles.use_denoising=True; sc.cycles.device='CPU'; sc.cycles.max_bounces=4
sc.view_settings.view_transform='AgX'
H=int(W*float(os.environ.get('ASPECT','1'))); sc.render.resolution_x=W; sc.render.resolution_y=H
V={'front':(0,8),'back':(180,8),'left':(90,8),'right':(-90,8),'top':(0,85),'q1':(35,22),'q2':(145,25),'q3':(-40,14),'rts':(30,50),'low':(25,2)}
import numpy as np
ims=[]
for i,v in enumerate(views):
    if v.startswith('close:'):
        x,y,z,dist,az,el=map(float,v[6:].split(',')); t=Vector((x,y,z))
    else: az,el=V[v]; t=c; dist=r*float(os.environ.get('ZOOM','3.3'))
    az=math.radians(az-90); el=math.radians(el)
    co.location=t+dist*Vector((math.cos(az)*math.cos(el),math.sin(az)*math.cos(el),math.sin(el)))
    co.rotation_euler=(t-co.location).to_track_quat('-Z','Y').to_euler()
    sc.render.filepath=f'{out}.{i}.png'; bpy.ops.render.render(write_still=True); ims.append(f'{out}.{i}.png')
from PIL import Image
n=len(ims); cols=int(os.environ.get('COLS',min(n,3))); S=Image.new('RGB',(cols*W,-(-n//cols)*H))
for i,f in enumerate(ims): S.paste(Image.open(f).convert('RGB'),(i%cols*W,i//cols*H)); os.remove(f)
S.save(out)
