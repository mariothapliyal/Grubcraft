//! What a unit type is: its mass, its numbers, and the formations it can
//! stand in.

use gc_fixed::Fx;

use crate::formation::MAX_MODELS;
use crate::{StateHasher, TICKS_PER_SECOND, formation, tricks};

/// Index of a regiment type in the match's unit table.
pub type UnitId = u16;

/// How heavy a regiment's soldiers are when two lines crush together
/// (docs/05-combat.md): swarms are light, cavalry and monsters heavy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Mass {
    Light = 0,
    #[default]
    Medium = 1,
    Heavy = 2,
}

impl Mass {
    pub const ALL: [Mass; 3] = [Mass::Light, Mass::Medium, Mass::Heavy];

    pub fn from_u8(v: u8) -> Option<Mass> {
        Mass::ALL.get(v as usize).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Mass::Light => "light",
            Mass::Medium => "medium",
            Mass::Heavy => "heavy",
        }
    }

    /// How much a blow weighs when lines push (docs/05-combat.md, "Lines
    /// that push"): monsters and cavalry shove hardest, swarms least.
    pub fn heft(self) -> u64 {
        match self {
            Mass::Light => 1,
            Mass::Medium => 2,
            Mass::Heavy => 4,
        }
    }
}

/// How closely a regiment's soldiers stand (docs/05-combat.md, "Weapon
/// room"). The order changes the block's size, and with it how many arrows
/// find a mark, and how well each kind of weapon fights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Formation {
    /// The unit's own spacing. Nothing changes.
    #[default]
    Line = 0,
    /// Closer ranks: +[`TIGHT_DEFENCE`] melee defence, but a denser target
    /// for arrows, and swinging weapons are cramped.
    Tight = 1,
    /// Spread out: fewer arrows hit, but gaps cost [`LOOSE_DEFENCE`] melee
    /// defence (not for swinging weapons, which want the room), and spears
    /// and shields lose their mutual support.
    Loose = 2,
    /// Shields locked (shielded regiments only): as Tight from the front,
    /// where arrows mostly glance off too, but no help on the flanks; it
    /// marches at half pace and can't charge.
    ShieldWall = 3,
    /// A marching column, at most [`COLUMN_FILES`] wide: it marches
    /// [`COLUMN_PACE_PERCENT`] of its pace and fits gates and bridges
    /// without narrowing, but can't charge and, strung out, loses
    /// [`COLUMN_DEFENCE`] melee defence.
    Column = 4,
    /// Cavalry's wedge ([`UnitStats::can_wedge`]), [`WEDGE_RANKS`] deep: a
    /// narrow point whose charge carries [`WEDGE_CHARGE_PERCENT`] of its
    /// bonus and ploughs in as much harder, but which loses
    /// [`WEDGE_DEFENCE`] melee defence in a standing fight.
    Wedge = 5,
}

/// Widest a column stands, in soldiers.
pub const COLUMN_FILES: u16 = 4;

/// Marching pace of a column, percent of the regiment's pace.
pub const COLUMN_PACE_PERCENT: i64 = 125;

/// Melee defence a regiment caught in column loses.
pub const COLUMN_DEFENCE: i32 = 10;

/// Ranks of a wedge: its frontage is its riders shared among them.
pub const WEDGE_RANKS: u16 = 3;

/// Charge bonus, and weight ploughing in, of a wedge, percent.
pub const WEDGE_CHARGE_PERCENT: u64 = 150;

/// Melee defence a wedge loses.
pub const WEDGE_DEFENCE: i32 = 10;

/// Melee defence a regiment gains in Tight order or a shield wall.
pub const TIGHT_DEFENCE: i32 = 10;

/// Percent of its own melee defence a disciplined regiment adds standing
/// still in Tight order or a shield wall (rounded down, at least 1).
pub const DISCIPLINE_PERCENT: i32 = 15;

/// Melee defence a regiment loses in Loose order (unless its weapons
/// need room to swing).
pub const LOOSE_DEFENCE: i32 = 10;

/// Damage, percent, swinging weapons deal from Tight order or a shield wall.
pub const CRAMPED_SWING_PERCENT: u64 = 80;

/// Damage, percent, spears and shields deal in Loose order.
pub const LOOSE_SUPPORT_PERCENT: u64 = 85;

/// Damage, percent, arrows do to a shield wall from the front.
pub const SHIELD_WALL_ARROW_PERCENT: u64 = 30;

/// Marching pace of a shield wall, percent of the regiment's speed.
pub const SHIELD_WALL_PACE_PERCENT: i32 = 50;

/// How much the second rank of a spear or pike regiment adds, percent of
/// a front-rank soldier's blow.
pub const SECOND_RANK_PERCENT: u64 = 50;

impl Formation {
    pub const ALL: [Formation; 6] = [
        Formation::Line,
        Formation::Tight,
        Formation::Loose,
        Formation::ShieldWall,
        Formation::Column,
        Formation::Wedge,
    ];

    pub fn from_u8(v: u8) -> Option<Formation> {
        Formation::ALL.get(v as usize).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Formation::Line => "Line",
            Formation::Tight => "Tight",
            Formation::Loose => "Loose",
            Formation::ShieldWall => "Shield wall",
            Formation::Column => "Column",
            Formation::Wedge => "Wedge",
        }
    }

    /// `spacing` (a unit's file or rank spacing) in this formation.
    pub fn space(self, spacing: Fx) -> Fx {
        let percent = match self {
            Formation::Line => 100,
            Formation::Tight => 80,
            Formation::Loose => 150,
            Formation::ShieldWall => 70,
            Formation::Column | Formation::Wedge => 100,
        };
        Fx::from_raw((i64::from(spacing.raw()) * percent / 100).max(1) as i32)
    }

    /// Whether the soldiers stand closer than usual.
    pub fn close(self) -> bool {
        matches!(self, Formation::Tight | Formation::ShieldWall)
    }

    /// Marching pace, percent of the regiment's speed.
    pub fn pace_percent(self) -> i32 {
        match self {
            Formation::ShieldWall => SHIELD_WALL_PACE_PERCENT,
            _ => 100,
        }
    }

    /// Whether this formation stands in close order on the side it is hit
    /// from: a shield wall guards its front only.
    pub fn close_on(self, front: bool) -> bool {
        self.close() && (front || self != Formation::ShieldWall)
    }

    /// Percent of their weight its ranks put against a charge on their
    /// front (docs/05-combat.md, "Charges that plough in"): close order
    /// half again, gaps a third less. Nobody braces a side, so any order
    /// holds a flank or rear alike.
    pub fn hold_percent(self, front: bool) -> u64 {
        match self {
            _ if !front => 100,
            f if f.close() => 150,
            Formation::Loose => 67,
            _ => 100,
        }
    }

    /// Whether a regiment in this formation can charge.
    pub fn can_charge(self) -> bool {
        !matches!(self, Formation::ShieldWall | Formation::Column)
    }

    /// The frontage a regiment of `models` soldiers given `files` stands
    /// at in this formation: a column at most [`COLUMN_FILES`] wide, a
    /// wedge [`WEDGE_RANKS`] deep, any other as given.
    pub fn files(self, files: u16, models: u16) -> u16 {
        match self {
            Formation::Column => files.min(COLUMN_FILES),
            Formation::Wedge => models.div_ceil(WEDGE_RANKS),
            _ => files,
        }
        .clamp(1, models.max(1))
    }

    /// Whether this formation has a frontage of its own (a column's width,
    /// a wedge's depth) rather than the one the regiment is given.
    pub fn own_frontage(self) -> bool {
        matches!(self, Formation::Column | Formation::Wedge)
    }

    /// Percent of its charge bonus (and of its weight ploughing in) a
    /// regiment's charge carries in this formation.
    pub fn charge_percent(self) -> u64 {
        if self == Formation::Wedge {
            WEDGE_CHARGE_PERCENT
        } else {
            100
        }
    }

    /// Damage, percent, a volley does to a regiment in this formation,
    /// landing on its `front` or not.
    pub fn arrow_percent(self, front: bool) -> u64 {
        match self {
            Formation::ShieldWall if front => SHIELD_WALL_ARROW_PERCENT,
            _ => 100,
        }
    }
}

/// Weapon flags as bits ([`UnitStats::weapons`]), as the data, the network
/// and replays carry them.
pub const WEAPON_REACH: u8 = 1;

pub const WEAPON_SWING_ROOM: u8 = 2;

pub const WEAPON_SHIELD: u8 = 4;

pub const WEAPON_DISCIPLINE: u8 = 8;

/// What the simulation needs from a regiment type's definition. The game
/// builds these from the baked data tables (`gc_data`); tests build them by
/// hand so golden hashes don't move when balance numbers are tuned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitStats {
    /// Marching speed, tiles per second.
    pub speed: Fx,
    /// Turning speed, in [`gc_fixed::Angle`] steps per second (65,536 is a full turn).
    pub turn_rate: u32,
    /// Soldiers at full strength, at most [`MAX_MODELS`].
    pub models: u16,
    pub hp_per_model: u16,
    /// Soldiers per rank when the regiment is raised.
    pub files: u16,
    /// Distance between neighbouring soldiers in a rank, in tiles.
    pub file_spacing: Fx,
    /// Distance between ranks, in tiles.
    pub rank_spacing: Fx,
    /// Melee skill and defence, 0 to 100. A blow lands with chance
    /// 50 + attack - defence percent, kept between 10 and 90.
    pub melee_attack: u8,
    pub melee_defence: u8,
    /// Hit points a landed melee blow takes.
    pub melee_damage: u16,
    /// Extra melee damage, percent, at the moment a charge hits home.
    pub charge_bonus: u8,
    /// Shooting range in tiles; zero for regiments that don't shoot.
    pub range: Fx,
    /// Hit points a landed arrow takes.
    pub missile_damage: u16,
    /// Ticks between volleys.
    pub reload_ticks: u16,
    /// Percent of arrows that hit a block of normal density.
    pub accuracy: u8,
    /// Morale when fresh, 1 to 100 (see [`crate::morale`]). Zero means the regiment
    /// never routs (the Concord's undead).
    pub morale: u8,
    /// How heavy its soldiers are, for lines that push.
    pub mass: Mass,
    /// Spears and pikes: the second rank fights too, at
    /// [`SECOND_RANK_PERCENT`], and they strike at once when lines meet.
    pub reach: bool,
    /// Big swinging weapons: cramped in Tight order, at home in Loose.
    pub swing_room: bool,
    /// Shields: may form a shield wall.
    pub shield: bool,
    /// The Clans' formation discipline: [`DISCIPLINE_PERCENT`] more melee
    /// defence standing still in close order (see
    /// [`UnitStats::melee_defence_in`]).
    pub discipline: bool,
    /// What it does that these numbers don't say, and what it is to others
    /// that do: the bits of [`tricks`].
    pub tricks: u64,
}

impl UnitStats {
    /// The same stats forced into the ranges the simulation relies on, so
    /// it is safe whatever it is handed. The unit data's own checks
    /// (`gc_data`) are mostly stricter but not the same: a turn rate under
    /// one step a tick passes them and is raised to one step a tick here.
    pub fn sanitized(self) -> UnitStats {
        let models = self.models.clamp(1, MAX_MODELS);
        UnitStats {
            speed: self.speed.max(Fx::ZERO),
            turn_rate: self.turn_rate.max(TICKS_PER_SECOND),
            models,
            hp_per_model: self.hp_per_model.max(1),
            files: self.files.clamp(1, models),
            file_spacing: self.file_spacing.max(Fx::from_raw(1)),
            rank_spacing: self.rank_spacing.max(Fx::from_raw(1)),
            melee_attack: self.melee_attack.min(100),
            melee_defence: self.melee_defence.min(100),
            accuracy: self.accuracy.min(100),
            range: self.range.max(Fx::ZERO),
            morale: self.morale.min(100),
            tricks: self.tricks & tricks::ALL,
            ..self
        }
    }

    pub(super) fn hash_into(&self, h: &mut StateHasher) {
        h.i32(self.speed.raw());
        h.u32(self.turn_rate);
        h.u16(self.models);
        h.u16(self.hp_per_model);
        h.u16(self.files);
        h.i32(self.file_spacing.raw());
        h.i32(self.rank_spacing.raw());
        h.u8(self.melee_attack);
        h.u8(self.melee_defence);
        h.u16(self.melee_damage);
        h.u8(self.charge_bonus);
        h.i32(self.range.raw());
        h.u16(self.missile_damage);
        h.u16(self.reload_ticks);
        h.u8(self.accuracy);
        h.u8(self.morale);
        // Only when set, so unit tables from before weapon room hash as
        // they did.
        if self.mass != Mass::Medium || self.weapons() != 0 {
            h.u8(self.mass as u8);
            h.u8(self.weapons());
        }
        tricks::hash_into(self.tricks, h);
    }

    /// The weapon flags as `WEAPON_*` bits.
    pub fn weapons(&self) -> u8 {
        let bit = |on: bool, b: u8| if on { b } else { 0 };
        bit(self.reach, WEAPON_REACH)
            | bit(self.swing_room, WEAPON_SWING_ROOM)
            | bit(self.shield, WEAPON_SHIELD)
            | bit(self.discipline, WEAPON_DISCIPLINE)
    }

    /// The same stats with the weapon flags `bits` (as [`Self::weapons`]
    /// gives them); `None` if a bit is unknown.
    pub fn with_weapons(self, bits: u8) -> Option<UnitStats> {
        let known = WEAPON_REACH | WEAPON_SWING_ROOM | WEAPON_SHIELD | WEAPON_DISCIPLINE;
        (bits & !known == 0).then_some(UnitStats {
            reach: bits & WEAPON_REACH != 0,
            swing_room: bits & WEAPON_SWING_ROOM != 0,
            shield: bits & WEAPON_SHIELD != 0,
            discipline: bits & WEAPON_DISCIPLINE != 0,
            ..self
        })
    }

    /// File and rank spacing in `formation`.
    pub fn spacing(&self, formation: Formation) -> (Fx, Fx) {
        (
            formation.space(self.file_spacing),
            formation.space(self.rank_spacing),
        )
    }

    /// Size of a block of `models` soldiers in `files` files, standing in
    /// `formation`: (width, depth).
    pub fn block_size_in(&self, formation: Formation, files: u16, models: u16) -> (Fx, Fx) {
        let (fs, rs) = self.spacing(formation);
        formation::block_size(files, models, fs, rs)
    }

    /// Whether this regiment may stand in `formation`.
    pub fn can_form(&self, formation: Formation) -> bool {
        match formation {
            Formation::ShieldWall => self.shield,
            Formation::Wedge => self.can_wedge(),
            _ => true,
        }
    }

    /// Whether this is charging cavalry, which can form a wedge: fast
    /// (5 tiles a second or more, as [`crate::arrange::Role::guess`]'s
    /// flankers), with a real charge (a bonus of 40 or more), no bows,
    /// and at least [`WEDGE_RANKS`] riders.
    pub fn can_wedge(&self) -> bool {
        self.speed >= tricks::HORSE_SPEED
            && self.charge_bonus >= 40
            && self.range.raw() == 0
            && self.models >= WEDGE_RANKS
    }

    /// Whether this regiment can skirmish ([`crate::Command::Skirmish`]): it
    /// shoots.
    pub fn can_skirmish(&self) -> bool {
        self.range.raw() > 0
    }

    /// Soldiers who strike at a foe ahead, in percent of a soldier: the
    /// front rank, and for spears and pikes the second rank at
    /// [`SECOND_RANK_PERCENT`].
    pub fn front_fighters_percent(&self, files: u16, models: u16) -> u64 {
        let front = u64::from(files.min(models));
        let second = if self.reach {
            front.min(u64::from(models) - front)
        } else {
            0
        };
        front * 100 + second * SECOND_RANK_PERCENT
    }

    /// Percent of its usual melee damage it deals in `formation`.
    pub fn weapon_room_percent(&self, formation: Formation) -> u64 {
        if self.swing_room && formation.close() {
            CRAMPED_SWING_PERCENT
        } else if (self.reach || self.shield) && formation == Formation::Loose {
            LOOSE_SUPPORT_PERCENT
        } else {
            100
        }
    }

    /// Melee defence in `formation` against a blow on its `front` or not,
    /// `still` meaning it isn't marching: its own, plus what close order
    /// gives or gaps cost. A shield wall guards its front only. A
    /// disciplined regiment standing still in close order has
    /// [`DISCIPLINE_PERCENT`] more of its own, at least 1 (a shield wall's
    /// flanks get neither bonus).
    pub fn melee_defence_in(&self, formation: Formation, front: bool, still: bool) -> i32 {
        i32::from(self.melee_defence)
            + match formation {
                f if f.close_on(front) => TIGHT_DEFENCE + self.discipline_bonus(still),
                Formation::ShieldWall => 0,
                Formation::Loose if !self.swing_room => -LOOSE_DEFENCE,
                Formation::Column => -COLUMN_DEFENCE,
                Formation::Wedge => -WEDGE_DEFENCE,
                _ => 0,
            }
    }

    /// What formation discipline adds to melee defence (in close order).
    fn discipline_bonus(&self, still: bool) -> i32 {
        if self.discipline && still {
            (i32::from(self.melee_defence) * DISCIPLINE_PERCENT / 100).max(1)
        } else {
            0
        }
    }
}
