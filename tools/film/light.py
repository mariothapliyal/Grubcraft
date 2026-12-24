import bpy, math, json, numpy as np
from mathutils import Vector
def light(G):
    sc, SHOT, F, R, opt, eye, look = (G[k] for k in ('sc', 'SHOT', 'F', 'R', 'opt', 'eye', 'look')); from shots import SUN; SUN = SHOT.get('sunpos', SUN)
    s = Vector((SUN[0], -SUN[2], SUN[1])).normalized(); w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; t = w.node_tree; img = bpy.data.images.load(R + '/battlefield-src/hdri/belfast_sunset_puresky.hdr')
    W, H = img.size; px = np.empty(W * H * 4, 'f4'); img.pixels.foreach_get(px); px = px.reshape(H, W, 4)[H // 2:, :, :3].sum(-1); q = px[:H // 6].sum(0); k = np.convolve(np.r_[q, q], np.ones(81) / 81, 'same')[W // 2:W // 2 + W]; u = (int(k.argmax()) + W // 2) % W / W
    e, m, c, b = t.nodes.new('ShaderNodeTexEnvironment'), t.nodes.new('ShaderNodeMapping'), t.nodes.new('ShaderNodeTexCoord'), t.nodes['Background']; e.image = img
    m.inputs['Rotation'].default_value[2] = -(u - .5) * 2 * math.pi - math.atan2(s.y, s.x); t.links.new(c.outputs['Generated'], m.inputs[0]); t.links.new(m.outputs[0], e.inputs[0]); N = t.nodes.new; K = t.links.new; b.inputs[1].default_value = SHOT.get('sky', .8)
    # Seen directly the storm is darker and deeper than the light it gives.
    g = N('ShaderNodeGamma'); K(e.outputs[0], g.inputs[0]); g.inputs[1].default_value = SHOT.get('skygamma', 2.1); x = N('ShaderNodeMix'); x.data_type = 'RGBA'; lp = N('ShaderNodeLightPath'); y = N('ShaderNodeMix'); y.data_type = 'RGBA'; y.blend_type = 'MULTIPLY'; y.inputs[0].default_value = 1.; K(g.outputs[0], y.inputs[6]); y.inputs[7].default_value = (*[SHOT.get('skyview', .42) * v for v in (.86, .97, 1.1)], 1)
    # A shelf of black cloud over the valley, torn open low down where the sun is.
    def M(op, a, b=0., c=None):
        n = N('ShaderNodeMath'); n.operation = op
        for i, v in enumerate((a, b) if c is None else (a, b, c)): K(v, n.inputs[i]) if hasattr(v, 'links') else setattr(n.inputs[i], 'default_value', v)
        return n.outputs[0]
    def R_(v, a, b_): n = N('ShaderNodeMapRange'); n.interpolation_type = 'SMOOTHSTEP'; K(v, n.inputs[0]); n.inputs[1].default_value = a; n.inputs[2].default_value = b_; return n.outputs[0]
    sp = N('ShaderNodeSeparateXYZ'); K(c.outputs['Generated'], sp.inputs[0]); up = M('MAXIMUM', sp.outputs[2], 0.); flat = N('ShaderNodeCombineXYZ'); d_ = M('ADD', up, .11); K(M('DIVIDE', sp.outputs[0], d_), flat.inputs[0]); K(M('DIVIDE', sp.outputs[1], d_), flat.inputs[1])
    cl = N('ShaderNodeTexNoise'); K(flat.outputs[0], cl.inputs['Vector']); cl.inputs['Scale'].default_value = .62; cl.inputs['Detail'].default_value = 9.; cl.inputs['Roughness'].default_value = .56; cl.inputs['Distortion'].default_value = .5
    shelf = R_(M('MULTIPLY_ADD', cl.outputs[0], .20, up), .15, .30); body = M('MULTIPLY_ADD', R_(cl.outputs[0], .34, .68), .30, .07); k_ = M('ADD', M('MULTIPLY', M('SUBTRACT', 1., shelf), .75), M('MULTIPLY', shelf, body)); z7 = N('ShaderNodeMix'); z7.data_type = 'RGBA'; z7.blend_type = 'MULTIPLY'; z7.inputs[0].default_value = 1.; K(y.outputs[2], z7.inputs[6]); gc = N('ShaderNodeCombineColor'); [K(k_, gc.inputs[i]) for i in range(3)]; K(gc.outputs[0], z7.inputs[7]); y = z7
    cap = N('ShaderNodeMix'); cap.data_type = 'RGBA'; cap.blend_type = 'DARKEN'; cap.inputs[0].default_value = .72; K(y.outputs[2], cap.inputs[6]); cap.inputs[7].default_value = (*SHOT.get('skycap', (1.7, .98, .50)), 1); y = cap   # the torn-open strip burns gold, never white
    K(lp.outputs[0], x.inputs[0]); K(e.outputs[0], x.inputs[6]); K(y.outputs[2], x.inputs[7]); K(x.outputs[2], b.inputs[0])
    l = bpy.data.lights.new('sun', 'SUN'); l.energy = SHOT.get('sun', 16.); l.color = (1., .56, .27); l.angle = math.radians(1.1); o = bpy.data.objects.new('sun', l); o.rotation_euler = s.to_track_quat('Z', 'Y').to_euler(); sc.collection.objects.link(o)
    # The far mountains stay out of the low sun's way.
    far = bpy.data.collections.new('no_shadow'); [far.objects.link(bpy.data.objects[n]) for n in ('far', 'near', 'distant')]; o.light_linking.blocker_collection = far
    for x in far.collection_objects: x.light_linking.link_state = 'EXCLUDE'
    # The wooded hills behind stand in their own shade.
    lit = bpy.data.collections.new('no_sun'); [lit.objects.link(bpy.data.objects[n]) for n in ('far', 'distant', 'castle') if n in bpy.data.objects]; o.light_linking.receiver_collection = lit
    for x in lit.collection_objects: x.light_linking.link_state = 'EXCLUDE'
    from fire import fire, embers
    fire(G); embers(G)
    [lit.objects.link(q) for q in bpy.data.objects if q.name.startswith('smoke')]   # the smoke stays black: sky and fire light it, not the sun
    for x in lit.collection_objects: x.light_linking.link_state = 'EXCLUDE'
    # Broken cloud: the last sun reaches the field only in pools. Painted in the field's own coordinates on a sheet the shadows alone can see.
    if 'pools' in SHOT:
        up_ = 45.; g0 = float(G['height'](np.array(20.), np.array(40.))); off = s * (up_ / s.z); m_ = G['Mat']('cloud_shadow'); m_.t.nodes.remove(m_.b); p_ = m_('VectorMath', m_('NewGeometry').outputs[0], (off.x, off.y, 0), operation='SUBTRACT').outputs[0]; q_ = m_('SeparateXYZ', p_).outputs; n_ = m_('TexNoise', p_); n_.inputs['Scale'].default_value = .045; n_.inputs['Detail'].default_value = 4.; best = 0.
        for px_, pz_, ra, rb, turn in SHOT['pools']:
            u_ = m_.math('SUBTRACT', q_[0], px_); v_ = m_.math('ADD', q_[1], pz_); c_, s_ = math.cos(turn), math.sin(turn); a_ = m_.math('DIVIDE', m_.math('ADD', m_.math('MULTIPLY', u_, c_), m_.math('MULTIPLY', v_, s_)), ra); e_ = m_.math('DIVIDE', m_.math('SUBTRACT', m_.math('MULTIPLY', v_, c_), m_.math('MULTIPLY', u_, s_)), rb); r_ = m_.math('SQRT', m_.math('ADD', m_.math('MULTIPLY', a_, a_), m_.math('MULTIPLY', e_, e_))); best = m_.math('MAXIMUM', best, m_.math('SUBTRACT', 1.35, r_))
        k7 = m_.math('MULTIPLY_ADD', m_.ramp(m_.math('ADD', best, m_.math('MULTIPLY', m_.math('SUBTRACT', n_.outputs[0], .5), 1.5)), .15, .62), 1 - SHOT.get('shade', .06), SHOT.get('shade', .06)); m_.t.links.new(m_('BsdfTransparent', m_('CombineColor', k7, k7, k7)).outputs[0], m_.out.inputs[0])
        w_ = 260; sheet = G['obj']('cloud_shadow', G['mesh']('cloud_shadow', np.array([(-w_, -w_, 0), (w_, -w_, 0), (w_, w_, 0), (-w_, w_, 0)], float), np.array([(0, 1, 2, 3)]), quad=True, smooth=False, mats=[m_.m])); sheet.location = (20 + off.x, -40 + off.y, g0 + up_)
        for k_ in ('camera', 'diffuse', 'glossy', 'transmission', 'volume_scatter'): setattr(sheet, 'visible_' + k_, False)
    cam = bpy.data.cameras.new('cam'); co = bpy.data.objects.new('cam', cam); sc.collection.objects.link(co); sc.camera = co; a, b_ = (Vector((p[0], -p[2], p[1])) for p in (eye, look)); co.location = a; co.rotation_euler = (b_ - a).to_track_quat('-Z', 'Y').to_euler(); cam.angle = math.radians(SHOT['fov']); cam.clip_end = 20000; cam.clip_start = .02
    cam.dof.use_dof = True; cam.dof.focus_distance = SHOT['focus']; cam.dof.aperture_fstop = SHOT['fstop']; cam.dof.aperture_blades = 9
    c = bpy.context.preferences.addons['cycles'].preferences if 'cycles' in bpy.context.preferences.addons else (bpy.ops.preferences.addon_enable(module='cycles'), bpy.context.preferences.addons['cycles'].preferences)[1]
    c.compute_device_type = 'METAL'; c.get_devices()
    for d in c.devices: d.use = d.type == 'METAL'
    sc.render.engine = 'CYCLES'; y = sc.cycles; y.device = 'GPU'; y.samples = opt('--spp', 48); y.use_adaptive_sampling = True; y.adaptive_threshold = .02; y.use_denoising = True; y.denoiser = 'OPENIMAGEDENOISE'; y.denoising_use_gpu = True; y.max_bounces = 7; y.diffuse_bounces = 3; y.glossy_bounces = 3; y.transmission_bounces = 4; y.transparent_max_bounces = 16; y.volume_bounces = 1; y.sample_clamp_indirect = 6; y.caustics_reflective = False; y.caustics_refractive = False
    r = sc.render; r.resolution_x, r.resolution_y = 1920, SHOT.get('h', 804); r.resolution_percentage = int(opt('--scale', .5) * 100); r.use_persistent_data = False; r.image_settings.file_format = 'OPEN_EXR_MULTILAYER'; r.image_settings.color_depth = '16'; r.image_settings.exr_codec = 'DWAA'; sc.view_layers[0].use_pass_z = True; sc.view_settings.view_transform = 'Raw'
    if '--crop' in G['A']: x0, x1, y0, y1 = map(float, opt('--crop', '').split(',')); r.use_border = r.use_crop_to_border = True; r.border_min_x, r.border_max_x, r.border_min_y, r.border_max_y = x0, x1, 1 - y1, 1 - y0
    bpy.context.view_layer.update(); M = co.matrix_world.to_3x3(); json.dump(dict(m=[list(v) for v in M], fov=SHOT['fov'], eye=list(a), sun=list(s)), open(f"{F}/out/{opt('--out', G['A'][0])}.json", 'w'))
