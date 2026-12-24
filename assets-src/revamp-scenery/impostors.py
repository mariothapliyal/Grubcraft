"""Pictures of whole trees for the farthest level.
python impostors.py bake OUT TMP name...   (Blender module)   then   python impostors.py pack OUT TMP"""
import sys,os,numpy as np
mode,OUT,TMP=sys.argv[1:4]; OUT=os.path.abspath(OUT); os.makedirs(TMP,exist_ok=True); STATES=['spring','summer','autumn','winter','snow','charred']
import trees
def bake(nm):
    import bpy,math; from mathutils import Vector
    t=trees.ALL[nm](); half,top,H=t.frame()
    bpy.ops.wm.read_factory_settings(use_empty=True); sc=bpy.context.scene; sc.render.engine='CYCLES'; sc.cycles.samples=12; sc.cycles.use_denoising=False; sc.cycles.transparent_max_bounces=40; sc.cycles.max_bounces=0; sc.render.film_transparent=True; sc.render.resolution_x=sc.render.resolution_y=512; sc.view_settings.view_transform='Raw'; sc.render.image_settings.color_mode='RGBA'; sc.render.image_settings.color_depth='16'; sc.render.threads_mode='FIXED'; sc.render.threads=1; sc.cycles.pixel_filter_type='BOX'
    bpy.ops.import_scene.gltf(filepath=f'{OUT}/{nm}/{nm}_lod0.glb'); o=[x for x in bpy.data.objects if x.type=='MESH'][0]
    m=bpy.data.materials.new('b'); m.use_nodes=True; nt=m.node_tree; nt.nodes.clear(); N=nt.nodes.new; K=nt.links.new; o.data.materials.clear(); o.data.materials.append(m)
    im=N('ShaderNodeTexImage'); em=N('ShaderNodeEmission'); tp=N('ShaderNodeBsdfTransparent'); mix=N('ShaderNodeMixShader'); gt=N('ShaderNodeMath'); gt.operation='GREATER_THAN'; gt.inputs[1].default_value=.4; om=N('ShaderNodeOutputMaterial'); ca=N('ShaderNodeVertexColor'); ca.layer_name=o.data.color_attributes[0].name
    K(im.outputs['Alpha'],gt.inputs[0]); K(gt.outputs[0],mix.inputs[0]); K(tp.outputs[0],mix.inputs[1]); K(em.outputs[0],mix.inputs[2]); K(mix.outputs[0],om.inputs[0]); mu=N('ShaderNodeVectorMath'); mu.operation='MULTIPLY'; ga=N('ShaderNodeGamma'); ga.inputs[1].default_value=1/2.2; K(ca.outputs[0],ga.inputs[0]); K(im.outputs[0],mu.inputs[0]); K(ga.outputs[0],mu.inputs[1])
    # normals: the leaves' outward normals, seen from the camera, never flipped
    at=N('ShaderNodeAttribute'); at.attribute_name='nn'; vt=N('ShaderNodeVectorTransform'); vt.vector_type='VECTOR'; vt.convert_from='OBJECT'; vt.convert_to='CAMERA'; ad=N('ShaderNodeVectorMath'); ad.operation='MULTIPLY_ADD'; ad.inputs[1].default_value=(.5,.5,-.5); ad.inputs[2].default_value=(.5,.5,.5); K(at.outputs['Vector'],vt.inputs[0]); K(vt.outputs[0],ad.inputs[0])
    A=o.data.attributes.new('nn','FLOAT_VECTOR','CORNER'); A.data.foreach_set('vector',np.array([l.vector for l in o.data.corner_normals]).ravel())
    c=bpy.data.cameras.new('c'); c.type='ORTHO'; co=bpy.data.objects.new('c',c); sc.collection.objects.link(co); sc.camera=co; c.clip_end=100
    for v,(p,r) in enumerate([((0,-20,H/2),(90,0,0)),((20,0,H/2),(90,0,90)),((0,0,20),(0,0,0))]):
        co.location=p; co.rotation_euler=[math.radians(q) for q in r]; c.ortho_scale=2*(half if v<2 else top)*256/254
        for s in STATES+['n']:
            for l in list(em.inputs[0].links): nt.links.remove(l)
            im.image=bpy.data.images.load(f'{OUT}/_trees/albedo_{"summer" if s=="n" else s}.png',check_existing=True); im.image.colorspace_settings.name='Non-Color'; K((ad if s=='n' else mu).outputs[0],em.inputs[0])
            sc.render.filepath=f'{TMP}/{nm}_{v}_{s}.png'; bpy.ops.render.render(write_still=True)
    print(nm,'baked',flush=True)
def pack():
    import cv2; from cards import bleed
    def rd(p): i=cv2.imread(p,-1).astype(np.float32)/65535; return i[...,[2,1,0]],i[...,3]   # straight alpha png
    for s in STATES+['normal','orm']:
        f=f'{OUT}/_trees/{"albedo_"+s if s in STATES else s}.png'; A=cv2.imread(f,-1)
        if s=='orm': A[2048:]=[0,205,255]
        for nm in trees.ORDER:
            for v in range(3):
                if s=='orm': continue
                x,y=trees.imp_cell(nm,v); c,a=rd(f'{TMP}/{nm}_{v}_{"n" if s=="normal" else s}.png')
                if s=='normal': c=c*2-1; q=bleed(c*a[...,None],a,(0,0,1)); q=q*[.6,.6,1]; q[...,2]=np.maximum(q[...,2],.35); q/=np.linalg.norm(q,axis=-1,keepdims=True); A[y:y+512,x:x+512]=((q*.5+.5)*255+.5).clip(0,255).astype('uint8')[...,::-1]
                else:
                    gain=1.0; q=bleed(c*a[...,None],a)*gain; a=np.clip(a*1.35,0,1); A[y:y+512,x:x+512]=(np.dstack([q[...,::-1],a])*255+.5).clip(0,255).astype('uint8')
        cv2.imwrite(f,A,[cv2.IMWRITE_PNG_COMPRESSION,6])
        if s=='summer': cv2.imwrite(f'{OUT}/_trees/albedo.png',A,[cv2.IMWRITE_PNG_COMPRESSION,6])
    cv2.imwrite(f'{OUT}/_trees/team.png',np.zeros((1024,1024),'uint8'))
if mode=='bake':
    for n in sys.argv[4:]: bake(n)
else: pack()
