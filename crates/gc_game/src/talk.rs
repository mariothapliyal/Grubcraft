//! What is said in a match, as this machine shows it: chat lines and the
//! pings on the ground, from people over the network (`gc_net`) and from
//! allied computer players, on this machine alone too.

use gc_ui::match_kit::{self, ChatBox, ChatLine, LineKind, PING_LIFE_MS, PingKind};

/// Most pings on the ground at once; a new one pushes out the oldest.
const MAX_PINGS: usize = 8;

/// A ping from you or an ally, still on the ground.
#[derive(Clone, Debug)]
pub struct LivePing {
    pub id: u32,
    pub from: String,
    /// The pinger's colour.
    pub color: [u8; 4],
    pub choice: PingKind,
    /// Where, in map tiles.
    pub at: [f32; 2],
    /// When it came, on the HUD's clock (`Running::now_ms`).
    pub born_ms: u64,
}

/// The Alt+left press that may become a ping: where on the screen (UI
/// pixels, the wheel's middle) and on the map (tiles).
#[derive(Clone, Copy, Debug)]
pub struct PingPress {
    pub screen: (i32, i32),
    pub at: [f32; 2],
}

/// The talk of one match.
#[derive(Default)]
pub struct Talk {
    /// The chat box (Enter, Shift+Enter; network matches only) and the chat
    /// and ping lines so far.
    pub chat_box: ChatBox,
    pub lines: Vec<ChatLine>,
    pub pings: Vec<LivePing>,
    next_ping: u32,
    /// An Alt+left press waiting to become a ping.
    pub ping_press: Option<PingPress>,
}

impl Talk {
    /// A chat line arrived (or this player's own came back).
    pub fn hear(&mut self, from: String, color: [u8; 4], team: bool, text: String, now_ms: u64) {
        let kind = if team { LineKind::Team } else { LineKind::All };
        let line = ChatLine {
            kind,
            from,
            color,
            text,
            born_ms: now_ms,
        };
        match_kit::push_line(&mut self.lines, line);
    }

    /// A ping arrived: a marker on the ground for a few seconds, and a
    /// line in the log ("Ana: Attack here").
    pub fn ping(
        &mut self,
        from: String,
        color: [u8; 4],
        kind: PingKind,
        at: [f32; 2],
        now_ms: u64,
    ) {
        self.mark(from.clone(), color, kind, at, now_ms);
        let line = ChatLine {
            kind: LineKind::Ping,
            from,
            color,
            text: kind.label().to_string(),
            born_ms: now_ms,
        };
        match_kit::push_line(&mut self.lines, line);
    }

    /// The marker of a ping alone.
    fn mark(&mut self, from: String, color: [u8; 4], choice: PingKind, at: [f32; 2], now_ms: u64) {
        self.next_ping += 1;
        self.pings.push(LivePing {
            id: self.next_ping,
            from,
            color,
            choice,
            at,
            born_ms: now_ms,
        });
        if self.pings.len() > MAX_PINGS {
            self.pings.remove(0);
        }
    }

    /// Forget pings that have run their course.
    pub fn tidy_pings(&mut self, now_ms: u64) {
        self.pings
            .retain(|p| now_ms.saturating_sub(p.born_ms) < PING_LIFE_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pings_land_in_the_log_and_run_out() {
        let mut o = Talk::default();
        o.ping(
            "Ana".into(),
            [1, 2, 3, 255],
            PingKind::Attack,
            [10.0, 20.0],
            1_000,
        );
        o.hear("Bo".into(), [4, 5, 6, 255], true, "hi".into(), 1_500);
        assert_eq!(o.lines.len(), 2);
        assert_eq!(o.lines[0].text, "Attack here");
        assert_eq!(o.lines[0].kind, LineKind::Ping);
        assert_eq!(o.lines[1].kind, LineKind::Team);
        o.tidy_pings(1_000 + PING_LIFE_MS - 1);
        assert_eq!(o.pings.len(), 1);
        o.tidy_pings(1_000 + PING_LIFE_MS);
        assert!(o.pings.is_empty());
        for i in 0..20 {
            o.ping("Ana".into(), [0; 4], PingKind::Look, [0.0; 2], i);
        }
        assert_eq!(o.pings.len(), MAX_PINGS);
        assert_eq!(o.pings.last().unwrap().id, 21);
    }
}
