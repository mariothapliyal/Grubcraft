//! A tip for the loading screen. Every one is a rule of the game that
//! docs/quick-reference.md states, so a change to a rule changes its tip.

use gc_ui::lobby::GameMode;

const ANY: [&str; 12] = [
    "Only the men who touch the enemy strike: a longer line brings more blades to bear than a deeper block.",
    "Blows on the flank and the rear kill faster, and a regiment losing men fast is a regiment about to run.",
    "The tick on a regiment's health bar is its breaking point. Until it is down to that, it will not run.",
    "A general rides with one regiment on each side. When he falls, every regiment near him loses heart.",
    "Archers aim where a marching block will be. Halt it, turn it or change its pace and part of the volley misses.",
    "Press {Report} at any time for the match report: income, army value and the biggest battles so far.",
    "At night an unlit regiment in the open is seen only from close by. Torches ({Slot10}) light the way, and give it away.",
    "Fire runs with the wind, and wet ground stops it. Woods where an enemy hides burn like any others.",
    "Inside a river's bend there is water on three sides: one way in to hold, and one way out to lose.",
    "Nobody sees over a hill. Keep a reserve on the far slope, and send someone up yours to look.",
    "A ring on the ground marks where an enemy was last seen. Whoever went behind that ridge may still be there.",
    "Hover any regiment to see what it is doing, how its nerve holds, and why.",
];

const CONQUEST: [&str; 11] = [
    "Upkeep takes a quarter of your Grub once your army is past 60 supply, and nearly half past 100.",
    "Repairs are free: a worker on a damaged wall costs you nothing but his time.",
    "A regiment short of men refills beside your hall once it has stood out of the fight for three seconds.",
    "Close a ring of walls, gates and cliffs round your hall and it becomes a Walled Town, whose buildings take a quarter less harm.",
    "Blast towers cannot hit anything close under them. Keep troops at their feet.",
    "Press {Slot12} on a finished tower, from tier 2, for half as many hit points again and four tiles more range.",
    "A broken regiment caught with no friend near gives itself up. Buy it back with Ransom, or take enemies into your own army with Recruit.",
    "Heroes grow from every enemy that dies near them, and a fallen hero comes back at the level he had.",
    "A veteran regiment wiped out leaves its standard. Bring it home and the next of its kind starts as a veteran.",
    "Long heavy rain shuts the fords. Troops caught in one are lost to the river.",
    "Troops sent over a flooded river wait by the bank, and cross when a ford opens or a bridge goes up.",
];

const SIEGE: [&str; 8] = [
    "The attackers win when they have held the keep for two minutes. The defenders win when the clock runs out.",
    "Siege engines are trained at the attackers' main building. March an army ahead of them.",
    "A Siege is won one holding at a time: each one the attackers take brings them supply and Grub.",
    "Defenders share their walls: any of them can mend a work, whoever's it is.",
    "Your war council's great moves are under the Siege panel. A full war chest wins nothing.",
    "Digging under your wall? Stand foot soldiers over the ring for ten seconds and the mine is found.",
    "The defenders are shut in and their stores run down: they are strongest at the start of a Siege and hungriest at its end.",
    "Once an act has fallen its ground is lost for good. Drive the attackers off it before it does.",
];

/// The tip number `n` for a match of `mode` (`None`: no match from the
/// lobby).
pub(crate) fn pick(mode: Option<GameMode>, n: u64) -> &'static str {
    let own: &[&str] = match mode {
        Some(GameMode::Conquest) => &CONQUEST,
        Some(GameMode::Siege) => &SIEGE,
        Some(GameMode::FieldBattle) | None => &[],
    };
    let k = (n % (own.len() + ANY.len()) as u64) as usize;
    own.iter().chain(&ANY).nth(k).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tip comes up, and only where its rule holds.
    #[test]
    fn each_mode_has_its_own_tips() {
        let all = |mode| (0..40).map(|n| pick(mode, n)).collect::<Vec<_>>();
        let conquest = all(Some(GameMode::Conquest));
        assert!(CONQUEST.iter().chain(&ANY).all(|t| conquest.contains(t)));
        assert!(!conquest.contains(&SIEGE[0]));
        let field = all(Some(GameMode::FieldBattle));
        assert!(ANY.iter().all(|t| field.contains(t)));
        assert!(!field.contains(&CONQUEST[0]));
    }

    /// The numbers a tip gives are the rules'.
    #[test]
    fn the_siege_tips_say_the_rules_numbers() {
        assert_eq!(gc_sim::siege::KEEP_HOLD_SECS, 120, "{}", SIEGE[0]);
        assert_eq!(gc_sim::council::COUNTERMINE_SECS, 10, "{}", SIEGE[5]);
    }
}
