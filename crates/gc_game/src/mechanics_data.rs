//! The Guide's Mechanics tab: a short entry for each rule every faction
//! plays by, the new world systems of milestone 4 and the older ones the
//! Guide used to leave unexplained.
//!
//! The prose is written here, but every number in it is read from the
//! simulation's or the data's own constants (`gc_sim::camps::AGGRO_TILES`
//! and so on), so the text cannot drift from the rules. Where a rule keeps
//! its number private, the text says no number. Each entry is a plain
//! [`GuideEntry`]: a summary, a "Numbers" table and a "See also" row.

use crate::buildings::price_text;
use crate::guide_data::{fact, fight_kind_name, kinds_where, num, secs, tiles};
use gc_fixed::Fx;
use gc_sim::{
    TICKS_PER_SECOND, camps, combat, companies, economy, gut_fog, hamlets, items, lines, morale,
    pleas, prisoners, relations, shrines, siege, siege_kit, sites, standards, terrain, titan,
    tricks::{self, Kind},
    vision,
};
use gc_ui::guide::GuideEntry;
use gc_ui::omens::Omen;

/// The longest label a "Numbers" row can show (the card's label column).
#[cfg_attr(not(test), allow(dead_code))]
pub const MAX_LABEL: usize = 14;

/// What a faction's main building costs to raise to tiers 2 and 3, as the
/// Guide's rosters give it: (faction, "tier 2 text", "tier 3 text").
pub type TierPrices = Vec<(String, String, String)>;

type Rows = Vec<(String, String)>;

fn ticks(t: u32) -> String {
    secs(f64::from(t) / f64::from(TICKS_PER_SECOND))
}

fn minutes(m: u32) -> String {
    format!("{m} min")
}

/// Tiles in a fixed-point constant (the whole ones).
fn fx_tiles(v: Fx) -> String {
    tiles(v.floor_int())
}

/// Morale kept in tenths, as points: "1.5", "2".
fn morale_points(tenths: i16) -> String {
    num(f64::from(tenths) / f64::from(gc_sim::morale::SCALE))
}

/// Grub and Marrow as a price: "150 Grub", "500 Grub, 100 Marrow".
fn price((grub, marrow): (u32, u32)) -> String {
    price_text(grub, marrow)
}

/// A price at a hamlet: Marrow worth a lot of Grub, as a one-place figure.
fn grub_per_marrow(p: Fx) -> String {
    num(f64::from(p.raw()) / 65536.0)
}

fn entry(
    name: &str,
    kind: &str,
    tag: &str,
    summary: &str,
    facts: Rows,
    see_also: &str,
) -> GuideEntry {
    GuideEntry {
        name: name.to_string(),
        kind: kind.to_string(),
        tag: tag.to_string(),
        summary: summary.to_string(),
        facts,
        links: if see_also.is_empty() {
            Vec::new()
        } else {
            vec![("See also".to_string(), see_also.to_string())]
        },
        ..GuideEntry::default()
    }
}

/// Every Mechanics entry, the core rules first and then the world's.
/// `tiers` is each faction's main-building prices, from the rosters.
pub fn entries(tiers: &TierPrices) -> Vec<GuideEntry> {
    vec![
        tiers_entry(tiers),
        upkeep_entry(),
        fog_of_war_entry(),
        formations_entry(),
        charges_entry(),
        counters_entry(),
        morale_entry(),
        standards_entry(),
        research_entry(),
        prisoners_entry(),
        creeps_entry(),
        items_entry(),
        hamlets_entry(),
        market_entry(),
        mercenaries_entry(),
        companies_entry(),
        raiding_entry(),
        reputation_entry(),
        pleas_entry(),
        sites_entry(),
        titan_events_entry(),
        shrines_entry(),
        gut_fog_entry(),
        omens_entry(),
        rivers_entry(),
        siege_entry(),
        council_entry(),
        walls_entry(),
        post_game_entry(),
        restage_entry(),
        controls_entry(),
    ]
}

// ---- the core rules -------------------------------------------------------

fn walls_entry() -> GuideEntry {
    use gc_sim::breaches;
    let percent = |permille: u16| permille / 10;
    let mut f = Rows::new();
    fact(
        &mut f,
        "Cracked",
        format!(
            "At {}% hit points: a warning only",
            percent(breaches::CRACKED_PERMILLE)
        ),
    );
    fact(
        &mut f,
        "Parapet gone",
        format!(
            "At {}%: arrows do {}% to men on it, not {}%",
            percent(breaches::BARE_PERMILLE),
            breaches::BARE_COVER_PERCENT,
            gc_sim::manning::WALL_COVER_PERCENT
        ),
    );
    fact(
        &mut f,
        "Gap",
        format!(
            "At {}%: foot squeeze through; heavy cavalry, monsters and engines can't",
            percent(breaches::GAP_PERMILLE)
        ),
    );
    fact(
        &mut f,
        "Patching",
        format!(
            "A worker shuts a gap at {}%, at {}% pace under fire. Brood walls heal instead",
            percent(breaches::SHUT_PERMILLE),
            breaches::UNDER_FIRE_PERCENT
        ),
    );
    fact(
        &mut f,
        "Winching",
        format!(
            "{} s unfought on the wall by a gate opens it to all",
            gc_sim::manning::along::WINCH_SECONDS
        ),
    );
    fact(
        &mut f,
        "Stones",
        format!(
            "Every {} s, {} damage a man, on the enemies most of them stand over",
            gc_sim::drops::DROP_TICKS / gc_sim::TICKS_PER_SECOND,
            gc_sim::drops::DROP_HP
        ),
    );
    fact(
        &mut f,
        "Going along",
        "Foot on a wall go by themselves to where it is climbed. On Hold they stay put",
    );
    fact(
        &mut f,
        "Two ranks",
        "On level 3 walls and gatehouses: melee in front, shooters behind",
    );
    fact(
        &mut f,
        "Leave wall",
        "{Slot8}: all on it fall back to the next wall in, or the keep",
    );
    entry(
        "Holding a wall",
        "Rule, Conquest",
        "core",
        "Men on a wall drop stones on whoever is at its foot, and go along it to meet a climb. \
         Foot that climb your wall fight along it and can winch your gate open, so keep men on \
         it by every gate. A wall fails in steps. Plug a gap with spears on Hold, \
         archers behind a barricade. When a wall is lost, fall back: the gate shuts \
         behind the last man.",
        f,
        "Siege, Formations and frontage",
    )
}

fn tiers_entry(tiers: &TierPrices) -> GuideEntry {
    let mut f = Rows::new();
    for (faction, two, three) in tiers {
        fact(&mut f, faction, format!("Tier 2: {two}. Tier 3: {three}"));
    }
    fact(
        &mut f,
        "Heroes",
        format!(
            "One at a time at tier 1, up to {} at tier 3",
            gc_sim::heroes::MAX_HEROES
        ),
    );
    entry(
        "Tiers",
        "Rule, Conquest",
        "core",
        "Your main building grows in tiers. Each tier opens more buildings, troops, towers and walls, \
         and lets you keep another hero. Raising it costs Grub and Marrow and takes a while, so \
         start early if you want elite troops or monsters in the middle of a match.",
        f,
        "Upkeep and supply, Hero items",
    )
}

fn upkeep_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Supply cap",
        format!("Housing raises it, to at most {}", economy::SUPPLY_LIMIT),
    );
    let mut from = 0;
    for (up_to, keep) in economy::UPKEEP {
        fact(
            &mut f,
            "Grub kept",
            format!("{keep}% with {from} to {up_to} supply used"),
        );
        from = up_to + 1;
    }
    fact(
        &mut f,
        "Hired troops",
        "Mercenaries take supply like your own",
    );
    entry(
        "Upkeep and supply",
        "Rule, Conquest",
        "core",
        "Every regiment takes supply, and housing raises your cap. The more supply you have in use, \
         the smaller the share of each Grub load that reaches your bank. That is upkeep. It cuts \
         Grub only, never Marrow, and it shows in amber on the top bar once it bites.",
        f,
        "Tiers, Mercenaries",
    )
}

fn fog_of_war_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Sight",
        format!("{} edge to edge", fx_tiles(vision::SIGHT)),
    );
    fact(
        &mut f,
        "From above",
        format!("A War Kite sees {}", fx_tiles(tricks::HIGH_SIGHT)),
    );
    fact(
        &mut f,
        "Hills",
        format!(
            "Nobody sees over one, but hears within {}",
            fx_tiles(vision::EARSHOT)
        ),
    );
    fact(
        &mut f,
        "Thick woods",
        format!("No sight through {} tiles of trees", lines::WOOD_DEPTH),
    );
    fact(
        &mut f,
        "In a wood",
        format!(
            "Seen within {} standing, {} marching",
            fx_tiles(vision::WOOD_STILL),
            fx_tiles(vision::WOOD_MOVING)
        ),
    );
    fact(
        &mut f,
        "Tall grass",
        format!(
            "Seen within {} standing still",
            fx_tiles(vision::GRASS_STILL)
        ),
    );
    fact(
        &mut f,
        "At night",
        format!(
            "Seen in the open within {} standing, {} marching",
            fx_tiles(vision::DARK_STILL),
            fx_tiles(vision::DARK_MOVING)
        ),
    );
    fact(
        &mut f,
        "Torches",
        format!(
            "Never hidden, and light {} round them",
            fx_tiles(vision::TORCH_LIGHT)
        ),
    );
    fact(
        &mut f,
        "Scouts",
        format!("Spot the hidden from {}% as far", tricks::SCOUT_PERCENT),
    );
    fact(
        &mut f,
        "Stealthy",
        format!("Spotted from {}% as far", tricks::STEALTHY_PERCENT),
    );
    fact(
        &mut f,
        "Last seen",
        format!("The mark stays {}", ticks(crate::last_seen::KEPT)),
    );
    fact(
        &mut f,
        "Ambush",
        format!(
            "Costs the victim {} morale, and its blows deal {}% for {}",
            vision::AMBUSH_SHOCK,
            vision::OFF_GUARD_DAMAGE_PERCENT,
            ticks(u32::from(vision::OFF_GUARD_TICKS))
        ),
    );
    fact(
        &mut f,
        "Volleys",
        format!(
            "Loosing one shows the archers to everyone for {}",
            ticks(u32::from(vision::VOLLEY_REVEAL_TICKS))
        ),
    );
    fact(
        &mut f,
        "Tracks",
        "Marching leaves tracks: rest the mouse on one in sight".to_string(),
    );
    entry(
        "Fog of war",
        "Rule, Conquest",
        "core",
        "In Conquest you see only what your regiments and buildings see. Buildings stay as you \
         last saw them, even once fallen; a regiment out of sight leaves a ring where it was. \
         In every mode hills, woods, tall grass and the dark hide regiments, and springing out of \
         hiding or over a crest shakes the victim's nerve.",
        f,
        "Morale, Gut Fog, Shrines",
    )
}

fn formations_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Tight, shields",
        format!("+{} melee defence", gc_sim::TIGHT_DEFENCE),
    );
    fact(
        &mut f,
        "Column",
        format!(
            "Up to {} soldiers wide, marches at {}% pace, {} less melee defence",
            gc_sim::COLUMN_FILES,
            gc_sim::COLUMN_PACE_PERCENT,
            gc_sim::COLUMN_DEFENCE
        ),
    );
    fact(
        &mut f,
        "Wedge",
        format!(
            "{} ranks, {}% charge bonus, {} less melee defence",
            gc_sim::WEDGE_RANKS,
            gc_sim::WEDGE_CHARGE_PERCENT,
            gc_sim::WEDGE_DEFENCE
        ),
    );
    fact(&mut f, "Keys", "{Slot4} or {Slot8} cycles the formation");
    entry(
        "Formations and frontage",
        "Rule, battle",
        "core",
        "A regiment is a block of soldiers, and only the ones touching the enemy can strike. A wide \
         front kills faster; a deep one holds longer. Drag a line with the right button to set \
         where it stands, how wide and which way it faces. Each side of a block has room for only \
         so many strikers, so surrounding an enemy brings more blades to bear.",
        f,
        "Charges, Morale",
    )
}

fn charges_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Run-up",
        format!(
            "A regiment must march forward for {}",
            ticks(u32::from(combat::RUN_UP_TICKS))
        ),
    );
    fact(
        &mut f,
        "Lasts",
        format!(
            "The bonus fades over {}",
            ticks(u32::from(combat::CHARGE_TICKS))
        ),
    );
    fact(
        &mut f,
        "Downhill",
        format!("{}% of the bonus", terrain::CHARGE_DOWNHILL_PERCENT),
    );
    fact(
        &mut f,
        "Uphill",
        format!("{}% of the bonus", terrain::CHARGE_UPHILL_PERCENT),
    );
    fact(
        &mut f,
        "Wedge",
        format!("{}% of the bonus", gc_sim::WEDGE_CHARGE_PERCENT),
    );
    fact(
        &mut f,
        "Fall back",
        format!(
            "Pulls out {} in {}",
            fx_tiles(combat::FALL_BACK_TILES),
            ticks(u32::from(combat::FALL_BACK_TICKS))
        ),
    );
    entry(
        "Charges",
        "Rule, battle",
        "core",
        "A regiment that has been marching forward and then hits an enemy charges. The blow carries \
         its weight times its speed, so riders and monsters hit hardest and need room to run. The \
         bonus fades after the first clash, so fall back, re-form and go in again. Braced spears \
         stop a charge that comes at their front. Mud, woods and slopes uphill soften it.",
        f,
        "Formations and frontage, Morale",
    )
}

fn counters_entry() -> GuideEntry {
    let mut f = Rows::new();
    for kind in Kind::ALL {
        let beaten = kinds_where(|k| kind.beats(k));
        if !beaten.is_empty() {
            fact(&mut f, fight_kind_name(kind), format!("Beat {beaten}"));
        }
    }
    entry(
        "Who beats whom",
        "Rule, battle",
        "core",
        &format!(
            "Every fighting regiment has something it beats, and does {}% more damage to it, in \
             melee and with arrows. Its card in the Guide says what it is strong and weak against. \
             Artillery beats no troops: it is for walls and buildings. Heroes and workers count as \
             nothing here. A good position can still win the wrong match-up.",
            tricks::COUNTER_PERCENT - 100
        ),
        f,
        "Formations and frontage, Charges",
    )
}

fn morale_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Breaking point",
        format!(
            "Levies {}% of full strength, line troops {}%, elite (morale {}+) {}%",
            morale::LEVY_BREAK,
            morale::LINE_BREAK,
            morale::ELITE_MORALE,
            morale::ELITE_BREAK
        ),
    );
    fact(
        &mut f,
        "Rolled",
        format!(
            "Each regiment's is up to {} points either way; its general near lowers it by {}",
            morale::BREAK_SPREAD,
            morale::LED_BREAK
        ),
    );
    fact(
        &mut f,
        "Never above",
        format!("{}% of hit points", morale::BREAK_CAP),
    );
    fact(
        &mut f,
        "Wavering",
        format!(
            "Under {} morale and near its breaking point: deals {}% damage",
            morale::WAVER_BELOW,
            morale::WAVERING_DAMAGE_PERCENT
        ),
    );
    fact(
        &mut f,
        "Hits to nerve",
        format!(
            "A flank hit costs {} a second, outnumbered {} or {}",
            morale::FLANK_SHOCK,
            morale::OUTNUMBERED_2,
            morale::OUTNUMBERED_3
        ),
    );
    fact(
        &mut f,
        "Terror",
        format!(
            "Enemies who see a monster within {} lose {} a second and recover none; {} when it charges them",
            tiles(tricks::TERROR_TILES),
            morale_points(tricks::TERROR_DRAIN as i16),
            tricks::TERROR_SHOCK
        ),
    );
    fact(
        &mut f,
        "Rally",
        format!(
            "A router runs for home and rallies after {} with no enemy near, or {} by its general or hall",
            secs(morale::RALLY_SECONDS),
            secs(morale::RALLY_SECONDS_LED)
        ),
    );
    fact(
        &mut f,
        "Shattered",
        format!(
            "Routing again within {} ends the regiment's war",
            secs(morale::SHATTER_SECONDS)
        ),
    );
    entry(
        "Morale",
        "Rule, battle",
        "core",
        "Armies lose because they break, not because every soldier dies. A regiment's nerve drops \
         from casualties, blows in the flank or rear, being pinned and being outnumbered. Once it \
         is down to its breaking point it can waver, then rout, run from the field and shake its \
         friends. A hero near it steadies it. The selection panel says why it is shaken.",
        f,
        "Prisoners, Shrines, Charges",
    )
}

fn research_entry() -> GuideEntry {
    use crate::research_words::effect_words;
    use gc_sim::research::Effect;
    let mut f = Rows::new();
    fact(
        &mut f,
        "Where",
        "Forge (Ember Clans), Chrysalis Chamber (Brood), Harmonics Lab (Shard Choir), \
         Guildhall (Carrion Concord)",
    );
    for (label, effect) in [
        ("Weapons", Effect::Weapons),
        ("Armour", Effect::Armour),
        ("Nerve", Effect::Nerve),
    ] {
        fact(
            &mut f,
            label,
            format!("A level: {}", effect_words(effect, 1)),
        );
    }
    fact(
        &mut f,
        "Levels",
        format!(
            "{} in each line, taken in order; then at tier 3 one of two great works",
            gc_sim::research::MAX_LEVEL
        ),
    );
    fact(
        &mut f,
        "Calling off",
        format!(
            "Gives {}% back; a building that falls loses the study",
            gc_sim::structures::CANCEL_REFUND_PERCENT
        ),
    );
    entry(
        "Research",
        "Rule, Conquest",
        "core",
        "A finished study reaches every regiment you have, and every one you raise later, at once. \
         One study at a time in a building. A regiment that changes sides fights with what its new \
         side knows. Each study's price and time are on its building's page.",
        f,
        "Tiers, Morale",
    )
}

fn prisoners_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Surrender",
        format!(
            "A rout that has run {} and is caught with no fighting friend within {}",
            secs(prisoners::RUN_SECONDS),
            tiles(prisoners::ALONE_TILES)
        ),
    );
    fact(
        &mut f,
        "Stockade",
        format!(
            "A main building holds {} soldiers, an outpost hall {}",
            prisoners::MAIN_HOLDS,
            prisoners::OUTPOST_HOLDS
        ),
    );
    fact(
        &mut f,
        "Work",
        format!(
            "Each held soldier earns {} Grub a minute",
            prisoners::WORK_GRUB
        ),
    );
    fact(
        &mut f,
        "Recruit",
        format!("{}% of the ransom price", prisoners::RECRUIT_PERCENT),
    );
    entry(
        "Prisoners",
        "Rule, Conquest",
        "core",
        "A broken regiment that is run down gives itself up instead of dying. Its men are held at \
         your stockade and work for you. Their owner can ransom them back, you can recruit them \
         for less, or you can put them all to death, after which that owner's regiments never \
         surrender to you again. Lose the stockade and they walk free.",
        f,
        "Morale",
    )
}

fn standards_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Leaves one",
        format!(
            "A regiment of Veteran rank {} or more, not a hero, worker, engine or summoned one",
            standards::LEAST_RANK
        ),
    );
    fact(
        &mut f,
        "Take up",
        format!(
            "Stand within {}, out of a fight; one each",
            tiles(standards::REACH_TILES)
        ),
    );
    fact(
        &mut f,
        "Home",
        format!(
            "Within {} of a finished main or training building of the bearer's side",
            tiles(standards::HOME_TILES)
        ),
    );
    fact(
        &mut f,
        "Trophy",
        format!(
            "Breaking point {}% lower each, up to {}",
            standards::TROPHY_BREAK,
            standards::MOST_TROPHIES
        ),
    );
    fact(
        &mut f,
        "Rots",
        format!(
            "After {} on the ground in all",
            secs(u32::from(standards::LIES_SECONDS))
        ),
    );
    entry(
        "Fallen standards",
        "Rule, Conquest",
        "core",
        "A veteran regiment wiped out leaves its standard. Any regiment standing by can take it \
         up, and drops it if it breaks or dies. Bring your own side's home and the next regiment \
         of that kind trained by its owner starts with the fallen's rank. Bring an enemy's home \
         and it hangs as a trophy: your regiments hold out longer.",
        f,
        "Morale",
    )
}

// ---- the world ------------------------------------------------------------

fn creeps_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Wakes",
        format!(
            "A regiment within {} by day, {} at night",
            tiles(camps::AGGRO_TILES),
            tiles(camps::AGGRO_NIGHT_TILES)
        ),
    );
    fact(
        &mut f,
        "Chases",
        format!(
            "Up to {} from its post, then walks home",
            tiles(camps::LEASH_TILES)
        ),
    );
    fact(
        &mut f,
        "Heals at home",
        format!("{}% of its hit points a second", camps::HEAL_PERCENT),
    );
    fact(
        &mut f,
        "No building",
        format!("Within {} of an uncleared camp", tiles(camps::GUARD_TILES)),
    );
    fact(
        &mut f,
        "Size",
        format!("Up to {} regiments a camp", camps::MAX_CAMP_REGIMENTS),
    );
    entry(
        "Creep camps",
        "World, Conquest",
        "M4",
        "Titan-spawn sleep at camp sites on grown maps: Gutworms, Bile Toads, Marrow Golems and Rib \
         Harpies, and the Old Mouth on the largest maps. A camp wakes when you come near, chases to \
         its leash and goes home. Clearing it pays Grub, Marrow, hero experience and often an item, \
         and nearby hamlets thank you. Camps do not come back.",
        f,
        "Hero items, Reputation",
    )
}

fn items_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Slots",
        format!("{} a hero, kept when it falls", items::SLOTS),
    );
    fact(
        &mut f,
        "Pick up",
        format!(
            "A standing hero with a free slot within {}",
            tiles(items::PICKUP_TILES)
        ),
    );
    for tier in 1..=3u8 {
        let names: Vec<String> = items::ITEMS
            .iter()
            .filter(|i| i.tier == tier)
            .map(|i| {
                let mut gives = Vec::new();
                if i.hp > 0 {
                    gives.push(format!("+{} hp", i.hp));
                }
                if i.melee_percent > 0 {
                    gives.push(format!("+{}% melee", i.melee_percent));
                }
                if i.missile_percent > 0 {
                    gives.push(format!("+{}% missile", i.missile_percent));
                }
                if i.mend > 0 {
                    gives.push(format!("+{} hp/s", i.mend));
                }
                format!("{} ({})", i.name, gives.join(", "))
            })
            .collect();
        fact(
            &mut f,
            &format!("Tier {tier}"),
            format!(
                "{}. Costs {} at a shop",
                names.join("; "),
                price(hamlets::item_price(tier))
            ),
        );
    }
    entry(
        "Hero items",
        "World, Conquest",
        "M4",
        "A hero carries a few passive items that add hit points, damage or healing. Camps drop them \
         where they stood, in better tiers for bigger camps, and the nearest standing hero with a \
         free slot takes one, whoever it belongs to, so a prize can be raced for. Towns and the \
         Bazaar sell them too.",
        f,
        "Creep camps, The market",
    )
}

fn hamlets_entry() -> GuideEntry {
    let kinds = [
        ("Village", hamlets::HamletKind::Village),
        ("Town", hamlets::HamletKind::Town),
        ("Bazaar", hamlets::HamletKind::Bazaar),
    ];
    let mut f = Rows::new();
    for (name, kind) in kinds {
        let (grub, marrow) = kind.store();
        let (stalls, top) = kind.shop();
        let shop = if stalls == 0 {
            "no items".to_string()
        } else {
            format!("{stalls} items up to tier {top}")
        };
        fact(
            &mut f,
            name,
            format!(
                "Store {grub} Grub and {marrow} Marrow, hires {} at a time, {shop}",
                kind.pool()
            ),
        );
    }
    fact(
        &mut f,
        "Meet",
        format!(
            "A regiment within {} of a hamlet meets it",
            tiles(hamlets::MEET_TILES)
        ),
    );
    fact(
        &mut f,
        "Guard",
        format!(
            "The garrison fights foes within {}",
            tiles(hamlets::GUARD_TILES)
        ),
    );
    fact(
        &mut f,
        "Raised again",
        format!(
            "A garrison killed without a sack returns after {}",
            secs(hamlets::REFORM_SECS)
        ),
    );
    fact(
        &mut f,
        "Held",
        format!(
            "An enemy of yours within {} of the middle blocks your trade",
            tiles(hamlets::CLEAR_TILES)
        ),
    );
    fact(
        &mut f,
        "Talk",
        format!(
            "Click a villager with a regiment within {} for news, advice and what they need",
            tiles(hamlets::MEET_TILES)
        ),
    );
    entry(
        "Hamlets",
        "World, Conquest",
        "M4",
        "Grubfolk hamlets are places, not scenery: a garrison, a store and a mind about you. They \
         trade, hire out troops, sell rumours and items, and fight only those they are Hostile to. \
         Their people wave at friends, look strangers over and run from enemies. Ask one about \
         trouble, and they mark on the map what you could do for them.",
        f,
        "The market, Mercenaries, Reputation, What hamlets ask, Raiding and ruin",
    )
}

fn market_entry() -> GuideEntry {
    let kinds = [
        ("Village", hamlets::HamletKind::Village),
        ("Town", hamlets::HamletKind::Town),
        ("Bazaar", hamlets::HamletKind::Bazaar),
    ];
    let mut f = Rows::new();
    fact(
        &mut f,
        "Lot",
        format!("{} Grub for Marrow, or Marrow for Grub", hamlets::LOT_GRUB),
    );
    for (name, kind) in kinds {
        fact(
            &mut f,
            name,
            format!(
                "A Marrow costs {} Grub before anyone trades",
                grub_per_marrow(kind.base_price())
            ),
        );
    }
    fact(
        &mut f,
        "Each trade",
        format!(
            "Moves the price {}% against the trader",
            hamlets::PRICE_STEP_PERCENT
        ),
    );
    fact(
        &mut f,
        "Drifts back",
        format!("1% every {}", secs(hamlets::DRIFT_SECS)),
    );
    fact(
        &mut f,
        "Where",
        format!(
            "A worker or caravan within {} of the middle",
            tiles(hamlets::TRADE_TILES)
        ),
    );
    entry(
        "The market",
        "World, Conquest",
        "M4",
        "Swap Grub for Marrow or back at a hamlet, a lot at a time. Every trade moves that hamlet's \
         price against you, and it drifts back slowly. The price is one for everybody, so a rival \
         buying there makes it dearer for you. Selling pays less than buying costs. Wary hamlets \
         charge more and Friendly ones less.",
        f,
        "Hamlets, Reputation",
    )
}

fn mercenaries_entry() -> GuideEntry {
    let names = ["Militia", "Slingers", "Reeve", "Tamers"];
    let mut f = Rows::new();
    for (name, hire) in names.iter().zip(hamlets::Hire::ALL) {
        let rule = hire.rule();
        let upkeep = if rule.upkeep == (0, 0) {
            format!("paid once, stays {}", secs(hamlets::REEVE_SECS))
        } else {
            format!("then {} a minute", price(rule.upkeep))
        };
        fact(
            &mut f,
            name,
            format!("{}, {upkeep}, supply {}", price(rule.fee), rule.supply),
        );
    }
    fact(
        &mut f,
        "Upkeep",
        format!(
            "Falls due every {}; miss one and you are warned",
            secs(hamlets::UPKEEP_SECS)
        ),
    );
    fact(
        &mut f,
        "Pools",
        format!(
            "Each pool refills one hire every {}",
            secs(hamlets::POOL_REFILL_SECS)
        ),
    );
    fact(
        &mut f,
        "Need",
        format!(
            "A regiment of yours within {} of the hamlet",
            tiles(hamlets::TRADE_TILES)
        ),
    );
    entry(
        "Mercenaries",
        "World, Conquest",
        "M4",
        "A hamlet that is Neutral or better will hire you troops: Militia from any, Slingers and a \
         hero for a while from Towns, and Tamers with a tamed Golem from the Bazaar. You pay a fee, \
         then upkeep each minute. Stop paying and they leave. They take supply like your own \
         regiments, and a hamlet sells nothing while an enemy of yours holds it.",
        f,
        "Mercenary companies, Upkeep and supply",
    )
}

fn companies_entry() -> GuideEntry {
    let names = ["Free Company", "Tamers", "Ronin"];
    let looks = [
        "spears and slings",
        "a Marrow Golem and Toads",
        "swords and bows",
    ];
    let mut f = Rows::new();
    for ((name, look), kind) in names.iter().zip(looks).zip(companies::CompanyKind::ALL) {
        let rule = kind.rule();
        fact(
            &mut f,
            name,
            format!(
                "{look}. {}, then {} a minute, supply {}",
                price(rule.fee),
                price(rule.upkeep),
                rule.supply
            ),
        );
    }
    fact(
        &mut f,
        "On the map",
        format!("Up to {} a match", companies::MAX_COMPANIES),
    );
    fact(
        &mut f,
        "Term",
        format!(
            "{}, upkeep every {}",
            secs(companies::TERM_SECS),
            secs(companies::UPKEEP_SECS)
        ),
    );
    fact(
        &mut f,
        "Outbid",
        format!(
            "A rival offers {}% of the fee; it is taken if the company's trust plus honour is under {}",
            companies::OUTBID_PERCENT,
            companies::LOYAL_SUM
        ),
    );
    fact(
        &mut f,
        "Cheated",
        format!(
            "A cheated company's kin charge {}%",
            companies::CHEAT_PERCENT
        ),
    );
    fact(
        &mut f,
        "Wander",
        format!(
            "Moves to the next hamlet every {}",
            secs(companies::WANDER_SECS)
        ),
    );
    entry(
        "Mercenary companies",
        "World, Conquest",
        "M4",
        "Medium and large maps have free companies camped near hamlets, each with a captain and a \
         few regiments. Hire one by standing a regiment by it. While it serves, you command it. \
         Pay late and it loses trust; miss twice and it walks away, Hostile, and its kin hear. A \
         rival can outbid you, but a company never changes sides in the middle of a fight.",
        f,
        "Mercenaries, Reputation",
    )
}

fn raiding_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "To sack",
        format!(
            "Hold the green within {} for {} with no unbroken garrison",
            tiles(hamlets::SACK_TILES),
            secs(hamlets::SACK_SECS)
        ),
    );
    fact(
        &mut f,
        "Loot",
        format!(
            "Its store: {}, {}, {}",
            price(hamlets::HamletKind::Village.store()),
            price(hamlets::HamletKind::Town.store()),
            price(hamlets::HamletKind::Bazaar.store())
        ),
    );
    fact(
        &mut f,
        "Ruined",
        format!("Burns and stands ruined for {}", secs(hamlets::RUIN_SECS)),
    );
    fact(
        &mut f,
        "Rebuilt",
        format!(
            "Hostile to the raider, store filling over {}",
            secs(hamlets::REFILL_SECS)
        ),
    );
    fact(
        &mut f,
        "Cost",
        format!(
            "Liking {} for the raid, and {} to every other hamlet that hears",
            relations::rule(relations::Deed::Raided).liking,
            relations::rule(relations::Deed::KinAttacked).liking
        ),
    );
    entry(
        "Raiding and ruin",
        "World, Conquest",
        "M4",
        "You can sack a hamlet: beat its garrison, hold its green and take its store. It burns and \
         stands ruined, closed to trade and hire, then rebuilds Hostile to you with an empty \
         store, so raiding it again soon pays little. Other hamlets hear and turn Wary. A raid \
         can pay for an army, but it costs you every market nearby.",
        f,
        "Reputation, Hamlets",
    )
}

fn reputation_entry() -> GuideEntry {
    use relations::Deed;
    let deed = |d: Deed| {
        let r = relations::rule(d);
        format!("{:+} liking, trust {:+}", r.liking, r.trust)
    };
    let mut f = Rows::new();
    fact(
        &mut f,
        "Start",
        format!(
            "Every hamlet starts at liking {:+} and trust {}",
            relations::START_LIKING,
            relations::START_TRUST
        ),
    );
    fact(&mut f, "Traded", deed(Deed::Traded));
    fact(&mut f, "Cleared creeps", deed(Deed::Creeps));
    fact(&mut f, "Rescued", deed(Deed::Rescued));
    fact(&mut f, "Plea answered", deed(Deed::Answered));
    fact(&mut f, "Attacked", deed(Deed::Attacked));
    fact(&mut f, "Robbed", deed(Deed::Robbed));
    fact(&mut f, "Raided", deed(Deed::Raided));
    fact(&mut f, "Upkeep late", deed(Deed::PaidLate));
    fact(&mut f, "Broke a deal", deed(Deed::BrokeContract));
    fact(
        &mut f,
        "Fades",
        format!(
            "Half gone in {} for a trade, {} for a raid",
            secs(relations::rule(Deed::Traded).half_secs),
            secs(relations::rule(Deed::Raided).half_secs)
        ),
    );
    fact(
        &mut f,
        "Stance gap",
        format!("Liking must pass a line by {} to change it", relations::GAP),
    );
    entry(
        "Reputation",
        "World, Conquest",
        "M4",
        "Each hamlet keeps memories of what you did: trades, gifts, cleared creeps, attacks and \
         raids. Good deeds raise its liking and bad ones cut it, and old memories fade. Liking sets \
         its stance: Friendly trades cheaper, Neutral deals fairly, Wary charges more and Hostile \
         fights you. Word travels, so a raid in one place is felt in others.",
        f,
        "Hamlets, Raiding and ruin, Mercenary companies",
    )
}

fn pleas_entry() -> GuideEntry {
    use pleas::PleaKind;
    let mut f = Rows::new();
    let when = |k: PleaKind| {
        format!(
            "From {}, {} to do it",
            secs(k.from_secs()),
            secs(k.lasts_secs())
        )
    };
    fact(
        &mut f,
        "Seed grain",
        format!(
            "{}: clear the camp they name. Leave the grain and Militia come, their first {} paid; \
             keep it for {} Grub and they count it a robbery",
            when(PleaKind::SeedGrain),
            secs(pleas::FREE_SECS),
            pleas::GRAIN_GRUB
        ),
    );
    fact(
        &mut f,
        "Guard",
        format!(
            "{}: stand on the green for {} in all. Friendly prices for {}",
            when(PleaKind::Guard),
            secs(pleas::GUARD_SECS),
            secs(pleas::FAVOUR_SECS)
        ),
    );
    fact(
        &mut f,
        "Lean winter",
        format!("{}: a gift counts twice", when(PleaKind::LeanWinter)),
    );
    fact(
        &mut f,
        "Toll",
        format!(
            "{}: be there with no fighter of that rival within {}. They show you the rival's base",
            when(PleaKind::Toll),
            tiles(pleas::TOLL_TILES)
        ),
    );
    fact(
        &mut f,
        "Last asked",
        format!("Before {}, one plea at a time", secs(pleas::LAST_SECS)),
    );
    entry(
        "What hamlets ask",
        "World, Conquest",
        "M4",
        "A hamlet that has met you and is not Wary of you may ask for help: to clear a camp that \
         took its grain, guard its green, feed it, or drive off a rival. Two yellow rings mark the \
         place. Help and it thanks you and likes you more; ignore it and nothing is lost.",
        f,
        "Hamlets, Reputation, Creep camps",
    )
}

fn sites_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Waystation",
        format!(
            "A regiment within {} takes the cache: {}",
            tiles(sites::TAKE_TILES),
            price(sites::CACHE)
        ),
    );
    fact(
        &mut f,
        "Lost caravan",
        format!(
            "Clear its creeps to rescue it for {} Grub, or rob it for {}; it leaves after {}",
            sites::RESCUE_GRUB,
            price(sites::ROB),
            secs(sites::CARAVAN_SECS)
        ),
    );
    fact(
        &mut f,
        "Titan scar",
        format!(
            "The first regiment within {} claims it: that side sees round it all match",
            tiles(sites::TAKE_TILES)
        ),
    );
    fact(
        &mut f,
        "Hermit",
        format!(
            "{} Grub buys the place of the next Tremor, shown {} before its beacon",
            sites::HERMIT_GRUB,
            secs(titan::FORETELL_SECS)
        ),
    );
    fact(&mut f, "Relic barrow", "A strong camp guards a tier 3 item");
    fact(
        &mut f,
        "Most",
        format!("{} sites on a map", sites::MAX_SITES),
    );
    entry(
        "Frontier sites",
        "World, Conquest",
        "M4",
        "Grown maps scatter frontier sites between the starts: a ruined waystation, a lost caravan, a \
         Titan scar, a relic barrow, a hermit's hollow and a company's camp. Each pays off for the \
         side that gets there first. The first time you see one, the minimap pings and the news \
         says so.",
        f,
        "Creep camps, Titan Events",
    )
}

fn titan_events_entry() -> GuideEntry {
    let [t1, t2, t3] = titan::TREMOR_MINUTES;
    let (b_lo, b_hi) = titan::BLOOM_EVERY_MINUTES;
    let mut f = Rows::new();
    fact(
        &mut f,
        "Tremors",
        format!("At minutes {t1}, {t2} and {t3} on Standard tempo"),
    );
    fact(
        &mut f,
        "Beacon",
        format!(
            "Marks the site {} before the ground opens; idle regiments on it are moved off {} early",
            secs(titan::BEACON_SECS),
            secs(titan::CLEAR_SECS)
        ),
    );
    fact(
        &mut f,
        "Bloodseep",
        format!(
            "A Grub seep holding {}, gathered at {}% speed, on ground unbuildable all match",
            titan::BLOODSEEP_GRUB,
            titan::BLOODSEEP_PERCENT
        ),
    );
    fact(
        &mut f,
        "Marrow Bloom",
        format!(
            "From minute {}, a vein refills every {b_lo} to {b_hi} minutes",
            titan::BLOOM_FROM_MINUTES
        ),
    );
    fact(
        &mut f,
        "Heartbeat",
        format!(
            "Every {} for {}: regiments within {} of the Heart heal {} hp a soldier a second and gain {} morale a second",
            minutes(titan::HEARTBEAT_MINUTES),
            secs(titan::HEARTBEAT_SECS),
            tiles(titan::HEARTBEAT_TILES),
            titan::HEARTBEAT_HP,
            morale_points(titan::HEARTBEAT_MORALE)
        ),
    );
    let [(first, two), (last, one)] = gc_sim::HEART_WAKES;
    let mins = |t: u32| t / gc_sim::TICKS_PER_SECOND / 60;
    fact(
        &mut f,
        "Waking",
        format!(
            "From minute {} holding the Heart for {} wins, from minute {} for {}; whoever is \
             holding it then has no longer left than before. From then on everyone sees who \
             stands at the Heart while it beats",
            mins(first),
            minutes(mins(two)),
            mins(last),
            minutes(mins(one))
        ),
    );
    fact(&mut f, "Tempo", "Faster tempos bring every time forward");
    entry(
        "Titan Events",
        "World, Conquest",
        "M4",
        &format!(
            "The Titan stirs. Tremors open Bloodseeps, rich seeps far from every start, so they \
             are always contested. A Marrow Bloom refills a creep-guarded vein. Every {} the \
             Titan's Heart beats and heals everyone near it, creeps too. Late on the Titan \
             wakes, and a shorter hold on its Heart wins. A lobby switch turns it all off.",
            minutes(titan::HEARTBEAT_MINUTES)
        ),
        f,
        "Frontier sites, Shrines, Gut Fog",
    )
}

fn shrines_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Take",
        format!(
            "Stand within {} for {}; an enemy regiment that near contests it",
            tiles(shrines::CAPTURE_TILES),
            secs(u32::from(shrines::CAPTURE_SECS))
        ),
    );
    fact(
        &mut f,
        "Aura",
        format!(
            "Your regiments within {} gain {} morale a second more",
            tiles(shrines::AURA_TILES),
            morale_points(shrines::AURA_MORALE)
        ),
    );
    fact(
        &mut f,
        "Sight",
        "A held Shrine is seen round, like a watch post",
    );
    fact(
        &mut f,
        "Most",
        format!("{} Shrines on a map", shrines::MAX_SHRINES),
    );
    entry(
        "Shrines",
        "World, Conquest",
        "M4",
        "Standing stones that any regiment, workers too, can take by standing at them. One regiment \
         is as good as ten. A held Shrine shows the land round it, steadies your regiments nearby \
         and pays the Clans Honor as an Ancestor Shrine does. Rivals can retake it the same way. \
         On Hollow Lung four of them stand on the rim of the great bowl.",
        f,
        "Morale, Fog of war",
    )
}

fn gut_fog_entry() -> GuideEntry {
    let (lo, hi) = gut_fog::DRIFT_SECS;
    let mut f = Rows::new();
    fact(&mut f, "Light", format!("{} banks", gut_fog::LIGHT_BANKS));
    fact(&mut f, "Heavy", format!("{} banks", gut_fog::HEAVY_BANKS));
    fact(
        &mut f,
        "Reach",
        format!(
            "Each bank spreads {} from its middle",
            tiles(gut_fog::BANK_TILES)
        ),
    );
    fact(
        &mut f,
        "Drifts",
        format!("To a new place every {lo} to {hi} s, over low ground"),
    );
    fact(&mut f, "Sight", "Half as far into, out of or within a bank");
    entry(
        "Gut Fog",
        "World, lobby setting",
        "M4",
        "A lobby setting, Off, Light or Heavy. Banks of fog drift over the low ground and cut sight \
         in half for anyone in, looking into or looking out of one. It only matters where fog of \
         war or cover is on, and it never slows anyone down. Ambushes get stronger, so watch the \
         valleys.",
        f,
        "Fog of war, Titan Events",
    )
}

fn omens_entry() -> GuideEntry {
    let mut f = Rows::new();
    for omen in Omen::ALL {
        fact(&mut f, omen.name(), omen.tells());
    }
    entry(
        "Omens",
        "World, lobby setting",
        "M4",
        "A lobby setting for Conquest, None unless the host changes it. An Omen makes one thing \
         different for the whole match, the same for everyone. The host picks one, or By lot, \
         which draws one that suits the map. The loading screen says which it is and what it \
         does, and so does the news as the match begins.",
        f,
        "Titan Events, Gut Fog",
    )
}

fn rivers_entry() -> GuideEntry {
    use gc_sim::rivers::dams;
    let mut f = Rows::new();
    fact(
        &mut f,
        "Fords",
        "Wading is slow and stops charges; in flood they shut, to siege engines first",
    );
    fact(
        &mut f,
        "Floods",
        "Every river floods, with a ford or without",
    );
    fact(
        &mut f,
        "Flash floods",
        "A storm can send a front down a river; each ford shuts as it arrives, and troops in it are swept downstream",
    );
    fact(
        &mut f,
        "Bridges",
        "Drawn bank to bank, 3 to 5 tiles wide; troops cross on the deck",
    );
    fact(
        &mut f,
        "Dams",
        format!(
            "Tier 2, straight across a ford's stretch, {} or {} tiles deep; {} a player, {} a map",
            dams::DAM_WIDTHS[0],
            dams::DAM_WIDTHS[1],
            dams::DAMS_EACH,
            dams::MAX_DAMS
        ),
    );
    fact(
        &mut f,
        "Reservoir",
        format!(
            "Fills in about {} once every tile over the water is up, and drowns the fords above",
            secs(dams::FILL_SECONDS as f64)
        ),
    );
    fact(
        &mut f,
        "Spillway",
        format!(
            "O or the dam card: a flood down the river at three quarters of the level, draining over {}, then {} to wait",
            secs(dams::SPILL_SECONDS as f64),
            secs(f64::from(dams::COOLDOWN_SECONDS))
        ),
    );
    fact(
        &mut f,
        "Below a dam",
        "The river runs low, and deep crossings near the dam become fords",
    );
    fact(
        &mut f,
        "Mending",
        "Send a worker to a standing tile of a broken dam: the gap is paid for and built again",
    );
    fact(
        &mut f,
        "Burst",
        "Break a tile of a holding dam and the whole reservoir comes down at once",
    );
    fact(
        &mut f,
        "Hard winter",
        "The deep rivers freeze: foot and light horse cross anywhere; heavy horse, monsters and engines break the ice",
    );
    fact(
        &mut f,
        "Against floods",
        "A line from high ground to high ground keeps the land behind it dry: an earth bank to half a tile deep, a stone wall or gate to a full tile",
    );
    fact(
        &mut f,
        "Channels",
        "Fill from a river or lake and bar the way; strike a tile to fill it in, dam upstream to drain it, or cross when it freezes",
    );
    entry(
        "Rivers, floods and dams",
        "World, Conquest",
        "M4",
        "Rain swells rivers and shuts the fords, and storms send floods down that sweep away \
         anyone wading. A dam across a river holds a reservoir that drowns the fords above it, a \
         moat with a walkway. Open its spillway to flood the fords below, or break an enemy's \
         dam to let it all go at once.",
        f,
        "Gut Fog, Fog of war",
    )
}

fn siege_entry() -> GuideEntry {
    use gc_ui::lobby::thousands;
    let mut f = Rows::new();
    fact(
        &mut f,
        "War chest",
        format!(
            "{} Grub and {} Marrow a minute, {}% for the attackers; no gathering",
            thousands(siege::CHEST_GRUB_PER_MIN),
            thousands(siege::CHEST_MARROW_PER_MIN),
            siege::ATTACKER_PERCENT
        ),
    );
    fact(
        &mut f,
        "Stores",
        format!(
            "The defenders' pay and supply cap fall evenly to {}% over the clock the match starts with",
            siege::STORES_LEAST_PERCENT
        ),
    );
    fact(
        &mut f,
        "Take",
        format!(
            "Stand within {} for {}",
            tiles(siege::TAKE_TILES),
            secs(u32::from(siege::TAKE_SECS))
        ),
    );
    fact(
        &mut f,
        "Each holding",
        format!(
            "+{} supply (from {} up to {}), {} Grub and {} Marrow a minute",
            siege::SUPPLY_PER_HOLDING,
            siege::SUPPLY_BASE,
            siege::SUPPLY_MAX,
            siege::HOLDING_GRUB_PER_MIN,
            siege::HOLDING_MARROW_PER_MIN
        ),
    );
    fact(
        &mut f,
        "Attack supply",
        format!(
            "{}% of that ({} up to {}, +{} a holding; more where a story map says so)",
            siege::ATTACKER_PERCENT,
            siege::SUPPLY_BASE * siege::ATTACKER_PERCENT / 100,
            siege::SUPPLY_MAX * siege::ATTACKER_PERCENT / 100,
            siege::SUPPLY_PER_HOLDING * siege::ATTACKER_PERCENT / 100
        ),
    );
    fact(
        &mut f,
        "The keep",
        format!(
            "Hold the last objective for {} to win",
            secs(siege::KEEP_HOLD_SECS)
        ),
    );
    fact(
        &mut f,
        "Clock",
        format!(
            "Defenders win when it runs out; the first take of some holdings adds {}",
            secs(siege::ADD_SECS)
        ),
    );
    fact(
        &mut f,
        "Extra time",
        format!(
            "Attackers in the keep as it runs out fight on, {} at most, until they hold it or are out",
            secs(siege::EXTRA_SECS)
        ),
    );
    fact(
        &mut f,
        "Acts",
        format!(
            "Once the attackers hold half an act's ground and the defenders none, it falls: \
             it can't be retaken. The defenders rally, and none of them rout for {}",
            secs(siege::FALL_BACK_SECS)
        ),
    );
    fact(
        &mut f,
        "Towers",
        format!("At most {} a player", siege::TOWER_CAP),
    );
    fact(
        &mut f,
        "Beacon",
        format!(
            "A defender lights a beacon they hold, once; relief comes {} later",
            secs(siege::BEACON_DELAY_SECS)
        ),
    );
    fact(
        &mut f,
        "Hidden way",
        format!(
            "Shut to the attackers until they hold its hut for {}",
            secs(siege::HUT_HOLD_SECS)
        ),
    );
    fact(
        &mut f,
        "Dam holding",
        "Whoever holds it works the dam's spillway, not the builder",
    );
    fact(
        &mut f,
        "Maps",
        format!(
            "Any Conquest map (a fortress is laid on it), or a story map: {}",
            gc_ui::lobby::SIEGE_STORY_MAPS.join(", ")
        ),
    );
    {
        use crate::fortress::clock_secs;
        use gc_ui::lobby::SiegeFortress::{Castle, Citadel, Outpost};
        fact(
            &mut f,
            "Fortress",
            format!(
                "On a Conquest map: Outpost, one wall ({}); Castle, a bailey round a walled keep ({}); Citadel, a town wall too ({})",
                secs(clock_secs(Outpost)),
                secs(clock_secs(Castle)),
                secs(clock_secs(Citadel))
            ),
        );
    }
    fact(
        &mut f,
        "Both sides",
        "Play it twice with the sides swapped; the faster attack on the keep wins",
    );
    fact(
        &mut f,
        "Siege kit",
        "Attackers' main buildings train a ram, a siege tower and a wall-breaker; engines hit only buildings",
    );
    fact(
        &mut f,
        "Siege blows",
        format!(
            "Spread {}% to the wall tile each side; a felled piece leaves rubble {} round it",
            siege_kit::SPREAD_PERCENT,
            tiles(siege_kit::BREACH_RUBBLE_TILES)
        ),
    );
    fact(
        &mut f,
        "Siege weapons",
        format!(
            "Arrows do {}% to them and soldiers' blades {}%, and they never rout; bolts, blasts, monsters, heroes and fire do full damage",
            gc_sim::tricks::ENGINE_ARROW_PERCENT,
            gc_sim::tricks::ENGINE_BLADE_PERCENT
        ),
    );
    fact(
        &mut f,
        "Siege tower",
        format!(
            "Docks in {} over {} of clear ground; {} foot regiments go over, {} abreast",
            secs(f64::from(siege_kit::DOCK_TICKS) / f64::from(TICKS_PER_SECOND)),
            tiles(siege_kit::DOCK_CLEAR_TILES),
            siege_kit::TOWER_REGIMENTS,
            siege_kit::TOWER_FRONT
        ),
    );
    fact(
        &mut f,
        "Wall-breaker",
        format!(
            "Shoots buildings from afar, never nearer than {}",
            tiles(siege_kit::BREAKER_MIN_TILES)
        ),
    );
    fact(
        &mut f,
        "Braced gate",
        format!(
            "Foot within {} of a shut gate: it takes {}% of each blow",
            tiles(siege_kit::BRACE_TILES),
            siege_kit::BRACED_PERCENT
        ),
    );
    fact(
        &mut f,
        "Siege ramp",
        format!(
            "Attackers draw it from a ramp site's foot to its top: {} wide, built from the foot up; \
             a finished tile opens the slope to anyone, a fallen one drops those on it to the foot",
            tiles(u32::from(gc_sim::ramps::RAMP_WIDTH))
        ),
    );
    entry(
        "Siege",
        "Mode, Conquest",
        "M5",
        "The attackers (team 1) face the defenders (every other team), both paid from a war chest \
         instead of gathering. Take holdings for supply and pay, then hold the keep before the clock \
         runs out. Attackers build rams, siege towers and wall-breakers at their main building, and \
         siege ramps up the cliffs at a map's ramp sites.",
        f,
        "Upkeep and supply",
    )
}

/// The war council of a Siege: a row for each side's four moves.
fn council_entry() -> GuideEntry {
    use crate::council_ui::{moves, name, tip};
    use gc_ui::lobby::thousands;
    let mut f = Rows::new();
    for m in [true, false].into_iter().flat_map(moves) {
        let (grub, marrow) = m.cost();
        fact(
            &mut f,
            name(m),
            format!(
                "{} Grub, {marrow} Marrow, again after {}. {}",
                thousands(grub),
                secs(m.cooldown_secs()),
                tip(m)
            ),
        );
    }
    fact(
        &mut f,
        "Reach",
        format!(
            "A move you aim lands within {} of your side's regiments or holdings",
            tiles(gc_sim::council::AIM_TILES)
        ),
    );
    entry(
        "War council",
        "Siege",
        "M5",
        "The great moves of a Siege, bought from the war chest with the buttons under the Siege \
         panel. The first four are the attackers', the rest the defenders'. Both sides are told \
         of every call and see its ring on the ground.",
        f,
        "Siege",
    )
}

fn post_game_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "War scroll",
        "Unrolls two seconds after the match is decided, and at the end of a replay",
    );
    fact(
        &mut f,
        "Report",
        "From the scroll's Match report button, or any time with {Report}",
    );
    fact(
        &mut f,
        "Graphs",
        format!(
            "Income, Army value and Supply, sampled every {}",
            secs(gc_match::chronicle::SAMPLE_SECS)
        ),
    );
    fact(
        &mut f,
        "Battles",
        format!(
            "Up to {} biggest, deaths within {} of each other, ended by {} of quiet; under {} soldiers lost is dropped",
            gc_ui::post_game::MAX_BATTLES,
            tiles(gc_match::chronicle::JOIN_TILES as i32),
            secs(gc_match::chronicle::QUIET_SECS),
            gc_match::chronicle::MIN_LOST
        ),
    );
    fact(
        &mut f,
        "Watch",
        format!(
            "Opens the replay {} before the battle's first death",
            secs(gc_match::chronicle::LEAD_IN_SECS)
        ),
    );
    entry(
        "Post-game report",
        "Screen",
        "M4",
        "When a match ends a war scroll unrolls and tells its story, its battles painted from the \
         match itself. Save picture keeps it as a picture on this computer. Match report shows who \
         won, graphs of income, army value and supply, the biggest battles and the deadliest \
         regiment. Watch jumps to a battle in the replay. J opens or closes the report any time.",
        f,
        "Restage",
    )
}

fn restage_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Copies",
        format!(
            "Every player regiment that fought the battle or stood within {} of it, as it stood: soldiers, frontage, rank, hero level and items",
            tiles(gc_match::restage::STANDING_BY_TILES as i32)
        ),
    );
    fact(
        &mut f,
        "Left out",
        "Workers, creeps, hamlet garrisons, buildings and the economy",
    );
    fact(&mut f, "Where", "Conquest matches only, on this machine");
    entry(
        "Restage",
        "Screen",
        "M4",
        "Restage this battle sets the fight up again on the same map with only the armies that \
         fought it, so you can try another plan. You take your own side if you fought there; \
         computer players take the rest. It is recorded like any battle.",
        f,
        "Post-game report, Morale",
    )
}

fn controls_entry() -> GuideEntry {
    let mut f = Rows::new();
    fact(
        &mut f,
        "Whole type",
        "Double-click or Ctrl+click a regiment or building: all of that type on screen. Shift adds",
    );
    fact(
        &mut f,
        "Army",
        "A box with fighters leaves workers out. {WholeArmy} or All takes every fighting regiment",
    );
    fact(
        &mut f,
        "Tab",
        "Steps through the types selected (Shift back). The grid, Z, C and abilities are theirs; other orders go to all",
    );
    fact(
        &mut f,
        "Buildings",
        "Several of one type train in the shortest queue and share a rally point",
    );
    fact(
        &mut f,
        "Groups",
        "Ctrl+number saves, the number recalls, twice goes there. Ctrl+Alt+number moves into it",
    );
    fact(
        &mut f,
        "Views",
        "Ctrl+Shift+F2 to F5 saves a view, Shift+F2 to F5 returns. The wheel zooms on the pointer",
    );
    fact(
        &mut f,
        "Buttons",
        "Madder on a price is what you're short of; T2 is the tier needed; the tip says why",
    );
    fact(
        &mut f,
        "Plates",
        "Over regiments in fights and when selected. Alt shows all; Settings, Interface sets when",
    );
    fact(
        &mut f,
        "Minimap",
        "Click to look, right-click to order (Shift queues), Alt+click to ping. {BigMap} opens a large one",
    );
    entry(
        "Controls",
        "Screen",
        "Keys",
        "The quick ways to pick and order an army. Filled control groups stand on tabs above the minimap, \
         with their health, a red edge while they fight and a lock on a standing army. Press {Scroll} for \
         every key; Settings, Controls changes them.",
        f,
        "Formations and frontage, Restage",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide_data::MAX_SUMMARY;

    fn tiers() -> TierPrices {
        vec![(
            "Clans".into(),
            "300 Grub, 100 Marrow".into(),
            "600 Grub, 250 Marrow".into(),
        )]
    }

    /// Names the Codex must cover: every M4 system and the older rules the
    /// Guide did not explain.
    const WANTED: [&str; 31] = [
        "Tiers",
        "Upkeep and supply",
        "Fog of war",
        "Formations and frontage",
        "Charges",
        "Who beats whom",
        "Morale",
        "Fallen standards",
        "Research",
        "Prisoners",
        "Creep camps",
        "Hero items",
        "Hamlets",
        "The market",
        "Mercenaries",
        "Mercenary companies",
        "Raiding and ruin",
        "Reputation",
        "What hamlets ask",
        "Frontier sites",
        "Titan Events",
        "Shrines",
        "Gut Fog",
        "Omens",
        "Rivers, floods and dams",
        "Siege",
        "War council",
        "Holding a wall",
        "Post-game report",
        "Restage",
        "Controls",
    ];

    #[test]
    fn every_system_has_an_entry_once() {
        let e = entries(&tiers());
        let names: Vec<&str> = e.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, WANTED, "the Mechanics list changed");
    }

    #[test]
    fn no_entry_is_empty_and_all_fit_the_card() {
        for e in entries(&tiers()) {
            let who = &e.name;
            assert!(!e.kind.is_empty() && !e.tag.is_empty(), "{who}: bare");
            assert!(
                e.summary.len() > 100 && e.summary.len() <= MAX_SUMMARY,
                "{who}: summary is {} characters, wants 100 to {MAX_SUMMARY}",
                e.summary.len()
            );
            assert!(e.facts.len() >= 2, "{who}: too few numbers");
            assert!(!e.links.is_empty(), "{who}: no See also row");
            assert!(e.upgrades.is_empty(), "{who}: a rule has no upgrades");
            let rows = e.facts.iter().chain(&e.links);
            for (label, value) in rows {
                assert!(
                    !label.is_empty() && label.len() <= MAX_LABEL,
                    "{who}: label {label:?} is empty or over {MAX_LABEL}"
                );
                assert!(!value.trim().is_empty(), "{who}: {label} is empty");
            }
            let text = [&e.name, &e.kind, &e.tag, &e.summary]
                .into_iter()
                .cloned()
                .chain(
                    e.facts
                        .iter()
                        .chain(&e.links)
                        .flat_map(|(a, b)| [a.clone(), b.clone()]),
                );
            for s in text {
                assert!(
                    s.chars().all(|c| (' '..='~').contains(&c)),
                    "{who}: {s:?} has characters the font cannot draw"
                );
                assert!(!s.contains("  "), "{who}: stray spaces in {s:?}");
            }
        }
    }

    #[test]
    fn see_also_names_real_entries() {
        let e = entries(&tiers());
        for entry in &e {
            for (_, list) in &entry.links {
                for name in list.split(", ") {
                    assert!(
                        e.iter().any(|x| x.name == name),
                        "{}: See also names {name:?}, which is no entry",
                        entry.name
                    );
                }
            }
        }
    }

    #[test]
    fn numbers_are_the_simulations() {
        let e = entries(&tiers());
        let find = |name: &str| e.iter().find(|x| x.name == name).unwrap();
        let has = |name: &str, label: &str, needle: &str| {
            let (_, v) = find(name)
                .facts
                .iter()
                .find(|(l, _)| l == label)
                .unwrap_or_else(|| panic!("{name} has no {label} row"));
            assert!(v.contains(needle), "{name}/{label}: {v:?} lacks {needle:?}");
        };
        has("Creep camps", "Wakes", &camps::AGGRO_TILES.to_string());
        has("Creep camps", "Chases", &camps::LEASH_TILES.to_string());
        has("Hero items", "Slots", &items::SLOTS.to_string());
        has("Shrines", "Take", &shrines::CAPTURE_SECS.to_string());
        has(
            "Siege",
            "Beacon",
            &(siege::BEACON_DELAY_SECS / 60).to_string(),
        );
        has("Siege", "Hidden way", &siege::HUT_HOLD_SECS.to_string());
        has(
            "Fallen standards",
            "Take up",
            &standards::REACH_TILES.to_string(),
        );
        has(
            "Fallen standards",
            "Home",
            &standards::HOME_TILES.to_string(),
        );
        has("Siege", "Acts", &siege::FALL_BACK_SECS.to_string());
        has("War council", "Dig a mine", "2,500 Grub");
        has("Morale", "Breaking point", &morale::LINE_BREAK.to_string());
        has("Prisoners", "Stockade", &prisoners::MAIN_HOLDS.to_string());
        has(
            "Fog of war",
            "Sight",
            &vision::SIGHT.floor_int().to_string(),
        );
        has("Mercenaries", "Militia", "55 Grub");
        has("Mercenary companies", "Free Company", "230 Grub");
        has("Gut Fog", "Heavy", &gut_fog::HEAVY_BANKS.to_string());
        has("Raiding and ruin", "Ruined", "5 min");
        has("The market", "Village", "4 Grub");
        has("The market", "Town", "3.6 Grub");
        has("The market", "Bazaar", "3.2 Grub");
        has("Upkeep and supply", "Supply cap", "150");
    }

    #[test]
    fn upkeep_rows_follow_the_table() {
        let e = upkeep_entry();
        let rows: Vec<&str> = e
            .facts
            .iter()
            .filter(|(l, _)| l == "Grub kept")
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(rows.len(), economy::UPKEEP.len());
        assert_eq!(rows[0], "100% with 0 to 60 supply used");
        assert_eq!(rows[2], "55% with 101 to 150 supply used");
    }

    #[test]
    fn the_titan_summary_gives_the_heartbeat_the_sim_has() {
        let e = entries(&tiers());
        let titan = e.iter().find(|e| e.name == "Titan Events").unwrap();
        let every = format!("Every {} the", minutes(titan::HEARTBEAT_MINUTES));
        assert!(titan.summary.contains(&every), "{}", titan.summary);
    }

    #[test]
    fn helpers_format_plainly() {
        assert_eq!(secs(20), "20 s");
        assert_eq!(secs(300), "5 min");
        assert_eq!(secs(90), "90 s");
        assert_eq!(ticks(60), "3 s");
        // Not a whole number of seconds: no rounding down.
        assert_eq!(ticks(TICKS_PER_SECOND / 2 * 3), "1.5 s");
        assert_eq!(price((150, 0)), "150 Grub");
        assert_eq!(price((500, 100)), "500 Grub, 100 Marrow");
        assert_eq!(grub_per_marrow(Fx::from_int(4)), "4");
        assert_eq!(grub_per_marrow(Fx::from_ratio(18, 5)), "3.6");
    }
}
