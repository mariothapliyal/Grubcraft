"""Aerial perspective inside the render: every surface fades into sunlit mist by its distance from the camera, so smoke, leaves and soft edges sit in it correctly."""
import bpy, math
def air(G):
    SHOT, sc = G['SHOT'], G['sc']; from shots import SUN; SUN = SHOT.get('sunpos', SUN)
    n = math.sqrt(sum(v * v for v in SUN)); sun = (SUN[0] / n, -SUN[2] / n, SUN[1] / n)
    base, warm = SHOT.get('air', (.10, .125, .17)), (1., .46, .18); k1, k2 = SHOT.get('glow', (.50, 1.5)); H, y0 = SHOT.get('misttop', 26.), 6.
    g = bpy.data.node_groups.new('air', 'ShaderNodeTree'); g.interface.new_socket('s', in_out='INPUT', socket_type='NodeSocketShader'); g.interface.new_socket('s', in_out='OUTPUT', socket_type='NodeSocketShader')
    N, K = g.nodes.new, g.links.new
    def M(op, a, b=0.):
        q = N('ShaderNodeMath'); q.operation = op
        for i, v in enumerate((a, b)): K(v, q.inputs[i]) if hasattr(v, 'links') else setattr(q.inputs[i], 'default_value', v)
        return q.outputs[0]
    def tint(mu):
        s = M('ADD', M('MULTIPLY', M('POWER', mu, 6.), k1), M('MULTIPLY', M('POWER', mu, 60.), k2)); c = N('ShaderNodeCombineColor')
        for i in range(3): K(M('ADD', M('MULTIPLY', s, warm[i]), base[i]), c.inputs[i])
        e = N('ShaderNodeEmission'); K(c.outputs[0], e.inputs[0]); return e.outputs[0], c.outputs[0]
    inc = N('ShaderNodeNewGeometry').outputs['Incoming']; dot = N('ShaderNodeVectorMath'); dot.operation = 'DOT_PRODUCT'; K(inc, dot.inputs[0]); dot.inputs[1].default_value = [-v for v in sun]; mu = M('MAXIMUM', dot.outputs['Value'], 0.); sp = N('ShaderNodeSeparateXYZ'); K(inc, sp.inputs[0]); z = N('ShaderNodeCameraData').outputs['View Distance']
    u = M('ADD', M('MAXIMUM', M('MULTIPLY', M('MULTIPLY', sp.outputs[2], z), -1 / H), -3.), .00137); f = M('DIVIDE', M('SUBTRACT', 1., M('EXPONENT', M('MULTIPLY', u, -1.))), u)
    od = M('ADD', M('MULTIPLY', M('MULTIPLY', z, SHOT.get('mist', .0011) * math.exp(-y0 / H)), f), M('MULTIPLY', z, SHOT.get('haze', .00013))); a = M('MULTIPLY', M('SUBTRACT', 1., M('EXPONENT', M('MULTIPLY', od, -1.))), N('ShaderNodeLightPath').outputs['Is Camera Ray'])
    m = N('ShaderNodeMixShader'); i, o = N('NodeGroupInput'), N('NodeGroupOutput'); K(a, m.inputs[0]); K(i.outputs[0], m.inputs[1]); K(tint(mu)[0], m.inputs[2]); K(m.outputs[0], o.inputs[0])
    for x in bpy.data.materials:
        if not x.use_nodes or x.name == 'cloud_shadow': continue
        x.cycles.emission_sampling = 'NONE'   # haze is not a lamp
        t = x.node_tree; out = next((q for q in t.nodes if q.type == 'OUTPUT_MATERIAL'), None)
        if not out or not out.inputs[0].links: continue
        s = out.inputs[0].links[0].from_socket; q = t.nodes.new('ShaderNodeGroup'); q.node_tree = g
        # Cut-out leaves: only the leaf itself takes the haze, not the clear part of its card.
        if s.node.type == 'MIX_SHADER' and any(l.from_node.type == 'BSDF_TRANSPARENT' for l in s.node.inputs[1].links): h = s.node.inputs[2]; s = h.links[0].from_socket; t.links.new(s, q.inputs[0]); t.links.new(q.outputs[0], h)
        else: t.links.new(s, q.inputs[0]); t.links.new(q.outputs[0], out.inputs[0])
    # the same air in front of the sky, thickest at the horizon
    g = sc.world.node_tree; N, K = g.nodes.new, g.links.new; b = g.nodes['Background']; w = next(q for q in g.nodes if q.type == 'OUTPUT_WORLD'); inc = N('ShaderNodeNewGeometry').outputs['Incoming']; dot = N('ShaderNodeVectorMath'); dot.operation = 'DOT_PRODUCT'; K(inc, dot.inputs[0]); dot.inputs[1].default_value = [-v for v in sun]; sp = N('ShaderNodeSeparateXYZ'); K(inc, sp.inputs[0])
    c = tint(M('MAXIMUM', dot.outputs['Value'], 0.))[1]; e = N('ShaderNodeBackground'); K(c, e.inputs[0]); m = N('ShaderNodeMixShader'); K(M('MULTIPLY', M('MULTIPLY', M('EXPONENT', M('MULTIPLY', M('MAXIMUM', M('MULTIPLY', sp.outputs[2], -1.), 0.), -16.)), SHOT.get('skyhaze', .55)), N('ShaderNodeLightPath').outputs['Is Camera Ray']), m.inputs[0]); K(b.outputs[0], m.inputs[1]); K(e.outputs[0], m.inputs[2]); K(m.outputs[0], w.inputs[0])
