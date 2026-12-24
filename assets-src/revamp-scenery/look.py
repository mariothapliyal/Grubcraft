"""Check pictures. python look.py out.png WxH spp cam(x,y,z) target(x,y,z) lens item... ; item = file.glb@x,y,rot,scale[,state]"""
import bpy,sys,math,os
from mathutils import Vector
a=sys.argv[1:]; out=a[0]; W,H=map(int,a[1].split('x')); spp=int(a[2]); cam=Vector(map(float,a[3].split(','))); tgt=Vector(map(float,a[4].split(','))); lens=float(a[5]); items=a[6:]
bpy.ops.wm.read_factory_settings(use_empty=True); sc=bpy.context.scene; sc.render.engine='CYCLES'; sc.cycles.samples=spp; sc.cycles.use_denoising=True; sc.cycles.transparent_max_bounces=24; sc.cycles.max_bounces=5; sc.render.resolution_x=W; sc.render.resolution_y=H
sc.view_settings.view_transform='AgX'; sc.view_settings.look='AgX - Medium High Contrast'; sc.view_settings.exposure=.35
cache={}
def load(f,state):
    k=(f,state)
    if k in cache: return cache[k]
    b=set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=f); o=[x for x in bpy.data.objects if x not in b and x.type=='MESH'][0]
    m=o.data.materials[0]=o.data.materials[0].copy(); nt=m.node_tree; bs=[n for n in nt.nodes if n.type=='BSDF_PRINCIPLED'][0]
    for n in nt.nodes:
        if n.type=='TEX_IMAGE' and n.image and 'albedo' in n.image.filepath:
            alb=n
            if state: n.image=bpy.data.images.load(os.path.join(os.path.dirname(bpy.path.abspath(n.image.filepath)),f'albedo_{state}.png'),check_existing=True)
    if bs.inputs['Alpha'].is_linked:   # vertex alpha is sway, not see-through
        gt=nt.nodes.new('ShaderNodeMath'); gt.operation='GREATER_THAN'; gt.inputs[1].default_value=.4; nt.links.new(alb.outputs['Alpha'],gt.inputs[0]); nt.links.new(gt.outputs[0],bs.inputs['Alpha'])
    src=alb.outputs['Color']; ca=nt.nodes.new('ShaderNodeVertexColor'); ca.layer_name=o.data.color_attributes[0].name; mx=nt.nodes.new('ShaderNodeVectorMath'); mx.operation='MULTIPLY'
    nt.links.new(src,mx.inputs[0]); nt.links.new(ca.outputs['Color'],mx.inputs[1]); nt.links.new(mx.outputs[0],bs.inputs['Base Color']); 
    if bs.inputs['Alpha'].is_linked and bs.inputs['Normal'].is_linked:   # two-sided leaves keep their outward normal
        ns=bs.inputs['Normal'].links[0].from_socket; ge=nt.nodes.new('ShaderNodeNewGeometry'); ma=nt.nodes.new('ShaderNodeMath'); ma.operation='MULTIPLY_ADD'; ma.inputs[1].default_value=-2; ma.inputs[2].default_value=1; nt.links.new(ge.outputs['Backfacing'],ma.inputs[0])
        sc_=nt.nodes.new('ShaderNodeVectorMath'); sc_.operation='SCALE'; nt.links.new(ns,sc_.inputs[0]); nt.links.new(ma.outputs[0],sc_.inputs['Scale']); nt.links.new(sc_.outputs[0],bs.inputs['Normal'])
    if bs.inputs['Alpha'].is_linked:   # light through the leaves, as the game's leaf shader does
        uv=nt.nodes.new('ShaderNodeUVMap'); se=nt.nodes.new('ShaderNodeSeparateXYZ'); nt.links.new(uv.outputs[0],se.inputs[0]); g=[]
        for sock,op,v in((0,'GREATER_THAN',.5),(1,'LESS_THAN',.5)):
            q=nt.nodes.new('ShaderNodeMath'); q.operation=op; q.inputs[1].default_value=v; nt.links.new(se.outputs[sock],q.inputs[0]); g.append(q)
        q=nt.nodes.new('ShaderNodeMath'); q.operation='MAXIMUM'; nt.links.new(g[0].outputs[0],q.inputs[0]); nt.links.new(g[1].outputs[0],q.inputs[1]); w=nt.nodes.new('ShaderNodeMath'); w.operation='MULTIPLY'; w.inputs[1].default_value=.45; nt.links.new(q.outputs[0],w.inputs[0])
        if 'undergrowth' in alb.image.filepath: w.inputs[0].default_value=1; nt.links.remove(w.inputs[0].links[0])
        tr=nt.nodes.new('ShaderNodeBsdfTranslucent'); br=nt.nodes.new('ShaderNodeVectorMath'); br.operation='SCALE'; br.inputs['Scale'].default_value=1.5; nt.links.new(mx.outputs[0],br.inputs[0]); nt.links.new(br.outputs[0],tr.inputs[0]); a1=nt.nodes.new('ShaderNodeMixShader'); a2=nt.nodes.new('ShaderNodeMixShader'); tp=nt.nodes.new('ShaderNodeBsdfTransparent')
        nt.links.new(w.outputs[0],a1.inputs[0]); nt.links.new(bs.outputs[0],a1.inputs[1]); nt.links.new(tr.outputs[0],a1.inputs[2]); gt_=bs.inputs['Alpha'].links[0]; al=gt_.from_socket; nt.links.remove(gt_); bs.inputs['Alpha'].default_value=1
        nt.links.new(al,a2.inputs[0]); nt.links.new(tp.outputs[0],a2.inputs[1]); nt.links.new(a1.outputs[0],a2.inputs[2]); om=[n for n in nt.nodes if n.type=='OUTPUT_MATERIAL'][0]; nt.links.new(a2.outputs[0],om.inputs[0])
    o.hide_render=True; cache[k]=o; return o
for it in items:
    f,p=it.split('@'); p=p.split(','); o=load(f,p[4] if len(p)>4 else ''); q=o.copy(); q.hide_render=False; sc.collection.objects.link(q)
    q.rotation_mode='XYZ'; q.location=(float(p[0]),float(p[1]),float(p[5]) if len(p)>5 else 0); q.rotation_euler=(math.radians(90) if False else o.rotation_euler.x,0,math.radians(float(p[2]))); q.scale=[float(p[3])]*3
g=os.environ.get('GROUND','.10,.115,.055'); bpy.ops.mesh.primitive_plane_add(size=300); gm=bpy.data.materials.new('g'); gm.use_nodes=True; b=gm.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value=(*map(float,g.split(',')),1); b.inputs['Roughness'].default_value=1; bpy.context.object.data.materials.append(gm)
if os.environ.get('MAN','1')=='1':
    bpy.ops.mesh.primitive_cylinder_add(radius=.2,depth=1.6,location=[*map(float,os.environ.get('MANAT','-2,-1').split(',')),.8])
s=bpy.data.lights.new('s','SUN'); s.energy=4.2; s.angle=.02; s.color=(1,.9,.76); so=bpy.data.objects.new('s',s); so.rotation_euler=(math.radians(48),0,math.radians(-38)); sc.collection.objects.link(so)
w=bpy.data.worlds.new('w'); sc.world=w; w.use_nodes=True; w.node_tree.nodes['Background'].inputs[0].default_value=(.50,.62,.80,1); w.node_tree.nodes['Background'].inputs[1].default_value=.75
c=bpy.data.cameras.new('c'); c.lens=lens; co=bpy.data.objects.new('c',c); co.location=cam; co.rotation_euler=(tgt-cam).to_track_quat('-Z','Y').to_euler(); sc.collection.objects.link(co); sc.camera=co
sc.render.filepath=out; bpy.ops.render.render(write_still=True)
