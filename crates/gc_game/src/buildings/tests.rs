use super::*;
use gc_data::Faction;
use gc_sim::BuildingId;

use crate::buildings::gates::{GateSwings, LEAF_REACH, LEAF_THICK, gate_parts, leaf_spots};
use crate::buildings::ghosts::{
    Fit, PLATE, REFUSED, RIM_COLOR, RIM_LINE, footprint_view, push_ghost, push_outline,
};
use crate::buildings::lines::{WallPiece, wall_look, wall_piece};
use crate::buildings::looks::{
    FINISHED, Looks, boxed_line, crew_spots, spots_along, stage_name, stage_of,
};
use crate::buildings::manned::{
    LADDER_APART, LADDER_STANDOFF, ladders_against, wall_slot, wall_stand_height,
};
use crate::buildings::rings::{
    Aura, GRAVE_BONE_MAX_LEN, grave_marks, push_aim_ring, push_regiment_aura, push_reliquary_rings,
};
use crate::buildings::sides::inside_left;

/// The building type called `name`.
fn id(table: &Table, name: &str) -> BuildingId {
    (0..table.len() as BuildingId)
        .find(|&b| table.name(b) == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn the_baked_twist_numbers_are_the_sims() {
    use gc_sim::structures::WallTwist;
    for (byte, twist) in [
        (record::TWIST_NONE, WallTwist::None),
        (record::TWIST_STONES, WallTwist::Stones),
        (record::TWIST_MENDS, WallTwist::Mends),
        (record::TWIST_SINGS, WallTwist::Sings),
        (record::TWIST_THORNS, WallTwist::Thorns),
    ] {
        assert_eq!(WallTwist::from_u8(byte), Some(twist));
    }
    assert_eq!(WallTwist::from_u8(record::TWIST_THORNS + 1), None);
}

#[test]
fn men_stand_on_the_coping_of_a_raised_wall() {
    let plain = wall_look(Some(Faction::EmberClans), 0, 1, false);
    let raised = wall_look(Some(Faction::EmberClans), 0, 2, false);
    assert_eq!(wall_stand_height(plain), plain.height);
    assert!(raised.cap.is_some());
    assert_eq!(wall_stand_height(raised), raised.height + COPING_HEIGHT);
    assert!(wall_stand_height(raised) > wall_stand_height(plain));
}

#[test]
fn each_faction_wall_has_its_own_look() {
    use gc_sim::structures::{GROWN, LINE, PASS};
    let plain = wall_look(Some(Faction::EmberClans), LINE, 1, false);
    assert_eq!(plain, WallLook::PLAIN);
    let bone = wall_look(Some(Faction::CarrionConcord), LINE, 1, false);
    assert!(bone.colour.is_some() && bone.height < plain.height);
    let up = wall_look(Some(Faction::Choir), LINE | PASS, 1, false);
    let down = wall_look(Some(Faction::Choir), LINE | PASS, 1, true);
    assert!(up.thick < plain.thick && up.height > down.height);
    assert!(up.glow > down.glow);
    let resin = wall_look(Some(Faction::Brood), LINE | GROWN, 1, false);
    assert!(resin.thick > plain.thick && resin.height < plain.height);
    // A dropped curtain stays flat and bare however high it was raised.
    let flat = wall_look(Some(Faction::Choir), LINE | PASS, 3, true);
    assert_eq!(flat, down);
}

#[test]
fn wall_levels_follow_the_upgrade_chain() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let chains = [
        ["Palisade", "Stone Wall", "Castle Wall"],
        ["Bone Fence", "Ossuary Wall", "Mausoleum Wall"],
        ["Light Curtain", "Glass Wall", "Singing Wall"],
        ["Resin Ridge", "Chitin Wall", "Thorn Bulwark"],
    ];
    for chain in chains {
        let looks = chain.map(|n| {
            let b = id(&table, n);
            let level = table.level(b);
            (level, table.wall_look(b, false))
        });
        assert_eq!(looks.map(|l| l.0), [1, 2, 3], "{chain:?}");
        let [a, b, c] = looks.map(|l| l.1);
        assert!(a.cap.is_none() && !a.merlons, "{chain:?}");
        assert!(
            b.height > a.height && b.thick > a.thick && b.cap.is_some(),
            "{chain:?}"
        );
        assert!(c.height > b.height && c.thick > b.thick, "{chain:?}");
        assert!(c.merlons && !b.merlons, "{chain:?}");
        assert_ne!(a.colour, b.colour);
        assert_ne!(b.colour, c.colour);
    }
    assert_eq!(table.level(id(&table, "Clan Hall")), 1);
}

#[test]
fn a_raised_wall_gets_a_coping_and_merlons() {
    let look = |level| {
        wall_look(
            Some(Faction::EmberClans),
            gc_sim::structures::LINE,
            level,
            false,
        )
    };
    let body = BoxInstance {
        pos: [4.0, 4.0],
        facing: [1.0, 0.0],
        size: [0.6, 2.0, 1.0],
        color: [1, 2, 3, 0],
        lift: 0.0,
    };
    let count = |level| {
        let l = look(level);
        let mut out = Vec::new();
        push_wall_top(&body, l, &mut out);
        out.len()
    };
    assert_eq!((count(1), count(2), count(3)), (0, 1, 3));
}

#[test]
fn every_baked_building_converts_whole() {
    let data = crate::data::load();
    let table = Table::new(&data);
    assert_eq!(table.len(), data.buildings.len());
    assert!(table.len() >= 40, "{}", table.len());
    for (b, s) in data.buildings.iter().zip(&table.stats) {
        // Nothing needed forcing into range.
        assert_eq!(*s, s.sanitized(), "{}", b.name());
        assert_eq!((s.width, s.depth, s.hp), (b.width, b.depth, b.hp));
        assert_eq!(s.attack.is_some(), b.attack_range > 0, "{}", b.name());
        assert_eq!(s.upgrades_from.is_some(), b.upgrades_from != record::NONE);
    }
    // A Clan Hall is a main building and a Palisade a wall.
    let role = |name: &str| {
        let i = data.buildings.iter().position(|b| b.name() == name);
        table.stats[i.unwrap_or_else(|| panic!("no {name}"))].role
    };
    assert_eq!(role("Clan Hall"), Role::Main);
    assert_eq!(role("Palisade"), Role::Wall);
    assert_eq!(role("Watchtower"), Role::Defence);
    assert_eq!(table.units.len(), data.units.len());
    assert!(table.describe(0).contains("Clan Hall"));
}

#[test]
fn each_faction_has_a_flat_bridge_that_is_in_its_build_menu() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let mut seen = Vec::new();
    for b in 0..table.len() as BuildingId {
        if !table.is_bridge(b) {
            continue;
        }
        let faction = table.faction(b).expect("a bridge has a faction");
        // Its braced and reinforced levels are raised, not built.
        if table.stats[usize::from(b)].upgrades_from.is_some() {
            assert!(!table.buildable(faction).any(|x| x == b));
            continue;
        }
        assert!(!seen.contains(&faction), "two bridges for {faction:?}");
        seen.push(faction);
        assert!(table.is_wall(b), "a bridge is drawn as a line");
        assert!(table.buildable(faction).any(|x| x == b));
        let look = table.wall_look(b, false);
        // A flat deck a tile wide, not a wall slab, and men stand on it.
        assert!(look.height < 0.3 && look.thick == 1.0 && look.lift > 0.0);
        assert!(look.cap.is_none() && !look.merlons);
        assert!((table.stand_height(b, false) - DECK_TOP).abs() < 1e-6);
        assert!(table.stand_height(b, false) < WALL_HEIGHT);
    }
    assert_eq!(seen.len(), 4, "{seen:?}");
}

#[test]
fn every_ramp_has_its_kit_and_joins_no_wall() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    let ramps: Vec<_> = (0..table.len() as BuildingId)
        .filter(|&b| table.is_ramp(b))
        .collect();
    assert_eq!(ramps.len(), 4);
    for b in ramps {
        assert!(looks.ramp_kit_for(b).is_some(), "{}", table.name(b));
        assert_eq!(table.line_kind(b), None, "{}", table.name(b));
        assert!(looks.stages[usize::from(b)].iter().all(Option::is_none));
    }
}

#[test]
fn every_dam_stands_men_on_its_walkway_and_has_a_kit() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    let dams: Vec<_> = (0..table.len() as BuildingId)
        .filter(|&b| table.is_dam(b))
        .collect();
    assert_eq!(dams.len(), 4);
    for b in dams {
        assert!(table.is_deck(b) && !table.is_bridge(b) && table.is_wall(b));
        assert!((table.stand_height(b, false) - crate::dam_kit::DAM_TOP).abs() < 1e-6);
        assert!(looks.dam_kit_for(b).is_some(), "{}", table.name(b));
        // Its finished tile and its stages are models, not boxes.
        assert!(looks.finished(b).is_some(), "{}", table.name(b));
        assert_eq!(table.line_kind(b), None);
    }
}

#[test]
fn every_bridge_is_built_from_the_timber_kit_along_its_line() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    for b in (0..table.len() as BuildingId).filter(|&b| table.is_bridge(b)) {
        let mut view = footprint_view((10, 5), 1, 1, 0);
        view.building = b;
        view.line = Some([10, 3, 10, 9]);
        view.built_percent = 100;
        // No model of its own: the timber kit builds it.
        assert_eq!(looks.model_of(&view), None);
        assert!(looks.kit_for(b).is_some());
        view.built_percent = 10;
        assert_eq!(looks.model_of(&view), None);
        // Along the line (south here), and east for a line across the map.
        assert_eq!(looks.facing(&view), Vec2::Y);
        view.line = Some([3, 5, 9, 5]);
        view.tile = (4, 5);
        assert_eq!(looks.facing(&view), Vec2::X);
        // The upper lane of a bridge is stored running back: it faces back.
        view.line = Some([9, 5, 3, 5]);
        assert_eq!(looks.facing(&view), Vec2::NEG_X);
    }
}

#[test]
fn a_bridge_tile_is_a_deck_with_rails_and_a_frame_while_it_goes_up() {
    let mut view = footprint_view((10, 5), 1, 1, 0);
    view.line = Some([10, 3, 10, 9]);
    view.built_percent = 100;
    let mut out = Vec::new();
    push_bridge_tile(
        &view,
        [150, 106, 62, 0],
        [200, 40, 40],
        &|_| false,
        0.0,
        &mut out,
    );
    // Deck, two rails, two posts; nothing taller than the railing.
    assert_eq!(out.len(), 5);
    let top = out.iter().map(|b| b.lift + b.size[1]).fold(0.0, f32::max);
    assert!((top - (DECK_TOP + RAIL_HEIGHT)).abs() < 1e-5, "{top}");
    assert!(top < WALL_HEIGHT);
    // The deck runs a tile wide along the line (y here).
    assert_eq!((out[0].size[0], out[0].facing[0]), (1.0, 0.0));
    view.built_percent = 20;
    let mut frame = Vec::new();
    push_bridge_tile(
        &view,
        [150, 106, 62, 0],
        [200, 40, 40],
        &|_| false,
        0.0,
        &mut frame,
    );
    assert_eq!(frame.len(), 2);
    view.built_percent = 80;
    let mut later = Vec::new();
    push_bridge_tile(
        &view,
        [150, 106, 62, 0],
        [200, 40, 40],
        &|_| false,
        0.0,
        &mut later,
    );
    assert!(later[0].size[1] > frame[0].size[1]);
}

#[test]
fn each_faction_has_its_field_works_low_and_not_walls() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let (mut stakes, mut barricades, mut banks, mut channels) = (0, 0, 0, 0);
    for b in 0..table.len() as BuildingId {
        if !table.is_fieldwork(b) {
            continue;
        }
        let faction = table.faction(b).expect("a field work has a faction");
        assert!(table.is_wall(b) && !table.is_bridge(b));
        assert!(table.buildable(faction).any(|x| x == b));
        let role = table.stats[usize::from(b)].role;
        if role == Role::Stakes {
            stakes += 1;
            assert_eq!(table.stakes_of(faction), Some(b));
        } else if role == Role::Barricade {
            barricades += 1;
        } else if role == Role::Bank {
            banks += 1;
        } else {
            channels += 1;
        }
        let look = table.wall_look(b, false);
        let low = if role == Role::Channel { 0.0 } else { 0.5 };
        assert!(
            look.height < WALL_HEIGHT * 0.6 && look.height > low,
            "{look:?}"
        );
        assert!(look.cap.is_none() && !look.merlons && look.lift == 0.0);
        assert_eq!(height_of(role), look.height);
    }
    assert_eq!((stakes, barricades, banks, channels), (4, 4, 4, 4));
}

#[test]
fn field_work_tiles_are_boxes_that_stay_low_and_grow_while_going_up() {
    let works = |stakes| Fieldwork {
        role: if stakes {
            Role::Stakes
        } else {
            Role::Barricade
        },
        body: [140, 98, 58, 0],
        trim: [190, 150, 98],
        team: [200, 40, 40],
    };
    let flat = |_: f32, _: f32| 0.0;
    for stakes in [true, false] {
        let mut view = footprint_view((10, 5), 1, 1, 0);
        view.line = Some([10, 3, 10, 9]);
        let mut done = Vec::new();
        push_fieldwork_tile(&view, works(stakes), own_piece(&view), &flat, &mut done);
        assert!(done.len() >= 4 && done.len() <= 10, "{}", done.len());
        let top = done.iter().map(|b| b.lift + b.size[1]).fold(0.0, f32::max);
        assert!(top <= BARRICADE_HEIGHT + 0.1 && top > 0.5, "{top}");
        view.built_percent = 20;
        let mut early = Vec::new();
        push_fieldwork_tile(&view, works(stakes), own_piece(&view), &flat, &mut early);
        let early_top = early.iter().map(|b| b.lift + b.size[1]).fold(0.0, f32::max);
        assert!(!early.is_empty() && early.len() < done.len(), "{stakes}");
        assert!(early_top < top, "{early_top} {top}");
    }
}

/// The extent of `slabs` along one axis (`x` or not), as (low, high).
fn span(slabs: &[Slab], x: bool) -> (f32, f32) {
    let side = |s: &Slab| {
        if x {
            (s.centre.x, s.size.x)
        } else {
            (s.centre.y, s.size.y)
        }
    };
    slabs.iter().fold((f32::MAX, f32::MIN), |(lo, hi), s| {
        let (c, len) = side(s);
        (lo.min(c - len / 2.0), hi.max(c + len / 2.0))
    })
}

#[test]
fn leaf_models_meet_in_the_middle_shut_and_lie_clear_of_the_doorway_open() {
    // A leaf model reaches LEAF_REACH along its -z from its hinge; its
    // far edge, laid as the soldier shader lays a model.
    let tip = |(at, way): (Vec2, Vec2)| at - way * LEAF_REACH;
    let (centre, facing, hinge) = (Vec2::new(10.5, 4.5), Vec2::X, -0.3);
    let left = Vec2::new(facing.y, -facing.x);
    let shut = leaf_spots(centre, facing, hinge, 0.0);
    for spot in shut {
        // Hung behind the wall line, meeting in the middle.
        assert!((tip(spot) - (centre + left * hinge)).length() < 1e-4);
    }
    // Both hinges at the two ends of the doorway.
    let ends = shut.map(|(at, _)| (at - centre).dot(facing));
    assert!((ends[0] - LEAF_REACH).abs() < 1e-4 && (ends[1] + LEAF_REACH).abs() < 1e-4);
    for (at, way) in leaf_spots(centre, facing, hinge, 1.0) {
        // Swung a quarter turn to the same side, along the passage.
        assert!((way - left).length() < 1e-4, "{way}");
        let t = tip((at, way)) - centre;
        assert!(t.dot(facing).abs() > 1.42 && t.dot(left) < hinge, "{t}");
    }
    // Half open, they stay the length of a leaf from their hinges.
    for spot in leaf_spots(centre, facing, hinge, 0.5) {
        assert!(((tip(spot) - spot.0).length() - LEAF_REACH).abs() < 1e-4);
    }
}

#[test]
fn gate_leaves_swing_over_time_and_start_as_the_gate_is() {
    let mut swings = GateSwings::default();
    let mut gate = StructureView {
        gate: Some(gc_sim::gates::GateMode::Auto),
        open: true,
        ..footprint_view((0, 0), 1, 3, 0)
    };
    let h = gate.handle;
    assert_eq!(swings.swing(h), 0.0);
    swings.update(std::iter::once(gate), 0.0);
    assert_eq!(swings.swing(h), 1.0, "first seen as it is");
    gate.open = false;
    swings.update(std::iter::once(gate), 0.2);
    let partly = swings.swing(h);
    assert!(0.0 < partly && partly < 1.0, "{partly}");
    for k in 1..=10 {
        swings.update(std::iter::once(gate), 0.2 + k as f32 * 0.2);
    }
    assert_eq!(swings.swing(h), 0.0);
    swings.update(std::iter::empty(), 3.0);
    assert!(swings.swings.is_empty(), "gone gates are forgotten");
}

#[test]
fn shut_leaves_span_the_doorway_and_open_ones_lie_along_the_jambs() {
    // As drawn: 1 wide (x), 3 deep (y), so the wall runs along y.
    let centre = Vec2::new(10.5, 21.5);
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    let shut = gate_parts(centre, 1, 3, false);
    // The posts take half a tile at each end; the leaves meet between.
    let (lo, hi) = span(&shut.posts, false);
    assert!(near(lo, 20.0) && near(hi, 23.0), "{lo} {hi}");
    let (lo, hi) = span(&shut.leaves, false);
    assert!(near(lo, 20.5) && near(hi, 22.5), "{lo} {hi}");
    assert!(near(
        shut.leaves[0].centre.y + shut.leaves[0].size.y / 2.0,
        shut.leaves[1].centre.y - shut.leaves[1].size.y / 2.0
    ));
    for leaf in shut.leaves {
        // Thin across the passage, on the footprint's middle line.
        assert!(near(leaf.size.x, LEAF_THICK) && near(leaf.centre.x, centre.x));
    }
    let open = gate_parts(centre, 1, 3, true);
    for (leaf, post) in open.leaves.iter().zip(&open.posts) {
        // Along the passage, inside the footprint, beside its post.
        assert!(near(leaf.size.y, LEAF_THICK) && near(leaf.size.x, 1.0));
        assert!(leaf.centre.x - leaf.size.x / 2.0 >= 10.0 - 1e-4);
        assert!(leaf.centre.x + leaf.size.x / 2.0 <= 11.0 + 1e-4);
        let gap = (leaf.centre.y - post.centre.y).abs() - (leaf.size.y + post.size.y) / 2.0;
        assert!(near(gap, 0.0), "{gap}");
    }
    // The doorway is clear between the open leaves.
    let (a, b) = (open.leaves[0], open.leaves[1]);
    assert!(b.centre.y - a.centre.y > 1.5);
    // Turned a quarter, the wall runs along x and the same holds.
    let turned = gate_parts(centre, 3, 1, false);
    let (lo, hi) = span(&turned.leaves, true);
    assert!(near(lo, 9.5) && near(hi, 11.5), "{lo} {hi}");
    assert!(turned.leaves.iter().all(|l| near(l.size.y, LEAF_THICK)));
    let turned_open = gate_parts(centre, 3, 1, true);
    assert!(
        turned_open
            .leaves
            .iter()
            .all(|l| near(l.size.x, LEAF_THICK) && near(l.size.y, 1.0))
    );
}

#[test]
fn stages_follow_the_work_done() {
    assert_eq!(stage_of(0), 0);
    assert_eq!(stage_of(24), 0);
    assert_eq!(stage_of(25), 1);
    assert_eq!(stage_of(59), 1);
    assert_eq!(stage_of(60), 2);
    assert_eq!(stage_of(99), 2);
    assert_eq!(stage_of(100), FINISHED);
    assert_eq!(stage_name("Clan Hall", 0), "Clan Hall #1");
    assert_eq!(stage_name("Clan Hall", FINISHED), "Clan Hall");
}

/// A tower with no model of its own shows its faction's cheapest arrow
/// tower (all four stages); one with a model of its own keeps it.
#[test]
fn modelless_towers_stand_in_for_the_arrow_tower() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    for (i, stats) in table.stats.iter().enumerate() {
        let own: Vec<_> = (0..STAGES)
            .map(|k| models.by_name(&stage_name(&table.names[i], k)))
            .collect();
        // Bridges are built from the timber kit, and some walls from
        // wall kits, moats and banks from ditch kits.
        if stats.is_bridge()
            || stats.role == Role::Ramp
            || looks.wall_kits[i].is_some()
            || looks.ditch_kits[i].is_some()
        {
            continue;
        }
        if own.iter().any(Option::is_some) {
            assert!(
                own.iter()
                    .zip(&looks.stages[i])
                    .all(|(o, s)| o.is_none() || o == s),
                "{} lost its own model",
                table.names[i]
            );
            continue;
        }
        // A tower with no model of its own still stands as one.
        if stats.attack.is_some() {
            assert!(
                looks.stages[i].iter().any(Option::is_some),
                "{} has no look",
                table.names[i]
            );
        }
    }
}

/// The sphere the game culls a still model by holds every one of its
/// vertices, and it matters: some pieces are far wider than a sphere
/// sized by their height (half way up, height + 0.75) would hold.
#[test]
fn a_still_models_reach_holds_all_of_it() {
    let table = Table::new(&crate::data::load());
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    let mut wider = 0;
    for (i, m) in models.models.iter().enumerate() {
        if !m.is_still() {
            assert_eq!(looks.reach(i), 0.0);
            continue;
        }
        let first = m.first_vertex as usize;
        let by_height = Vec3::Y * (looks.top(i) * 0.5);
        let mut out = false;
        for v in &models.vertices[first..first + m.vertex_count as usize] {
            let at = Vec3::from(v.pos.map(f32::from)) / gc_assets::model::POSITION_SCALE;
            assert!(at.length() <= looks.reach(i) + 1e-4, "{}", m.name());
            out |= at.distance(by_height) > looks.top(i) + 0.75;
        }
        wider += u32::from(out);
    }
    assert!(wider > 0, "no still model is wider than its height");
}

/// Every building model in the pack dresses a building (or one of its
/// stages), fits the name field and its footprint, and stands still.
#[test]
fn building_models_dress_buildings() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    let names: Vec<String> = (table.names.iter())
        .flat_map(|n| (0..STAGES).map(move |k| stage_name(n, k)))
        .collect();
    for n in &names {
        assert!(n.len() <= gc_assets::model::NAME_BYTES, "{n}");
    }
    // The models in use (every faction's bridge may share one).
    let mut dressed = std::collections::BTreeSet::new();
    for (b, stages) in looks.stages.iter().enumerate() {
        let stats = table.stats[b];
        for (stage, m) in stages.iter().enumerate() {
            let Some(m) = m else { continue };
            let r = models.models[*m];
            assert_eq!(r.bones, 1, "{} is rigged", r.name());
            // Inside its footprint, give or take the eaves (and the
            // scaffolding, while it goes up).
            let over = if stage == FINISHED { 0.45 } else { 0.6 };
            let reach = f32::from(stats.width.max(stats.depth)) / 2.0 + over;
            let first = r.first_vertex as usize;
            for v in &models.vertices[first..first + r.vertex_count as usize] {
                let [x, _, z] = v
                    .pos
                    .map(|c| f32::from(c) / gc_assets::model::POSITION_SCALE);
                assert!(
                    x.abs() <= reach && z.abs() <= reach,
                    "{} at {x}, {z}",
                    r.name()
                );
            }
            dressed.insert(*m);
        }
        // A finished model needs every stage a worker can lay.
        if stages[FINISHED].is_some() && stats.upgrades_from.is_none() {
            assert!(
                stages.iter().all(Option::is_some),
                "{} lacks a stage",
                table.name(b as u16)
            );
        }
    }
    // Every gate with a model hangs door leaves of its own.
    for b in 0..table.len() as BuildingId {
        if table.is_gate(b) && looks.stage(b, FINISHED).is_some() {
            let leaf = looks.leaf_of(b);
            assert!(leaf.is_some(), "{} has no leaf", table.name(b));
            dressed.extend(leaf.map(|l| l.model));
        }
    }
    // The rest are known by name: what a kit lays along a line or a
    // crossing, a one-piece look its kit replaced, or a look the game
    // does not draw yet.
    let replaced: std::collections::BTreeSet<String> =
        (table.names.iter().zip(&table.stats).zip(&looks.wall_kits))
            .filter(|((_, s), kit)| boxed_line(s) || s.role == Role::Ramp || kit.is_some())
            .flat_map(|((n, _), _)| (0..STAGES).map(move |k| stage_name(n, k)))
            .chain((0..STAGES).map(|k| stage_name(SHARED_BRIDGE, k)))
            .collect();
    let laid = |n: &str| {
        [
            // `bridge_kit` and `wall_kit` (bridges.ron, wall-kits.ron).
            "Bridge ",
            "Palisade Kit ",
            "Bone Fence ",
            "Ossuary Wall ",
            "Mausoleum Wall ",
            "Stone Wall ",
            "Castle Wall ",
            "Resin Ridge ",
            "Chitin Wall ",
            "Thorn Bulwark ",
            "Light Curtain ",
            "Glass Wall ",
            "Singing Wall ",
            "Stakes",
            "Bone Stakes ",
            "Spine Stakes ",
            "Shard Stakes ",
            "Cart Barricade ",
            "Coffin Barricade ",
            "Husk Barricade ",
            "Glass Barricade ",
        ]
        .iter()
        .any(|p| n.starts_with(p))
            || (crate::dam_kit::KITS.iter()).any(|(_, p)| n.starts_with(&format!("{p} ")))
            || crate::siege_kit::is_part(n)
    };
    let waiting = |n: &str| {
        // An old model whose name a new one took.
        n.starts_with('~')
            // Works the game has no building for yet.
            || [
                "Moat",
                "Earth Bank",
                "Gnawed D",
                "Spoil Bank",
                "Burial D",
                "Grave Bank",
                "Mirror C",
                "Crystal Levee",
            ]
            .iter()
            .any(|p| n.starts_with(p))
            // The Brood's, Choir's and Concord's own bridges, which are
            // still built from the timber kit.
            || ["Chitin Sp", "Glass Sp", "Bone Caus"]
                .iter()
                .any(|p| n.starts_with(p))
            || n.starts_with("Cocoon")
            // Worn looks and the pieces of a fall.
            || [" Piece", " Damaged", " Breach", " Lost", " Broken", " Partial Gap", " Rubble", " Cracked", " Sprung", " Burst"]
                .iter()
                .any(|p| n.contains(p))
            || n == "Palisade Tips Lost"
            || n.starts_with("Palisade Half Run Stage")
            // The houses the scenery takes (scenery.rs).
            || ["Grubfolk ", "Haystack", "Market Stall", "Wattle Fence"]
                .iter()
                .any(|p| n.starts_with(p))
            // Small things `props` draws none of yet: a plain chip, the
            // other shots, the Ancestors' standard and the torches. (The
            // Bloodseep is a landmark.)
            || ["Chips", "Standard Ancestors"].contains(&n)
            || ["Shots ", "Torch", "Bloodseep"]
                .iter()
                .any(|p| n.starts_with(p))
    };
    let lost: Vec<&str> = (models.models.iter().enumerate())
        .filter(|(m, r)| r.is_still() && !dressed.contains(m))
        .map(|(_, r)| r.name())
        .filter(|n| !crate::props::names().any(|p| p == *n))
        .filter(|n| !replaced.contains(*n) && !laid(n) && !waiting(n))
        .collect();
    assert!(lost.is_empty(), "models that match no building: {lost:?}");
    assert!(
        looks.stages[0][FINISHED].is_some(),
        "the Clan Hall has no model"
    );
    // The drawn Palisade, Stone Wall and the bone walls are built from
    // their kits.
    for name in [
        "Palisade",
        "Stone Wall",
        "Bone Fence",
        "Ossuary Wall",
        "Mausoleum Wall",
    ] {
        let b = table.named(name);
        assert!(looks.wall_kit_for(b).is_some(), "{name} has no wall kit");
        assert!(looks.stages[usize::from(b)].iter().all(Option::is_none));
    }
    assert!(
        looks.crews.iter().all(Option::is_some),
        "a faction lacks its worker"
    );
}

#[test]
fn a_building_shows_its_stage_and_its_upgrade() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    let (hall, keep) = (id(&table, "Clan Hall"), id(&table, "Castle Keep"));
    let mut s = StructureView {
        handle: StructureHandle {
            index: 0,
            generation: 0,
        },
        owner: 0,
        building: hall,
        tile: (0, 0),
        width: 5,
        depth: 5,
        turn: 0,
        hp: 100,
        max_hp: 100,
        built_percent: 30,
        upgrading: None,
        growing: false,
        seen: 1,
        gate: None,
        open: false,
        wear: Default::default(),
        line: None,
        drawing: None,
    };
    let model = |s: &StructureView| looks.model_of(s).map(|m| models.models[m].name());
    assert_eq!(model(&s), Some("Clan Hall #2"));
    assert_eq!(looks.crew_of(&s), None);
    s.built_percent = 100;
    assert_eq!(model(&s), Some("Clan Hall"));
    // Hurt, it is holed; a tower loses its top as well.
    // (Only the art files have those looks.)
    if models.by_name("Clan Hall Damaged").is_some() {
        s.hp = 59;
        assert_eq!(model(&s), Some("Clan Hall Damaged"));
        s.building = id(&table, "Watchtower");
        assert_eq!(model(&s), Some("Watchtower Damaged"));
        s.hp = 29;
        assert_eq!(model(&s), Some("Watchto Battlements Lost"));
        // One that shares its cut name with another's look keeps its own.
        for (name, look) in [
            ("Castle Keep", "Castle Keep Damaged"),
            ("Great Hive", "Great Hive Damaged"),
            ("Great Bell Tower", "Great Bell Tower Damaged"),
            ("Ossuary", "Ossuary Damaged"),
            ("Ossuary Catapult", "Ossuary Catapult Damaged"),
            ("Great Horoku Tower", "Great H Battlements Lost"),
            ("Great Ballista Yagura", "Great B Battlements Lost"),
        ] {
            // (A build may have only some factions' art.)
            if models.by_name(look).is_some() {
                s.building = id(&table, name);
                assert_eq!(model(&s), Some(look));
            }
        }
    }
    (s.building, s.hp) = (hall, 100);
    // An upgrade shows the old hall, then the upgrade going up (or the
    // old hall while the upgrade has no model), with a crew at work.
    s.upgrading = Some((keep, 20));
    assert_eq!(model(&s), Some("Clan Hall"));
    assert_eq!(
        looks.crew_of(&s).map(|m| models.models[m].name()),
        Some("Hands")
    );
    s.upgrading = Some((keep, 70));
    let later = model(&s).unwrap();
    assert!(later == "Castle Keep #3" || later == "Clan Hall", "{later}");
}

/// A gate-sized piece at `tile`, as drawn (1 wide, 3 deep) or turned.
fn piece(building: BuildingId, tile: (i32, i32), turned: bool) -> StructureView {
    let (width, depth) = if turned { (3, 1) } else { (1, 3) };
    StructureView {
        handle: StructureHandle {
            index: 0,
            generation: 0,
        },
        owner: 0,
        building,
        tile,
        width,
        depth,
        turn: u8::from(turned),
        hp: 10,
        max_hp: 10,
        built_percent: 100,
        upgrading: None,
        growing: false,
        seen: 1,
        gate: Some(gc_sim::gates::GateMode::Auto),
        open: false,
        wear: Default::default(),
        line: None,
        drawing: None,
    }
}

#[test]
fn each_gate_has_its_gatehouse_and_only_those_are_gatehouses() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let mut found = Vec::new();
    for (gate, house) in [
        ("Gate", "Yagura Gatehouse"),
        ("Iron Gate", "Gate of Debts"),
        ("Maw Gate", "Chitin Maw"),
    ] {
        let (g, h) = (id(&table, gate), id(&table, house));
        assert!(table.is_gate(g) && !table.is_gatehouse(g));
        assert!(table.is_gatehouse(h));
        assert_eq!(table.stats[usize::from(h)].upgrades_from, Some(g));
        assert_eq!(table.level(h), 2);
        // The ring tool still suggests the plain gate.
        assert_eq!(table.gate_for(g), Some(g));
        assert_eq!(table.gate_for(h), Some(g));
        found.push(h);
    }
    let all: Vec<BuildingId> = (0..table.len() as BuildingId)
        .filter(|&b| table.is_gatehouse(b))
        .collect();
    found.sort_unstable();
    assert_eq!(all, found);
}

#[test]
fn a_gatehouse_slot_has_the_deck_lift_and_its_length() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let house = id(&table, "Gate of Debts");
    let stats = table.stats[usize::from(house)];
    assert_eq!((stats.width, stats.depth), (1, 3));
    let slot = wall_slot(&table, &piece(house, (10, 20), false));
    assert_eq!(slot.lift, GATEHOUSE_DECK);
    assert_eq!(slot.half, Vec2::new(0.0, 1.5));
    assert_eq!(slot.centre, Vec2::new(10.5, 21.5));
    // Turned, it runs along x.
    let turned = wall_slot(&table, &piece(house, (10, 20), true));
    assert_eq!(turned.half, Vec2::new(1.5, 0.0));
    assert_eq!(turned.centre, Vec2::new(11.5, 20.5));
    // The deck is above a plain wall's top.
    assert!(GATEHOUSE_DECK > wall_stand_height(WallLook::PLAIN));
}

#[test]
fn ladders_lean_on_the_long_side_of_a_gatehouse_at_the_deck() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let house = id(&table, "Yagura Gatehouse");
    let slot = wall_slot(&table, &piece(house, (10, 20), false));
    for (from, side) in [(Vec2::new(4.0, 23.0), -1.0), (Vec2::new(17.0, 19.0), 1.0)] {
        let (at, facing, top) = ladders_against(&slot, from).unwrap();
        assert_eq!(top, GATEHOUSE_DECK);
        // Square on to the long side, whichever way the man stands.
        assert_eq!(facing, Vec2::new(-side, 0.0));
        for a in at {
            assert!((a.x - (10.5 + side * LADDER_STANDOFF)).abs() < 1e-5, "{a}");
        }
        // Along its length: one at each end and one in the middle.
        let ys = at.map(|a| a.y);
        assert!(ys.iter().all(|y| (20.0..=23.0).contains(y)), "{ys:?}");
        assert!((ys[1] - 21.5).abs() < 1e-5 && (ys[2] - ys[0]).abs() > 1.5);
    }
    // A tile of wall is as before: ladders a tile apart, square-ish.
    let tile = crate::puppets::WallSlot {
        centre: Vec2::new(5.5, 5.5),
        lift: 2.0,
        half: Vec2::ZERO,
    };
    let (at, facing, _) = ladders_against(&tile, Vec2::new(5.5, 9.5)).unwrap();
    assert_eq!(facing, Vec2::NEG_Y);
    assert!((at[1] - Vec2::new(5.5, 5.5 + LADDER_STANDOFF)).length() < 1e-5);
    assert!((at[2].x - at[0].x - 2.0 * LADDER_APART).abs() < 1e-5);
}

#[test]
fn a_gate_upgrading_shows_its_crew_and_its_third_look() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let models = crate::models::load().unwrap();
    let looks = Looks::new(&table, &models);
    let (gate, house) = (id(&table, "Gate"), id(&table, "Yagura Gatehouse"));
    let mut s = piece(gate, (10, 20), false);
    let name = |s: &StructureView| looks.model_of(s).map(|m| models.models[m].name());
    assert_eq!(name(&s), Some("Gate"));
    assert_eq!(looks.crew_of(&s), None);
    s.upgrading = Some((house, 20));
    assert_eq!(name(&s), Some("Gate"));
    let crew = looks.crew_of(&s).map(|m| models.models[m].name());
    assert_eq!(crew, Some("Hands"));
    // The upgrade's third look, or the gate while it has none.
    s.upgrading = Some((house, 70));
    let later = name(&s).unwrap();
    assert!(later == "Yagura Gatehouse #3" || later == "Gate", "{later}");
    // A worker never lays a gatehouse: no foundation or frame.
    assert!(looks.stage(house, 0).is_none() && looks.stage(house, 1).is_none());
    // Its door is drawn as the gate's is: the same leaves, open or shut.
    s.upgrading = None;
    s.building = house;
    let ground = |_: f32, _: f32| 0.0;
    let (mut shut, mut open) = (Vec::new(), Vec::new());
    push_gate(&s, None, true, &ground, &mut shut);
    s.open = true;
    push_gate(&s, None, true, &ground, &mut open);
    assert_eq!((shut.len(), open.len()), (2, 2));
    assert_ne!(shut[0].size, open[0].size);
}

#[test]
fn a_gatehouse_without_a_model_is_roofed_at_the_deck() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let house = (0..table.len() as BuildingId)
        .find(|&b| table.is_gatehouse(b))
        .unwrap();
    let s = piece(house, (10, 20), false);
    let ground = |_: f32, _: f32| 0.0;
    let mut boxes = Vec::new();
    push_gate(&s, Some([1, 2, 3]), true, &ground, &mut boxes);
    // Two posts, the deck slab and two leaves; the deck tops at the deck.
    assert_eq!(boxes.len(), 5);
    let top = |b: &BoxInstance| b.lift + b.size[1];
    assert!(
        boxes[..3]
            .iter()
            .all(|b| (top(b) - GATEHOUSE_DECK).abs() < 1e-5)
    );
    assert_eq!(boxes[2].size[0], 1.0);
    assert_eq!(boxes[2].size[2], 3.0);
}

#[test]
fn the_crew_of_a_gate_stands_on_its_long_sides() {
    for (w, d) in [(1, 3), (3, 1)] {
        let centre = Vec2::new(20.0, 30.0);
        let (hw, hd) = (f32::from(w) / 2.0, f32::from(d) / 2.0);
        for (at, facing) in crew_spots(centre, w, d) {
            let off = at - centre;
            // Beside a long side, not beyond the ends, turned to it.
            let ((thin, long), (across, along)) = if w < d {
                ((hw, hd), (off.x, off.y))
            } else {
                ((hd, hw), (off.y, off.x))
            };
            assert!(across.abs() > thin && along.abs() <= long, "{off}");
            assert!(facing.dot(-off) > 0.0, "{off} {facing}");
        }
    }
}

#[test]
fn the_upgrade_crew_stands_outside_the_walls() {
    let centre = Vec2::new(20.0, 30.0);
    for (at, facing) in crew_spots(centre, 5, 4) {
        let off = at - centre;
        assert!(off.x.abs() > 2.5 || off.y.abs() > 2.0, "{off}");
        // Facing the building.
        assert!(facing.dot(-off) > 0.0, "{off} {facing}");
    }
}

#[test]
fn building_types_wrap_round() {
    let table = Table::new(&crate::data::load());
    let last = (table.len() - 1) as BuildingId;
    assert_eq!(table.step(0, -1), last);
    assert_eq!(table.step(last, 1), 0);
    assert_eq!(table.step(3, 2), 5);
}

#[test]
fn buildings_darken_as_they_fall() {
    let full = shade([200, 100, 50], 100, 100);
    assert_eq!(full, [200, 100, 50]);
    let half = shade([200, 100, 50], 50, 100);
    let low = shade([200, 100, 50], 1, 100);
    assert!(half[0] < full[0] && low[0] < half[0], "{half:?} {low:?}");
    assert!(low[0] > 0, "a building with hit points left still shows");
}

#[test]
fn the_footprint_centres_on_the_cursor() {
    // A 3x3 centred on the middle of tile (10, 10) takes tiles 9 to 11.
    assert_eq!(tile_for(Vec2::new(10.5, 10.5), 3, 3), (9, 9));
    // A 2x2 centred on a tile corner.
    assert_eq!(tile_for(Vec2::new(10.0, 10.0), 2, 2), (9, 9));
    assert_eq!(tile_for(Vec2::new(10.4, 10.6), 1, 2), (10, 10));
}

#[test]
fn a_turned_ghost_swaps_its_sides_and_keeps_its_middle() {
    let table = Table::new(&crate::data::load());
    let stats = *table
        .stats
        .iter()
        .find(|s| s.width != s.depth)
        .expect("a building that is not square");
    let at = Vec2::new(20.0, 20.0);
    for turn in 0..gc_sim::structures::TURNS {
        let (w, d) = stats.size(turn);
        assert_eq!((w, d) == (stats.depth, stats.width), turn % 2 == 1);
        let tile = tile_for(at, w, d);
        let mut out = Vec::new();
        push_ghost(
            &stats,
            tile,
            turn,
            Fit::Open,
            [1, 2, 3],
            false,
            |_, _| 0.0,
            &mut out,
        );
        let (Some(&ghost), Some(&step)) = (out.first(), out.last()) else {
            panic!("the building and its front mark");
        };
        assert_eq!(ghost.size[0], f32::from(w));
        assert_eq!(ghost.size[2], f32::from(d));
        assert!((Vec2::from(ghost.pos) - at).length() <= 0.5 + 1e-3);
        // The mark sits just outside its front edge.
        let out_of = (Vec2::from(step.pos) - Vec2::from(ghost.pos)).dot(facing_of(turn));
        let half = if turn % 2 == 0 { d } else { w };
        assert!((out_of - (f32::from(half) / 2.0 + 0.35)).abs() < 1e-3);
    }
}

#[test]
fn a_modelled_ghost_is_only_marks_on_the_ground_round_its_footprint() {
    let table = Table::new(&crate::data::load());
    let stats = table.stats[0];
    let (w, d) = stats.size(0);
    let mut out = Vec::new();
    push_ghost(
        &stats,
        (10, 20),
        0,
        Fit::Refused,
        [1, 2, 3],
        true,
        |_, _| 0.0,
        &mut out,
    );
    // Dashes on all four sides, and the front mark.
    assert!(out.len() >= 5);
    for mark in &out {
        assert!(mark.size[1] <= PLATE + 1e-6, "flat: {mark:?}");
        assert_eq!(mark.color, REFUSED);
        let [x, y] = mark.pos;
        assert!((10.0..=10.0 + f32::from(w)).contains(&x), "{mark:?}");
        // Only the front mark lies outside, beyond the south edge.
        assert!((20.0..=21.0 + f32::from(d)).contains(&y), "{mark:?}");
    }
}

#[test]
fn the_selection_ring_is_a_thin_flat_line_round_the_building() {
    let mut out = Vec::new();
    push_outline(
        [0.0, 0.0, 4.0, 3.0],
        RIM_LINE,
        1.0,
        RIM_COLOR,
        &|_, _| 0.0,
        &mut out,
    );
    // In pieces of about a tile: four along each long side, three down
    // each short one.
    assert_eq!(out.len(), 14);
    let covered: f32 = out.iter().map(|b| b.size[0].max(b.size[2])).sum();
    assert!((covered - (2.0 * 4.0 + 2.0 * (3.0 - 2.0 * RIM_LINE))).abs() < 1e-3);
    assert!(
        out.iter()
            .all(|b| b.size[1] <= PLATE && b.size[0].min(b.size[2]) <= RIM_LINE)
    );
}

#[test]
fn a_trap_is_drawn_low_and_inside_its_tile() {
    use gc_sim::structures::Trap;
    for built in [40, 100] {
        for trap in [Trap::Pit, Trap::Hands, Trap::Mine, Trap::Nest(0)] {
            let view = StructureView {
                handle: StructureHandle {
                    index: 0,
                    generation: 0,
                },
                owner: 0,
                building: 0,
                tile: (4, 6),
                width: 1,
                depth: 1,
                turn: 0,
                hp: 60,
                max_hp: 60,
                built_percent: built,
                upgrading: None,
                growing: false,
                seen: 1,
                gate: None,
                open: false,
                wear: Default::default(),
                line: None,
                drawing: None,
            };
            let mut out = Vec::new();
            push_trap_tile(&view, trap, |c| c, &mut out);
            assert!(!out.is_empty());
            for b in &out {
                assert!(b.lift + b.size[1] <= 0.4, "{trap:?} too tall");
                let off = Vec2::from(b.pos) - Vec2::new(4.5, 6.5);
                assert!(off.abs().max_element() <= 0.5, "{trap:?} off its tile");
            }
        }
    }
}

#[test]
fn a_wall_line_of_one_tile_is_a_block() {
    assert_eq!(wall_piece([5, 5, 5, 5], (5, 5)), None);
}

#[test]
fn wall_pieces_meet_end_to_end_along_the_line() {
    for line in [
        [2, 2, 12, 2],
        [2, 2, 2, 9],
        [2, 2, 9, 9],
        [2, 2, 14, 7],
        [20, 3, 4, 9],
    ] {
        let tiles = gc_sim::walls::wall_tiles((line[0], line[1]), (line[2], line[3])).unwrap();
        let pieces: Vec<WallPiece> = tiles
            .iter()
            .map(|&t| wall_piece(line, t).unwrap())
            .collect();
        let end = |p: &WallPiece| p.centre + p.dir * (p.len / 2.0);
        let start = |p: &WallPiece| p.centre - p.dir * (p.len / 2.0);
        for pair in pieces.windows(2) {
            // The next starts before the last ends: they overlap a little.
            let gap = (start(&pair[1]) - end(&pair[0])).dot(pair[0].dir);
            assert!(gap < 0.0 && gap > -0.2, "{line:?} {gap}");
        }
        // The line's own ends are capped out to their tile's edge.
        let first = Vec2::new(line[0] as f32 + 0.5, line[1] as f32 + 0.5);
        let behind = (first - start(&pieces[0])).dot(pieces[0].dir);
        let step = Vec2::new((line[2] - line[0]) as f32, (line[3] - line[1]) as f32).length()
            / (line[2] - line[0]).abs().max((line[3] - line[1]).abs()) as f32;
        assert!((behind - step / 2.0).abs() < 1e-3, "{line:?} {behind}");
    }
}

#[test]
fn a_wall_piece_stays_by_its_tile() {
    for line in [[2, 2, 14, 7], [20, 3, 4, 9], [3, 3, 3, 20], [10, 10, 1, 1]] {
        for t in gc_sim::walls::wall_tiles((line[0], line[1]), (line[2], line[3])).unwrap() {
            let piece = wall_piece(line, t).unwrap();
            let tile_mid = Vec2::new(t.0 as f32 + 0.5, t.1 as f32 + 0.5);
            let off = (piece.centre - tile_mid).abs();
            assert!(off.x <= 0.8 && off.y <= 0.8, "{line:?} {t:?} {off:?}");
            assert!(piece.len > 0.9 && piece.len < 1.7, "{line:?} {t:?}");
        }
    }
}

#[test]
fn a_diagonal_wall_piece_runs_corner_to_corner() {
    let p = wall_piece([0, 0, 4, 4], (2, 2)).unwrap();
    assert!((p.centre - Vec2::splat(2.5)).length() < 1e-4);
    assert!((p.len - (2f32.sqrt() + 2.0 * LINE_JOINT)).abs() < 1e-4);
}

/// The Palisade model's length along the line once baked (2.02 tiles
/// modelled, scaled 0.625).
const PALISADE_LEN: f32 = 1.26;

#[test]
fn wall_models_cover_their_line_with_no_gap() {
    for line in [
        [2, 2, 12, 2],
        [2, 2, 2, 9],
        [2, 2, 9, 9],
        [2, 2, 14, 7],
        [20, 3, 4, 9],
    ] {
        let tiles = gc_sim::walls::wall_tiles((line[0], line[1]), (line[2], line[3])).unwrap();
        let mut spans: Vec<(f32, f32)> = Vec::new();
        let along = Vec2::new((line[2] - line[0]) as f32, (line[3] - line[1]) as f32);
        let dir = along.normalize();
        let from = Vec2::new(line[0] as f32 + 0.5, line[1] as f32 + 0.5);
        for &t in &tiles {
            let view = StructureView {
                line: Some(line),
                ..footprint_view(t, 1, 1, 0)
            };
            for (centre, facing) in spots_along(&view, PALISADE_LEN).unwrap() {
                assert!(
                    (facing - dir).length() < 1e-4,
                    "{line:?}: faces along the line"
                );
                let mid = (centre - from).dot(dir);
                spans.push((mid - PALISADE_LEN / 2.0, mid + PALISADE_LEN / 2.0));
            }
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Each model reaches the next, or leaves no more than a slit.
        for pair in spans.windows(2) {
            assert!(pair[1].0 - pair[0].1 < 0.2, "{line:?} {pair:?}");
        }
        // Models only double up where one would fall well short: never
        // more than two to a tile.
        assert!(spans.len() <= tiles.len() * 2, "{line:?}");
        if line[0] == line[2] || line[1] == line[3] {
            assert_eq!(
                spans.len(),
                tiles.len(),
                "{line:?}: one to a tile when straight"
            );
        }
    }
}

#[test]
fn a_lone_wall_tile_has_no_spots_along() {
    let view = StructureView {
        line: Some([4, 4, 4, 4]),
        ..footprint_view((4, 4), 1, 1, 0)
    };
    assert!(spots_along(&view, PALISADE_LEN).is_none());
}

#[test]
fn a_door_turns_clockwise_from_south() {
    // Clockwise seen from above, y south: south, west, north, east.
    let turns: Vec<Vec2> = (0..4).map(facing_of).collect();
    assert_eq!(turns, [Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y, Vec2::X]);
}

#[test]
fn rays_find_the_box_they_cross() {
    let (min, max) = (Vec3::new(10.0, 0.0, 10.0), Vec3::new(13.0, 3.0, 13.0));
    let down = Vec3::new(0.0, -1.0, 0.0);
    // From above, straight down through the roof.
    let t = ray_box(Vec3::new(11.0, 10.0, 11.0), down, min, max).unwrap();
    assert!((t - 7.0).abs() < 1e-4, "{t}");
    // Beside it.
    assert!(ray_box(Vec3::new(5.0, 10.0, 11.0), down, min, max).is_none());
    // A slanting look at its side, below the roof line.
    let slant = Vec3::new(1.0, -0.2, 0.0).normalize();
    assert!(ray_box(Vec3::new(5.0, 2.0, 11.0), slant, min, max).is_some());
    // Behind the eye.
    assert!(ray_box(Vec3::new(5.0, 10.0, 11.0), -down, min, max).is_none());
}

#[test]
fn placement_is_refused_for_the_reasons_the_simulation_has() {
    let data = crate::data::load();
    let table = Table::new(&data);
    let units: Vec<gc_sim::UnitStats> = data.units.iter().map(gc_match::stats_of).collect();
    let tiles = 32u32;
    let side = tiles as usize * gc_sim::nav::CELLS_PER_TILE as usize;
    let mut costs = vec![1u8; side * side];
    // A cliff along the east edge of the map's top left corner tile.
    costs[side * 6 + 20] = gc_sim::nav::BLOCKED;
    let mut world = World::new(&gc_sim::MatchSetup {
        seed: 1,
        capacities: gc_sim::Capacities { regiments: 8 },
        units: &units,
        map_tiles: tiles,
        nav: &costs,
        teams: &[],
        ground: gc_sim::Ground::FLAT,
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: true,
    });
    table.conquer(&mut world);
    let farm = table
        .stats
        .iter()
        .position(|s| s.role == Role::Housing)
        .unwrap();
    let farm = farm as BuildingId;
    assert_eq!(world.can_build(farm, (8, 8), 0), Ok(()));
    assert!(world.can_build(farm, (-1, 8), 0).is_err());
    assert!(world.can_build(farm, (tiles as i32 - 1, 8), 0).is_err());
    // Cell (20, 6) is tile (10, 3).
    assert!(world.can_build(farm, (9, 2), 0).is_err());
    // What the check allows, the simulation accepts, and then the
    // spot is taken.
    let place = |world: &mut World, tile: (i32, i32)| {
        let command = gc_sim::Command::SpawnStructure {
            building: farm,
            tile: (tile.0 as i16, tile.1 as i16),
            turn: 0,
        };
        world
            .tick(&[gc_sim::PlayerCommand { player: 0, command }])
            .commands_applied
            == 1
    };
    assert!(place(&mut world, (8, 8)));
    assert_eq!(world.structures().unwrap().len(), 1);
    assert!(world.can_build(farm, (9, 9), 0).is_err());
    assert!(!place(&mut world, (9, 9)));
    let standing = world.structures().unwrap().iter().next().unwrap();
    assert_eq!(standing.tile, (8, 8));
}

/// Conquest's command card has 12 slots: a worker's build menu and a
/// building's units (the last slot is its upgrade) must fit.
#[test]
fn every_build_menu_and_training_card_fits_the_grid() {
    let data = crate::data::load();
    let table = Table::new(&data);
    for f in Faction::ALL {
        let menu: Vec<BuildingId> = table.buildable(f).collect();
        // More than 12 take two pages, the last slot flipping them.
        assert!(
            !menu.is_empty() && menu.len() <= 2 * 11,
            "{f:?}: {}",
            menu.len()
        );
        assert!(
            menu.iter()
                .all(|&b| table.stats[usize::from(b)].role != Role::Main)
        );
        assert!(table.expansion(f).is_some(), "{f:?} can't expand");
    }
    assert!(
        table
            .buildable(Faction::EmberClans)
            .any(|b| b == id(&table, "Farmstead"))
    );
    // A building trains what its whole upgrade chain does.
    for b in 0..table.len() as BuildingId {
        let mut chain = vec![b];
        while let Some(from) = table.stats[usize::from(*chain.last().unwrap())].upgrades_from {
            chain.push(from);
        }
        let trains = (data.conquest_units.iter())
            .filter(|u| chain.contains(&u.trained_at))
            .count();
        assert!(trains <= 11, "{} trains {trains}", table.name(b));
    }
}

#[test]
fn a_hasted_regiment_is_outlined_round_its_block_whichever_way_it_faces() {
    let draw = |facing: Vec2| {
        let mut out = Vec::new();
        push_regiment_aura(
            Aura::Haste,
            Vec2::new(50.0, 40.0),
            facing,
            (10.0, 4.0),
            180,
            &mut out,
        );
        out
    };
    let north = draw(Vec2::NEG_Y);
    assert!(north.len() >= 4);
    assert!(
        north
            .iter()
            .all(|b| b.color[3] == 180 && b.color[2] > b.color[0])
    );
    // Round the block: some pieces beyond its width and some beyond its
    // depth, but none far outside it.
    let reach = |out: &[BoxInstance], axis: usize| {
        let at = |b: &BoxInstance| (b.pos[axis] - [50.0, 40.0][axis]).abs();
        out.iter().map(at).fold(0.0f32, f32::max)
    };
    assert!(reach(&north, 0) >= 5.0 && reach(&north, 1) >= 2.0);
    assert!(reach(&north, 0) < 7.0 && reach(&north, 1) < 4.0);
    // Turned to face east, the long way runs north-south.
    let east = draw(Vec2::X);
    assert!(reach(&east, 1) >= 5.0 && reach(&east, 0) < 4.0);
    // A full list draws nothing more.
    let mut full = vec![BoxInstance::default(); MAX_BOX_INSTANCES];
    push_regiment_aura(Aura::Haste, Vec2::ZERO, Vec2::X, (4.0, 4.0), 100, &mut full);
    assert_eq!(full.len(), MAX_BOX_INSTANCES);
}

#[test]
fn each_aura_has_its_own_colour_and_stands_further_out() {
    let outline = |aura| {
        let mut out = Vec::new();
        push_regiment_aura(aura, Vec2::ZERO, Vec2::NEG_Y, (6.0, 2.0), 150, &mut out);
        out
    };
    let reach = |out: &[BoxInstance]| out.iter().map(|b| b.pos[0].abs()).fold(0.0f32, f32::max);
    let (haste, march, steady, ghost) = (
        outline(Aura::Haste),
        outline(Aura::March),
        outline(Aura::Steadfast),
        outline(Aura::Spectral),
    );
    assert!(reach(&haste) < reach(&march) && reach(&march) < reach(&steady));
    assert!(reach(&steady) < reach(&ghost));
    let colour = |out: &[BoxInstance]| out[0].color;
    let colours = [&haste, &march, &steady, &ghost].map(|o| colour(o));
    for (i, a) in colours.iter().enumerate() {
        for b in &colours[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

#[test]
fn the_aim_ring_circles_the_point_at_the_radius() {
    let mut out = Vec::new();
    push_aim_ring(Vec2::new(30.0, 20.0), 12.0, 140, &mut out);
    assert!(out.len() >= 16);
    for b in &out {
        let d = (Vec2::from(b.pos) - Vec2::new(30.0, 20.0)).length();
        assert!((d - 12.0).abs() < 0.5, "{d}");
    }
    let mut full = vec![BoxInstance::default(); MAX_BOX_INSTANCES];
    push_aim_ring(Vec2::ZERO, 12.0, 140, &mut full);
    assert_eq!(full.len(), MAX_BOX_INSTANCES);
}

#[test]
fn a_wall_line_is_inside_on_its_halls_side_all_along() {
    use gc_sim::drawn::DrawnPath;
    let c = |x: i32, y: i32| ((2 * x + 1) as i16, (2 * y + 1) as i16);
    // A line drawn east at y = 20, the hall to its north (lower y).
    let east = DrawnPath::new(&[c(0, 20), c(30, 20)], |_| true).unwrap();
    let west = DrawnPath::new(&[c(30, 20), c(0, 20)], |_| true).unwrap();
    let hall = Vec2::new(10.0, 10.0);
    // Left of east (math axes: (-d.y, d.x) = (0, 1)) is +y: the hall is
    // on the right. Drawn west, on the left.
    assert_eq!(inside_left(&east, hall), Some(false));
    assert_eq!(inside_left(&west, hall), Some(true));
    // Either way, the outside is south (+y), as `WallSides::out` works it.
    let out = |path: &DrawnPath, dir: Vec2| {
        let left = Vec2::new(-dir.y, dir.x);
        if inside_left(path, hall).unwrap() {
            -left
        } else {
            left
        }
    };
    assert_eq!(out(&east, Vec2::X), Vec2::Y);
    assert_eq!(out(&west, Vec2::NEG_X), Vec2::Y);
    // A spur pointing straight at the hall still picks one side, once.
    let spur = DrawnPath::new(&[c(10, 40), c(11, 14)], |_| true).unwrap();
    assert!(inside_left(&spur, hall).is_some());
    // A loop round the hall: inside is its middle, whichever way round.
    let ring: Vec<_> = [(0, 0), (20, 0), (20, 20), (0, 20), (0, 0)]
        .iter()
        .map(|&(x, y)| c(x, y))
        .collect();
    let back: Vec<_> = ring.iter().rev().copied().collect();
    let a = DrawnPath::new(&ring, |_| false).unwrap();
    let b = DrawnPath::new(&back, |_| false).unwrap();
    assert!(a.closed() && b.closed());
    assert_ne!(inside_left(&a, hall), inside_left(&b, hall));
}

#[test]
fn a_reliquary_shows_its_two_reaches_as_rings_round_its_edge() {
    let mut out = Vec::new();
    push_reliquary_rings([40, 50, 3, 3], 100, &mut out);
    assert!(!out.is_empty());
    // Every piece lies flat on the ground, just outside one of the two
    // reaches from the footprint's edge (12 and 30 tiles).
    let edge_gap = |p: [f32; 2]| {
        let (x, y) = (p[0].clamp(40.0, 43.0), p[1].clamp(50.0, 53.0));
        (Vec2::from(p) - Vec2::new(x, y)).length()
    };
    let (near, far) = (12.0, 30.0);
    let (mut on_near, mut on_far) = (0, 0);
    for b in &out {
        assert!(b.lift < 0.2 && b.size[1] < 0.2);
        let gap = edge_gap(b.pos);
        if (gap - near).abs() < 1.0 {
            on_near += 1;
        } else if (gap - far).abs() < 1.0 {
            on_far += 1;
        } else {
            panic!("a ring piece {gap} tiles out");
        }
    }
    assert!(on_near > 8 && on_far > on_near, "{on_near} {on_far}");
}

#[test]
fn a_grave_is_two_crossed_bones_longer_for_more_corpses() {
    let at = Vec2::new(10.0, 20.0);
    let few = grave_marks(at, 1, false);
    let many = grave_marks(at, 12, false);
    let huge = grave_marks(at, u16::MAX, false);
    assert!(few.iter().all(|b| b.pos == at.to_array()));
    // Crossed: the two lie along different lines.
    assert!(
        Vec2::from(few[0].facing)
            .dot(Vec2::from(few[1].facing))
            .abs()
            < 0.01
    );
    assert!(many[0].size[0] > few[0].size[0]);
    assert_eq!(huge[0].size[0], GRAVE_BONE_MAX_LEN);
    assert!(few.iter().all(|b| b.size[1] < 0.1 && b.lift < 0.1));
    // Brighter while a raising is aimed.
    let lit = grave_marks(at, 1, true);
    assert!(lit[0].color[0] > few[0].color[0]);
}
