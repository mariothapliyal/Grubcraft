"""How a faction dresses the shared bridges, dams, ramps and field works: material used here -> its own.

The shapes in works.py name Ember's materials. Another faction adds its material functions to
kit/faction_materials.py and a line here, then runs `python works.py OUT --theme NAME`. Anything left out stays
Ember's. Deck heights, widths and piece names come from the game's rules and do not change with the theme."""
THEMES = dict(
    ember={},
    concord=dict(trodden='cc_deck', wood='cc_oak', wet_wood='cc_wet_oak', bark='cc_bone', wet_pole='cc_wet_bone', wet_stone='cc_wet_brick',
                 stone_wall='cc_brick', stone_block='cc_block', wet_block='cc_wet_block', bronze='cc_verdigris', paper_lantern='cc_lantern',
                 cloth='cc_cloth', straw='cc_sack'),
)
# every material the works use
ROLES = dict(trodden='walkway planks', wood='squared dark timber', raw_wood='fresh timber', bark='round poles and logs',
             wet_wood='squared timber in water', wet_pole='poles in water', wet_stone='masonry in water',
             wet_block='dressed blocks in water', stone_block='dressed blocks', paving='flagstones, seen from afar',
             rope='lashings', iron='straps and caps', bronze='finials', cloth='team cloth', paper_lantern='lamps',
             packed_earth='ramp surface', burnt_earth='the same, burnt', earth='fill', fascine='brushwood bundles',
             wattle='woven side walls', stick_ends='ends of bundles and bales', straw='bales', charred='burnt timber', splinter='torn ends')
