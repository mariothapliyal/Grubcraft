//! Holding a wall and losing it, as the player sees it
//! (docs/26-fortifications.md, "Holding a wall, and losing it"): the Leave
//! wall button, what a worn wall tile's card says, and the news of a gate
//! winched open from inside.

use gc_sim::breaches::{
    BARE_COVER_PERCENT, BARE_PERMILLE, SHUT_PERMILLE, UNDER_FIRE_PERCENT, Wear,
};
use gc_sim::events::Event;
use gc_sim::manning::WALL_COVER_PERCENT;
use gc_sim::manning::withdraw::Refuge;
use gc_sim::structures::{Role, StructureHandle, StructureView};
use gc_sim::{BuildingId, RegimentHandle};
use gc_ui::alerts::AlertKind;
use gc_ui::news::News;

use crate::Running;
use crate::sounds::UiSound;

/// What the card of a wall tile says of how far gone it is: a heading and a
/// line. `own`: yours to patch; `grown`: a Brood wall, which no worker
/// patches.
pub(crate) fn wear_words(wear: Wear, own: bool, grown: bool) -> Option<(&'static str, String)> {
    let cracked = || {
        format!(
            "Holds as before: a warning. At {}% the parapet goes.",
            BARE_PERMILLE / 10
        )
    };
    let bare =
        || format!("Men on it take {BARE_COVER_PERCENT}% from arrows, not {WALL_COVER_PERCENT}%.");
    let gap = || {
        let mut line = "Foot squeeze through, a tile wide. Monsters and engines can't.".to_string();
        if own && grown {
            line.push_str(" It closes as it heals on the veins.");
        } else if own {
            line.push_str(&format!(
                " Patch it with a worker to {}%: {UNDER_FIRE_PERCENT}% pace under fire.",
                SHUT_PERMILLE / 10
            ));
        }
        line
    };
    match wear {
        Wear::Sound => None,
        Wear::Cracked => Some(("Cracked", cracked())),
        Wear::Bare => Some(("Parapet gone", bare())),
        Wear::Gap => Some(("Gap", gap())),
    }
}

/// The Leave wall button's tooltip: `men` regiments fall back, to the keep
/// or the next wall, and whether there are gates to shut behind them.
pub(crate) fn fall_back_words(men: usize, to_keep: bool, gates: bool) -> String {
    let who = if men == 1 {
        "1 regiment falls".to_string()
    } else {
        format!("{men} regiments fall")
    };
    let to = if to_keep { "the keep" } else { "the next wall" };
    let gate = match (gates, to_keep) {
        (false, _) => "",
        (true, false) => "; its gate shuts behind the last",
        (true, true) => "; this wall's gate shuts behind the last",
    };
    format!("{who} back to {to}{gate}.")
}

/// Whether two footprints (tile x, tile y, width, depth) touch or overlap.
fn touches(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] <= b[0] + b[2] && b[0] <= a[0] + a[2] && a[1] <= b[1] + b[3] && b[1] <= a[1] + a[3]
}

fn footprint(s: &StructureView) -> [i32; 4] {
    [s.tile.0, s.tile.1, i32::from(s.width), i32::from(s.depth)]
}

impl Running {
    /// Whether `building` is a gate, or a wall with a walkway to leave.
    pub(crate) fn holds_men(&self, building: BuildingId) -> bool {
        self.buildings.is_gate(building)
            || (self.buildings.stats.get(usize::from(building))).is_some_and(|b| {
                b.role == Role::Wall && b.upgrades_from.is_some() && self.is_wall(building)
            })
    }

    /// The piece of your side's wall the first selected regiment on one
    /// holds.
    pub(crate) fn wall_held(&self) -> Option<StructureHandle> {
        let side = self.sandbox.side;
        let structures = self.world.structures()?;
        let own =
            |h: &RegimentHandle| (self.world.regiments.get(*h)).is_some_and(|r| r.owner == side);
        (self.selected.regiments().iter().filter(|h| own(h)))
            .filter_map(|&h| self.world.wall_tiles(h).first().copied())
            .find(|&t| structures.get(t).is_some_and(|s| s.owner == side))
    }

    /// The order Leave wall would give now, for the selected wall piece or
    /// else the selected regiments' wall: the piece to name, and the words
    /// of its tooltip. Or why there is none.
    pub(crate) fn fall_back_quote(&self) -> Result<(StructureHandle, String), &'static str> {
        const NOBODY: &str = "Nobody of yours is on this wall";
        let side = self.sandbox.side;
        let structures = self.world.structures().ok_or(NOBODY)?;
        let piece = (self.picked_structure().or_else(|| self.wall_held())).ok_or(NOBODY)?;
        let view = structures.get(piece).ok_or(NOBODY)?;
        let ask = |h| self.world.fall_back_from(side, h).map(|found| (h, found));
        // A plain Gate bears nobody: ask the wall on either side of it.
        let found = ask(piece).or_else(|| {
            if !self.buildings.is_gate(view.building) {
                return None;
            }
            (structures.iter())
                .filter(|s| s.owner == side && touches(footprint(s), footprint(&view)))
                .find_map(|s| ask(s.handle))
        });
        let Some((h, (men, refuge))) = found else {
            let keep = structures.iter().any(|s| {
                s.owner == side
                    && s.finished()
                    && (self.buildings.stats.get(usize::from(s.building)))
                        .is_some_and(|b| b.role == Role::Main)
            });
            return Err(if keep {
                NOBODY
            } else {
                "No keep left to fall back to"
            });
        };
        let gates = self.buildings.gate_for(view.building).is_some();
        let to_keep = matches!(refuge, Refuge::Keep(_));
        Ok((h, fall_back_words(men.len(), to_keep, gates)))
    }

    /// The news of `gate` winched open from inside: the line for the viewer,
    /// and whether the gate is theirs. `None` for anyone else's business.
    fn seized_news(&self, gate: StructureHandle) -> Option<(&'static str, bool)> {
        let side = self.sandbox.side;
        let structures = self.world.structures()?;
        let owner = structures.get(gate)?.owner;
        if owner == side {
            return Some((
                "Enemies on your wall have winched your gate open from inside",
                true,
            ));
        }
        // Yours did it: you have someone up on that side's wall.
        let up = self.world.hostile(side, owner)
            && self.world.regiments.iter().any(|r| {
                r.owner == side
                    && (self.world.wall_tiles(r.handle).iter())
                        .any(|&t| structures.get(t).is_some_and(|s| s.owner == owner))
            });
        up.then_some(("Your men have winched the enemy's gate: it is open", false))
    }

    /// The last tick's news of walls, marked where it is yours: a gate
    /// winched open, and your wall's first gap. None while catching up.
    pub(crate) fn wall_alerts(&mut self) -> Vec<News> {
        let mut lines = Vec::new();
        if self.online.is_some() && self.menu.net().catching_up() {
            return lines;
        }
        for e in self.world.events().to_vec() {
            match e {
                Event::GateSeized { structure } => {
                    let Some((line, ours)) = self.seized_news(structure) else {
                        continue;
                    };
                    let Some(s) = self.world.structures().and_then(|a| a.get(structure)) else {
                        continue;
                    };
                    let at = crate::buildings::centre_of(s.tile, s.width, s.depth);
                    if ours {
                        self.hud
                            .note(AlertKind::Attack, at, self.world.tick_count());
                        // Base alerts make no sound of their own; this one
                        // can't wait to be seen.
                        self.ui_sound(UiSound::Countdown);
                    }
                    lines.push(News::new(AlertKind::Attack, line).at(at.to_array()));
                }
                Event::Struck { structure, .. } => {
                    if let Some(at) = self.first_gap(structure) {
                        lines.push(News::new(AlertKind::Attack, GAP_NEWS).at(at));
                    }
                }
                _ => {}
            }
        }
        lines
    }

    /// The one-time news of your wall's first gap, if `struck` is one.
    fn first_gap(&mut self, struck: StructureHandle) -> Option<[f32; 2]> {
        if self.hud.gap_told {
            return None;
        }
        let s = self.world.structures()?.get(struck)?;
        if s.owner != self.sandbox.side || s.wear != Wear::Gap {
            return None;
        }
        self.hud.gap_told = true;
        Some(crate::buildings::centre_of(s.tile, s.width, s.depth).to_array())
    }
}

/// The line of that news.
const GAP_NEWS: &str = "Your wall has a gap: foot can squeeze through it. Put spears behind it";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_says_how_far_gone_it_is() {
        assert_eq!(wear_words(Wear::Sound, true, false), None);
        let (head, line) = wear_words(Wear::Cracked, true, false).unwrap();
        assert_eq!(head, "Cracked");
        assert!(line.contains("50%"), "{line}");
        let (head, line) = wear_words(Wear::Bare, false, false).unwrap();
        assert_eq!(head, "Parapet gone");
        assert!(line.contains("75%") && line.contains("50%"), "{line}");
        let patch = |own, grown| wear_words(Wear::Gap, own, grown).unwrap().1;
        assert!(patch(true, false).contains("worker to 35%"));
        assert!(patch(true, true).contains("heals"));
        assert!(!patch(false, false).contains("worker"));
    }

    #[test]
    fn falling_back_says_who_goes_where() {
        assert_eq!(
            fall_back_words(6, false, true),
            "6 regiments fall back to the next wall; its gate shuts behind the last."
        );
        assert_eq!(
            fall_back_words(1, true, false),
            "1 regiment falls back to the keep."
        );
    }

    #[test]
    fn pieces_beside_a_gate_touch_it() {
        let gate = [10, 10, 3, 1];
        assert!(touches(gate, [13, 10, 1, 1]));
        assert!(touches(gate, [9, 11, 1, 1]));
        assert!(!touches(gate, [15, 10, 1, 1]));
    }
}
