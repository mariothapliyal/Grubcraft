//! The frontier sites on screen (docs/47 stage 3): the words for each kind,
//! the colour and shape of its mark on the ground and the minimap, its
//! tooltip, the news lines for what happens at one, and the words of the Rob
//! button. All of it is read from the world; none of it changes play. The
//! Rob button itself is in `site_ui.rs`.

use gc_render::BoxInstance;
use gc_sim::hamlets::Refused;
use gc_sim::sites::{CACHE, CARAVAN_SECS, HERMIT_GRUB, RESCUE_GRUB, ROB, Site, SiteKind};
use gc_sim::{PlayerId, TICKS_PER_SECOND};
use glam::Vec2;

use crate::camp_marks::{nearest, push_dashed_ring};
use crate::hamlet_marks::{cost_text, refusal_words};

/// How far from a site's spot a click or the mouse still counts as on it,
/// in tiles.
pub const SITE_TILES: f32 = 3.0;

/// The kind's plain name, as the tooltip titles it.
pub fn kind_name(kind: SiteKind) -> &'static str {
    match kind {
        SiteKind::Waystation => "Ruined waystation",
        SiteKind::Caravan => "Lost caravan",
        SiteKind::Scar => "Titan scar",
        SiteKind::Barrow => "Relic barrow",
        SiteKind::Hermit => "Hermit's hollow",
    }
}

/// The kind with its article, as the news says it: "a ruined waystation".
fn kind_phrase(kind: SiteKind) -> &'static str {
    match kind {
        SiteKind::Waystation => "a ruined waystation",
        SiteKind::Caravan => "a lost caravan",
        SiteKind::Scar => "a Titan scar",
        SiteKind::Barrow => "a relic barrow",
        SiteKind::Hermit => "a hermit's hollow",
    }
}

/// The colour of a site's mark: amber for a waystation, green for a
/// caravan, blue for a scar, red for a barrow, violet for a hermit; one
/// taken is dark.
pub fn mark_color(kind: SiteKind, taken: bool) -> [u8; 3] {
    if taken {
        return [70, 62, 54];
    }
    match kind {
        SiteKind::Waystation => [235, 180, 60],
        SiteKind::Caravan => [110, 205, 120],
        SiteKind::Scar => [90, 170, 235],
        SiteKind::Barrow => [215, 70, 60],
        SiteKind::Hermit => [180, 120, 220],
    }
}

/// Whether site `s` is shown to `side`: it has found it, or the whole map is
/// in view.
pub fn shown(s: &Site, side: PlayerId, reveal_all: bool) -> bool {
    reveal_all || s.seen_by(side)
}

/// Whether site `s` is done with: taken, or a caravan gone (rescued,
/// robbed, left or killed), so its mark is dark.
pub fn settled(s: &Site) -> bool {
    s.taken.is_some() || (s.setup.kind == SiteKind::Caravan && s.caravan.is_none())
}

/// The seconds a seen caravan has left at `tick`, given the tick it leaves
/// (none before anyone has seen it, so no countdown).
pub fn leaves_in_secs(leaves: Option<u32>, tick: u32) -> Option<u32> {
    leaves.map(|t| t.saturating_sub(tick).div_ceil(TICKS_PER_SECOND))
}

/// A mark's dash count by kind, so the marks differ for the colour-blind:
/// four, six, eight, twelve or ten dashes. One taken has half as many.
fn dashes(kind: SiteKind, taken: bool) -> usize {
    let all = match kind {
        SiteKind::Waystation => 4,
        SiteKind::Caravan => 6,
        SiteKind::Scar => 8,
        SiteKind::Barrow => 12,
        SiteKind::Hermit => 10,
    };
    if taken { all / 2 } else { all }
}

/// A small ring of dashes round a site's spot, in its colour. A barrow has
/// its camp's ring already; its mark is a smaller one inside.
pub fn push_mark(instances: &mut Vec<BoxInstance>, at: Vec2, kind: SiteKind, taken: bool) {
    let radius = if kind == SiteKind::Barrow { 1.2 } else { 1.8 };
    push_dashed_ring(
        instances,
        at,
        radius,
        dashes(kind, taken),
        [0.55, 0.06, 0.2],
        mark_color(kind, taken),
    );
}

/// What the mouse on a site reads: the title, then its lines. `secs` is a
/// caravan's wait left, if it is counting down.
pub fn site_tip(kind: SiteKind, taken: bool, secs: Option<u32>) -> (String, Vec<String>) {
    let mut lines = Vec::new();
    match kind {
        SiteKind::Waystation => lines.push(format!(
            "The first regiment there takes {}",
            cost_text(CACHE.0, CACHE.1).replace(", ", " and ")
        )),
        SiteKind::Scar => lines
            .push("Stand a regiment on it and your side sees round it for the match".to_string()),
        SiteKind::Caravan => {
            let wait = match secs {
                Some(s) => format!("leaves in {s} s"),
                None => format!("leaves {CARAVAN_SECS} s after it is first seen"),
            };
            lines.push(format!(
                "Clear its attackers to rescue it, or rob it; {wait}"
            ));
        }
        SiteKind::Barrow => lines.push(barrow_line().to_string()),
        SiteKind::Hermit => lines.push(format!(
            "Stand a regiment by it and pay {HERMIT_GRUB} Grub to learn where the next Tremor opens, a minute before its beacon"
        )),
    }
    if taken {
        lines.push("Taken".to_string());
    }
    (kind_name(kind).to_string(), lines)
}

/// The barrow's line, which a camp's own tooltip takes too.
pub fn barrow_line() -> &'static str {
    "A strong camp guarding a tier-3 item"
}

/// The news line for finding a site.
pub fn found_line(kind: SiteKind) -> String {
    format!("Found {}", kind_phrase(kind))
}

/// The news line for the viewer taking a waystation's cache.
pub fn cache_line() -> String {
    format!(
        "Took a waystation's cache (+{} Grub, +{} Marrow)",
        CACHE.0, CACHE.1
    )
}

/// The news line for the viewer claiming a scar.
pub fn scar_line() -> &'static str {
    "Claimed a Titan scar"
}

/// The news line for the viewer rescuing a caravan.
pub fn rescued_line() -> String {
    format!("Rescued a Grubfolk caravan (+{RESCUE_GRUB} Grub); the hamlets heard of it")
}

/// The news line for the viewer robbing a caravan.
pub fn robbed_line() -> String {
    format!(
        "Robbed a Grubfolk caravan (+{} Grub, +{} Marrow); the hamlets heard of it",
        ROB.0, ROB.1
    )
}

/// The news line for a caravan the viewer had found leaving unsaved.
pub fn gone_line() -> &'static str {
    "The lost caravan went on its way"
}

/// The Rob button's tooltip: the loot and the cost in standing, or why not.
pub fn rob_tip(answer: Result<(u32, u32), Refused>) -> String {
    const WARNING: &str = "Every hamlet will hear of it and think the worse of you";
    match answer {
        Ok((grub, marrow)) => format!(
            "Rob the caravan: take {}. {WARNING}.",
            cost_text(grub, marrow)
        ),
        Err(why) => format!("Rob the caravan: {}. {WARNING}.", refusal_words(why)),
    }
}

/// Which site the ground point `p` is on, among those `sites` offered as
/// (index, spot) pairs: the nearest within [`SITE_TILES`].
pub fn site_at(sites: impl Iterator<Item = (usize, Vec2)>, p: Vec2) -> Option<usize> {
    nearest(sites, p, SITE_TILES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_its_own_name_colour_and_shape() {
        for a in SiteKind::ALL {
            for b in SiteKind::ALL {
                if a != b {
                    assert_ne!(kind_name(a), kind_name(b));
                    assert_ne!(mark_color(a, false), mark_color(b, false));
                    assert_ne!(dashes(a, false), dashes(b, false));
                }
            }
            assert_eq!(mark_color(a, true), mark_color(SiteKind::Scar, true));
            assert!(dashes(a, true) < dashes(a, false));
        }
    }

    #[test]
    fn the_news_reads_plainly() {
        assert_eq!(
            found_line(SiteKind::Waystation),
            "Found a ruined waystation"
        );
        assert_eq!(found_line(SiteKind::Scar), "Found a Titan scar");
        assert_eq!(
            cache_line(),
            "Took a waystation's cache (+150 Grub, +40 Marrow)"
        );
        assert_eq!(
            rescued_line(),
            "Rescued a Grubfolk caravan (+120 Grub); the hamlets heard of it"
        );
        assert_eq!(
            robbed_line(),
            "Robbed a Grubfolk caravan (+300 Grub, +60 Marrow); the hamlets heard of it"
        );
    }

    #[test]
    fn a_caravan_counts_down_only_once_seen() {
        assert_eq!(leaves_in_secs(None, 500), None);
        assert_eq!(
            leaves_in_secs(Some(500 + TICKS_PER_SECOND * 7), 500),
            Some(7)
        );
        assert_eq!(leaves_in_secs(Some(400), 500), Some(0));
        let (_, unseen) = site_tip(SiteKind::Caravan, false, None);
        assert!(unseen[0].contains("120 s after"));
        let (title, seen) = site_tip(SiteKind::Caravan, false, Some(45));
        assert_eq!(title, "Lost caravan");
        assert!(seen[0].ends_with("leaves in 45 s"));
    }

    #[test]
    fn tips_say_what_each_site_gives_and_when_it_is_taken() {
        let (_, way) = site_tip(SiteKind::Waystation, false, None);
        assert_eq!(
            way[0],
            "The first regiment there takes 150 Grub and 40 Marrow"
        );
        let (_, scar) = site_tip(SiteKind::Scar, true, None);
        assert_eq!(scar.last().map(String::as_str), Some("Taken"));
        let (_, barrow) = site_tip(SiteKind::Barrow, false, None);
        assert_eq!(barrow[0], "A strong camp guarding a tier-3 item");
    }

    #[test]
    fn rob_says_the_loot_the_warning_and_the_refusal() {
        let ok = rob_tip(Ok(ROB));
        assert!(ok.contains("300 Grub, 60 Marrow") && ok.contains("Every hamlet will hear"));
        let no = rob_tip(Err(Refused::Absent));
        assert!(no.contains("Bring one of your regiments within"));
    }

    #[test]
    fn a_site_is_shown_to_those_who_found_it_or_when_nothing_is_hidden() {
        let s = Site {
            setup: gc_sim::sites::SiteSetup {
                at: gc_fixed::FxVec2::from_ints(5, 5),
                kind: SiteKind::Scar,
                camp: None,
                caravan: None,
            },
            seen: 0b10,
            taken: None,
            caravan: None,
            leaves: None,
        };
        assert!(shown(&s, 1, false));
        assert!(!shown(&s, 0, false));
        assert!(shown(&s, 0, true));
    }

    #[test]
    fn a_click_finds_the_nearest_site_within_three_tiles() {
        let spots = [(0, Vec2::new(10.0, 10.0)), (1, Vec2::new(20.0, 10.0))];
        assert_eq!(site_at(spots.into_iter(), Vec2::new(12.0, 10.0)), Some(0));
        assert_eq!(site_at(spots.into_iter(), Vec2::new(18.5, 10.0)), Some(1));
        assert_eq!(site_at(spots.into_iter(), Vec2::new(15.0, 10.0)), None);
    }
}
