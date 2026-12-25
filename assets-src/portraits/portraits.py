"""Renders the game's portraits from the revamped models (Blender's Cycles, one light setup, a backdrop for each faction).

portraits.py OUT [--only NAME ...] [--faction ember] [--new] [--part K/N] [--samples 40]
portraits.py OUT --sheet          joins what is there into atlases and a picture to look at

Names, order, 96 px cells, angles, framing and upgrade pips are those of tools/gc_artbake/src/portraits (the names are
read from assets/portraits.txt).  For each name, in OUT/<faction>/: <Name>.png (96, on the backdrop), large/<Name>.png (384, on the
backdrop), cut/<Name>.png (96, clear ground and the soft dark line, as today's atlas), cut-large/<Name>.png (384, clear)."""
import argparse, math, os, re, sys, glob
import numpy as np
from PIL import Image, ImageDraw, ImageFilter
HERE = os.path.dirname(os.path.abspath(__file__)); REVAMP = os.environ.get('REVAMP', '/mnt/project-files/assets-src/revamp'); BIG, CELL, COLUMNS = 384, 96, 16
CLOTH = (172, 160, 142)
NAMES = f'{HERE}/../../assets/portraits.txt'
names = [l.split('\t') for l in open(NAMES).read().splitlines()]; ORDER = [n for n, _ in names]; MODEL = dict(names); UNITS = set(ORDER[:ORDER.index('Clan Hall')])
FIRST = dict(ember='Clan Hall', brood='Hive', choir='Spire', concord='Counting House'); S = list(FIRST)
def faction(n):
    if n in ORDER[5:19]: return 'wild'
    if n not in UNITS: i = ORDER.index(n); return [f for f in S if ORDER.index(FIRST[f]) <= i][-1]
    for f in S:
        if n in UNIT_OF[f]: return f
UNIT_OF = dict(
    ember='Yari Ashigaru|Yumi Ashigaru|Hands|Battering Ram|Katana Samurai|Mounted Samurai|Yabusame Riders|Ember Rocket Cart|War Kite|Oni-Bound|Spectral Samurai|Fire Spirit|The Daimyo|The Ronin|The Onmyoji|Seiro|Ishibiya'.split('|'),
    brood='Skitterlings|Gnawer|Chitin Guard|Reclaimer|Spitters|Burrowers|Mantid Reapers|Shellbacks|Drone-Moths|Broodmother Bulk|Colossus Maw|Spawnlings|The Queen-in-Waiting|The Devourer|The Whisperer|Butting Grub|Climbing Hulk|Spitting Gorge'.split('|'),
    choir='Shardlings|Tuner|Prism Lancers|Harmonic Walkers|Glass Striders|Skyglass|Conductor|Monolith|The Maestro|The Refractor|The Hollow Bell|Resonance Spike|Phase Arch|Shatter Harp'.split('|'),
    concord='Bone Pikes|Ledger Clerk|Caravan|Crossbow Auditors|Gravewardens|Debt Collectors|Lantern Wraiths|Mausoleum Engine|The Insolvent|Bound Dead|Grubfolk Militia|The Magnate|The Undertaker|The Usurer|Coffin Ram|Bone Belfry|Corpse Flinger'.split('|'))
L1 = "Castle Keep|Fire-Arrow Watchtower|Great Ballista Yagura|Great Horoku Tower|Stone Wall|Yagura Gatehouse|Braced Timber Bridge|Great Hive|Spine Bastion|Harpoon Gullet|Acid Gorger|Chitin Wall|Chitin Maw|Ribbed Chitin Span|Cathedral|Great Bell Tower|Prism Spire|Choral Obelisk|Glass Wall|Braced Glass Span|Exchange|Toll House|Debt Collector's Bolt|Ossuary Catapult|Ossuary Wall|Gate of Debts|Braced Bone Causeway".split('|')
L2 = "Daimyo's Citadel|Castle Wall|Stone-Footed Bridge|Throne Hive|Thorn Bulwark|Rooted Chitin Span|Grand Organ|Singing Wall|Anchored Glass Span|Grand Bourse|Mausoleum Wall|Iron-Shod Causeway".split('|')
# Creeps and hirelings that borrow a faction's model: their cloth and wash, as in subjects.rs.
CAMP = (128, 140, 96); GRUB = (160, 104, 62); RONIN = (46, 50, 66)
BORROWED = {'Gutworms': (CAMP, (1.25, .70, .70)), 'Bile Toads': (CAMP, (.65, 1.10, .45)), 'Marrow Golems': (CAMP, (1.30, 1.20, .85)), 'Rib Harpies': (CAMP, (1.20, .90, .55)), 'The Old Mouth': (CAMP, (.90, .50, .60)), 'Village Guard': ((110, 130, 70), (.80, 1.10, .70)), 'Town Watch': ((72, 104, 170), (.70, .88, 1.40)), 'Bazaar Guard': ((224, 120, 52), (1.45, .82, .55)), 'Grubfolk Slingers': (GRUB, (1.10, .95, .80)), 'Grubfolk Reeve': (GRUB, (1.10, .95, .80)), 'Titan-spawn Tamers': (GRUB, (.85, .80, 1.15)), 'Grubfolk Caravan': (GRUB, (1.12, 1.0, .82)), 'Ronin Blades': (RONIN, (.82, .82, .90)), 'Ronin Bows': (RONIN, (.82, .82, .90))}
# The models made for the creeps, as OWN in gc_game's creeps.rs.
OWN = {'Gutworms': 'gutworm', 'Bile Toads': 'bile-toad', 'Marrow Golems': 'marrow-golem', 'Titan-spawn Tamers': 'marrow-golem', 'Rib Harpies': 'rib-harpy', 'The Old Mouth': 'old-mouth'}
BUST = set('Yari Ashigaru|Yumi Ashigaru|Hands|Katana Samurai|Oni-Bound|Spectral Samurai|The Daimyo|The Ronin|The Onmyoji|Ledger Clerk|Bone Pikes|Crossbow Auditors|Gravewardens|Debt Collectors|Lantern Wraiths|The Insolvent|Bound Dead|Grubfolk Militia|The Magnate|The Undertaker|The Usurer'.split('|'))
CLOSER = {'Mounted Samurai': (.72, 0, .22), 'Yabusame Riders': (.74, 0, .16), 'War Kite': (.82, 0, 0), 'Shardlings': (.66, 0, .30), 'Tuner': (.66, 0, .30), 'Prism Lancers': (.68, 0, .28), 'Harmonic Walkers': (.66, 0, .30), 'Glass Striders': (.74, 0, .18), 'Conductor': (.68, 0, .28), 'The Maestro': (.66, 0, .32), 'The Refractor': (.68, 0, .28), 'The Hollow Bell': (.85, 0, .1), 'Skyglass': (.82, 0, 0), 'Yari Ashigaru': (1.25, 0, -.1), 'Yumi Ashigaru': (1.45, 0, -.25), 'The Daimyo': (.80, 0, -.36)}
TURNED = {'The Daimyo': 22}
FLIES = {'War Kite', 'Skyglass', 'Drone-Moths', 'Fire Spirit', 'Lantern Wraiths'}
ALIAS = {'Castle Wall': 'castle_wall', 'Yagura Gatehouse': 'yagura_gatehouse', 'Mounted Samurai': 'mounted-samurai', 'Yabusame Riders': 'yabusame', 'Ember Rocket Cart': 'rocket-cart', 'Chitin Guard': 'chitinguard', 'Mantid Reapers': 'mantid', 'Drone-Moths': 'moths', 'Broodmother Bulk': 'bulk', 'Colossus Maw': 'maw', 'Stone Wall': 'stone_wall', 'Stake Line': 'stakes', 'Cart Barricade': 'barricade', 'Stone Weir': 'weir', 'Bone Stakes': 'stakes', 'Coffin Barricade': 'barricade', 'Ossuary Dam': 'weir', 'Bone Ramp': 'earth-ramp', 'The Queen-in-Waiting': 'queen'}
DUG = r'Moat$|Ditch$|Channel$'; LINE = DUG + r'|Bank$|Levee$'
SPAN = dict(ember='bridge', brood='chitin-span', choir='glass-span', concord='bridge')
def slug(s): return re.sub(r'[^a-z0-9]+', '-', s.lower().replace("'", '')).strip('-')
def file(f, folder, look=''):
    for l in ([look, look.replace('_', '-')] if look else ['']):
        p = f'{REVAMP}/{f}/{folder}/{folder}{"_" + l if l else ""}_lod0.glb'
        if os.path.exists(p): return p
def folder_of(n):
    """The faction and folder that hold a name's model, or None while it is not there."""
    if n in BORROWED:                        # a hireling or creep with a model of its own by now
        for f in S + ['wild']:
            for k in (slug(n), OWN.get(n)):
                if k and file(f, k): return f, k
    m = MODEL[n]; k = slug(m); c = [ALIAS.get(m), k, k.replace('-', '_'), k.removeprefix('the-'), 'the-' + k]
    for f in ([faction(m)] if faction(m) != 'wild' else S) + ['wild']:
        for x in c:
            if x and file(f, x): return f, x
def parts(n):
    """What stands in a picture: (file, x, y, z, turn), glb axes, as built.rs puts the pieces."""
    f = faction(n); out = []
    def put(folder, look, x=0, y=0, z=0, t=0, need=False):
        p = file(f, folder, look)
        if p: out.append((p, x, y, z, t))
        return p
    if re.search(r'Bridge$|Span$|Causeway$', n):
        k = SPAN[f]; lv = 1 + (n in L1) + 2 * (n in L2)
        if not file(f, k): return None
        for i, z in enumerate((-1, 0, 1)):
            put(k, 'deck_' + 'abc'[i], z=z) or put(k, '', z=z); put(k, 'stringer', z=z)
            for s in (0, 180): put(k, 'rail_rope' if lv == 1 else 'rail', z=z, t=s)
        for t in (0, 180):
            for z in (-1.5, -.5, .5, 1.5): put(k, 'rail_post', z=z, t=t)
        for z in (-1, 1):
            put(k, f'pier_l{lv}_mid', z=z)
            if lv == 3: put(k, 'cutwater_mid', z=z)
        return out
    g = folder_of(n)
    if not g: return None
    f, k = g
    if n.endswith('Ramp') or n == 'Glass Stair':
        put(k, 'foot', y=-.2, z=-1.9)
        for i, z in enumerate((-.5, .5, 1.5)):
            y = .95 * i; put(k, 'deck_b' if i % 2 else 'deck_a', y=y, z=z) or put(k, '', y=y, z=z); put(k, 'footing', y=y, z=z)
            for t in (0, 180): put(k, 'kerb', y=y, z=z, t=t); put(k, 'kerb_post', y=y, z=z, t=t)
        put(k, 'head', y=2.5, z=2.6); return out
    if file(f, k, 'run_b') or n in ('Stake Line', 'Cart Barricade', 'Bone Stakes', 'Coffin Barricade'):
        put(k, '', -.5, t=-90); put(k, 'run_b', .5, t=-90) or put(k, 'b', .5, t=-90) or put(k, '', .5, t=-90)
        put(k, 'post', 0, t=-90); put(k, 'end_post', -1, t=-90); put(k, 'end_post', 1, t=-90); return out
    if re.search(LINE, n):                   # a length of it with both its ends; a ditch full, as it is once it meets a river
        full = '_full' if re.search(DUG, n) else ''
        for x, look, t in ((-1, 'end', -90), (0, '', -90), (1, 'end', 90)): put(k, (look + full.replace('_', '-') if look else full[1:]), x, t=t)
        return out
    if n in ('Stone Weir', 'Chitin Dam', 'Glass Sluice', 'Ossuary Dam'):
        for x in (-1, 0, 1): put(k, '', x, t=-90)
        return out
    put(k, 'sprung' if n == 'Grave Hands' else ''); return out          # Grave Hands lie hidden until they spring
# ---- backdrops: out of focus, darkest at the edges, lit where the subject stands
def noise(rs, n, cells):
    a = Image.fromarray((rs.rand(cells + 1, cells + 1) * 255).astype('uint8')).resize((n, n), Image.BICUBIC); return np.asarray(a, float) / 255
def backdrop(f, n=BIG):
    rs = np.random.RandomState(dict(ember=3, brood=8, choir=5, concord=11, wild=14)[f]); y, x = np.mgrid[0:n, 0:n] / (n - 1); c = lambda *v: np.array(v, float)
    top, mid, low, glow, dark = dict(ember=(c(62, 34, 44), c(196, 104, 62), c(92, 52, 44), c(255, 190, 120), c(44, 26, 32)), brood=(c(40, 24, 44), c(120, 84, 62), c(52, 34, 34), c(226, 176, 92), c(30, 18, 28)), choir=(c(26, 26, 70), c(74, 70, 138), c(34, 34, 78), c(170, 150, 230), c(18, 18, 50)), concord=(c(34, 48, 50), c(98, 122, 108), c(44, 52, 48), c(224, 214, 150), c(22, 30, 32)), wild=(c(56, 78, 92), c(142, 148, 112), c(74, 72, 50), c(236, 224, 170), c(36, 44, 36)))[f]
    t = np.clip(y / .62, 0, 1)[..., None] ** 1.4; a = top * (1 - t) + mid * t; b = np.clip((y - .62) / .38, 0, 1)[..., None]; a = a * (1 - b) + low * b
    g = np.exp(-(((x - .54) / .36) ** 2 + ((y - .46) / .34) ** 2))[..., None]; a = a * (1 - .42 * g) + glow * .42 * g
    im = Image.new('L', (n, n), 0); d = ImageDraw.Draw(im); q = lambda pts: [(px * n, py * n) for px, py in pts]
    if f == 'ember':                       # far roofs and a mountain
        d.polygon(q([(-.1, .7), (.18, .42), (.27, .40), (.6, .7)]), fill=90)
        for cx, by, s in ((.05, .72, .20), (.93, .70, .26)):
            for k in range(3): w = s * (1 - .25 * k); yy = by - s * .55 * k; d.polygon(q([(cx - w, yy), (cx - w * .6, yy - .10), (cx + w * .6, yy - .10), (cx + w, yy), (cx + w * .5, yy + .02), (cx + w * .5, yy + .12), (cx - w * .5, yy + .12), (cx - w * .5, yy + .02)]), fill=210)
    elif f == 'brood':                     # resin strands and ribs of a hive
        for cx in (.02, .14, .86, .99): d.line(q([(cx + .07 * math.sin(5 * v + cx * 9), v) for v in np.linspace(-.05, 1.05, 30)]), fill=200, width=int(n * (.05 + .05 * (cx % .3))))
        d.arc((-.15 * n, -.2 * n, 1.15 * n, 1.3 * n), 180, 360, fill=170, width=int(.09 * n))
    elif f == 'choir':                     # tall crystals
        for cx, h, w, l in ((.06, .30, .09, .03), (.20, .48, .06, -.02), (.83, .40, .07, .03), (.95, .20, .10, -.03)): d.polygon(q([(cx - w, 1), (cx - w * .8, h + .14), (cx + l, h), (cx + w * .8, h + .12), (cx + w, 1)]), fill=170)
    elif f == 'concord':                   # gables and crosses in fog
        for cx, w, h in ((.07, .13, .44), (.24, .08, .58), (.80, .09, .54), (.96, .14, .38)): d.polygon(q([(cx - w, 1), (cx - w, h + .10), (cx - w * .55, h + .09), (cx - w * .5, h + .04), (cx, h), (cx + w * .5, h + .04), (cx + w * .55, h + .09), (cx + w, h + .10), (cx + w, 1)]), fill=190)
    else:
        for i in range(9): cx = rs.rand(); h = .45 + .14 * rs.rand(); d.polygon(q([(cx - .1, .74), (cx, h), (cx + .1, .74)]), fill=150)
    s = np.asarray(im.filter(ImageFilter.GaussianBlur(n * .012)), float)[..., None] / 255 * (1 - .75 * np.clip((y - .5) / .3, 0, 1)[..., None]); a = a * (1 - .62 * s) + dark * .62 * s
    fog = (noise(rs, n, 5) * .6 + noise(rs, n, 11) * .4 - .5)[..., None]; a = a * (1 + .22 * fog)
    r = np.hypot((x - .5) / .72, (y - .47) / .74)[..., None]; a = a * (1 - .62 * np.clip(r - .35, 0, 1) ** 1.3)
    l = Image.new('L', (n, n), 0); d = ImageDraw.Draw(l)          # sparks, spores, glints, lanterns
    for i in range(dict(ember=26, brood=16, choir=22, concord=7, wild=8)[f]):
        px, py = rs.rand(2) * n; rr = n * (.003 + .006 * rs.rand()) * (2.2 if f == 'concord' else 1); d.ellipse((px - rr, py - rr, px + rr, py + rr), fill=int(120 + 130 * rs.rand()))
    e = (np.asarray(l.filter(ImageFilter.GaussianBlur(n * .003)), float) * .8 + 1.4 * np.asarray(l.filter(ImageFilter.GaussianBlur(n * .012)), float))[..., None] / 255
    spark = dict(ember=(255, 170, 80), brood=(170, 240, 90), choir=(200, 240, 255), concord=(255, 214, 120), wild=(240, 240, 190))[f]
    return np.clip(a + np.array(spark) * e * .8, 0, 255)
def pips(im, level):
    k = 8; n = CELL * k; o = Image.new('RGBA', (n, n)); d = ImageDraw.Draw(o)
    for i in range(level):
        cx, cy = (10 + 13 * i) * k, n - 10 * k
        for r, c in ((6, (30, 22, 18, 255)), (4, (242, 196, 70, 255))): d.polygon([(cx - r * k, cy), (cx, cy - r * k), (cx + r * k, cy), (cx, cy + r * k)], fill=c)
    im.alpha_composite(o.resize(im.size, Image.LANCZOS)); return im
def finish(n, raw, out):
    f = faction(n); D = f'{out}/{f}'; lv = 1 * (n in L1) + 2 * (n in L2)
    for s in ('', '/large', '/cut', '/cut-large'): os.makedirs(D + s, exist_ok=True)
    pre = np.asarray(raw.convert('RGBa'), float); al = pre[..., 3:] / 255
    halo = np.asarray(raw.getchannel('A').filter(ImageFilter.GaussianBlur(7)), float)[..., None] / 255      # a soft shade behind, so dark and light both stand off
    big = Image.fromarray(np.clip(pre[..., :3] + backdrop(f) * (1 - .45 * halo) * (1 - al), 0, 255).astype('uint8')).convert('RGBA'); small = big.resize((CELL, CELL), Image.LANCZOS).filter(ImageFilter.UnsharpMask(.7, 60, 0))
    pips(big, lv).convert('RGB').save(f'{D}/large/{n}.png'); pips(small, lv).convert('RGB').save(f'{D}/{n}.png')
    pips(raw.copy(), lv).save(f'{D}/cut-large/{n}.png'); c = raw.convert('RGBa').resize((CELL, CELL), Image.LANCZOS).convert('RGBA'); a = c.getchannel('A')
    ring = a.point(lambda v: 255 if v > 90 else 0).filter(ImageFilter.MaxFilter(5)).filter(ImageFilter.GaussianBlur(.7)).point(lambda v: int(v * .8)); o = Image.new('RGBA', (CELL, CELL), (30, 22, 18, 0)); o.putalpha(ring); o.alpha_composite(c); pips(o, lv).save(f'{D}/cut/{n}.png')
def sheet(out):
    rows = -(-len(ORDER) // COLUMNS); lost = []; os.makedirs(f'{out}/atlas', exist_ok=True)
    for kind, sub in (('portraits', ''), ('portraits-cut', '/cut')):
        Z = Image.new('RGBA', (COLUMNS * CELL, rows * CELL))
        for i, n in enumerate(ORDER):
            p = f'{out}/{faction(n)}{sub}/{n}.png'
            if os.path.exists(p): Z.paste(Image.open(p).convert('RGBA'), (i % COLUMNS * CELL, i // COLUMNS * CELL))
            elif not sub: lost.append(n)
        Z.save(f'{out}/atlas/{kind}.png')
    open(f'{out}/atlas/portraits.txt', 'w').write(open(NAMES).read()); open(f'{out}/atlas/missing.txt', 'w').write('\n'.join(lost) + '\n'); print(len(ORDER) - len(lost), 'of', len(ORDER), 'missing:', ', '.join(lost))
# ---- Blender
def render(n, ps, png, samples):
    import bpy
    from mathutils import Vector, Matrix
    bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; f = faction(n); cloth, wash = BORROWED.get(n, (CLOTH, (1, 1, 1))); wash = (1, 1, 1) if folder_of(n) and folder_of(n)[1] in (slug(n), OWN.get(n)) else wash; lin = [((v / 255 + .055) / 1.055) ** 2.4 for v in cloth]; mats = {}
    def mat(D):
        if D in mats: return mats[D]
        m = bpy.data.materials.new('m'); m.use_nodes = True; nt = m.node_tree; L = nt.links.new; N = nt.nodes.new; b = nt.nodes['Principled BSDF']; mats[D] = m
        def tex(k, data=True):
            t = N('ShaderNodeTexImage'); t.image = bpy.data.images.load(f'{D}/{k}.png', check_existing=True); t.image.colorspace_settings.name = 'Non-Color' if data else 'sRGB'; return t.outputs[0]
        has = lambda k: os.path.exists(f'{D}/{k}.png')
        def mix(a, c, fac, kind='MIX'):
            t = N('ShaderNodeMix'); t.data_type = 'RGBA'; t.blend_type = kind; t.clamp_result = False
            for i, v in ((0, fac), (6, a), (7, c)):
                if hasattr(v, 'is_output'): L(v, t.inputs[i])
                else: t.inputs[i].default_value = v
            return t.outputs[2]
        al = tex('albedo', False); g = N('ShaderNodeRGBToBW'); L(al, g.inputs[0]); q = N('ShaderNodeMath'); q.operation = 'MULTIPLY'; q.inputs[1].default_value = 1.25; q.use_clamp = True; L(g.outputs[0], q.inputs[0])
        col = mix(al, mix((*lin, 1), q.outputs[0], 1.0, 'MULTIPLY'), tex('team')) if has('team') else al
        if wash != (1, 1, 1): col = mix(col, (*wash, 1), 1.0, 'MULTIPLY')
        s = N('ShaderNodeSeparateColor'); L(tex('orm'), s.inputs[0]); ao = N('ShaderNodeMapRange'); ao.inputs[3].default_value = .45; L(s.outputs[0], ao.inputs[0]); L(mix(col, ao.outputs[0], 1.0, 'MULTIPLY'), b.inputs['Base Color'])
        L(s.outputs[1], b.inputs['Roughness']); L(s.outputs[2], b.inputs['Metallic']); nm = N('ShaderNodeNormalMap'); L(tex('normal'), nm.inputs['Color']); L(nm.outputs[0], b.inputs['Normal'])
        if has('emissive'): L(tex('emissive', False), b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 3.0 if has('glass') else 1.6
        if has('glass'):
            hs = N('ShaderNodeHueSaturation'); hs.inputs['Saturation'].default_value = 1.7; L(b.inputs['Base Color'].links[0].from_socket, hs.inputs['Color']); L(hs.outputs[0], b.inputs['Base Color'])
        if has('glass'):                    # clear parts: a hard shine, and light carried inside them
            z = N('ShaderNodeSeparateColor'); L(tex('glass'), z.inputs[0]); L(z.outputs[0], b.inputs['Coat Weight']); b.inputs['Coat Roughness'].default_value = .05; L(col, b.inputs['Subsurface Radius']); b.inputs['Subsurface Scale'].default_value = .12; L(z.outputs[0], b.inputs['Subsurface Weight'])
        return m
    root = bpy.data.objects.new('root', None); sc.collection.objects.link(root); body = []; heads = None
    for p, x, y, z, t in ps:
        old = set(bpy.data.objects); acts = set(bpy.data.actions); bpy.ops.import_scene.gltf(filepath=p); new = set(bpy.data.objects) - old; at = bpy.data.objects.new('at', None); sc.collection.objects.link(at); at.parent = root; at.location = (x, -z, y); at.rotation_euler = (0, 0, math.radians(t))
        for o in new:
            if o.name not in sc.collection.all_objects: continue
            if o.parent is None: o.parent = at
            if o.type == 'MESH' and len(o.data.polygons) > 1 and not o.name.startswith('Icosphere'):
                o.data.materials.clear(); o.data.materials.append(mat(os.path.dirname(p))); body.append(o)
            elif o.type == 'MESH': o.hide_render = True
        arm = next((o for o in new if o.type == 'ARMATURE'), None); A = {re.sub(r'\.\d+$', '', a.name).split('_Armature')[0]: a for a in set(bpy.data.actions) - acts}
        if arm and A:
            pick = next((k for k in [IDLE.get(MODEL[n]), 'Idle_Sword', 'Idle'] + [k for k in A if 'Idle' in k] if k in A), None)
            if arm.animation_data is None: arm.animation_data_create()
            for t_ in list(arm.animation_data.nla_tracks): arm.animation_data.nla_tracks.remove(t_)
            if pick:
                a = A[pick]; arm.animation_data.action = a
                if getattr(a, 'slots', None): arm.animation_data.action_slot = a.slots[0]
                sc.frame_set(int(a.frame_range[0]))
            heads = arm
    borrowed_model = MODEL[n]; bust = n in UNITS and borrowed_model in BUST; ramp = n.endswith('Ramp') or n == 'Glass Stair'; build = n not in UNITS
    root.rotation_euler = (0, 0, math.radians(-68 if ramp else -35 if build else TURNED.get(borrowed_model, -28))); bpy.context.view_layer.update(); pitch = math.radians(-2 if bust else 20)
    look = Vector((0, math.cos(pitch), -math.sin(pitch))); up = Vector((0, math.sin(pitch), math.cos(pitch))); dg = bpy.context.evaluated_depsgraph_get(); P = []
    for o in body:
        e = o.evaluated_get(dg); me = e.to_mesh(); v = np.empty(len(me.vertices) * 3, 'f'); me.vertices.foreach_get('co', v); M = np.array(e.matrix_world); P.append(v.reshape(-1, 3) @ M[:3, :3].T + M[:3, 3]); e.to_mesh_clear()
    P = np.concatenate(P); wet = bool(re.search(DUG + r'|Bridge$|Span$|Causeway$|Weir$|Dam$|Sluice$', n)); ground = not bust and not wet and borrowed_model not in FLIES and not ramp
    dug = bool(re.search(DUG, n)); low = -.36 if dug else -.02
    if ground and build or dug:              # foundations are under the ground in the game, and most of a ditch
        P = P[P[:, 2] > low]
        for m in mats.values():
            nt = m.node_tree; L = nt.links.new; N = nt.nodes.new; ge = N('ShaderNodeNewGeometry'); s = N('ShaderNodeSeparateXYZ'); L(ge.outputs['Position'], s.inputs[0]); k = N('ShaderNodeMath'); k.operation = 'LESS_THAN'; k.inputs[1].default_value = low; L(s.outputs[2], k.inputs[0]); x = N('ShaderNodeMixShader'); L(k.outputs[0], x.inputs[0]); L(nt.nodes['Principled BSDF'].outputs[0], x.inputs[1]); L(N('ShaderNodeBsdfTransparent').outputs[0], x.inputs[2]); L(x.outputs[0], nt.nodes['Material Output'].inputs[0])
    X = P[:, 0]; Y = P @ np.array(up); lo = np.array([X.min(), Y.min()]); hi = np.array([X.max(), Y.max()]); mid = (lo + hi) / 2; half = (hi - lo).max() / 2
    if bust:
        J = {b.name: heads.matrix_world @ b.head for b in heads.pose.bones} if heads else {}
        if 'Head' in J and 'Hips' in J: h, k = J['Head'], J['Hips']; torso = abs(h.z - k.z); mid = np.array([h.x, h @ up + torso * .10]); half = torso * .69
        else: half = (hi[1] - lo[1]) * .3; mid = np.array([(lo[0] + hi[0]) / 2, hi[1] - half])
    zoom, sx, sy = CLOSER.get(borrowed_model, (1, 0, 0)); zoom, sy = (min(zoom * 1.12, 1), sy * .72) if f == 'choir' and not build else (zoom, sy)   # the new Choir carries its team crystal overhead
    mid = mid + np.array([sx, sy]) * half; half *= zoom * 1.04
    size = float(np.linalg.norm(P.max(0) - P.min(0))); c = Vector((mid[0], 0, 0)) + up * mid[1]; cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); cam.data.type = 'ORTHO'; cam.data.ortho_scale = 2 * half; cam.data.clip_end = 1000; cam.location = c - look * (size * 3 + 10); cam.rotation_euler = look.to_track_quat('-Z', 'Y').to_euler(); sc.collection.objects.link(cam); sc.camera = cam
    if ground:                               # a patch of the faction's ground, fading out
        r = max(half * 1.0, 1e-3); foot = P[P[:, 2] < P[:, 2].min() + (P[:, 2].max() - P[:, 2].min()) * .25]; gc = (foot.max(0) + foot.min(0)) / 2; me = bpy.data.meshes.new('g'); r2 = r * 1.6; z = float(max(P[:, 2].min(), 0) if build else P[:, 2].min()); me.from_pydata([(gc[0] + a * r2, gc[1] + b * r2, z) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))], [], [(0, 1, 2, 3)]); uv = me.uv_layers.new()
        for i, q in enumerate(((0, 0), (1, 0), (1, 1), (0, 1))): uv.data[i].uv = q
        m = bpy.data.materials.new('g'); m.use_nodes = True; nt = m.node_tree; L = nt.links.new; N = nt.nodes.new; b = nt.nodes['Principled BSDF']; tc = N('ShaderNodeTexCoord'); no = N('ShaderNodeTexNoise'); no.inputs['Scale'].default_value = 14; no.inputs['Detail'].default_value = 8; L(tc.outputs['UV'], no.inputs[0]); ra = N('ShaderNodeValToRGB'); g = dict(ember=(.12, .075, .05), brood=(.075, .04, .035), choir=(.13, .16, .27), concord=(.06, .07, .06), wild=(.10, .10, .045))[f]
        ra.color_ramp.elements[0].position = .3; ra.color_ramp.elements[1].position = .7; ra.color_ramp.elements[0].color = (*[v * .45 for v in g], 1); ra.color_ramp.elements[1].color = (*[v * 1.6 for v in g], 1); L(no.outputs[0], ra.inputs[0]); L(ra.outputs[0], b.inputs['Base Color']); b.inputs['Roughness'].default_value = .9; bu = N('ShaderNodeBump'); bu.inputs['Strength'].default_value = .5; L(no.outputs[0], bu.inputs['Height']); L(bu.outputs[0], b.inputs['Normal'])
        d = N('ShaderNodeVectorMath'); d.operation = 'DISTANCE'; d.inputs[1].default_value = (.5, .5, 0); L(tc.outputs['UV'], d.inputs[0]); mr = N('ShaderNodeMapRange'); mr.interpolation_type = 'SMOOTHSTEP'; mr.inputs[1].default_value = .20; mr.inputs[2].default_value = .40; mr.inputs[3].default_value = .85; mr.inputs[4].default_value = 0; L(d.outputs['Value'], mr.inputs[0]); L(mr.outputs[0], b.inputs['Alpha']); me.materials.append(m); o = bpy.data.objects.new('g', me); sc.collection.objects.link(o)
    def sun(d, e, col, soft): l = bpy.data.lights.new('l', 'SUN'); l.energy = e; l.color = col; l.angle = math.radians(soft); o = bpy.data.objects.new('l', l); o.rotation_euler = (-Vector(d)).to_track_quat('-Z', 'Y').to_euler(); sc.collection.objects.link(o)
    rim = dict(ember=(1, .55, .28), brood=(.80, .95, .35), choir=(.72, .70, 1), concord=(.60, 1, .82), wild=(1, .92, .7))[f]
    sun((-.62, -.62, .72), 5.2, (1, .90, .76), 14); sun((.9, -.5, .12), .9, (.60, .74, 1), 60); sun((.75, .75, .55), 5.0, rim, 10); sun((-.85, .7, .35), 2.6, rim, 20)
    w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; nt = w.node_tree; L = nt.links.new; N = nt.nodes.new; tc = N('ShaderNodeTexCoord'); se = N('ShaderNodeSeparateXYZ'); L(tc.outputs['Generated'], se.inputs[0]); mr = N('ShaderNodeMapRange'); mr.inputs[1].default_value = -1; L(se.outputs[2], mr.inputs[0]); ra = N('ShaderNodeValToRGB'); e = ra.color_ramp.elements; e[0].color = (.10, .08, .065, 1); e[1].color = (.75, .86, 1.05, 1)
    for p_, c_ in ((.48, (.20, .17, .15, 1)), (.53, (.85, .78, .70, 1)), (.68, (.36, .44, .58, 1))): e.new(p_).color = c_
    L(mr.outputs[0], ra.inputs[0]); L(ra.outputs[0], nt.nodes['Background'].inputs[0]); nt.nodes['Background'].inputs[1].default_value = .85
    r = sc.render; r.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.use_denoising = True; sc.cycles.max_bounces = 5; r.film_transparent = True; r.resolution_x = r.resolution_y = BIG; r.image_settings.color_mode = 'RGBA'; r.filepath = png; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Punchy'; sc.view_settings.exposure = .85 if f == 'choir' else .25; r.threads_mode = 'FIXED'; r.threads = int(os.environ.get('THREADS', os.cpu_count())); bpy.ops.render.render(write_still=True)
IDLE = {'Yumi Ashigaru': 'Idle_Bow', 'The Onmyoji': 'Idle_Staff', 'Prism Lancers': 'Idle_Gun', 'The Refractor': 'Idle_Gun', 'Mounted Samurai': 'Ride_Idle', 'Yabusame Riders': 'Ride_Idle', 'The Daimyo': 'Ride_Idle', 'Glass Striders': 'Ride_Idle', 'Ember Rocket Cart': 'Cart_Idle', 'War Kite': 'Kite_Idle'}
if __name__ == '__main__':
    a = argparse.ArgumentParser(); a.add_argument('out'); a.add_argument('--only', nargs='+'); a.add_argument('--faction'); a.add_argument('--new', action='store_true'); a.add_argument('--part', default='0/1'); a.add_argument('--samples', type=int, default=40); a.add_argument('--sheet', action='store_true'); a = a.parse_args()
    if a.sheet: sheet(a.out); sys.exit()
    k, m = map(int, a.part.split('/')); todo = [n for n in ORDER if (not a.only or n in a.only) and (not a.faction or faction(n) == a.faction)]
    def fresh(n):
        p = f'{a.out}/{faction(n)}/{n}.png'
        return os.path.exists(p) and all(os.path.getmtime(q) < os.path.getmtime(p) for f in {x[0] for x in parts(n) or []} for q in (f, os.path.dirname(f) + '/albedo.png'))
    todo = [n for n in todo if parts(n) and not (a.new and fresh(n))][k::m]
    for n in todo:
        raw = f'/tmp/portrait-{os.getpid()}.png'
        try: render(n, parts(n), raw, a.samples); finish(n, Image.open(raw).convert('RGBA'), a.out); print('done', n, flush=True)
        except Exception as e: print('FAILED', n, repr(e)[:300], flush=True)
