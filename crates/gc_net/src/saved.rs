//! A match's start as its recording keeps it (`gc_replay::Header::resume`),
//! so the game can seat everyone again and go on with the match: the same
//! bytes the host starts one with, under the protocol they are in.

use gc_ui::lobby::MatchStart;

use crate::proto::{Msg, PROTOCOL};

/// The lobby `start` came from, and what its computer players' tempers were
/// rolled with.
pub fn write_start(start: &MatchStart, roll: u64) -> Vec<u8> {
    let msg = Msg::Start {
        map_hash: 0,
        settings: start.settings.clone(),
        players: start.players.clone(),
        you: start.local_player as u8,
        input_delay: 0,
        pass: 0,
        id: start.id,
    };
    let mut bytes = vec![PROTOCOL];
    bytes.extend(roll.to_le_bytes());
    bytes.extend(msg.encode());
    bytes
}

/// The start and roll [`write_start`] wrote, with no seed (the recording
/// has it); `None` for bytes this build can't read, another build's
/// included.
pub fn read_start(bytes: &[u8]) -> Option<(MatchStart, u64)> {
    let (&protocol, rest) = bytes.split_first()?;
    let (&roll, msg) = rest.split_first_chunk()?;
    if protocol != PROTOCOL {
        return None;
    }
    match Msg::decode(msg)? {
        Msg::Start {
            settings,
            players,
            you,
            id,
            ..
        } => {
            let start = MatchStart {
                settings,
                players,
                local_player: usize::from(you),
                seed: None,
                id,
            };
            Some((start, u64::from_le_bytes(roll)))
        }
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
            id: 1 << 63,
        };
        let bytes = write_start(&start, u64::MAX - 7);
        let (back, roll) = read_start(&bytes).expect("readable");
        assert_eq!(roll, u64::MAX - 7);
        assert_eq!(back.settings, start.settings);
        assert_eq!(back.players, start.players);
        assert_eq!((back.local_player, back.seed), (1, None));
        assert_eq!(back.id, start.id);
        // Another build's, a cut one, and none at all.
        let mut other = bytes.clone();
        other[0] ^= 1;
        assert!(read_start(&other).is_none());
        assert!(read_start(&bytes[..bytes.len() - 3]).is_none());
        assert!(read_start(&[]).is_none());
    }
}
