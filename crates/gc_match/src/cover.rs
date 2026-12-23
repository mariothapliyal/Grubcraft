//! The computer standing in for people who dropped out of a network match
//! (docs/11-networking.md, "Disconnects and rejoining"). Only the host
//! does this: it asks its `gc_net::Lan` which people's places nobody
//! commands (`gc_net::Lan::uncommanded`), seats a mind in each, and
//! takes the mind away again once its player is back and caught up. The
//! minds' orders reach every machine through the turns, as any computer
//! player's do, so nothing here can make two machines' worlds differ, and
//! a replay records the orders like a person's.

use gc_ai::{Difficulty, Mind, Minds};
use gc_sim::{Command, PlayerCommand, PlayerId, World};
use gc_ui::lobby::MatchStart;

/// How well the computer plays a dropped player's side: well enough to
/// hold the line, without a Warlord's rehearsals adding to the host's work.
pub const COVER_LEVEL: Difficulty = Difficulty::General;

/// A side changing hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The computer took over this player's side.
    Took(PlayerId),
    /// The computer gave this player's side back.
    Gave(PlayerId),
}

impl Change {
    /// The player whose side changed hands.
    pub fn player(self) -> PlayerId {
        match self {
            Change::Took(p) | Change::Gave(p) => p,
        }
    }
}

/// The sides the computer is playing for people who are away.
#[derive(Debug, Default)]
pub struct Cover {
    covering: Vec<PlayerId>,
}

impl Cover {
    /// Whether the computer is playing `player`'s side for them.
    pub fn covers(&self, player: PlayerId) -> bool {
        self.covering.contains(&player)
    }

    /// The sides the computer is playing for someone, in player order.
    pub fn covering(&self) -> &[PlayerId] {
        &self.covering
    }

    /// Whether [`Cover::follow`] would leave every seat as it is.
    pub fn settled(&self, away: &[PlayerId], world: &World) -> bool {
        away.iter().all(|&p| self.covers(p) || is_done(world, p))
            && self.covering.iter().all(|p| away.contains(p))
    }

    /// Follow `away` (the places nobody commands, from
    /// `gc_net::Lan::uncommanded`): seat a mind made by `seat` in each
    /// new one and take the mind out of each side whose player is back,
    /// with what it undoes first in `out` (see `Mind::hand_back`).
    /// A side taken over while the armies are still deploying is made
    /// ready there too, so the battle doesn't wait out the clock for
    /// someone who isn't there. Returns what changed, for the notices.
    pub fn follow(
        &mut self,
        away: &[PlayerId],
        world: &World,
        minds: &mut Minds,
        out: &mut Vec<PlayerCommand>,
        mut seat: impl FnMut(PlayerId) -> Mind,
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        self.covering.retain(|&p| {
            let back = !away.contains(&p);
            if back {
                if let Some(mind) = minds.remove(p) {
                    mind.hand_back(out);
                }
                changes.push(Change::Gave(p));
            }
            !back
        });
        for &p in away {
            // A side a computer player already holds (the lobby's) is left
            // be too.
            if self.covers(p) || minds.get(p).is_some() || is_done(world, p) {
                continue;
            }
            minds.add(seat(p));
            self.covering.push(p);
            changes.push(Change::Took(p));
            if world.deploying() {
                out.push(PlayerCommand {
                    player: p,
                    command: Command::Ready,
                });
            }
        }
        self.covering.sort_unstable();
        changes
    }
}

/// Whether `player`'s side is beaten or has surrendered: nobody needs to
/// play it.
fn is_done(world: &World, player: PlayerId) -> bool {
    world.is_out(player) || world.has_conceded(player)
}

/// The Field Battle mind that plays `player`'s side of `setup` for them, of
/// their faction, its temper and choices seeded from `roll`.
pub fn field_mind(setup: &MatchStart, player: PlayerId, roll: u64) -> Mind {
    let faction = setup.players[usize::from(player)].faction;
    crate::battle::field_mind(player, faction, COVER_LEVEL, roll)
}

/// The notice for everyone when the computer takes over or gives back
/// `name`'s side.
pub fn notice(change: Change, name: &str) -> String {
    match change {
        Change::Took(_) => format!(
            "The computer ({}) is playing {name}'s side until they are back.",
            COVER_LEVEL.name()
        ),
        Change::Gave(_) => format!("{name} has caught up and commands their side again."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_ai::terrain::Terrain;

    #[test]
    fn nothing_is_left_to_do_for_someone_who_surrendered_and_left() {
        // Two sides against two.
        let (_, mut world) = crate::rebuild::tests::drill();
        world.tick(&[PlayerCommand {
            player: 1,
            command: Command::Concede,
        }]);
        assert!(world.has_conceded(1));
        let mut cover = Cover::default();
        let mut minds = Minds::new(Terrain::open(64));
        let mut follow = |cover: &mut Cover, away: &[PlayerId]| {
            let seat = |p| crate::battle::field_mind(p, gc_ai::Faction::ALL[0], COVER_LEVEL, 1);
            let changes = cover.follow(away, &world, &mut minds, &mut Vec::new(), seat);
            assert!(cover.settled(away, &world), "it would be asked for ever");
            changes
        };
        assert!(cover.settled(&[], &world));
        assert!(cover.settled(&[1], &world), "surrendered");
        assert!(!cover.settled(&[1, 2], &world));
        assert_eq!(follow(&mut cover, &[1, 2]), [Change::Took(2)]);
        assert_eq!(cover.covering(), [2]);
        assert!(!cover.settled(&[1], &world), "2 is back");
        assert_eq!(follow(&mut cover, &[1]), [Change::Gave(2)]);
    }
}
