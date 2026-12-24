"""The burning hamlet: smoke and flame as real volumes, its light, and sparks on the wind."""
import bpy, math, numpy as np
def fire(G):
    SHOT, Mat, height, sc, mesh, obj, scatter = (G[k] for k in ('SHOT', 'Mat', 'height', 'sc', 'mesh', 'obj', 'scatter'))
    if not SHOT.get('burn'): return
    r = np.random.default_rng(9)
    for i, (x, z, big, flame) in enumerate(SHOT.get('fires', [(-46, 18, 1., 1.), (-58, -8, .75, .6), (-150, -60, 1.5, .0)])):
        y = float(height(np.array(float(x)), np.array(float(z)))); H = 95 * big; m = Mat(f'smoke{i}'); m.t.nodes.remove(m.b)
        p = m('SeparateXYZ', m('TexCoord').outputs[3]); X, Y, Z = p.outputs; hh = m.math('MAXIMUM', Z, 0.); t = m.math('DIVIDE', hh, H); lean = m.math('MULTIPLY', m.math('POWER', t, 1.35), H * .62)
        pos = m('CombineXYZ', m.math('SUBTRACT', X, lean), Y, m.math('MULTIPLY', Z, .62)); warp = m('TexNoise', pos.outputs[0]); warp.inputs['Scale'].default_value = .07 / big; warp.inputs['Detail'].default_value = 2
        q = m('VectorMath', pos, m('VectorMath', m('VectorMath', warp.outputs[1], (.5, .5, .5), operation='SUBTRACT').outputs[0], (16 * big,) * 3, operation='MULTIPLY').outputs[0], operation='ADD').outputs[0]
        s = m('SeparateXYZ', q); wide = m.math('MULTIPLY_ADD', hh, .23, 3.6 * big); rad = m.math('DIVIDE', m.math('SQRT', m.math('ADD', m.math('POWER', s.outputs[0], 2.), m.math('POWER', s.outputs[1], 2.))), wide)
        n = m('TexNoise', q); n.inputs['Scale'].default_value = .21 / big; n.inputs['Detail'].default_value = 7; n.inputs['Roughness'].default_value = .62
        d = m.ramp(m.math('SUBTRACT', m.math('MULTIPLY_ADD', n.outputs[0], 1.7, -.30), m.math('MULTIPLY', rad, .62)), .06, .30); thin = m.math('MULTIPLY', m.math('SUBTRACT', 1., m.ramp(t, .45, 1.)), m.math('DIVIDE', 1.0 / big, m.math('MULTIPLY_ADD', hh, .035, 1.))); dens = m.math('MULTIPLY', m.math('MULTIPLY', d, thin), m.ramp(hh, 5. * big, 15. * big))   # smoke gathers above the flames
        hot = m.math('MULTIPLY', m.math('SUBTRACT', 1., m.ramp(hh, 2., 13. * big)), m.ramp(m.math('SUBTRACT', n.outputs[0], m.math('MULTIPLY', rad, .16)), .34, .56))
        v = m('VolumePrincipled'); m.put(v.inputs['Color'], (.16, .145, .14, 1)); m.put(v.inputs['Density'], dens); m.put(v.inputs['Anisotropy'], .35); m.put(v.inputs['Emission Color'], (1., .27, .045, 1)); m.put(v.inputs['Emission Strength'], m.math('MULTIPLY', hot, 1.6 * flame)); m.t.links.new(v.outputs[0], m.out.inputs[1])
        if flame:   # tongues of flame, in a tight volume of their own
            fh = 15. * flame ** .5; t = m.math('DIVIDE', m.math('MAXIMUM', Z, 0.), fh)
            sway = m('TexNoise', m('CombineXYZ', X, Y, m.math('MULTIPLY', Z, .5))); sway.inputs['Scale'].default_value = .22; sv = m('VectorMath', m('VectorMath', sway.outputs[1], (.5, .5, .5), operation='SUBTRACT').outputs[0], (5., 5., 0), operation='MULTIPLY').outputs[0]
            q = m('VectorMath', m('CombineXYZ', m.math('SUBTRACT', X, m.math('MULTIPLY', m.math('MULTIPLY', t, t), 5.)), Y, m.math('MULTIPLY', Z, .30)), sv, operation='ADD').outputs[0]
            n = m('TexNoise', q); n.inputs['Scale'].default_value = .95; n.inputs['Detail'].default_value = 5.; n.inputs['Roughness'].default_value = .55; ridge = m.math('SUBTRACT', 1., m.math('MULTIPLY', m.math('ABSOLUTE', m.math('SUBTRACT', n.outputs[0], .5)), 7.5))
            ex, ey = m.math('DIVIDE', m.math('SUBTRACT', X, m.math('MULTIPLY', t, 2.5)), 6.2), m.math('DIVIDE', Y, 5.4); rad = m.math('SQRT', m.math('ADD', m.math('MULTIPLY', ex, ex), m.math('MULTIPLY', ey, ey))); body = m.math('SUBTRACT', m.math('SUBTRACT', 1.12, m.math('MULTIPLY', rad, m.math('MULTIPLY_ADD', t, .9, .75))), m.math('MULTIPLY', t, 1.3))
            k = m.math('MULTIPLY', m.ramp(m.math('ADD', ridge, m.math('MULTIPLY_ADD', body, 1.1, -.95)), .05, .95), m.ramp(body, 0., .25)); hue = m('ValToRGB', k); e = hue.color_ramp.elements; e[0].color = (.9, .05, .004, 1); e[1].color = (1., .62, .20, 1); e.new(.45).color = (1., .20, .018, 1)
            f_ = m('VolumePrincipled'); m.put(f_.inputs['Color'], (.02, .015, .012, 1)); m.put(f_.inputs['Density'], m.math('MULTIPLY', m.math('MULTIPLY_ADD', k, .95, m.math('MULTIPLY', m.ramp(body, .15, .8), .16)), m.ramp(Z, 0., 1.6))); m.put(f_.inputs['Emission Color'], hue.outputs[0]); m.put(f_.inputs['Emission Strength'], m.math('MULTIPLY', m.math('POWER', k, 3.), 25.)); m.t.links.new(m('AddShader', v, f_).outputs[0], m.out.inputs[1])
        w = 26 * big; c = np.array([(a, 0 if k == 0 else H, b) for k in (0, 1) for a, b in ((-w * .7, -w), (H * .62 + w, -w), (H * .62 + w, w), (-w * .7, w))], float); f = np.array([(0, 1, 2, 3), (7, 6, 5, 4), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)])
        o = obj(f'smoke{i}', mesh(f'smoke{i}', G['B'](c), f, quad=True, smooth=False, mats=[m.m])); o.location = (x, -z, y + .1); o.visible_shadow = False
        try: m.m.cycles.volume_step_rate = .30 if flame else 2.
        except AttributeError: pass
        if flame:
            for k in range(4):
                l = bpy.data.lights.new('fire', 'POINT'); l.energy = 4200 * flame; l.color = (1., .36, .09); l.shadow_soft_size = 1.6; l.cycles.max_bounces = 2; a = bpy.data.objects.new('fire', l); a.location = (x + r.uniform(-6, 6), -z + r.uniform(-5, 5), y + r.uniform(2.5, 9)); sc.collection.objects.link(a)
def embers(G):
    """Sparks from the hamlet and the last fine rain, caught by the low sun."""
    SHOT, Mat, mesh, scatter, eye, look = (G[k] for k in ('SHOT', 'Mat', 'mesh', 'scatter', 'eye', 'look')); r = np.random.default_rng(31)
    d = look - eye; d = d / np.linalg.norm(d); s = np.cross(d, (0, 1, 0)); s /= np.linalg.norm(s); u = np.cross(s, d); t = math.tan(math.radians(SHOT['fov'] / 2)) * 1.1
    def cloud(n, a, b): z = (r.uniform(a ** 3, b ** 3, n)) ** (1 / 3); return eye + z[:, None] * (d + r.uniform(-t, t, n)[:, None] * s + r.uniform(-t, t, n)[:, None] * .6 * u)
    v = np.array([(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)], float); f = np.array([(0, 2, 4), (2, 1, 4), (1, 3, 4), (3, 0, 4), (2, 0, 5), (1, 2, 5), (3, 1, 5), (0, 3, 5)])
    if n := SHOT.get('embers', 0):
        m = Mat('ember'); m.set(Base_Color=(0, 0, 0, 1), Emission_Color=(1., .22, .03, 1), Emission_Strength=60.); m.m.cycles.emission_sampling = 'NONE'
        scatter('embers', [mesh('ember', v * (.0022, .0016, .0055), f, mats=[m.m])], cloud(n, SHOT.get('embernear', 3.2), 18), r.uniform(0, 6.28, (n, 3)), r.lognormal(0, .5, n), np.zeros(n))
    if n := SHOT.get('rain', 0):
        m = Mat('rain'); m.set(Base_Color=(1, 1, 1, 1), Roughness=.05, IOR=1.33, Transmission_Weight=1.)
        scatter('rain', [mesh('drop', v * (.0007, .0007, .045), f, mats=[m.m])], cloud(n, .9, 16), np.stack([r.normal(.10, .02, n), r.normal(.16, .02, n), np.zeros(n)], 1), np.ones(n), np.zeros(n))
    for x, z, h, e, size in SHOT.get('rims', []):   # x, z, height, power, size: more of the same low sun, for one man
        import bpy; from mathutils import Vector
        l = bpy.data.lights.new('rim', 'AREA'); l.energy = e; l.color = (1., .52, .22); l.size = size; o = bpy.data.objects.new('rim', l); y = float(G['height'](np.array(float(x)), np.array(float(z)))) + h; o.location = (x, -z, y); a = SHOT['rimto']; o.rotation_euler = (Vector((a[0], -a[1], y - h + 1.4)) - o.location).to_track_quat('-Z', 'Y').to_euler(); o.visible_camera = False; G['sc'].collection.objects.link(o)
