"""The Ember Clans town: every building but the Dojo, the walls, gates and towers.

    python town.py OUT_DIR [--size 4096] [--nobake] name [name ...]      (or `all`)

Sizes, doors and silhouettes follow the game's first models (design/buildings/source/buildings/ember)."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hall import *      # noqa: F401,F403
from hall import Hall, Roof, Storey, V3, rotx, roty, rotz, make, front_gable
from props import *     # noqa: F401,F403

D3 = lambda w=1.0, side=1.0, a='win', b='win': [(a, side), ('door', w), (b, side)]


class ClanHall(Hall):
    """Main building, tier 1 (5 x 5): a two-storey castle hall on a battered stone base."""
    SIZE = (5, 5)
    BASE = dict(w=4.7, d=4.5, h=.7, t=.16)
    STEPS = dict(n=4, w=1.5, depth=.15)
    STOREYS = [Storey('a', (-1.9, -1.7, 1.9, 1.7), .7, 2.25, dict(S=[('bars', .75), ('plain', .5), ('door', 1.30), ('plain', .5), ('bars', .75)], E=['win', 'plain', 'plain', 'win'], N=['win', 'plain', 'win', 'plain', 'win'], W=['win', 'plain', 'plain', 'win'])),
               Storey('b', (-1.3, -1.1, 1.3, 1.1), 2.78, 3.98, dict(S=['win', 'plain', 'win'], E=['win', 'win'], N=['win', 'plain', 'win'], W=['win', 'win']), boards=.24, rail=True)]
    ROOFS = [Roof.skirt('low', 4.95, 4.55, .52, 2.18, 1.3, 1.1, up=.22),
             Roof('top', 3.75, 3.25, 1.30, 3.92, .6, up=.26, stage=4, fish=1.1)]
    PORCH = dict(yw=-1.7, y=-2.02, x=.70, half=.95, z=1.98, h=.50, back=-1.2, door=1.12)
    SCAF = [((2, 3), (-2.6, 2.6), (-2.42, 2.42), 0, 3.1, (1.05, 2.0, 2.85)), ((3,), (-1.62, 1.62), (-1.42, 1.42), 2.45, 1.6, (.45, 1.2))]
    ROOF_HOLES = dict(top=[(.95, -.62, .52), (-.8, .75, .34)], low=[(1.75, -1.55, .42), (-1.95, .9, .34)])
    WALL_HOLES = [(1.3, -.55, 3.45, .32), (.95, -1.1, 3.4, .22), (1.9, -1.0, 1.7, .34), (-1.9, .9, 1.65, .28), (.9, 1.7, 1.6, .3)]
    BURN = [(1.0, -.65, 4.1, .95), (1.75, -1.4, 2.2, .9), (-.8, .8, 4.2, .7), (-1.9, .9, 2.2, .6)]
    DEBRIS = [(.8, -.4, 2.82, 12, .4), (1.5, -1.2, .74, 10, .3)]

    def dressing(s):
        s.banners(2.24, -2.26, 3.0)
        s.lanterns(1.02, -2.36)
        s.hang('a', 1.15, -2.0, 1.72)
        B = s.skin(False)
        s.node('mon'); mon(B, 'mon', (0, -2.235, 2.30), .13)
        if not s.far:
            s.node('banner_w'); wall_banner(B, 'wb/w', (-2.0, 0, 2.02), (-1, 0, 0), .62, .95)
            if not s.hurt:
                wall_banner(B, 'wb/e', (2.0, 0, 2.02), (1, 0, 0), .62, .95)
        s.node('banner_top'); wall_banner(B, 'wb/top', (0, -1.42, 3.72), (0, -1, 0), .52, .68)


class CastleKeep(Hall):
    """Main building, tier 2: the hall grown into a three-storey keep with gables. Stages: nearly done, finished."""
    SIZE, UPGRADE = (5, 5), True
    BASE = dict(w=4.75, d=4.5, h=1.0, t=.22)
    STEPS = dict(n=5, w=1.5, depth=.125)
    LOW = [Storey('a', (-1.9, -1.7, 1.9, 1.7), 1.0, 2.45, dict(S=[('bars', .75), ('plain', .5), ('door', 1.30), ('plain', .5), ('bars', .75)], E=['win', 'plain', 'plain', 'win'], N=['win', 'plain', 'win', 'plain', 'win'], W=['win', 'plain', 'plain', 'win']), wallmat='black_lacquer', win=(.5, .44)),
           Storey('b', (-1.4, -1.2, 1.4, 1.2), 2.92, 4.0, dict(S=['win', 'plain', 'win'], E=['win', 'plain', 'win'], N=['win', 'plain', 'win'], W=['win', 'plain', 'win']), boards=.26, rail=True, wallmat='black_lacquer', win=(.46, .36))]
    GAB = (dict(side='E', half=.55, h_=.46, out=1.62, back=.7), dict(side='W', half=.55, h_=.46, out=1.62, back=.7), dict(side='S', half=.62, h_=.50, out=1.42, back=.6), dict(side='N', half=.62, h_=.50, out=1.42, back=.6))
    STOREYS = LOW + [Storey('c', (-.95, -.8, .95, .8), 4.48, 5.5, dict(S=['win', 'win'], E=['win', 'plain'], N=['win', 'win'], W=['plain', 'win']), boards=.2, rail=True, stage=4, wallmat='black_lacquer', win=(.5, .38))]
    ROOFS = [Roof.skirt('low', 4.95, 4.55, .46, 2.38, 1.4, 1.2, up=.22),
             Roof.skirt('mid', 3.75, 3.35, .46, 3.94, .95, .8, up=.22, gables=GAB),
             Roof('top', 2.85, 2.5, .95, 5.44, .42, up=.26, stage=5, fish=1.05)]
    PORCH = dict(yw=-1.7, y=-2.02, x=.70, half=.95, z=2.22, h=.48, back=-1.25, door=1.12, noren=.5)
    SCAF = [((3,), (-1.62, 1.62), (-1.45, 1.45), 4.05, 1.85, (.5, 1.35)), ((3,), (-2.6, 2.6), (-2.42, 2.42), 0, 2.4, (1.05, 2.05))]
    ROOF_HOLES = dict(top=[(.72, -.5, .42), (-.6, .6, .28)], mid=[(1.35, -1.0, .32)], low=[(1.85, -1.5, .42), (-1.95, .9, .32)])
    WALL_HOLES = [(.95, -.45, 5.05, .30), (1.4, -.6, 3.5, .32), (1.9, -1.0, 1.9, .32), (-1.9, .9, 1.85, .28)]
    BURN = [(.75, -.5, 5.6, .8), (1.4, -.9, 4.0, .75), (1.85, -1.4, 2.4, .85), (-1.9, .9, 2.4, .55)]
    DEBRIS = [(.6, -.3, 4.52, 10, .3), (1.5, -1.2, 1.04, 10, .3)]

    def lower_dressing(s):
        s.banners(2.24, -2.26, 3.3)
        s.lanterns(1.02, -2.36)
        s.hang('a', 1.15, -2.0, 1.95)
        s.node('mon'); mon(s.skin(False), 'mon', (0, -2.235, 2.53), .13)

    def dressing(s):
        B = s.skin(False)
        s.banners(2.24, 2.26, 3.3, broken=False, tag='b')
        if not s.far:
            for sx, nm in ((-1, 'w'), (1, 'e')):
                if s.hurt and sx > 0:
                    continue
                s.node('banner_' + nm)
                wall_banner(B, 'wb/' + nm, (sx * 2.0, 0, 2.26), (sx, 0, 0), .62, .95)
        s.node('banner_top'); wall_banner(B, 'wb/top', (0, -1.03, 5.25), (0, -1, 0), .42, .52)
        s.hang('t', 1.18, -1.05, 5.30, r=.07)


class Citadel(CastleKeep):
    """Main building, tier 3: a five-roofed donjon, its top storey black lacquer and gold.

    Its storeys are a little lower than the Keep's: the game packs no point more than 7.9 tiles from the middle."""
    LOW = [Storey('a', (-1.9, -1.7, 1.9, 1.7), 1.0, 2.33, CastleKeep.LOW[0].bays, wallmat='black_lacquer', win=(.5, .40)),
           Storey('b', (-1.4, -1.2, 1.4, 1.2), 2.76, 3.72, CastleKeep.LOW[1].bays, boards=.22, rail=True, wallmat='black_lacquer', win=(.46, .34))]
    STOREYS = LOW + [Storey('c', (-1.02, -.88, 1.02, .88), 4.10, 4.92, dict(S=['win', 'plain', 'win'], E=['win', 'win'], N=['win', 'plain', 'win'], W=['win', 'win']), boards=0, rail=True, wallmat='black_lacquer', win=(.42, .36)),
                     Storey('d', (-.72, -.62, .72, .62), 5.28, 6.06, dict(S=['win', 'win'], E=['win'], N=['win', 'win'], W=['win']), boards=0, rail=True, stage=4, skin='black_lacquer', timber='bronze', win=(.46, .40), post=.12, glow=1.4)]
    ROOFS = [Roof.skirt('low', 4.95, 4.55, .44, 2.26, 1.4, 1.2, up=.22),
             Roof.skirt('mid', 3.75, 3.35, .38, 3.66, 1.02, .88, up=.22, gables=CastleKeep.GAB),
             Roof.skirt('high', 3.0, 2.7, .36, 4.86, .72, .62, up=.24, stage=4, gables=(dict(side='S', half=.5, h_=.38, out=1.12, back=.45), dict(side='N', half=.5, h_=.38, out=1.12, back=.45))),
             Roof('top', 2.35, 2.12, .72, 6.00, .34, up=.30, stage=5, fish=1.12)]
    PORCH = dict(CastleKeep.PORCH, z=2.12, h=.44)
    SCAF = [((3,), (-1.40, 1.40), (-1.24, 1.24), 4.95, 1.55, (.45, 1.2)), ((3,), (-2.6, 2.6), (-2.42, 2.42), 0, 2.3, (1.05, 1.95))]
    ROOF_HOLES = dict(top=[(.55, -.45, .34)], high=[(-.95, .7, .28), (1.1, -.75, .26)], mid=[(1.35, -1.0, .32)], low=[(1.85, -1.5, .42), (-1.95, .9, .32)])
    WALL_HOLES = [(.72, -.3, 5.68, .26), (1.02, -.4, 4.55, .28), (1.4, -.6, 3.28, .32), (1.9, -1.0, 1.8, .32), (-1.9, .9, 1.75, .28)]
    BURN = [(.6, -.45, 6.1, .65), (1.05, -.7, 4.9, .7), (1.4, -.9, 3.75, .75), (1.85, -1.4, 2.3, .85), (-1.9, .9, 2.3, .55)]
    DEBRIS = [(.4, -.2, 5.32, 8, .25), (1.5, -1.2, 1.04, 10, .3)]

    def lower_dressing(s):
        s.banners(2.24, -2.26, 3.3)
        s.lanterns(1.02, -2.36)
        s.hang('a', 1.15, -2.0, 1.85)
        s.node('mon'); mon(s.skin(False), 'mon', (0, -2.235, 2.42), .13)

    def dressing(s):
        B = s.skin(False)
        s.banners(2.24, 2.26, 3.6, broken=False, tag='b')
        for sx, nm in ((-1, 'w'), (1, 'e')):
            if s.hurt and sx > 0:
                continue
            s.node('banner_' + nm)
            wall_banner(B, 'wb/' + nm, (sx * 2.0, 0, 2.14), (sx, 0, 0), .66, .95)
            wall_banner(B, 'wb/f' + nm, (sx * 1.32, -1.80, 2.14), (0, -1, 0), .46, .88)
        s.node('banner_mid'); wall_banner(B, 'wb/mid', (0, -1.11, 4.72), (0, -1, 0), .46, .48)
        s.node('banner_top'); wall_banner(B, 'wb/top', (0, -.85, 5.88), (0, -1, 0), .26, .44)
        s.hang('t', 1.20, -1.10, 4.70, r=.07); s.hang('u', .95, -.86, 5.88, r=.06)


class Outpost(Hall):
    """Expansion hall (4 x 4): one fortified storey with a small lookout on top."""
    SIZE = (4, 4)
    BASE = dict(w=3.75, d=3.5, h=.55, t=.13)
    STEPS = dict(n=3, w=1.4, depth=.16)
    STOREYS = [Storey('a', (-1.45, -1.25, 1.45, 1.25), .55, 2.0, dict(S=[('win', .85), ('door', 1.2), ('win', .85)], E=['win', 'plain', 'win'], N=['win', 'plain', 'plain', 'win'], W=['win', 'plain', 'win'])),
               Storey('b', (-.8, -.65, .8, .65), 2.60, 3.52, dict(S=['win', 'win'], E=['win'], N=['win', 'win'], W=['win']), boards=.16, rail=True, win=(.5, .40))]
    ROOFS = [Roof.skirt('low', 3.9, 3.6, .60, 1.94, .8, .65, up=.20, gables=(dict(side='E', half=.5, h_=.44, out=1.55, back=.7), dict(side='W', half=.5, h_=.44, out=1.55, back=.7))),
             Roof('top', 2.4, 2.1, .85, 3.46, .36, up=.24, stage=4, fish=.85)]
    PORCH = dict(yw=-1.25, y=-1.52, x=.64, half=.88, z=1.80, h=.46, back=-.85, door=1.02, noren=.5)
    SCAF = [((2, 3), (-2.08, 2.08), (-1.92, 1.92), 0, 2.4, (1.0, 1.82)), ((3,), (-1.12, 1.12), (-.97, .97), 2.2, 1.6, (.5, 1.25))]
    ROOF_HOLES = dict(top=[(.6, -.42, .36)], low=[(1.2, -1.15, .42), (-1.3, .9, .36)])
    WALL_HOLES = [(.8, -.3, 3.1, .28), (1.45, -.75, 1.5, .32), (-1.45, .7, 1.45, .26), (.7, 1.25, 1.4, .28)]
    BURN = [(.6, -.4, 3.6, .7), (1.25, -1.1, 2.0, .85), (-1.3, .9, 2.0, .6)]
    DEBRIS = [(1.0, -.8, .59, 10, .3)]

    def dressing(s):
        s.banners(1.80, -1.84, 2.8)
        s.lanterns(.92, -1.86)
        s.hang('a', 1.02, -1.52, 1.52)
        B = s.skin(False)
        s.node('mon'); mon(B, 'mon', (0, -1.735, 2.10), .12)
        if not s.far:
            s.node('banner_w'); wall_banner(B, 'wb/w', (-1.55, 0, 1.82), (-1, 0, 0), .55, .9)
            if not s.hurt:
                wall_banner(B, 'wb/e', (1.55, 0, 1.82), (1, 0, 0), .55, .9)
        s.node('banner_top'); wall_banner(B, 'wb/top', (0, -.88, 3.32), (0, -1, 0), .42, .52)


class Shrine(Hall):
    """Ancestor Shrine (3 x 3): a small hall behind a red torii; heroes are called here."""
    SIZE = (3, 3)
    BASE = dict(w=2.9, d=2.5, h=.45, t=.11, oy=.2)
    STEPS = dict(n=3, w=1.15, depth=.12)
    STOREYS = [Storey('a', (-.95, -.35, .95, 1.25), .45, 2.05, dict(S=[('win', .5), ('door', 1.0), ('win', .5)], E=['win', 'plain'], N=['plain', 'win', 'plain'], W=['plain', 'win']), wallmat='black_lacquer', win=(.36, .5))]
    ROOFS = [Roof('top', 2.95, 2.5, 1.15, 1.98, .45, up=.28, oy=.45, stage=4, fish=.95)]
    PORCH = dict(yw=-.35, y=-.72, x=.55, half=.80, z=1.80, h=.46, back=.05, door=.86, noren=None)
    SCAF = [((2, 3), (-1.52, 1.52), (-1.0, 1.52), 0, 2.4, (1.0, 1.82))]
    ROOF_HOLES = dict(top=[(.8, -.1, .44), (-.7, 1.0, .32)])
    WALL_HOLES = [(.95, .1, 1.45, .30), (-.95, .8, 1.4, .26), (.3, 1.25, 1.4, .24)]
    BURN = [(.8, -.1, 2.1, .85), (-.7, 1.0, 2.2, .6)]
    DEBRIS = [(.5, .1, .49, 10, .3)]

    def dressing(s):
        B = s.skin(False)
        s.node('torii'); torii(s.skin(), 'torii', -1.27, 1.42, 1.95, s.hurt)
        B = s.skin(False)
        s.node('altar')
        if s.lod < 2:
            B.box('altar', (0, .55, .74), (.62, .34, .5), 'lacquer'); B.box('altar/top', (0, .55, 1.0), (.74, .42, .05), 'wood')
            B.lathe('altar/bowl', [(.05, 0), (.12, .06), (.13, .09), (.02, .10)], (0, .52, 1.02), 'bronze', (10, 6, 3, 3), cap=False)
            for sx in (-1, 1):
                B.box(f'altar/tablet{sx}', (sx * .2, .62, 1.16), (.10, .04, .28), 'black_lacquer', faces='nsewt')
        s.lanterns(1.13, -1.28, k=1.0)
        s.banners(1.38, -.98, 2.8)
        s.hang('a', .82, -.62, 1.55)
        s.node('edict'); edict_board(B, 1.08, -.70, .45)
        s.node('mon'); mon(B, 'mon', (0, -.945, 2.10), .12)
        if not s.far:
            s.node('banner_w'); wall_banner(B, 'wb/w', (-1.05, .45, 1.86), (-1, 0, 0), .5, .85)
            if not s.hurt:
                wall_banner(B, 'wb/e', (1.05, .45, 1.86), (1, 0, 0), .5, .85)


class Workshop(Hall):
    """Ember Workshop (4 x 4): siege works; a plank hall with a tall chimney, a ram and rockets in the yard."""
    SIZE = (4, 4)
    BASE = dict(w=3.55, d=2.9, h=.4, t=.1, oy=.5)
    STEPS = dict(n=2, w=1.7, depth=.16)
    STOREYS = [Storey('a', (-1.5, -.7, 1.5, 1.7), .4, 2.05, dict(S=[('full', .8), ('door', 1.4), ('full', .8)], E=['full', 'bars', 'full'], N=['full', 'bars', 'bars', 'full'], W=['full', 'bars', 'full']), wallmat='plank_old', win=(.5, .5))]
    ROOFS = [Roof('top', 3.75, 3.1, 1.05, 1.98, .7, up=.2, oy=.5, stage=4, top=None)]
    PORCH = dict(yw=-.7, y=-1.02, x=.74, half=1.0, z=1.84, h=.46, back=-.3, door=1.22, noren=.42)
    SCAF = [((2, 3), (-2.02, 2.02), (-1.16, 1.98), 0, 2.45, (1.0, 1.82))]
    ROOF_HOLES = dict(top=[(-1.05, -.35, .50), (.2, 1.2, .40), (1.3, -.3, .28)])
    WALL_HOLES = [(1.5, .3, 1.5, .34), (-1.5, .1, 1.4, .32), (-.4, 1.7, 1.4, .3)]
    BURN = [(-1.0, -.3, 2.2, .95), (1.4, 0, 1.9, .9), (.2, 1.2, 2.2, .7)]
    DEBRIS = [(-.8, 0, .44, 12, .4)]

    def extra_frame(s):
        s.node('chimney')
        chimney(s.skin(False), 'chimney', 1.0, 1.08, .3, .36, 3.75 if s.n > 2 else 1.9, .06, lit=s.n == 4 and not s.hurt, cap=s.n > 2)

    def dressing(s):
        B = s.skin(False)
        s.node('static_base')
        if s.lod < 2:
            B.box('fire/bed', (0, 1.0, .58), (1.0, .5, .36), 'stone_block'); B.quad('fire/coal', (-.45, .78, .77), (1, 0, 0), (0, 1, 0), .9, .44, 'coals', dens=1.0)
        s.node('ram'); ram(B, -1.18, -1.58)
        s.node('rockets'); rockets(B, 1.38, -1.72)
        s.node('anvil'); anvil(B, .80, -1.45, 0)
        s.node('barrel'); barrel(B, 'barrel/a', (1.72, -1.24, 0))
        s.node('coal_heap'); stone_pile_dark(B, .32, -1.62)
        s.banners(1.86, -1.02, 2.75)
        s.hang('a', 1.10, -.98, 1.55)
        if not s.far:
            s.node('banner_w'); wall_banner(B, 'wb/w', (-1.62, .5, 1.88), (-1, 0, 0), .55, .9)
            if not s.hurt:
                wall_banner(B, 'wb/e', (1.62, .5, 1.88), (1, 0, 0), .55, .9)


class Farmstead(Hall):
    """Farmstead (3 x 3): a thatched farmhouse with a smoke vent, veranda, rice rack and bales."""
    SIZE = (3, 3)
    BASE = dict(w=2.6, d=2.2, h=.3, t=.08)
    STEPS = None
    STOREYS = [Storey('a', (-1.0, -.8, 1.0, .8), .3, 1.72, dict(S=[('win', .55), ('door', .9), ('win', .55)], E=['win', 'plain'], N=['plain', 'win', 'plain'], W=['plain', 'win']), win=(.38, .42))]
    ROOFS = [Roof('top', 2.95, 2.5, 1.1, 1.62, .5, up=.05, sag=.25, mat='thatch', stage=4, top=None)]
    SCAF = [((2, 3), (-1.52, 1.52), (-1.35, 1.35), 0, 2.1, (.9, 1.55))]
    ROOF_HOLES = dict(top=[(.72, -.55, .42), (-.7, .6, .34)])
    WALL_HOLES = [(1.0, -.35, 1.25, .28), (-1.0, .4, 1.2, .24), (.3, .8, 1.2, .22)]
    BURN = [(.75, -.5, 1.8, .9), (-.7, .6, 1.9, .65)]
    DEBRIS = [(.5, -.4, .34, 10, .3)]

    def dressing(s):
        B = s.skin()
        lod = s.lod
        # smoke vent astride the ridge, with its own little thatch and crossed poles
        s.node('vent')
        zt = 1.62 + 1.1 + .16
        B.box('vent/box', (0, 0, zt + .10), (.66, .40, .34), 'plank_old', faces='nsew', dens=.9)
        if lod < 2:
            for sy in (-1, 1):
                B.quad(f'vent/glow{sy}', (-sy * -.24 if sy < 0 and False else (-.24 if sy < 0 else .24), sy * .206, zt + .07), (1, 0, 0) if sy < 0 else (-1, 0, 0), Z, .48, .13, 'shoji', dens=1.0, nx=6, ny=1, glow=0 if s.hurt else 1.2)
        v = Roof('vent', 1.0, .82, .30, zt + .26, .22, up=.02, sag=.2, mat='thatch', top=None)
        for pl in 'SENW':
            v.cover(B, pl)
            if lod < 2:
                v.under(B, pl, key='vent/soffit', dens=.3, nu=(2, 1, 1, 1), nv=(1, 1, 1, 1))
        s.ROOF_HOLES_ = None
        xs = np.linspace(-.34, .34, 5)
        B.sweep('vent/ridge', np.stack([xs, 0 * xs, 0 * xs + zt + .64], -1), np.array([(-.12, -.05), (-.08, .04), (0, .08), (.08, .04), (.12, -.05)]), 'thatch', (None, 3, 2, 2), (4, 2, 1, 1), ends=True)
        for sx in (-1, 1):
            for k in (-1, 1):
                B.beam(f'chigi/{sx}{k}', (sx * .66, k * .24, zt - .12), (sx * .60, -k * .20, zt + .44), .05, .05, 'raw_wood', caps='01', far=1.5)
        B = s.skin(False)
        s.node('veranda'); veranda(B, 1.95, -.80, .42, .30)
        if not s.far:
            s.B.prefix = 'D:' if s.hurt else ''
            s.node('noren'); s.noren(0, -.905, 1.50, .80, .46, s.hurt)
            B = s.skin(False)
        s.node('bales'); bale_stack(B, 'bales', (1.02, -1.30, 0), 3, 0)
        s.node('drying_rack'); drying_rack(B, 1.38, .10)
        s.node('barrel'); barrel(B, 'barrel/a', (-1.40, .15, 0), .9)
        s.node('nobori'); nobori(B, 'nobori/l', -1.34, -1.36, 2.5, side=1)
        s.node('static_base'); stone_lantern(B, 'lantern/l', -.86, -1.38)
        s.hang('a', .62, -1.02, 1.36, both=False)


class Granary(Hall):
    """Granary (3 x 3): a thick-walled white storehouse with iron-strapped doors, where Grub is brought in."""
    SIZE = (3, 3)
    BASE = dict(w=2.8, d=2.4, h=.4, t=.1, oy=.18)
    STEPS = dict(n=2, w=1.5, depth=.13)
    STOREYS = [Storey('a', (-1.1, -.62, 1.1, .98), .4, 2.1, dict(S=[('plain', .45), ('gate', 1.3), ('plain', .45)], E=['plain', 'plain'], N=['plain', 'plain'], W=['plain', 'plain']), boards=.55, wallmat='black_lacquer')]
    ROOFS = [Roof('top', 3.0, 2.5, 1.05, 2.03, .6, up=.18, oy=.18, stage=4, fish=.9)]
    SCAF = [((2, 3), (-1.52, 1.52), (-1.22, 1.52), 0, 2.45, (1.0, 1.82))]
    ROOF_HOLES = dict(top=[(.85, -.35, .46), (-.75, .75, .34)])
    WALL_HOLES = [(1.1, -.15, 1.5, .34), (-1.1, .5, 1.5, .28), (.4, .98, 1.5, .28)]
    BURN = [(.85, -.3, 2.1, .85), (-.75, .75, 2.2, .65)]
    DEBRIS = []

    def extra_frame(s):
        B = s.skin(s.hurt)
        # lean-to over the doorway: posts from stage 2, tiles from stage 3
        y0, y1, z0, z1 = -1.44, -.60, 1.46, 1.86
        for sx in (-1, 1):
            s.node(f'canopy_post_{"l" if sx < 0 else "r"}')
            B.beam(f'can/post{sx}', (sx * .92, y0 + .12, -.05), (sx * .92, y0 + .12, z0 - .02), .11, .11, 'lacquer', caps='')
            if s.lod < 2:
                B.box(f'can/foot{sx}', (sx * .92, y0 + .12, .04), (.2, .2, .12), 'stone_block', nudge=.012)
        s.node('canopy_roof')
        B.beam('can/beam', (-1.06, y0 + .12, z0 - .05), (1.06, y0 + .12, z0 - .05), .09, .12, 'lacquer', caps='01' if s.lod < 2 else '')
        for i, x in enumerate(np.linspace(-1.0, 1.0, 6)):
            if s.lod < 2 or s.n == 2 and i % 2:
                B.beam(f'can/raft{i}', (x, y0 + .02, z0 + .005), (x, y1, z1 - .06), .05, .06, 'raw_wood' if s.n == 2 else 'wood', caps='0', dens=.7)
        if s.n < 3:
            return
        S, W = np.hypot(y1 - y0, z1 - z0), 2.3

        def f(u, v, dz=0.):
            t = v / S
            return np.stack([u - W / 2, y0 + (y1 - y0) * t, z0 + .055 + (z1 - z0) * t - .05 * np.sin(np.pi * np.clip(t, 0, 1)) + dz], -1)
        g = (lambda u, v, P: ~((P[..., 0] > .55) & (P[..., 1] < -1.05 + .12 * np.sin(P[..., 0] * 21)))) if s.hurt and s.lod < 3 else None
        tile_sheet(B, 'can/tiles', W, S, f, mask=g, broken=s.hurt, rim='blr')
        if s.lod < 3:
            p = B.patch('can/under', W, S, lambda u, v: f(W - u, v, -.04), 'plank_old', .5)
            B.sheet(p, [0, W] if g is None else np.linspace(0, W, 9), np.linspace(0, S, 4), mask=None if g is None else g)
            if g is not None:
                B.sheet(B.patch('can/bared', W, S, lambda u, v: f(u, v, -.012), 'plank_old', .4, along='u'), np.linspace(W * .7, W, 7), np.linspace(0, S, 6), mask=lambda u, v, P: P[..., 1] < -.85)

    def dressing(s):
        B = s.skin(False)
        st = s.STOREYS[0]
        s.node('doors')
        yy = st.rect[1] - .05
        for sx in (-1, 1):
            if s.hurt and sx > 0:      # one leaf hangs open
                q = B.patch('door/1', .53, 1.38, lambda u, v: np.stack([.56 - u * .80, yy - u * .60 - .02, .53 + v - .10 * u], -1), 'gate_wood', 1.0)
                for fl in (False, True):
                    B.sheet(q, [0, .53], [0, 1.38], flip=fl)
                B.quad('door/void', (0, yy - .004, .53), (1, 0, 0), Z, .55, 1.38, 'dark', dens=.2)
                continue
            B.quad(f'door/{sx}', (min(0, sx * .555) + .004, yy - .03, .53), (1, 0, 0), Z, .547, 1.38, 'gate_wood', dens=1.3)
        if s.lod < 2:
            for sx in (-1, 1):
                B.beam(f'door/jamb{sx}', (sx * .60, yy - .02, .5), (sx * .60, yy - .02, 1.96), .10, .12, 'wood', up=(0, -1, 0), caps='')
            B.beam('door/head', (-.7, yy - .03, 1.97), (.7, yy - .03, 1.97), .12, .12, 'wood')
            for sx in (-1, 1):       # small iron-barred shutters high in the flanks
                for y in (-.2, .55):
                    B.box(f'shutter/{sx}{y > 0}', (sx * 1.14, y, 1.62), (.06, .34, .34), 'gate_wood', faces='nsewt')
        s.node('bales_l'); bale_stack(B, 'balesl', (-1.18, -1.20, 0), 3, 1.57)
        s.node('bales_r'); bale_stack(B, 'balesr', (1.2, -1.02, 0), 2, 1.57)
        s.node('sacks')
        for i, (x, y, z) in enumerate(((-.62, -1.06, .2), (-.40, -1.22, 0), (.68, -1.05, .2))):
            sack(B, f'sack/{i % 2}', (x, y, z))
        s.node('barrel'); barrel(B, 'barrel/a', (.55, -1.36, 0), .85)
        s.banners(1.40, -1.40, 2.75)
        s.hang('a', .5, -1.32, 1.12)


class Forge(Hall):
    """Forge (3 x 3): a smithy; walled back room, open work bay in front with hearth and anvil, tall chimney."""
    SIZE = (3, 3)
    BASE = dict(w=2.95, d=2.95, h=.4, t=.1)
    STEPS = None
    STOREYS = [Storey('a', (-1.25, -.2, 1.25, 1.25), .4, 2.05, dict(S=[('win', .85), ('door', .9), ('plain', .85)], E=['win', 'plain'], N=['win', 'plain', 'win'], W=['plain', 'win']))]
    ROOFS = [Roof('top', 3.25, 3.25, 1.05, 1.98, .5, up=.22, stage=4, top=None, split='left')]
    SCAF = [((2, 3), (-1.62, 1.62), (-1.62, 1.55), 0, 2.4, (1.0, 1.82))]
    ROOF_HOLES = dict(top=[(-.85, -.85, .48), (.95, -.2, .32), (-.5, .95, .32)])
    WALL_HOLES = [(1.25, .2, 1.45, .32), (-1.25, .6, 1.45, .28), (0, 1.25, 1.4, .26)]
    BURN = [(-.9, -.8, 2.1, .95), (1.1, 0, 2.0, .7), (-.5, 1.0, 2.2, .6)]
    DEBRIS = [(-.4, -.7, .44, 16, .45)]

    def extra_frame(s):
        B = s.skin(s.hurt)
        for i, x in enumerate((-1.25, 0, 1.25)):
            s.node(f'bay_post{i}')
            B.beam(f'bay/post{i}', (x, -1.25, .4), (x, -1.25, 2.05), .17, .17, 'lacquer', caps='', up=(0, -1, 0))
            if s.lod < 2:
                B.box(f'bay/foot{i}', (x, -1.25, .43), (.27, .27, .1), 'stone_block', nudge=.02)
                B.box(f'bay/lash{i}', (x, -1.25, 1.72), (.20, .20, .13), 'rope', faces='nsew')
        s.node('bay_beams')
        B.beam('bay/beam', (-1.4, -1.25, 1.94), (1.4, -1.25, 1.94), .14, .17, 'wood', caps='01')
        for sx in (-1, 1):
            B.beam(f'bay/side{sx}', (sx * 1.25, -1.25, 1.94), (sx * 1.25, -.2, 1.94), .13, .15, 'wood', caps='')
        s.node('chimney')
        chimney(s.skin(False), 'chimney', .85, .85, .3, .38, 3.55 if s.n > 2 else 1.8, .07, lit=s.n == 4 and not s.hurt, cap=s.n > 2)

    def dressing(s):
        B = s.skin(False)
        lod = s.lod
        s.node('vent')          # smoke cupola on the ridge
        zt = 1.98 + 1.05
        B.box('vent/box', (-.25, 0, zt + .14), (.62, .36, .32), 'plank_old', faces='nsew', dens=.8)
        for sg in (1, -1):
            f = lambda u, v, sg=sg: np.stack([-.25 + (u - .42) * (1 if sg < 0 else -1), sg * .34 * (1 - v / .39), zt + .28 + .20 * v / .39], -1)
            tile_sheet(B, f'vent/r{sg}', .84, .39, f, rim='blr')
        if lod < 2:
            for sx in (-1, 1):
                p = B.patch(f'vent/g{sx}', .6, .2, lambda u, v, sx=sx: np.stack([0 * u - .25 + sx * .34, sx * (u - .3), zt + .28 + v], -1), 'plaster', .7)
                B.sheet(p, [0, .3, .6], [0, .2], clamp=lambda u: .2 * (1 - np.abs(u - .3) / .3) + 1e-4)
        ridge_cap(B, 'vent/ridge', [(-.69, 0, zt + .47), (-.25, 0, zt + .47), (.19, 0, zt + .47)], .10, .10, nv=(2, 1, 1, 1))
        s.node('static_base'); hearth(B, -.72, -.78, .4, cold=False)
        s.node('anvil'); anvil(B, .38, -.88, .4)
        s.node('trough'); trough(B, 'trough', (.92, -.52, .4), .72, .34, .30)
        s.node('spears')
        if lod < 3:
            for z in (.75, 1.45):
                B.beam(f'sp/r{z}', (1.36, .05, z), (1.36, 1.15, z), .05, .05, 'wood', caps='01')
            for i in range(6):
                yari(B, f'sp/{i}', (1.44, .12 + i * .18, .40), (1.40, .12 + i * .18, 1.86))
        s.node('armour'); armour_stand(B, -1.0 + 2.0, -1.06, .4)
        s.banners(1.52, -1.52, 2.9)
        s.hang('a', .62, -1.25, 1.58)


class KiteLoft(Hall):
    """Kite Loft (3 x 3): a signal tower with an open launching gallery; war kites are flown from it."""
    SIZE = (3, 3)
    BASE = dict(w=2.5, d=2.5, h=.35, t=.08)
    STEPS = dict(n=2, w=1.1, depth=.15)
    STOREYS = [Storey('a', (-.95, -.95, .95, .95), .35, 1.85, dict(S=[('win', .5), ('door', 1.0), ('win', .5)], E=['win', 'win'], N=['win', 'plain', 'win'], W=['win', 'win']), win=(.36, .46)),
               Storey('g', (-.62, -.62, .62, .62), 2.46, 3.38, dict(S=['open'], E=['open'], N=[('win', 1)], W=['open']), boards=0, rail=True, timber='lacquer', post=.11, stage=3, win=(.9, .5))]
    ROOFS = [Roof.skirt('low', 2.75, 2.75, .52, 1.78, .62, .62, up=.2),
             Roof('top', 2.05, 2.05, .75, 3.32, 0.0, up=.24, stage=4, top='finial')]
    PORCH = dict(yw=-.95, y=-1.18, x=.52, half=.72, z=1.66, h=.38, back=-.6, door=.82, noren=.46)
    SCAF = [((2, 3), (-1.52, 1.52), (-1.50, 1.50), 0, 2.3, (1.0, 1.75)), ((3,), (-.98, .98), (-.98, .98), 2.1, 1.6, (.5, 1.2))]
    ROOF_HOLES = dict(top=[(.5, -.35, .34)], low=[(.95, -.8, .36), (-1.0, .6, .28)])
    WALL_HOLES = [(.95, -.4, 1.35, .30), (-.95, .5, 1.3, .26)]
    BURN = [(.5, -.35, 3.4, .7), (.95, -.75, 1.9, .75), (-1.0, .6, 1.9, .5)]
    DEBRIS = [(.4, -.4, .39, 8, .3)]

    def dressing(s):
        B = s.skin(False)
        s.node('mast')
        if s.hurt:
            B.beam('mast/fall', (1.36, 1.30, .05), (1.40, 1.33, 1.6), .06, .06, 'bark', jag='1')
        else:
            B.pole('mast', (1.36, 1.30, -.1), (1.36, 1.30, 4.5), .040, .018, 'bark', far=1.5)
            kite(B, 'kite/fly', (1.36, 1.26, 3.85), .95, 1.22)
        s.node('kite_rack'); kite_rack(B, -1.05, -1.24)
        kite(B, 'kite/spare', (-1.05, -1.36, .80), .66, .84, tail=False, lean=.18)
        s.node('gallery_kite')
        if not s.hurt:
            kite(B, 'kite/gal', (.0, -.90, 2.86), .62, .56, tail=False)
        s.node('winch'); winch(B, 1.13, -1.16)
        s.node('nobori'); nobori(B, 'nobori/r', 1.40, -.35, 2.6, side=-1)
        s.node('static_base'); stone_lantern(B, 'lantern/l', .70, -1.44, 0, .9)
        s.hang('a', .74, -1.14, 1.40)


class Stables(Hall):
    """Stables (5 x 4): long and low, four stall doors under a hay-loft gable, hitching rail in front."""
    SIZE = (5, 4)
    BASE = dict(w=4.7, d=3.0, h=.3, t=.08, oy=.2)
    STEPS = None
    STOREYS = [Storey('a', (-2.15, -1.05, 2.15, 1.45), .3, 1.98, dict(S=['door', 'door', 'door', 'door'], E=['plain', 'bars', 'plain'], N=['plain', 'bars', 'bars', 'plain'], W=['plain', 'bars', 'plain']), boards=.75, wallmat='plank_old', win=(.55, .4))]
    ROOFS = [Roof('top', 5.05, 3.4, 1.12, 1.92, 1.35, up=.2, oy=.2, stage=4, fish=.8, gables=(dict(side='S', half=.62, h_=.55, out=1.30, back=.35, wall='plank_old'),))]
    SCAF = [((2, 3), (-2.6, 2.6), (-1.62, 1.98), 0, 2.4, (1.0, 1.82))]
    ROOF_HOLES = dict(top=[(1.45, -.65, .60), (-1.7, .6, .46), (-.9, -1.0, .2)])
    WALL_HOLES = [(2.15, -.4, 1.45, .36), (-2.15, .6, 1.4, .3), (.8, 1.45, 1.4, .32)]
    BURN = [(1.5, -.6, 2.1, 1.1), (-1.7, .6, 2.2, .85)]
    DEBRIS = [(1.3, -.4, .34, 14, .45)]

    def extra_frame(s):
        """Stall fronts: half doors, partitions and team hangings."""
        if s.n < 3 or s.far and s.lod == 3:
            return
        B = s.skin(False)
        L = 4.3 / 4
        y = -1.05
        for i in range(4):
            x = -2.15 + L * (i + .5)
            s.node(f'stall_{i}')
            w = L - .20
            if s.hurt and i == 3:
                B.beam('stall/broken', (x - .3, y - .35, .06), (x + .35, y - .12, .10), .5, .05, 'plank_old', up=(0, -.2, 1), jag='1')
            else:
                B.box(f'stall/{i}', (x, y, .72), (w, .07, .72), 'plank_old', faces='nst')
                if s.lod < 2:
                    for zz in (.46, .98):
                        B.beam(f'stall/{i}b{zz}', (x - w / 2, y - .05, zz), (x + w / 2, y - .05, zz), .03, .08, 'iron', caps='')
                    B.beam(f'stall/{i}t', (x - w / 2, y, 1.10), (x + w / 2, y, 1.10), .12, .06, 'wood', caps='')
            if i and s.lod < 2:
                p = B.patch(f'stall/part{i}', 2.3, 1.1, lambda u, v, x=x: np.stack([0 * u + x - L / 2, y + .1 + u, .33 + v], -1), 'plank_old', .35)
                for fl in (False, True):
                    B.sheet(p, [0, 2.3], [0, 1.1], flip=fl)
            if s.n == 4 and not (s.hurt and i == 3):
                s.B.prefix = 'D:' if s.hurt and i == 2 else ''
                s.noren(x, y - .10, 1.72, w - .06, .30, s.hurt and i == 2, key=f'hang{i}', n=3)
                s.B.prefix = ''

    def dressing(s):
        B = s.skin(False)
        s.node('hitch_rail'); hitch(B, -1.72, (-1.95, -.65, .65, 1.95), s.hurt)
        s.node('trough'); trough(B, 'trough', (1.25, -1.50, 0), 1.05, .30, .32)
        s.node('hay'); hay(B, (-1.72, -1.46, 0))
        s.node('loft_hoist')
        if s.lod < 2:
            z = 2.80
            B.beam('hoist', (0, -1.05, z), (0, -1.62, z), .07, .08, 'wood', caps='1')
            B.pole('hoist/rope', (0, -1.56, z), (0, -1.56, z - .42), .009, mat='rope', segs=(4, 3, 3, 3))
            B.box('hoist/bale', (0, -1.56, z - .54), (.34, .24, .24), 'straw', faces='nsewtb')
        s.banners(2.36, -1.88, 2.75)
        s.lanterns(2.12, -1.55, k=.95)
        s.hang('a', 1.075, -1.32, 1.72)
        if not s.far:
            s.node('banner_w'); wall_banner(B, 'wb/w', (-2.26, .2, 1.80), (-1, 0, 0), .55, .9)
            if not s.hurt:
                wall_banner(B, 'wb/e', (2.26, .2, 1.80), (1, 0, 0), .55, .9)


ALL = {'clan-hall': ClanHall, 'castle-keep': CastleKeep, 'daimyos-citadel': Citadel, 'outpost-hall': Outpost, 'ancestor-shrine': Shrine, 'ember-workshop': Workshop,
       'farmstead': Farmstead, 'granary': Granary, 'forge': Forge, 'kite-loft': KiteLoft, 'stables': Stables}

if __name__ == '__main__':
    a = sys.argv[1:]
    size = int(a[a.index('--size') + 1]) if '--size' in a else 4096
    names = [k for k in ALL if k in a or 'all' in a]
    for k in names:
        make(ALL[k], f'{a[0]}/{k}', k, size, '--nobake' not in a)
