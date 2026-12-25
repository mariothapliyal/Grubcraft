//! News, objectives and refusals, each with a panel of its own over the
//! battlefield. Docs: docs/08-ui-ux.md#news-objectives-and-refusals.
//!
//! The game says what happened ([`Feed::push`]), what it would not do
//! ([`Feed::refuse`]) and what decides the match ([`Objective`]); this keeps
//! the last of the news, and draws the strips under the faction power
//! buttons, the log, the banners under the top bar and the refusal above the
//! command bar.

use std::collections::VecDeque;

use crate::alerts::AlertKind;
use crate::draw::{Color, DrawList, LINE_H, Rect, fit, text_width, wrap};
use crate::hud::{HudInput, HudLayout};
use crate::icons;
use crate::powers;
use crate::ui::{Press, theme};

/// How long a strip shows, and one of news that matters for longer.
pub const LIFE_MS: u64 = 8_000;
pub const LONG_LIFE_MS: u64 = 12_000;
/// A strip fades out over this, at the end of its life.
const FADE_MS: u64 = 1_000;
/// The same words again within this count up instead of adding a strip.
pub const REPEAT_MS: u64 = 3_000;
/// Most strips at once.
pub const STRIPS: usize = 4;
/// Most lines of a strip; the log has all of a longer one.
const STRIP_LINES: usize = 4;
/// Lines the log keeps.
pub const LOG_KEEP: usize = 50;
/// How long a refusal shows.
pub const REFUSAL_MS: u64 = 2_500;
/// Most objective banners at once.
const BANNERS: usize = 2;
/// The seconds left at which a countdown is heard.
const WARNINGS: [u32; 3] = [60, 30, 10];

const STRIP_W: i32 = 372;
/// The column starts this far in from the left, clear of an alert badge.
const INDENT: i32 = 40;
const GAP: i32 = 4;
const PAD: i32 = 6;
const EDGE_W: i32 = 5;
const ICON: i32 = 12;
/// Room kept at a strip's right for "x12".
const COUNT_W: i32 = 30;
const LOG_W: i32 = 56;
const LOG_H: i32 = 20;
const LOG_PANEL_W: i32 = 440;
const LOG_PANEL_H: i32 = 400;
/// Room for a match time in the log.
const TIME_W: i32 = 46;
const BANNER_W: i32 = 420;

const WIDGET_LOG: u32 = 1;
const WIDGET_REPORT: u32 = 2;
const WIDGET_WATCH: u32 = 3;
const WIDGET_STRIP: u32 = 1 << 16;
const WIDGET_ROW: u32 = 2 << 16;

/// One thing that happened, or that a tool said.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub kind: AlertKind,
    pub text: String,
    /// Where on the map, in tiles, if it has a place.
    pub at: Option<[f32; 2]>,
}

impl News {
    pub fn new(kind: AlertKind, text: impl Into<String>) -> News {
        News {
            kind,
            text: text.into(),
            at: None,
        }
    }

    pub fn at(mut self, at: impl Into<[f32; 2]>) -> News {
        self.at = Some(at.into());
        self
    }
}

/// A line of the log.
#[derive(Clone, Debug)]
pub struct Entry {
    id: u32,
    pub news: News,
    /// When it was last said, on the HUD's clock.
    said_ms: u64,
    /// The match time it was last said, in seconds.
    pub match_secs: u32,
    /// How many times running it was said.
    pub count: u32,
    dismissed: bool,
}

impl Entry {
    fn life(&self) -> u64 {
        match self.news.kind {
            AlertKind::Titan | AlertKind::Siege | AlertKind::Player => LONG_LIFE_MS,
            _ => LIFE_MS,
        }
    }

    /// How solid its strip is at `now`, 0 once it is gone.
    fn solid(&self, now: u64) -> f32 {
        let age = now.saturating_sub(self.said_ms);
        if self.dismissed || age >= self.life() {
            0.0
        } else {
            ((self.life() - age) as f32 / FADE_MS as f32).min(1.0)
        }
    }
}

/// Something that decides the match, on a banner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Objective {
    /// Which it is, the same from one frame to the next.
    pub key: u32,
    pub kind: Option<AlertKind>,
    pub text: String,
    /// How full its bar is, in thousandths; no bar without.
    pub bar: Option<u16>,
    /// Seconds left on its countdown.
    pub left_secs: Option<u32>,
    /// The countdown stands still, or runs back: drawn in another colour.
    pub waits: bool,
    /// Lower is more urgent.
    pub urgency: u8,
    /// The viewer is out of the match: offer the report, or to watch on.
    pub out: bool,
}

/// What the player asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NewsEvent {
    /// Look at a place, in tiles.
    Jump([f32; 2]),
    /// Open the match report.
    Report,
}

/// What the panels are drawn round, each frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct NewsView<'a> {
    pub screen: (i32, i32),
    /// Faction power buttons showing.
    pub powers: usize,
    /// Cards and panels over the battlefield to keep clear of.
    pub avoid: &'a [Rect],
    /// The large map, one of `avoid`, while it is open. It opens under the
    /// banners ([`Feed::banner_foot`]), so they don't move out of its way.
    pub big_map: Option<Rect>,
    pub objectives: &'a [Objective],
    /// The line about the replay on show.
    pub replay: Option<&'a str>,
}

/// The news kept, and the panels' own state.
#[derive(Default)]
pub struct Feed {
    entries: VecDeque<Entry>,
    refusal: Option<(String, u64)>,
    next_id: u32,
    log_open: bool,
    /// Log lines scrolled past, from the newest.
    scroll: usize,
    wheel: f32,
    /// "Watch on" was pressed: the "You are out" banner stays away.
    watching_on: bool,
    /// Seconds left on each countdown last seen.
    counting: Vec<(u32, u32)>,
    press: Press,
    over: Vec<Rect>,
    /// The foot of the banners in the last frame, from the field's top.
    banner_foot: i32,
}

impl Feed {
    /// Take in `news` at `now` (the HUD's clock) and `match_secs` into the
    /// match.
    pub fn push(&mut self, news: News, now: u64, match_secs: u32) {
        let again = self.entries.iter().position(|e| {
            e.news.text == news.text && now.saturating_sub(e.said_ms) <= REPEAT_MS && !e.dismissed
        });
        let (id, count) = match again.and_then(|i| self.entries.remove(i)) {
            Some(e) => (e.id, e.count + 1),
            None => {
                self.next_id = (self.next_id + 1) & 0xFFFF;
                (self.next_id, 1)
            }
        };
        if self.entries.len() >= LOG_KEEP {
            // What a tool said goes before what happened.
            let note = |e: &Entry| e.news.kind == AlertKind::Note;
            let oldest = self.entries.iter().position(note).unwrap_or(0);
            self.entries.remove(oldest);
        }
        self.entries.push_back(Entry {
            id,
            news,
            said_ms: now,
            match_secs,
            count,
            dismissed: false,
        });
    }

    /// Say why something just tried can't be done, in place of the last such
    /// line.
    pub fn refuse(&mut self, text: impl Into<String>, now: u64) {
        self.refusal = Some((text.into(), now));
    }

    /// The refusal showing at `now`.
    pub fn refusal(&self, now: u64) -> Option<&str> {
        (self.refusal.as_ref())
            .filter(|(_, at)| now.saturating_sub(*at) < REFUSAL_MS)
            .map(|(text, _)| text.as_str())
    }

    /// The strips showing at `now`, oldest first. Only the newest note has
    /// one, so that no run of them pushes news away.
    pub fn strips(&self, now: u64) -> Vec<&Entry> {
        let mut noted = false;
        let mut out: Vec<&Entry> = (self.entries.iter().rev())
            .filter(|e| e.solid(now) > 0.0)
            .filter(|e| e.news.kind != AlertKind::Note || !std::mem::replace(&mut noted, true))
            .take(STRIPS)
            .collect();
        out.reverse();
        out
    }

    /// Everything kept, oldest first.
    pub fn log(&self) -> impl DoubleEndedIterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn log_open(&self) -> bool {
        self.log_open
    }

    /// Shut the log; false if it was shut.
    pub fn close_log(&mut self) -> bool {
        std::mem::take(&mut self.log_open)
    }

    /// Whether the mouse at `mouse` belongs to these panels.
    pub fn wants(&self, mouse: (i32, i32)) -> bool {
        self.over.iter().any(|r| r.contains(mouse.0, mouse.1))
    }

    /// How many pixels of the field's top the banners take, 0 for none.
    pub fn banner_foot(&self) -> i32 {
        self.banner_foot
    }

    /// The panels aren't drawn this frame: they take no mouse.
    pub fn hide(&mut self) {
        self.over.clear();
        self.banner_foot = 0;
        self.press = Press::default();
    }

    /// The wheel over the log, `steps` notches, down being older.
    pub fn scroll(&mut self, steps: f32) {
        self.wheel += steps;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        let last = self.entries.len().saturating_sub(1);
        self.scroll = (self.scroll as i64 + whole as i64).clamp(0, last as i64) as usize;
    }

    /// The objectives banners are drawn for: the most urgent first, at most
    /// two.
    pub fn banners<'a>(&self, objectives: &'a [Objective]) -> Vec<&'a Objective> {
        let mut out: Vec<&Objective> = (objectives.iter())
            .filter(|o| !(o.out && self.watching_on))
            .collect();
        out.sort_by_key(|o| o.urgency);
        out.truncate(BANNERS);
        out
    }

    /// Whether a countdown has just come to 60, 30 or 10 seconds left.
    pub fn countdown(&mut self, objectives: &[Objective]) -> bool {
        let mut heard = false;
        for o in objectives {
            let Some(left) = o.left_secs else { continue };
            let before = self.counting.iter().find(|c| c.0 == o.key).map(|c| c.1);
            if let Some(before) = before {
                heard |= WARNINGS.iter().any(|&w| before > w && left <= w);
            }
        }
        self.counting.clear();
        (self.counting).extend((objectives.iter()).filter_map(|o| Some((o.key, o.left_secs?))));
        heard
    }

    /// Draw everything and report what was clicked.
    pub fn frame(
        &mut self,
        draw: &mut DrawList,
        input: HudInput,
        view: NewsView,
        events: &mut Vec<NewsEvent>,
    ) {
        self.over.clear();
        let field = HudLayout::new(view.screen).field;
        let under_banners = self.draw_top(draw, field, input, &view, events);
        self.banner_foot = under_banners.map_or(0, |r| r.bottom() - field.y);
        let column = feed_column(field, &view, under_banners);
        self.draw_strips(draw, column, input, events);
        if self.log_open {
            self.draw_log(draw, field, column, input, events);
        }
        if let Some(text) = self.refusal(input.now_ms) {
            draw_refusal(draw, view.screen, view.avoid, text);
        }
        self.press.end_frame(input.left_released);
    }

    /// The replay's strip and the objective banners, one under another in the
    /// top bar's middle. Returns where they stand.
    fn draw_top(
        &mut self,
        draw: &mut DrawList,
        field: Rect,
        input: HudInput,
        view: &NewsView,
        events: &mut Vec<NewsEvent>,
    ) -> Option<Rect> {
        let banners = self.banners(view.objectives);
        if view.replay.is_none() && banners.is_empty() {
            return None;
        }
        let w = BANNER_W.min(field.w - 16);
        // Under the power buttons and whatever else stands there.
        let is_map = |r: &&Rect| view.big_map.is_some_and(|m| r.intersect(m) == Some(m));
        let blocks: Vec<Rect> = (powers::row_rect(field, view.powers).into_iter())
            .chain(view.avoid.iter().filter(|r| !is_map(r)).copied())
            .collect();
        let (x, mut y) = banner_place(field, w, &blocks);
        let top = y;
        // Across: the replay's line may be wider than a banner.
        let (mut from, mut to) = (x, x + w);
        if let Some(line) = view.replay {
            let middle = x + w / 2;
            let beside = (blocks.iter())
                .filter(|a| a.y < y + 2 * LINE_H && a.bottom() > y)
                .map(|a| (a.x - middle).max(middle - a.right()));
            // Half the room there is about the middle.
            let edge = (middle - field.x).min(field.right() - middle);
            let half = beside.fold(edge, i32::min) - GAP;
            let lines = wrap(line, 1, (2 * half - 24).max(w - 24));
            let tw = (lines.iter()).map(|l| text_width(l, 1)).max().unwrap_or(0) + 24;
            let tall = lines.len() as i32 * LINE_H + 6;
            let r = Rect::new(middle - tw / 2, y, tw, tall);
            panel(draw, r, 1.0);
            for (k, line) in lines.iter().enumerate() {
                let row = Rect::new(r.x, r.y + 3 + k as i32 * LINE_H, r.w, LINE_H);
                draw.text_centered(row, 1, theme::INK, line);
            }
            self.over.push(r);
            (from, to) = (from.min(r.x), to.max(r.right()));
            y = r.bottom() + GAP;
        }
        let mut watch_on = false;
        for o in banners {
            let time = o.left_secs.map(|s| format!("{}:{:02}", s / 60, s % 60));
            let time_w = time.as_deref().map_or(0, |t| text_width(t, 1) + 10);
            let icon_w = if o.kind.is_some() { ICON + 8 } else { 0 };
            let lines = wrap(&o.text, 1, w - 2 * PAD - 8 - icon_w - time_w);
            let text_h = lines.len() as i32 * LINE_H;
            let h = 2 * PAD
                + text_h
                + if o.bar.is_some() { 10 } else { 0 }
                + if o.out { 32 } else { 0 };
            let r = Rect::new(x, y, w, h);
            panel(draw, r, 1.0);
            draw.border(r.inset(3), 1, theme::WELD);
            let mut tx = r.x + PAD + 4;
            if let Some(kind) = o.kind {
                let at = Rect::new(tx, r.y + PAD + 2, ICON, ICON);
                icons::icon(draw, at, kind.icon(), kind.color());
                tx += icon_w;
            }
            for (k, line) in lines.iter().enumerate() {
                draw.text_bold(tx, r.y + PAD + k as i32 * LINE_H, 1, theme::INK, line);
            }
            if let Some(t) = &time {
                let right = r.right() - PAD - 4 - text_width(t, 1);
                draw.text_bold(right, r.y + PAD, 1, theme::MADDER_INK, t);
            }
            let mut under = r.y + PAD + text_h;
            let bar = if o.waits { theme::WELD } else { theme::MADDER };
            if let Some(full) = o.bar {
                let track = Rect::new(r.x + PAD + 4, under + 3, r.w - 2 * PAD - 8, 6);
                draw.rect(track, theme::LINE);
                let filled = track.w * i32::from(full.min(1000)) / 1000;
                draw.rect(Rect::new(track.x, track.y, filled, track.h), bar);
                draw.border(track, 1, theme::EDGE);
                under += 10;
            }
            if o.out {
                let bw = 132;
                let left = r.x + (r.w - 2 * bw - 8) / 2;
                for (k, (id, label)) in
                    [(WIDGET_REPORT, "Match report"), (WIDGET_WATCH, "Watch on")]
                        .into_iter()
                        .enumerate()
                {
                    let b = Rect::new(left + k as i32 * (bw + 8), under + 6, bw, 24);
                    if self.button(draw, id, b, label, input) {
                        match id {
                            WIDGET_REPORT => events.push(NewsEvent::Report),
                            _ => watch_on = true,
                        }
                    }
                }
            }
            self.over.push(r);
            y = r.bottom() + GAP;
        }
        self.watching_on |= watch_on;
        Some(Rect::new(from, top, to - from, y - top))
    }

    fn button(
        &mut self,
        draw: &mut DrawList,
        id: u32,
        r: Rect,
        label: &str,
        input: HudInput,
    ) -> bool {
        let hot = r.contains(input.mouse.0, input.mouse.1);
        let (clicked, _) =
            self.press
                .widget(id, r, input.mouse, input.left_pressed, input.left_released);
        draw.boxed(r, if hot { theme::WELD_HI } else { theme::WELD }, 2);
        draw.text_centered(r, 1, theme::EDGE, label);
        clicked
    }

    fn draw_strips(
        &mut self,
        draw: &mut DrawList,
        column: Rect,
        input: HudInput,
        events: &mut Vec<NewsEvent>,
    ) {
        if self.entries.is_empty() {
            return;
        }
        let log = Rect::new(column.x, column.y, LOG_W, LOG_H);
        if self.button(draw, WIDGET_LOG, log, "Log", input) {
            self.log_open = !self.log_open;
            self.scroll = 0;
        }
        self.over.push(log);
        if self.log_open {
            return;
        }
        // The newest that fit, then drawn oldest first.
        let mut room = column.bottom() - log.bottom() - GAP;
        let mut shown = Vec::new();
        for e in self.strips(input.now_ms).into_iter().rev() {
            let lines = strip_lines(e, column.w);
            let h = lines.len() as i32 * LINE_H + 2 * PAD;
            if h > room {
                break;
            }
            room -= h + GAP;
            shown.push((
                e.id,
                e.news.clone(),
                e.count,
                e.solid(input.now_ms),
                lines,
                h,
            ));
        }
        let mut y = log.bottom() + GAP;
        let mut dismissed = None;
        for (id, news, count, solid, lines, h) in shown.into_iter().rev() {
            let r = Rect::new(column.x, y, column.w, h);
            y = r.bottom() + GAP;
            let hot = r.contains(input.mouse.0, input.mouse.1);
            let (clicked, _) = self.press.widget(
                WIDGET_STRIP + id,
                r,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if clicked && let Some(at) = news.at {
                events.push(NewsEvent::Jump(at));
            }
            if hot && input.right_pressed {
                dismissed = Some(id);
            }
            panel(draw, r, solid);
            if hot && news.at.is_some() {
                draw.border(r.inset(2), 1, faded(theme::WELD, solid));
            }
            let edge = Rect::new(r.x + 2, r.y + 2, EDGE_W, r.h - 4);
            draw.rect(edge, faded(news.kind.color(), solid));
            let at = Rect::new(edge.right() + PAD, r.y + PAD + 2, ICON, ICON);
            icons::icon(draw, at, news.kind.icon(), faded(theme::INK, solid));
            let tx = at.right() + PAD;
            for (k, line) in lines.iter().enumerate() {
                let ly = r.y + PAD + k as i32 * LINE_H;
                draw.text(tx, ly, 1, faded(theme::INK, solid), line);
            }
            if count > 1 {
                let times = format!("x{count}");
                let cx = r.right() - PAD - text_width(&times, 1);
                draw.text_bold(cx, r.y + PAD, 1, faded(theme::MADDER_INK, solid), &times);
            }
            self.over.push(r);
        }
        if let Some(id) = dismissed
            && let Some(e) = self.entries.iter_mut().find(|e| e.id == id)
        {
            e.dismissed = true;
        }
    }

    fn draw_log(
        &mut self,
        draw: &mut DrawList,
        field: Rect,
        column: Rect,
        input: HudInput,
        events: &mut Vec<NewsEvent>,
    ) {
        let y = column.y + LOG_H + GAP;
        let w = LOG_PANEL_W.min(field.right() - column.x - 8);
        let h = LOG_PANEL_H.min(field.bottom() - y - 4);
        let r = Rect::new(column.x, y, w, h);
        panel(draw, r, 1.0);
        self.over.push(r);
        let older = self.entries.len().saturating_sub(self.scroll);
        let mut ly = r.y + PAD;
        let mut shown = 0;
        for e in self.entries.iter().rev().skip(self.scroll) {
            let room = w - 2 * PAD - TIME_W - ICON - PAD - COUNT_W;
            let lines = wrap(&e.news.text, 1, room);
            let tall = lines.len() as i32 * LINE_H + 4;
            if ly + tall > r.bottom() - LINE_H - 2 {
                break;
            }
            let row = Rect::new(r.x + 3, ly - 2, w - 6, tall);
            let (clicked, _) = self.press.widget(
                WIDGET_ROW + e.id,
                row,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if let Some(at) = e.news.at {
                if row.contains(input.mouse.0, input.mouse.1) {
                    draw.rect(row, theme::CLOTH_HOT);
                }
                if clicked {
                    events.push(NewsEvent::Jump(at));
                }
            }
            let time = format!("{}:{:02}", e.match_secs / 60, e.match_secs % 60);
            draw.text(r.x + PAD, ly, 1, theme::INK_MUTED, &time);
            let at = Rect::new(r.x + PAD + TIME_W, ly + 2, ICON, ICON);
            icons::icon(draw, at, e.news.kind.icon(), e.news.kind.color());
            for (k, line) in lines.iter().enumerate() {
                draw.text(
                    at.right() + PAD,
                    ly + k as i32 * LINE_H,
                    1,
                    theme::INK,
                    line,
                );
            }
            if e.count > 1 {
                let times = format!("x{}", e.count);
                let cx = r.right() - PAD - text_width(&times, 1);
                draw.text_bold(cx, ly, 1, theme::MADDER_INK, &times);
            }
            ly += tall;
            shown += 1;
        }
        let rest = older - shown;
        let foot = if rest > 0 {
            format!("{rest} older: scroll with the wheel. Esc closes")
        } else {
            "Click a line to look there. Esc closes".to_string()
        };
        let line = Rect::new(r.x, r.bottom() - LINE_H - 4, r.w, LINE_H);
        draw.text_centered(line, 1, theme::INK_MUTED, &fit(&foot, 1, w - 2 * PAD));
    }
}

/// A strip's words, on up to [`STRIP_LINES`] lines.
fn strip_lines(e: &Entry, width: i32) -> Vec<String> {
    let counted = if e.count > 1 { COUNT_W } else { 0 };
    let room = width - EDGE_W - ICON - 4 * PAD - counted;
    let mut lines = wrap(&e.news.text, 1, room);
    if lines.len() > STRIP_LINES {
        let rest = lines.split_off(STRIP_LINES - 1).join(" ");
        lines.push(fit(&rest, 1, room));
    }
    lines
}

/// Where the banners' column of width `w` starts: in the `field`'s middle
/// under whatever of `blocks` stands there, or beside one of them where that
/// keeps it higher.
fn banner_place(field: Rect, w: i32, blocks: &[Rect]) -> (i32, i32) {
    let middle = field.x + (field.w - w) / 2;
    let under = |x: i32| {
        let mut y = field.y + GAP + 2;
        for r in blocks {
            if r.x < x + w && r.right() > x && r.y <= y + 40 {
                y = y.max(r.bottom() + GAP);
            }
        }
        y
    };
    (blocks.iter())
        .flat_map(|r| [r.x - GAP - w, r.right() + GAP])
        .filter(|&x| x >= field.x + 8 && x + w <= field.right() - 8)
        .chain([middle])
        .map(|x| (x, under(x)))
        .min_by_key(|&(x, y)| (y, (x - middle).abs()))
        .unwrap_or((middle, under(middle)))
}

/// Where the log button stands with nothing in its way, under a row of
/// `powers` buttons.
pub(crate) fn log_place(field: Rect, powers: usize) -> Rect {
    let under = if powers > 0 { powers::ROW_BOTTOM } else { 8 };
    Rect::new(field.x + INDENT, field.y + under, LOG_W, LOG_H)
}

/// Where the log button and the strips stand: down the left, under the power
/// buttons, clear of the cards and banners.
fn feed_column(field: Rect, view: &NewsView, banners: Option<Rect>) -> Rect {
    let least = LOG_H + GAP + 2 * (2 * LINE_H + 2 * PAD + GAP);
    let w = STRIP_W.min(field.w - INDENT - 8);
    let log = log_place(field, view.powers);
    let blocks: Vec<Rect> = (view.avoid.iter().copied()).chain(banners).collect();
    let span = |x: i32| {
        let mut top = log.y;
        let mut bottom = field.bottom() - 8;
        let across = |r: &&Rect| r.x < x + w && r.right() > x;
        // Below what starts at the top, above what stands lower down.
        for r in blocks.iter().filter(across) {
            if r.y <= top + least {
                top = top.max(r.bottom() + GAP);
            } else {
                bottom = bottom.min(r.y - GAP);
            }
        }
        Rect::new(x, top, w, (bottom - top).max(0))
    };
    let here = span(log.x);
    if here.h >= least {
        return here;
    }
    // Too little room there: beside what is in the way.
    let beside = (blocks.iter())
        .filter(|r| r.x < here.right() && r.right() > here.x)
        .map(Rect::right)
        .max()
        .unwrap_or(here.x);
    let there = span((beside + 8).min(field.right() - w - 8));
    if there.h > here.h { there } else { here }
}

/// `r` moved up until it touches none of `avoid`, or where it is if that
/// would take it above `top`.
fn lifted_clear(r: Rect, avoid: &[Rect], top: i32) -> Rect {
    let mut up = r;
    while let Some(under) = avoid.iter().find(|a| a.intersect(up).is_some()) {
        up.y = under.y - up.h - GAP;
    }
    if up.y < top { r } else { up }
}

/// Where the refusal of `lines` stands: over the command bar's middle, above
/// whatever of `avoid` is there.
fn refusal_rect(screen: (i32, i32), avoid: &[Rect], lines: &[String]) -> Rect {
    let widest = lines.iter().map(|l| text_width(l, 1)).max().unwrap_or(0);
    let (w, h) = (widest + 24, lines.len() as i32 * LINE_H + 8);
    let field = HudLayout::new(screen).field;
    let home = Rect::new((screen.0 - w) / 2, field.bottom() - h - 6, w, h);
    lifted_clear(home, avoid, field.y)
}

fn draw_refusal(draw: &mut DrawList, screen: (i32, i32), avoid: &[Rect], text: &str) {
    let lines = wrap(text, 1, screen.0 - 64);
    let r = refusal_rect(screen, avoid, &lines);
    panel(draw, r, 1.0);
    for (k, line) in lines.iter().enumerate() {
        let row = Rect::new(r.x, r.y + 4 + k as i32 * LINE_H, r.w, LINE_H);
        draw.text_centered(row, 1, theme::BAD_INK, line);
    }
}

fn faded(c: Color, solid: f32) -> Color {
    [c[0], c[1], c[2], (f32::from(c[3]) * solid) as u8]
}

/// A dark leather card in a thin frame.
fn panel(draw: &mut DrawList, r: Rect, solid: f32) {
    draw.rect(
        Rect::new(r.x + 2, r.y + 2, r.w, r.h),
        faded([20, 12, 6, 90], solid),
    );
    draw.rect(r, faded(theme::GROUND, solid));
    draw.border(r, 2, faded(theme::EDGE, solid));
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "A great storm has broken over the hills: a catastrophic flood is coming \
                        down the river. Get off the river and its banks";

    fn news(text: &str) -> News {
        News::new(AlertKind::Camp, text)
    }

    fn frame(feed: &mut Feed, view: NewsView, input: HudInput) -> (DrawList, Vec<NewsEvent>) {
        let (mut draw, mut events) = (DrawList::default(), Vec::new());
        feed.frame(&mut draw, input, view, &mut events);
        (draw, events)
    }

    fn view(screen: (i32, i32)) -> NewsView<'static> {
        NewsView {
            screen,
            powers: 4,
            ..NewsView::default()
        }
    }

    /// The strips as drawn: everything the mouse is kept from but the log
    /// button.
    fn strips(feed: &Feed) -> Vec<Rect> {
        feed.over.iter().filter(|r| r.w > LOG_W).copied().collect()
    }

    fn click(r: Rect, now_ms: u64) -> HudInput {
        HudInput {
            mouse: (r.x + 9, r.y + 5),
            left_pressed: true,
            left_released: true,
            now_ms,
            ..HudInput::default()
        }
    }

    #[test]
    fn a_refusal_never_removes_news_and_replaces_the_last_refusal() {
        let mut feed = Feed::default();
        feed.push(news("The enemy has lit the beacon"), 0, 0);
        feed.refuse("Not enough Grub", 10);
        feed.refuse("No room there", 20);
        assert_eq!(feed.strips(30).len(), 1);
        assert_eq!(feed.refusal(30), Some("No room there"));
        assert_eq!(feed.refusal(20 + REFUSAL_MS), None);
        assert_eq!(feed.strips(30 + REFUSAL_MS).len(), 1);
    }

    #[test]
    fn notes_push_no_news_off_the_field_nor_out_of_the_log() {
        let mut feed = Feed::default();
        feed.push(news("The enemy has lit the beacon"), 0, 0);
        for i in 0..80 {
            feed.push(News::new(AlertKind::Note, format!("Note {i}")), 10, 0);
        }
        let shown: Vec<&str> = (feed.strips(20).iter())
            .map(|e| e.news.text.as_str())
            .collect();
        assert_eq!(shown, ["The enemy has lit the beacon", "Note 79"]);
        assert_eq!(feed.log().count(), LOG_KEEP);
        assert_eq!(
            feed.log().next().unwrap().news.text,
            "The enemy has lit the beacon"
        );
    }

    #[test]
    fn a_refusal_is_whole_and_clear_of_the_hint_and_the_group_bar() {
        let long = "Army 10 is out of its shape: order it as a whole once, then send others to \
                    join it. A drawn road can take 12 regiments now (others have orders queued)";
        for screen in [(853, 480), (1280, 720)] {
            let field = HudLayout::new(screen).field;
            let groups = Rect::new(8, field.bottom() - 50, screen.0 / 2, 42);
            let hint = Rect::new(screen.0 / 2 - 200, field.bottom() - 60, 400, 40);
            let lines = wrap(long, 1, screen.0 - 64);
            let free = refusal_rect(screen, &[], &lines);
            assert_eq!(free.bottom(), field.bottom() - 6);
            let r = refusal_rect(screen, &[groups, hint], &lines);
            assert!(r.intersect(groups).is_none() && r.intersect(hint).is_none());
            assert!(r.x >= 0 && r.right() <= screen.0 && r.y >= field.y);
            // Nowhere to go: where it always is.
            assert_eq!(refusal_rect(screen, &[field], &lines), free);
        }
    }

    #[test]
    fn a_repeated_line_counts_up_for_three_seconds() {
        let mut feed = Feed::default();
        feed.push(news("A"), 0, 0);
        feed.push(news("B"), 100, 0);
        feed.push(news("A"), 2_000, 2);
        let shown = feed.strips(2_000);
        assert_eq!(shown.len(), 2);
        assert_eq!((shown[1].news.text.as_str(), shown[1].count), ("A", 2));
        feed.push(news("A"), 2_001 + REPEAT_MS, 6);
        assert_eq!(feed.strips(5_001).len(), 3);
    }

    #[test]
    fn strips_leave_after_their_time_and_the_log_keeps_fifty() {
        let mut feed = Feed::default();
        feed.push(news("short"), 0, 0);
        feed.push(News::new(AlertKind::Titan, "long"), 0, 0);
        assert_eq!(feed.strips(LIFE_MS - 1).len(), 2);
        assert!(feed.strips(LIFE_MS - 1)[0].solid(LIFE_MS - 1) < 0.1);
        assert_eq!(feed.strips(LIFE_MS).len(), 1);
        assert!(feed.strips(LONG_LIFE_MS).is_empty());
        for i in 0..80 {
            feed.push(news(&format!("line {i}")), i, 0);
        }
        assert_eq!(feed.log().count(), LOG_KEEP);
        assert_eq!(feed.strips(100).len(), STRIPS);
        assert_eq!(feed.strips(100)[STRIPS - 1].news.text, "line 79");
    }

    #[test]
    fn strips_wrap_inside_their_width_at_720p_and_at_200_per_cent() {
        for screen in [(1280, 720), (1920, 1080), (960, 540), (853, 480)] {
            let mut feed = Feed::default();
            for i in 0..4 {
                feed.push(news(&format!("{i} {LONG} {LONG}")), 0, 0);
                feed.push(news(&format!("{i} {LONG} {LONG}")), 1, 0);
            }
            let (draw, _) = frame(&mut feed, view(screen), HudInput::default());
            let shown = strips(&feed);
            assert!(!shown.is_empty(), "{screen:?}");
            let field = HudLayout::new(screen).field;
            for r in &shown {
                assert!(r.right() <= field.right() && r.bottom() <= field.bottom());
                assert_eq!(r.h, STRIP_LINES as i32 * LINE_H + 2 * PAD);
                for q in draw.quads.iter().filter(|q| q.ch().is_some()) {
                    let (x, y) = (i32::from(q.pos[0]), i32::from(q.pos[1]));
                    if (r.y..r.bottom() - 4).contains(&y) && x >= r.x {
                        assert!(x + i32::from(q.size[0]) <= r.right() + 1, "{screen:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_feed_stays_clear_of_the_power_buttons_and_the_cards() {
        let screen = (1280, 720);
        let field = HudLayout::new(screen).field;
        // The tutorial's card, then a building's tips card low on the left.
        let coach = Rect::new(12, field.y + powers::ROW_BOTTOM, 360, 130);
        let tips = Rect::new(176, field.bottom() - 210, 330, 202);
        for (powers, avoid) in [
            (6, vec![]),
            (6, vec![coach]),
            (6, vec![tips]),
            (6, vec![coach, tips]),
            (0, vec![coach, tips]),
        ] {
            let mut feed = Feed::default();
            for i in 0..4 {
                feed.push(news(&format!("{i} {LONG}")), 0, 0);
            }
            let view = NewsView {
                screen,
                powers,
                avoid: &avoid,
                ..NewsView::default()
            };
            frame(&mut feed, view, HudInput::default());
            assert!(strips(&feed).len() >= 2, "{powers} {avoid:?}");
            let row = powers::row_rect(field, powers);
            for r in &feed.over {
                for block in row.iter().chain(&avoid) {
                    assert!(r.intersect(*block).is_none(), "{r:?} over {block:?}");
                }
            }
        }
    }

    #[test]
    fn a_click_gives_the_place_and_a_right_click_dismisses() {
        let screen = (1280, 720);
        let mut feed = Feed::default();
        feed.push(news("here").at([3.0, 4.0]), 0, 0);
        frame(&mut feed, view(screen), HudInput::default());
        let r = strips(&feed)[0];
        let (_, events) = frame(&mut feed, view(screen), click(r, 0));
        assert_eq!(events, [NewsEvent::Jump([3.0, 4.0])]);
        assert!(feed.wants((r.x + 1, r.y + 1)));
        let right = HudInput {
            mouse: (r.x + 9, r.y + 5),
            right_pressed: true,
            ..HudInput::default()
        };
        frame(&mut feed, view(screen), right);
        assert!(feed.strips(0).is_empty());
        assert_eq!(feed.log().count(), 1);
    }

    #[test]
    fn the_log_opens_scrolls_and_gives_the_place() {
        let screen = (1280, 720);
        let mut feed = Feed::default();
        for i in 0..40 {
            feed.push(news(&format!("line {i}")).at([i as f32, 0.0]), 0, i);
        }
        frame(&mut feed, view(screen), HudInput::default());
        let button = feed.over[0];
        frame(&mut feed, view(screen), click(button, 0));
        assert!(feed.log_open());
        frame(&mut feed, view(screen), HudInput::default());
        let panel = *feed.over.last().unwrap();
        // The newest is on top.
        let top_row = Rect::new(panel.x, panel.y + PAD, panel.w, LINE_H);
        let (_, events) = frame(&mut feed, view(screen), click(top_row, 0));
        assert_eq!(events, [NewsEvent::Jump([39.0, 0.0])]);
        feed.scroll(5.0);
        let (_, events) = frame(&mut feed, view(screen), click(top_row, 0));
        assert_eq!(events, [NewsEvent::Jump([34.0, 0.0])]);
        feed.scroll(-100.0);
        assert_eq!(feed.scroll, 0);
        assert!(feed.close_log() && !feed.close_log());
    }

    fn heart(left: u32) -> Objective {
        Objective {
            key: 1,
            kind: Some(AlertKind::Titan),
            text: "Red holds the Titan's Heart".into(),
            bar: Some(500),
            left_secs: Some(left),
            urgency: 1,
            ..Objective::default()
        }
    }

    #[test]
    fn the_replay_line_is_whole_and_clear_of_a_panel_beside_it() {
        let line = "Replay of Red (Mario) and Green (Anna) v Blue (AI 3) and Violet (AI 4), 12:34 \
                    of 45:67. Plays differently from 10:00 on";
        for screen in [(853, 480), (1280, 720)] {
            let field = HudLayout::new(screen).field;
            let panel = Rect::new(field.right() - 170, field.y + 6, 162, 180);
            let view = NewsView {
                replay: Some(line),
                avoid: &[panel],
                ..view(screen)
            };
            let mut feed = Feed::default();
            feed.push(news("Millbrook is a Village"), 0, 5);
            let (draw, _) = frame(&mut feed, view, HudInput::default());
            let strip = feed.over[0];
            for r in &feed.over[1..] {
                assert!(r.intersect(strip).is_none(), "{r:?} over the line");
            }
            assert!(
                strip.x >= 0 && strip.intersect(panel).is_none(),
                "{strip:?}"
            );
            let drawn = draw.quads.iter().filter(|q| q.ch().is_some());
            let said = drawn
                .filter(|q| strip.contains(i32::from(q.pos[0]), i32::from(q.pos[1])))
                .count();
            let words = line.chars().filter(|c| !c.is_whitespace()).count();
            assert_eq!(said, words, "every letter");
        }
    }

    #[test]
    fn a_banner_stands_beside_a_panel_rather_than_under_it() {
        let screen = (853, 480);
        let field = HudLayout::new(screen).field;
        let clock = [heart(300)];
        let stands = |avoid: &[Rect]| {
            let mut feed = Feed::default();
            let mut view = view(screen);
            view.objectives = &clock;
            view.avoid = avoid;
            frame(&mut feed, view, HudInput::default());
            feed.over[0]
        };
        let free = stands(&[]);
        assert_eq!(free.x + free.w / 2, field.x + field.w / 2);
        // A Siege's panel on the right, the tutorial's card on the left.
        let siege = Rect::new(field.right() - 228, field.y + 60, 220, 200);
        let coach = Rect::new(12, field.y + 60, 360, 130);
        for block in [siege, coach] {
            let r = stands(&[block]);
            assert_eq!(r.y, free.y, "{r:?}");
            assert!(r.intersect(block).is_none() && field.intersect(r) == Some(r));
        }
        // With both there is no room beside them: under the lower one.
        let r = stands(&[siege, coach]);
        assert!(r.intersect(siege).is_none() && r.intersect(coach).is_none());
    }

    #[test]
    fn the_large_map_opens_under_the_banners() {
        for screen in [(1280, 720), (1920, 1080)] {
            let layout = HudLayout::new(screen);
            let objectives = [heart(300), heart(20)];
            let mut feed = Feed::default();
            let mut open = view(screen);
            open.objectives = &objectives;
            frame(&mut feed, open, HudInput::default());
            let before = feed.over.clone();
            let map = layout.big_map(screen, feed.banner_foot());
            assert!(before.iter().all(|r| r.intersect(map).is_none()));
            assert_eq!(layout.field.intersect(map), Some(map));
            // The map is up: they stay where they are.
            let avoid = [map.inset(-5)];
            open.avoid = &avoid;
            open.big_map = Some(map);
            frame(&mut feed, open, HudInput::default());
            assert_eq!(feed.over, before);
        }
    }

    #[test]
    fn two_banners_at_most_and_watch_on_puts_the_out_banner_away() {
        let screen = (1280, 720);
        let out = Objective {
            key: 2,
            text: "You are out".into(),
            urgency: 0,
            out: true,
            ..Objective::default()
        };
        let clock = Objective {
            key: 3,
            urgency: 5,
            ..heart(100)
        };
        let all = [clock, heart(50), out];
        let mut feed = Feed::default();
        let keys = |f: &Feed| f.banners(&all).iter().map(|o| o.key).collect::<Vec<_>>();
        assert_eq!(keys(&feed), [2, 1]);
        let view = NewsView {
            screen,
            objectives: &all,
            ..view(screen)
        };
        frame(&mut feed, view, HudInput::default());
        let banner = feed.over[0];
        // The buttons stand side by side at the banner's foot.
        let buttons = Rect::new(banner.x, banner.bottom() - 26, banner.w, 20);
        let report = Rect::new(banner.x + banner.w / 2 - 100, buttons.y, 1, 1);
        let watch = Rect::new(banner.x + banner.w / 2 + 40, buttons.y, 1, 1);
        assert_eq!(
            frame(&mut feed, view, click(report, 0)).1,
            [NewsEvent::Report]
        );
        frame(&mut feed, view, click(watch, 0));
        assert_eq!(keys(&feed), [1, 3]);
    }

    #[test]
    fn a_countdown_is_heard_at_sixty_thirty_and_ten() {
        let mut feed = Feed::default();
        let heard: Vec<u32> = (0..=100)
            .rev()
            .filter(|&left| feed.countdown(&[heart(left)]))
            .collect();
        assert_eq!(heard, [60, 30, 10]);
        // A countdown that begins under a mark is not one passing it.
        assert!(!Feed::default().countdown(&[heart(5)]));
    }
}
