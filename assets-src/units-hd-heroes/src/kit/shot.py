"""python shot.py out.png H views glb[@clip:t] ... ; views: front,back,left,right,top,q34,face ... grid cols=views rows=glbs"""
import bpy,sys,os,math,tempfile
from mathutils import Vector
from PIL import Image
out,H,views=sys.argv[1],int(sys.argv[2]),sys.argv[3].split(',')
S=int(os.environ.get('SAMP','24'));GREY=os.environ.get('GREY');TGT=os.environ.get('TGT');SP=os.environ.get('SPAN')
V={'front':(0,.05,1),'back':(0,.05,-1),'left':(1,.05,0),'right':(-1,.05,0),'top':(0,1,.02),'q':(.7,.25,.8),'qb':(-.7,.3,-.8),'play':(.4,.9,.8),'q2':(-.7,.25,.8)}
rows=[]
for a in sys.argv[4:]:
    p,_,c=a.partition('@')
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=p)
    sc=bpy.context.scene
    ms=[o for o in sc.objects if o.type=='MESH' and (o.find_armature() or not any(x.type=='ARMATURE' for x in sc.objects))]
    for o in list(sc.objects):
        if o.type=='MESH' and o not in ms: o.hide_render=True
    arm=[o for o in sc.objects if o.type=='ARMATURE']
    if arm:
        ar=arm[0]
        if c:
            n,_,t=c.partition(':');ac=[x for x in bpy.data.actions if x.name==n or x.name.startswith(n+'_') and x.name.count('_')==n.count('_')+1] or [x for x in bpy.data.actions if x.name.startswith(n)]
            ar.animation_data_create();ar.animation_data.action=ac[0]
            try: ar.animation_data.action_slot=ac[0].slots[0]
            except Exception: pass
            for tr in ar.animation_data.nla_tracks: tr.mute=True
            f=ac[0].frame_range;fr=f[0]+(f[1]-f[0])*float(t or 0);sc.frame_set(int(fr),subframe=fr%1)
        else: ar.data.pose_position='REST'
    if GREY:
        m=bpy.data.materials.new('g');m.use_nodes=True;m.node_tree.nodes['Principled BSDF'].inputs[0].default_value=(.4,.4,.4,1)
        for o in ms: o.data.materials.clear();o.data.materials.append(m)
    T=os.environ.get('TEX')
    if T:
        m=bpy.data.materials.new('g');m.use_nodes=True;nt=m.node_tree;B=nt.nodes['Principled BSDF']
        def im(n,cs):
            f=[x for x in os.listdir(T) if x.endswith(n+'.png')][0]
            i=nt.nodes.new('ShaderNodeTexImage');i.image=bpy.data.images.load(os.path.join(os.path.abspath(T),f));i.image.colorspace_settings.name=cs;return i
        a=im('albedo','sRGB');o=im('orm','Non-Color');n=im('normal','Non-Color');t=im('team','Non-Color')
        mx=nt.nodes.new('ShaderNodeMix');mx.data_type='RGBA';mx.blend_type='MULTIPLY' if os.environ.get('MUL') else 'COLOR'
        L=nt.links.new;L(t.outputs[0],mx.inputs[0]);L(a.outputs[0],mx.inputs[6]);mx.inputs[7].default_value=tuple(map(float,os.environ.get('TEAM','.5,.02,.02').split(',')))+(1,)
        ao=nt.nodes.new('ShaderNodeSeparateColor');L(o.outputs[0],ao.inputs[0])
        m2=nt.nodes.new('ShaderNodeMix');m2.data_type='RGBA';m2.blend_type='MULTIPLY';m2.inputs[0].default_value=.6;L(mx.outputs[2],m2.inputs[6]);L(ao.outputs[0],m2.inputs[7])
        L(m2.outputs[2],B.inputs['Base Color']);L(ao.outputs[1],B.inputs['Roughness']);L(ao.outputs[2],B.inputs['Metallic'])
        nm=nt.nodes.new('ShaderNodeNormalMap');L(n.outputs[0],nm.inputs[1]);L(nm.outputs[0],B.inputs['Normal'])
        for q in ms: q.data.materials.clear();q.data.materials.append(m)
    w=bpy.data.worlds.new('w');sc.world=w;w.use_nodes=True;w.node_tree.nodes['Background'].inputs[0].default_value=(.55,.62,.7,1);w.node_tree.nodes['Background'].inputs[1].default_value=.75
    l=bpy.data.lights.new('s','SUN');l.energy=3.2;l.angle=.05;lo=bpy.data.objects.new('s',l);sc.collection.objects.link(lo);lo.rotation_euler=(math.radians(48),0,math.radians(35))
    dg=bpy.context.evaluated_depsgraph_get();pts=[]
    for o in ms:
        e=o.evaluated_get(dg);me=e.to_mesh();pts+=[e.matrix_world@v.co for v in me.vertices]
    lo_=[min(p[i] for p in pts) for i in range(3)];hi=[max(p[i] for p in pts) for i in range(3)]
    ctr=Vector([(a+b)/2 for a,b in zip(lo_,hi)]);span=max(b-a for a,b in zip(lo_,hi))*1.05
    if TGT: x,y,z=map(float,TGT.split(','));ctr=Vector((x,-z,y))
    if SP: span=float(SP)
    cd=bpy.data.cameras.new('c');cam=bpy.data.objects.new('c',cd);sc.collection.objects.link(cam);sc.camera=cam;cd.lens=85
    sc.render.engine='CYCLES';sc.cycles.samples=S;sc.cycles.use_denoising=True;sc.render.resolution_x=int(H*float(os.environ.get('ASP','.8')));sc.render.resolution_y=H;sc.view_settings.view_transform='AgX' if hasattr(sc.view_settings,'view_transform') else 'Standard'
    sc.render.threads_mode='FIXED';sc.render.threads=int(os.environ.get('THR','4'))
    row=[]
    for v in views:
        x,y,z=V[v];d=Vector((x,-z,y)).normalized();cam.location=ctr+d*span*85/ (24 if 1 else 36)*1.0;cam.rotation_euler=(-d).to_track_quat('-Z','Y').to_euler();cd.sensor_fit='VERTICAL';cd.sensor_height=24;cd.sensor_width=36
        f=tempfile.mktemp('.png');sc.render.filepath=f;bpy.ops.render.render(write_still=True);row.append(Image.open(f).convert('RGB'))
    rows.append(row)
W,Hh=rows[0][0].size;im=Image.new('RGB',(W*len(views),Hh*len(rows)))
for i,r in enumerate(rows):
    for j,x in enumerate(r): im.paste(x,(j*W,i*Hh))
im.save(out)
