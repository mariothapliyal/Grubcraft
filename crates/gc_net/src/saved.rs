//! A match's start as its recording keeps it (`gc_replay::Header::lobby`),
//! so the game can seat everyone again and go on with the match: the same
//! bytes the host starts one with, under the protocol they are in.

use gc_ui::lobby::MatchStart;

use crate::proto::{Msg, PROTOCOL};

/// The lobby `start` came from.
pub fn write_start(start: &MatchStart) -> Vec<u8> {
    let msg = Msg::Start {
        map_hash: 0,
        settings: start.settings.clone(),
        players: start.players.clone(),
        you: start.local_player as u8,
        input_delay: 0,
    };
    let mut bytes = vec![PROTOCOL];
    bytes.extend(msg.encode());
    bytes
}

/// The start [`write_start`] wrote, with no seed (the recording has it);
/// `None` for bytes this build can't read, another build's included.
pub fn read_start(bytes: &[u8]) -> Option<MatchStart> {
    let (&protocol, msg) = bytes.split_first()?;
    if protocol != PROTOCOL {
        return None;
    }
    match Msg::decode(msg)? {
        Msg::Start {
            settings,
            players,
            you,
            ..
        } => Some(MatchStart {
            settings,
            players,
            local_player: usize::from(you),
            seed: None,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_ui::lobby::{GameMode, LobbySettings, Slot, SlotKind};

    #[test]
    fn a_start_is_read_back_as_it_was_written() {
        let slot = |name: &str, kind| Slot {
            name: name.into(),
            kind,
            ..Slot::open(2)
        };
        let start = MatchStart {
            settings: LobbySettings {
                mode: GameMode::Conquest,
                map: 3,
                map_seed: 77,
                ..LobbySettings::default()
            },
            players: vec![slot("AI 1", SlotKind::Ai), slot("Mario", SlotKind::Human)],
            local_player: 1,
            seed: Some(5),
        };
        let bytes = write_start(&start);
        let back = read_start(&bytes).expect("readable");
        assert_eq!(back.settings, start.settings);
        assert_eq!(back.players, start.players);
        assert_eq!((back.local_player, back.seed), (1, None));
        // Another build's, a cut one, and none at all.
        let mut other = bytes.clone();
        other[0] ^= 1;
        assert!(read_start(&other).is_none());
        assert!(read_start(&bytes[..bytes.len() - 3]).is_none());
        assert!(read_start(&[]).is_none());
    }
}
