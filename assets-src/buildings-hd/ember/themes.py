"""How a faction dresses the shared bridges, dams, ramps and field works: material used here -> its own.

The shapes in works.py name Ember's materials. Another faction adds its material functions to kit/materials.py
(or registers them in MATS) and a line here, then runs `python works.py OUT --theme NAME`. Anything left out stays
Ember's. Deck heights, widths and piece names come from the game's rules and do not change with the theme."""
THEMES = dict(
    ember={},
    # concord=dict(trodden='bone_planks', wood='black_iron_wood', bark='femur', wet_stone='rubble_and_bone', ...),
)
# every material the works use
ROLES = dict(trodden='walkway planks', wood='squared dark timber', raw_wood='fresh timber', bark='round poles and logs',
             wet_wood='squared timber in water', wet_pole='poles in water', wet_stone='masonry in water',
             wet_block='dressed blocks in water', stone_block='dressed blocks', paving='flagstones, seen from afar',
             rope='lashings', iron='straps and caps', bronze='finials', cloth='team cloth', paper_lantern='lamps',
             packed_earth='ramp surface', burnt_earth='the same, burnt', earth='fill', fascine='brushwood bundles',
             wattle='woven side walls', stick_ends='ends of bundles and bales', straw='bales', charred='burnt timber', splinter='torn ends')
