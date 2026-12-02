//! The Grubfolk's hamlets on screen: the names the game gives them, the
//! colour of a hamlet's mark by how it counts you (on the minimap and on the
//! ground), the sentences for the deeds it remembers, the market lines, the
//! news lines for the four hamlet events, and the hamlets as the viewer last
//! saw them. All of it is read from the world; none of it changes play.

use gc_render::BoxInstance;
use gc_sim::hamlets::{HamletKind, HamletView, LOT_GRUB, Quote, Refused, SACK_SECS, SACK_TILES};
use gc_sim::relations::{Deed, Stance};
use gc_sim::{PlayerId, TICKS_PER_SECOND};
use glam::Vec2;

use crate::camp_marks::push_dashed_ring;

/// How far from a hamlet's middle a click still opens its panel: its green.
pub const GREEN_TILES: f32 = SACK_TILES as f32;

/// The names of the hamlets, by hamlet number. Hamlets have no names in the
/// simulation; sixteen is the most a match has, so no two share one.
const NAMES: [&str; 16] = [
    "Millbrook",
    "Ashby",
    "Thornwick",
    "Copperfield",
    "Wetherby",
    "Dunmere",
    "Hollowell",
    "Marlow",
    "Peatford",
    "Larkhill",
    "Brindle",
    "Cresswell",
    "Fenwick",
    "Oakley",
    "Redmere",
    "Stokeley",
];

/// The Bazaar's name: there is only ever one.
const BAZAAR_NAME: &str = "The Great Bazaar";

/// The name of hamlet number `k`, of kind `kind`. The same every time, for
/// every player, so the panel and the news agree.
pub fn hamlet_name(k: usize, kind: HamletKind) -> &'static str {
    match kind {
        HamletKind::Bazaar => BAZAAR_NAME,
        _ => NAMES[k % NAMES.len()],
    }
}

/// "Village", "Town" or "Bazaar".
pub fn kind_word(kind: HamletKind) -> &'static str {
    match kind {
        HamletKind::Village => "Village",
        HamletKind::Town => "Town",
        HamletKind::Bazaar => "Bazaar",
    }
}

/// How a hamlet counts a player, in a word.
pub fn stance_word(stance: Stance) -> &'static str {
    match stance {
        Stance::Hostile => "Hostile",
        Stance::Wary => "Wary",
        Stance::Neutral => "Neutral",
        Stance::Friendly => "Friendly",
    }
}

/// The colour of a hamlet's mark: green when Friendly, amber when Neutral,
/// orange when Wary, red when Hostile, grey while unmet, dark once burnt.
pub fn mark_color(met: bool, ruined: bool, stance: Stance) -> [u8; 3] {
    if ruined {
        return [58, 46, 40];
    }
    if !met {
        return [140, 140, 140];
    }
    match stance {
        Stance::Friendly => [80, 190, 90],
        Stance::Neutral => [230, 180, 50],
        Stance::Wary => [235, 125, 40],
        Stance::Hostile => [215, 50, 40],
    }
}

/// What a remembered deed reads as in the panel: the hamlet speaking to you.
pub fn deed_sentence(deed: Deed) -> &'static str {
    match deed {
        Deed::Traded => "You traded with us",
        Deed::Gift => "Your gift",
        Deed::Creeps => "You cleared creeps near us",
        Deed::KinCreeps => "Word came you cleared creeps near a kin hamlet",
        Deed::Attacked => "You attacked our guard",
        Deed::KinAttacked => "Word came you attacked a kin hamlet",
        Deed::Raided => "You burned us",
    }
}

/// A deed and the liking it weighs, as one line: "You traded with us (+4)".
pub fn reason_line(deed: Deed, points: i32) -> String {
    format!("{} ({points:+})", deed_sentence(deed))
}

/// Why a trade or gift would be refused, in plain words.
pub fn refusal_words(why: Refused) -> &'static str {
    match why {
        Refused::NoHamlet => "There is no such place",
        Refused::Unknown => "You have not met them yet",
        Refused::Ruined => "They are burnt out and have nothing to trade",
        Refused::Hostile => "They will not deal with you",
        Refused::Held => "Enemy troops hold their green",
        Refused::NoTrader => "Bring a worker or caravan within 8 tiles",
        Refused::TooPoor => "You cannot afford it",
    }
}

/// What one lot of Marrow costs or pays: "100 Grub buys 25 Marrow" when
/// buying, "25 Marrow sells for 100 Grub" when selling.
pub fn quote_text(q: Quote, buy: bool) -> String {
    if buy {
        format!("{} Grub buys {} Marrow", q.grub, q.marrow)
    } else {
        format!("{} Marrow sells for {} Grub", q.marrow, q.grub)
    }
}

/// How many Marrow a lot of [`LOT_GRUB`] Grub trades for at `price` (Grub a
/// Marrow, before stance) for a player of `stance`, buying or selling. The
/// simulation's own sum, for showing a price before a trader is near
/// enough for it to be asked.
pub fn lot_marrow(price: f32, stance: Stance, buy: bool) -> u32 {
    let price = if buy {
        match stance {
            Stance::Wary => price * 1.25,
            Stance::Friendly => price * 0.9,
            _ => price,
        }
    } else {
        price * 0.7
    };
    ((LOT_GRUB as f32 / price.max(1.0 / 16.0)).floor() as u32).max(1)
}

/// The warning shown before attacking a hamlet that is not Hostile to you.
pub const ATTACK_WARNING: &str =
    "Attacking makes this hamlet Hostile and every other hamlet Wary. Attack again to confirm.";

/// How long the second click of an attack on a peaceful hamlet may wait, in
/// seconds.
pub const CONFIRM_SECS: f32 = 3.0;

/// The news line for meeting a hamlet.
pub fn met_line(name: &str, kind: HamletKind) -> String {
    format!("You met {name}, a {}", kind_word(kind))
}

/// The news line for a hamlet changing how it counts you.
pub fn stance_line(name: &str, stance: Stance) -> String {
    format!("{name} now counts you {}", stance_word(stance))
}

/// The news line for a sack: the loot to the one who did it, or the news of
/// who.
pub fn sacked_line(by_you: bool, who: &str, name: &str, grub: u32, marrow: u32) -> String {
    if by_you {
        format!("You sacked {name}: +{grub} Grub, +{marrow} Marrow")
    } else {
        format!("{who} sacked {name}")
    }
}

/// The news line for a hamlet raising its guard again.
pub fn raised_line(name: &str) -> String {
    format!("{name} has raised a new guard")
}

/// A hamlet as the viewer last saw it, and how it counts the viewer.
#[derive(Clone, Copy, Debug)]
pub struct HamletMark {
    pub view: HamletView,
    /// Whether the viewer has met it.
    pub met: bool,
    pub stance: Stance,
}

impl HamletMark {
    /// Burnt out, for a while or for good.
    pub fn ruined(&self) -> bool {
        self.view.ruined || self.view.razed
    }

    /// The colour of its mark.
    pub fn color(&self) -> [u8; 3] {
        mark_color(self.met, self.ruined(), self.stance)
    }
}

/// The hamlets as the viewer last saw them. A hamlet in sight copies the
/// live view; one out of sight keeps what was last seen (so a sack or a
/// rebuilding out of sight shows nothing), and one never seen shows as laid
/// out. How a hamlet counts the viewer is the viewer's own business and is
/// always live.
#[derive(Default)]
pub struct HamletMemory {
    marks: Vec<HamletMark>,
}

impl HamletMemory {
    /// Forget everything (a new match).
    pub fn reset(&mut self) {
        self.marks.clear();
    }

    /// Take in the live hamlets for `side`: `seen` says whether a hamlet's
    /// middle is in sight, `opinion` how hamlet number `k` counts the
    /// viewer.
    pub fn update(
        &mut self,
        side: PlayerId,
        live: impl Iterator<Item = HamletView>,
        seen: impl Fn(&HamletView) -> bool,
        opinion: impl Fn(usize) -> Stance,
    ) {
        for (k, v) in live.enumerate() {
            let met = v.known >> side & 1 != 0;
            let stance = opinion(k);
            let view = if seen(&v) {
                v
            } else if let Some(last) = self.marks.get(k) {
                last.view
            } else {
                HamletView {
                    ruined: false,
                    razed: false,
                    sack: None,
                    garrison: None,
                    grub: 0,
                    marrow: 0,
                    ..v
                }
            };
            let now = HamletMark { view, met, stance };
            match self.marks.get_mut(k) {
                Some(m) => *m = now,
                None => self.marks.push(now),
            }
        }
    }

    /// The hamlets as last seen, by hamlet number.
    pub fn marks(&self) -> &[HamletMark] {
        &self.marks
    }
}

/// Which hamlet's green the ground point `p` is on, if any: the nearest
/// middle within [`GREEN_TILES`].
pub fn hamlet_at(marks: &[HamletMark], p: Vec2) -> Option<usize> {
    marks
        .iter()
        .enumerate()
        .map(|(k, m)| (k, crate::from_fx_vec(m.view.at).distance_squared(p)))
        .filter(|&(_, d)| d <= GREEN_TILES * GREEN_TILES)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k)
}

/// How far a sack has got (0 to 1) at `tick`, having begun at `since`.
pub fn sack_progress(since: u32, tick: u32) -> f32 {
    let total = (SACK_SECS * TICKS_PER_SECOND) as f32;
    (tick.saturating_sub(since) as f32 / total).clamp(0.0, 1.0)
}

/// A small ring in the stance colour round a hamlet's middle (the whole
/// green's ring too when `selected`), and while it is being sacked an arc
/// of red dashes round the green, longer as the sack nears its end.
pub fn push_marks(
    instances: &mut Vec<BoxInstance>,
    at: Vec2,
    color: [u8; 3],
    selected: bool,
    sack: Option<f32>,
) {
    push_dashed_ring(instances, at, 2.2, 10, [0.5, 0.05, 0.14], color);
    if selected {
        push_dashed_ring(instances, at, GREEN_TILES, 28, [0.6, 0.05, 0.14], color);
    }
    if let Some(done) = sack {
        const DASHES: usize = 36;
        let lit = ((DASHES as f32 * done).ceil() as usize).min(DASHES);
        let red = [225, 60, 40];
        for k in 0..lit {
            let along = Vec2::from_angle(std::f32::consts::TAU * k as f32 / DASHES as f32);
            instances.push(BoxInstance {
                pos: (at + along * (GREEN_TILES + 0.8)).to_array(),
                facing: along.perp().to_array(),
                size: [0.5, 0.12, 0.45],
                color: [red[0], red[1], red[2], 255],
                lift: 0.01,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::{Fx, FxVec2};

    fn view(x: i32) -> HamletView {
        HamletView {
            at: FxVec2::from_ints(x, 10),
            kind: HamletKind::Village,
            garrison: None,
            ruined: false,
            razed: false,
            known: 0,
            grub: 300,
            marrow: 50,
            price: Fx::from_int(4),
            sack: None,
        }
    }

    #[test]
    fn names_are_fixed_and_the_hamlets_of_one_match_never_share_one() {
        let villages: std::collections::HashSet<_> = (0..16)
            .map(|k| hamlet_name(k, HamletKind::Village))
            .collect();
        assert_eq!(villages.len(), 16);
        assert_eq!(
            hamlet_name(3, HamletKind::Town),
            hamlet_name(3, HamletKind::Village)
        );
        assert_eq!(hamlet_name(5, HamletKind::Bazaar), "The Great Bazaar");
    }

    #[test]
    fn every_deed_has_its_own_plain_sentence() {
        let all: std::collections::HashSet<_> =
            Deed::ALL.iter().map(|&d| deed_sentence(d)).collect();
        assert_eq!(all.len(), Deed::ALL.len());
        assert_eq!(reason_line(Deed::Traded, 4), "You traded with us (+4)");
        assert_eq!(reason_line(Deed::Raided, -80), "You burned us (-80)");
        assert_eq!(deed_sentence(Deed::Attacked), "You attacked our guard");
    }

    #[test]
    fn a_quote_reads_both_ways() {
        let q = Quote {
            grub: 100,
            marrow: 25,
        };
        assert_eq!(quote_text(q, true), "100 Grub buys 25 Marrow");
        assert_eq!(quote_text(q, false), "25 Marrow sells for 100 Grub");
    }

    #[test]
    fn the_shown_lot_follows_the_stance_rules() {
        // 4 Grub a Marrow: 25 for a Neutral buyer, fewer when Wary, more
        // when Friendly, and a seller gets 70% of the price.
        assert_eq!(lot_marrow(4.0, Stance::Neutral, true), 25);
        assert_eq!(lot_marrow(4.0, Stance::Wary, true), 20);
        assert_eq!(lot_marrow(4.0, Stance::Friendly, true), 27);
        assert_eq!(lot_marrow(4.0, Stance::Friendly, false), 35);
    }

    #[test]
    fn every_refusal_is_said_in_words() {
        for why in [
            Refused::NoHamlet,
            Refused::Unknown,
            Refused::Ruined,
            Refused::Hostile,
            Refused::Held,
            Refused::NoTrader,
            Refused::TooPoor,
        ] {
            assert!(refusal_words(why).len() > 10);
        }
    }

    #[test]
    fn marks_are_coloured_by_stance_and_dark_when_burnt() {
        assert_eq!(mark_color(true, false, Stance::Friendly), [80, 190, 90]);
        assert_ne!(
            mark_color(true, false, Stance::Wary),
            mark_color(true, false, Stance::Hostile)
        );
        assert_eq!(mark_color(false, false, Stance::Hostile), [140, 140, 140]);
        assert_eq!(
            mark_color(true, true, Stance::Friendly),
            mark_color(false, true, Stance::Hostile)
        );
    }

    #[test]
    fn the_news_reads_plainly() {
        assert_eq!(
            stance_line("Millbrook", Stance::Hostile),
            "Millbrook now counts you Hostile"
        );
        assert_eq!(
            sacked_line(true, "", "Millbrook", 400, 100),
            "You sacked Millbrook: +400 Grub, +100 Marrow"
        );
        assert_eq!(
            sacked_line(false, "Brood", "Ashby", 1, 1),
            "Brood sacked Ashby"
        );
        assert_eq!(met_line("Ashby", HamletKind::Town), "You met Ashby, a Town");
    }

    #[test]
    fn a_sack_fills_over_its_twenty_seconds() {
        let total = SACK_SECS * TICKS_PER_SECOND;
        assert_eq!(sack_progress(100, 100), 0.0);
        assert!((sack_progress(100, 100 + total / 2) - 0.5).abs() < 0.01);
        assert_eq!(sack_progress(100, 100 + total * 3), 1.0);
    }

    #[test]
    fn memory_keeps_what_was_last_seen_and_shows_the_unseen_as_laid_out() {
        let mut m = HamletMemory::default();
        let mut burnt = view(10);
        burnt.ruined = true;
        // Never seen: shown standing, and not yet met.
        m.update(0, [burnt].into_iter(), |_| false, |_| Stance::Neutral);
        assert!(!m.marks()[0].ruined() && !m.marks()[0].met);
        // Seen: the live view, and met when its bit says so.
        burnt.known = 1;
        m.update(0, [burnt].into_iter(), |_| true, |_| Stance::Wary);
        assert!(m.marks()[0].ruined() && m.marks()[0].met);
        assert_eq!(m.marks()[0].stance, Stance::Wary);
        // Out of sight again: the burnt state stays, a rebuilt one is not
        // given away.
        burnt.ruined = false;
        m.update(0, [burnt].into_iter(), |_| false, |_| Stance::Wary);
        assert!(m.marks()[0].ruined());
    }

    #[test]
    fn a_click_on_a_green_finds_the_nearest_hamlet_within_six_tiles() {
        let mut m = HamletMemory::default();
        m.update(
            0,
            [view(10), view(20)].into_iter(),
            |_| true,
            |_| Stance::Neutral,
        );
        assert_eq!(hamlet_at(m.marks(), Vec2::new(12.0, 10.0)), Some(0));
        assert_eq!(hamlet_at(m.marks(), Vec2::new(18.0, 10.0)), Some(1));
        assert_eq!(hamlet_at(m.marks(), Vec2::new(15.0, 30.0)), None);
    }
}
