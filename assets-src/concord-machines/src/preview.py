"""Pictures of a finished model from its files: python preview.py FOLDER SLUG OUT.png view[,view...]  (views below)
A view is clip@time:level:camera ; camera = front, back, side, q (three-quarter), qb, head, hands, top, far. '-' = rest pose."""
import sys, os, math
import numpy as np, bpy
from mathutils import Vector
from rig import Rig, accessor
def scene(samples=20):
    bpy.ops.wm.read_factory_settings(use_empty=True); s = bpy.context.scene; s.render.engine = 'CYCLES'; s.cycles.samples = samples; s.cycles.use_denoising = True; s.cycles.max_bounces = 3; s.view_settings.view_transform = 'AgX'; s.view_settings.look = 'AgX - Medium High Contrast'
    w = bpy.data.worlds.new('w'); s.world = w; w.use_nodes = True; b = w.node_tree.nodes['Background']; b.inputs[0].default_value = (.50, .56, .66, 1); b.inputs[1].default_value = .6
    for e, r, c in ((4.4, (48, 0, 38), (1, .93, .82)), (1.8, (65, 0, -150), (.8, .88, 1))): l = bpy.data.lights.new('s', 'SUN'); l.energy = e; l.color = c; l.angle = .03; o = bpy.data.objects.new('s', l); o.rotation_euler = [math.radians(a) for a in r]; s.collection.objects.link(o)
    return s
def material(d, team=(.05, .16, .55), emissive=True):
    m = bpy.data.materials.new('t'); m.use_nodes = True; nt = m.node_tree; N, L = nt.nodes, nt.links; b = N['Principled BSDF']
    def im(n, c): x = N.new('ShaderNodeTexImage'); x.image = bpy.data.images.load(f'{d}/{n}.png', check_existing=True); x.image.colorspace_settings.name = 'sRGB' if c else 'Non-Color'; return x.outputs[0]
    A, O, T = im('albedo', 1), im('orm', 0), im('team', 0); bw = N.new('ShaderNodeRGBToBW'); L.new(A, bw.inputs[0]); mu = N.new('ShaderNodeMix'); mu.data_type = 'RGBA'; mu.blend_type = 'MULTIPLY'; mu.inputs[0].default_value = 1; mu.inputs[6].default_value = (*team, 1); k = N.new('ShaderNodeMath'); k.operation = 'MULTIPLY'; k.inputs[1].default_value = 1.25; L.new(bw.outputs[0], k.inputs[0]); L.new(k.outputs[0], mu.inputs[7])
    mx = N.new('ShaderNodeMix'); mx.data_type = 'RGBA'; L.new(T, mx.inputs[0]); L.new(A, mx.inputs[6]); L.new(mu.outputs[2], mx.inputs[7]); sp = N.new('ShaderNodeSeparateColor'); L.new(O, sp.inputs[0]); oc = N.new('ShaderNodeMix'); oc.data_type = 'RGBA'; oc.blend_type = 'MULTIPLY'; oc.inputs[0].default_value = .6; L.new(mx.outputs[2], oc.inputs[6]); L.new(sp.outputs[0], oc.inputs[7])
    L.new(oc.outputs[2], b.inputs['Base Color']); L.new(sp.outputs[1], b.inputs['Roughness']); L.new(sp.outputs[2], b.inputs['Metallic']); nm = N.new('ShaderNodeNormalMap'); L.new(im('normal', 0), nm.inputs[1]); L.new(nm.outputs[0], b.inputs['Normal'])
    if os.path.exists(f'{d}/emissive.png'): L.new(im('emissive', 1), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 2.2
    # like the game: backs of faces are not drawn
    g = N.new('ShaderNodeNewGeometry'); tr = N.new('ShaderNodeBsdfTransparent'); mi = N.new('ShaderNodeMixShader'); L.new(g.outputs['Backfacing'], mi.inputs[0]); L.new(b.outputs[0], mi.inputs[1]); L.new(tr.outputs[0], mi.inputs[2]); L.new(mi.outputs[0], N['Material Output'].inputs[0]); return m
_R = {}
def load(d, slug, L, clip=None, u=0, at=(0, 0, 0), mat=None, turn=0):
    key = (d, slug, L)
    if key not in _R: _R[key] = Rig(f'{d}/{slug}_lod{L}.glb')
    r = _R[key]; r0 = _R.setdefault((d, slug, 0), Rig(f'{d}/{slug}_lod0.glb')); a = r.j['meshes'][0]['primitives'][0]; g = lambda n: accessor(r.j, r.b, a['attributes'][n]).astype(float)
    V, N, U, J, W = g('POSITION'), g('NORMAL'), g('TEXCOORD_0'), g('JOINTS_0').astype(int), g('WEIGHTS_0'); I = accessor(r.j, r.b, a['indices']).reshape(-1, 3); I = I[(I[:, 0] != I[:, 1]) & (I[:, 1] != I[:, 2]) & (I[:, 0] != I[:, 2])]
    if clip: V2 = r0.skin(V, J, W, clip, u); N = r0.skin(V + N * 1e-3, J, W, clip, u) - V2; V = V2
    N /= np.linalg.norm(N, axis=1, keepdims=True) + 1e-12; c, s = math.cos(turn), math.sin(turn); R = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]]); V = V @ R.T + at; N = N @ R.T; f = lambda V: np.stack([V[:, 0], -V[:, 2], V[:, 1]], 1)
    m = bpy.data.meshes.new('x'); m.from_pydata(f(V).tolist(), [], I.tolist()); u_ = m.uv_layers.new(); q = U[I.ravel()].copy(); q[:, 1] = 1 - q[:, 1]; u_.data.foreach_set('uv', q.astype('f4').ravel()); m.update(); m.shade_smooth(); m.normals_split_custom_set_from_vertices(f(N).tolist()); m.materials.append(mat); o = bpy.data.objects.new('x', m); bpy.context.scene.collection.objects.link(o); return V, o
def shoot(frm, at, lens, path, w, h):
    s = bpy.context.scene; c = bpy.data.cameras.new('c'); c.lens = lens; o = bpy.data.objects.new('c', c); s.collection.objects.link(o); s.camera = o; f = lambda p: Vector((p[0], -p[2], p[1])); o.location = f(frm); o.rotation_euler = (f(at) - f(frm)).to_track_quat('-Z', 'Y').to_euler(); s.render.resolution_x = w; s.render.resolution_y = h; s.render.filepath = path; bpy.ops.render.render(write_still=True)
CAM = dict(front=(0, .1, 1), back=(0, .15, -1), side=(1, .1, 0), q=(.6, .25, 1), qb=(-.7, .35, -1), top=(.1, 1, .35), far=(0, .75, 1))
def main():
    d, slug, out, views = sys.argv[1:5]; W = int(os.environ.get('W', 520)); H = int(os.environ.get('H', 760)); size = float(os.environ.get('SIZE', 2.1)); cy = float(os.environ.get('CY', size * .46)); from PIL import Image; ims = []
    for i, v in enumerate(views.split(',')):
        cl, L, cam = v.split(':'); scene(int(os.environ.get('SPP', 20))); mat = material(d); clip, u = (None, 0) if cl == '-' else (cl.split('@') + ['0'])[:2]; V, _ = load(d, slug, int(L), clip, float(u), mat=mat)
        gnd = bpy.data.materials.new('g'); gnd.use_nodes = True; gnd.node_tree.nodes['Principled BSDF'].inputs[0].default_value = (.10, .11, .08, 1); gnd.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value = 1; gnd.node_tree.nodes['Principled BSDF'].inputs['Specular IOR Level'].default_value = 0; m = bpy.data.meshes.new('g'); m.from_pydata([(-40, -40, 0), (40, -40, 0), (40, 40, 0), (-40, 40, 0)], [], [(0, 1, 2, 3)]); m.materials.append(gnd); bpy.context.scene.collection.objects.link(bpy.data.objects.new('g', m))
        if '/' in cam: cam, zoom = cam.split('/'); at = [float(q) for q in zoom.split('_')]; s_ = at.pop(); at = np.array(at)      # cam/x_y_z_size
        else: s_ = size; at = np.array([0, cy, float(os.environ.get('CZ', 0))])
        dr = np.array(CAM[cam], float); dr /= np.linalg.norm(dr); f = f'/tmp/cc/_p{os.getpid()}_{i}.png'; shoot(at + dr * s_ * 2.55 * max(1, H / W * .75 if H > W else 1), at, 60, f, W, H); ims.append(Image.open(f).convert('RGB'))
    c = Image.new('RGB', (W * len(ims), H)); [c.paste(x, (W * i, 0)) for i, x in enumerate(ims)]; c.save(out)
if __name__ == '__main__': main()
