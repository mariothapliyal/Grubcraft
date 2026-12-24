//! The faction primers on the Learn screen: for each faction a short lesson
//! on how to play it, six cards a newcomer reads after the First Harvest
//! tutorial. Not reference text (the Guide has every building and troop
//! with its numbers); each card says what to do and why.
//! Docs: docs/08-ui-ux.md#onboarding.

use crate::lobby::Faction;

/// One card: a title and a few plain sentences.
#[derive(Clone, Copy, Debug)]
pub struct Lesson {
    pub title: &'static str,
    pub text: &'static str,
}

/// A faction's primer.
#[derive(Clone, Copy, Debug)]
pub struct Primer {
    /// How the faction feels to play, one line.
    pub tagline: &'static str,
    pub lessons: [Lesson; LESSONS],
    /// What to try in a practice match.
    pub goal: &'static str,
}

/// Cards in a primer: three rows of two on the page.
pub const LESSONS: usize = 6;
/// The longest a card's title and text may be (they have to fit the card).
pub const TITLE_MAX: usize = 26;
pub const TEXT_MAX: usize = 250;
pub const TAGLINE_MAX: usize = 80;
pub const GOAL_MAX: usize = 100;

/// The primer for `faction`.
pub fn primer(faction: Faction) -> &'static Primer {
    &PRIMERS[faction.index()]
}

const fn l(title: &'static str, text: &'static str) -> Lesson {
    Lesson { title, text }
}

/// In the order of [`Faction::ALL`].
static PRIMERS: [Primer; 4] = [CLANS, BROOD, CHOIR, CONCORD];

const CLANS: Primer = Primer {
    tagline: "Disciplined samurai who earn Honor in battle and spend it on Edicts.",
    lessons: [
        l(
            "Your opening",
            "You start with a Clan Hall, 5 Hands and 250 Grub. Train Hands at once and send them to a seep near the hall. Your supply cap starts at 12, so build a Farmstead early.",
        ),
        l(
            "Your economy",
            "Hands carry Grub back to the hall or a Granary. Five Hands on a seep near the hall bring in about 210 Grub a minute. Past 60 supply, upkeep cuts Grub income to 75%, so keep housing ahead of your army.",
        ),
        l(
            "Your Honor",
            "Honor rises when enemy regiments rout against yours (+5) and when you win while outnumbered (+10). It falls 5 when yours rout. Edicts need a finished Ancestor Shrine. Spend Honor on {Power1} Rice Tax (25, for 300 Grub) or {Power3} Banner of the Ancestors (35).",
        ),
        l(
            "Your army",
            "Form a line of Yari Ashigaru and Yumi Ashigaru, then add Katana Samurai to strike. Tight formation gives +15% defence while still. Keep Mounted Samurai away from bolt towers, which hit heavy riders twice as hard.",
        ),
        l(
            "Your heroes and orders",
            "Keep the Daimyo within 16 tiles of your line, since he leads the regiments there and his fall costs them 10 morale. To march in file, use Alt+right-click on the ground for a column of march.",
        ),
        l(
            "Common mistakes",
            "Letting supply reach the cap, so training waits in the queue with no room. Sending Mounted Samurai at a Ballista Yagura, which is strong against cavalry.",
        ),
    ],
    goal: "Build an Ancestor Shrine, then spend 25 Honor on {Power1} Rice Tax.",
};

const BROOD: Primer = Primer {
    tagline: "A swarm economy: cheap, weak soldiers hatched from larvae in numbers.",
    lessons: [
        l(
            "Your opening",
            "You start with a Hive, 6 Gnawers, 3 larvae and 300 Grub. Each Gnawer costs 50 Grub and one larva, so queue them while larvae last. Build a Pustule early for 8 supply.",
        ),
        l(
            "Your economy",
            "Gnawers burrow into seeps and send Grub home through root-veins. They fill a load in 87% of the normal time. Cut a Pustule and every seep beyond it stops, so guard your veins.",
        ),
        l(
            "Your larvae",
            "Each Hive or Hatchery Pit holds 3 larvae and makes one every 12 s. Gnawers hatch at a Hive. Fighters hatch at a Hatchery Pit, so build one before you need an army.",
        ),
        l(
            "Your army",
            "A Brood army fields about twice the soldiers of an equal-worth army, each one weak. Bolt towers are weak against wide lines of small soldiers, so mass your swarm in width. A Chrysalis Chamber lets tier-1 regiments cocoon into tier 2.",
        ),
        l(
            "Your heroes and orders",
            "Hire your heroes at your hero building: the Queen-in-Waiting, Devourer and Whisperer. Press {Slot5}, then click, to advance in line: the line stops to fight any enemy within 12 tiles, then marches on.",
        ),
        l(
            "Common mistakes",
            "Losing a Pustule to an enemy cuts off every seep beyond it. Expecting fighters from a Hive, since they hatch only at a Hatchery Pit.",
        ),
    ],
    goal: "Build a Hatchery Pit, then advance a swarm in line and watch how it holds the front.",
};

const CHOIR: Primer = Primer {
    tagline: "Chords and power: tune seeps with no workers and spend Resonance.",
    lessons: [
        l(
            "Your opening",
            "You start with a Spire, two Resonators, 3 Tuners and 300 Grub. Each Resonator tunes one seep with no workers, so put another on a third seep early. Tuners only build.",
        ),
        l(
            "Your economy",
            "Each Resonator tunes one seep for about 109 Grub a minute. Three Resonators within 14 tiles of each other, not in a line, form a Chord that adds 10% to 30% Grub to the seeps they tune. A Siphon tunes a vein for about 40 Marrow a minute.",
        ),
        l(
            "Resonance and power",
            "Chords charge Resonance, up to 100. {Power1} Overclock costs 20 Resonance, and {Power2} Phase Shift costs 60 and teleports selected regiments to one of your Resonators. Most Choir buildings need power from a Spire (8 tiles) or a Resonator (6 tiles).",
        ),
        l(
            "Your army",
            "Field Shardlings, Prism Lancers and Harmonic Walkers. Prism Lance beams run through up to 3 more regiments in line. Chord Obelisk bursts throw hit regiments into disorder.",
        ),
        l(
            "Your heroes and orders",
            "Hire your heroes at your Sanctum of Echoes: the Maestro, Refractor and Hollow Bell. Keep your hero within 16 tiles of your line, since his fall costs nearby regiments 10 morale. Press {Slot6} to hold a line so it fights only what reaches it.",
        ),
        l(
            "Common mistakes",
            "Building a Prism Lance or Chord Obelisk without power, since both need it. Placing any Choir building outside a Choir field, except the Spire, Resonator and Siphon.",
        ),
    ],
    goal: "Set three Resonators within 14 tiles, not in a line, and watch the Grub rise.",
};

const CONCORD: Primer = Primer {
    tagline: "Trade and undeath: caravans bring Grub home while the dead never rout.",
    lessons: [
        l(
            "Your opening",
            "You start with a Counting House, 4 Ledger Clerks, a Caravan and 350 Grub. Send the Caravan out at once to a trade post. Build a Tenement for 10 supply.",
        ),
        l(
            "Your economy",
            "Caravans carry Grub from the Counting House to a trade post. A neutral hamlet pays in full, your Waystation pays half, and an allied main building pays in full. Pay is 37 Grub plus 1.1 per tile, so a 40-tile run earns about 81 Grub.",
        ),
        l(
            "Tithe and the dead",
            "The Tithe meter holds up to 250 and gains 1 for each death within 12 tiles of a Reliquary. A hurt undead regiment near its Reliquary refills with Tithe. Keep undead within 30 tiles of a Reliquary or main building, or they crumble.",
        ),
        l(
            "Your army",
            "Bone Pikes and Gravewardens are undead and never rout; stand the living Crossbow Auditors behind them. Siege such as the Mausoleum Engine hits Fortified buildings three times as hard.",
        ),
        l(
            "Your heroes and orders",
            "The Undertaker, Magnate and Usurer are your heroes. Hire one for 200 Grub and 50 Marrow, and keep it within 16 tiles of your line. Press {Slot6} to hold undead in place, so they fight only what reaches them.",
        ),
        l(
            "Common mistakes",
            "Leaving undead more than 30 tiles from every Reliquary and main building, where they crumble. Skipping the Reliquary, so no Tithe builds up to refill your dead.",
        ),
    ],
    goal: "Send a Caravan to a neutral hamlet and to your Waystation, then compare the Grub.",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_primer_fits_its_cards() {
        for f in Faction::ALL {
            let p = primer(f);
            assert!(p.tagline.len() <= TAGLINE_MAX, "{f:?} tagline");
            assert!(crate::keys::fill(p.goal).len() <= GOAL_MAX, "{f:?} goal");
            for lesson in &p.lessons {
                assert!(lesson.title.len() <= TITLE_MAX, "{f:?} {}", lesson.title);
                assert!(
                    crate::draw::wrap(lesson.text, 1, 400).len() <= 6,
                    "{f:?} {}",
                    lesson.title
                );
                assert!(
                    crate::keys::fill(lesson.text).len() <= TEXT_MAX,
                    "{f:?} {}",
                    lesson.title
                );
                assert!(!lesson.title.is_empty() && !lesson.text.is_empty());
            }
            let all = p.lessons.iter().map(|x| x.text).collect::<String>();
            assert!(all.is_ascii(), "{f:?} has text the font can't draw");
        }
    }
}
