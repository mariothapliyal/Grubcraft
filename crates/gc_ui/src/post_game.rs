//! The post-game screen (docs/47-the-reach-lives.md, stage 5): the winner,
//! three graphs over time (income, army value, supply), the biggest battles
//! with a Watch button each, the deadliest regiment and one funny stat.
//!
//! Pure UI, like the Guide: it knows nothing of the simulation or of
//! `gc_match`. The game builds a [`PostGame`] from the match's chronicle,
//! hands it to [`PostGameScreen::new`] and calls [`PostGameScreen::frame`]
//! each frame while the screen is open.
//!
//! Layout, top to bottom: a banner with the headline and the match length;
//! the graph (tabs, chart, legend) on the left and the battles on the
//! right; the two stat lines; the buttons. It is laid out for a window of
//! 800 by 600 UI pixels or larger; smaller ones cut text rather than
//! overlap it. Escape is "Back to the field".

pub use crate::conquest::clock;
use crate::draw::{HEAD, HEAD_H, LINE_H, Rect, fit, text_width, wrap};
use crate::hud::rgb;
use crate::skin::Fade;
use crate::ui::{ButtonStyle, Press, Ui, theme};

/// Battles listed at most.
pub const MAX_BATTLES: usize = 5;
/// The graph tabs, in the order of [`PostGame::graphs`].
pub const GRAPH_NAMES: [&str; 3] = ["Income", "Army value", "Supply"];
/// The tab a Siege's retelling has, after the graphs' own numbers; it
/// stands first and opens first.
pub const TALE_TAB: usize = 3;
const TALE_NAME: &str = "The siege";
/// What each graph's vertical axis counts, shown over the chart.
const GRAPH_CAPTIONS: [&str; 3] = [
    "Grub and Marrow banked a minute",
    "Cost of the soldiers on the field",
    "Supply in use",
];

/// A player's name and colour, for the legend and the lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostPlayer {
    pub name: String,
    pub color: [u8; 3],
}

/// One row of the battle list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleRow {
    /// Seconds into the match when the first soldier fell.
    pub start_secs: u32,
    /// Soldiers killed, on every side.
    pub killed: u32,
    /// Each side's name and the soldiers it lost. World parties are named
    /// by the game ("Titan-spawn", "Grubfolk").
    pub losses: Vec<(String, u32)>,
    /// Whether it can be restaged (a battle of a Conquest match whose
    /// recording is at hand).
    pub restage: bool,
}

impl BattleRow {
    /// The first line of the row: when, and how many fell.
    pub fn headline(&self) -> String {
        let s = if self.killed == 1 { "" } else { "s" };
        format!(
            "{}  {} soldier{s} killed",
            clock(self.start_secs),
            self.killed
        )
    }

    /// The second line: what each side lost.
    pub fn losses_text(&self) -> String {
        let parts: Vec<String> = (self.losses.iter())
            .map(|(name, n)| format!("{name} lost {n}"))
            .collect();
        parts.join(", ")
    }
}

/// Everything the screen shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostGame {
    /// "Victory", "Defeat" or "<Side> wins".
    pub headline: String,
    /// Whether the player won, once their match is won or lost: the head of
    /// the screen is lit gold or red for it.
    pub won: Option<bool>,
    /// Match length in seconds.
    pub length_secs: u32,
    /// The players, in the order of each graph's lines.
    pub players: Vec<PostPlayer>,
    /// Seconds into the match of each sample.
    pub sample_secs: Vec<u32>,
    /// For each graph (income, army value, supply), each player's value at
    /// each sample.
    pub graphs: [Vec<Vec<u32>>; 3],
    /// The biggest battles, biggest first (at most [`MAX_BATTLES`] show).
    pub battles: Vec<BattleRow>,
    /// "Ashigaru of Mario: 51 kills".
    pub deadliest: Option<String>,
    /// One plain sentence.
    pub funny: Option<String>,
    /// A Siege played on both sides: how the rounds went.
    pub rounds: Option<RoundsCard>,
    /// A Siege retold.
    pub tale: Option<SiegeTale>,
    /// The match is over, so its war scroll can be unrolled.
    pub scroll: bool,
}

/// A Siege retold on its own tab: how it went in a line, and its moments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiegeTale {
    pub verdict: String,
    /// Each moment's seconds into the match and its sentence, in order.
    pub moments: Vec<(u32, String)>,
}

/// What a Siege's Play both sides adds to the screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoundsCard {
    /// Plain lines: each round's outcome, then who won after round 2.
    pub lines: Vec<String>,
    /// The button that starts the next round ("Round 2: swap sides"), if
    /// there is one.
    pub next: Option<String>,
}

/// What the screen asks the game to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostGameEvent {
    None,
    /// Watch this battle (its place in [`PostGame::battles`]).
    Watch(usize),
    /// Fight this battle again on its own (its place in
    /// [`PostGame::battles`]).
    Restage(usize),
    /// Close the screen; the match stays as it is.
    Back,
    /// Leave for the main menu.
    MainMenu,
    /// Unroll the match's war scroll.
    Scroll,
    /// Go on to the next round of Play both sides, the sides swapped.
    NextRound,
}

const ROW_H: i32 = 58;
const WATCH_W: i32 = 84;
const BUTTON_H: i32 = 34;
const STATS_H: i32 = 84;
const LEGEND_H: i32 = 36;
const GAP: i32 = 16;

/// Where one battle row's parts stand.
#[derive(Clone, Copy, Debug)]
pub struct RowRects {
    pub row: Rect,
    /// The two or three lines of text.
    pub text: Rect,
    pub watch: Rect,
    /// The Restage button, under Watch.
    pub extra: Rect,
}

/// Where everything stands in a window of `screen` UI pixels.
#[derive(Clone, Debug)]
pub struct Layout {
    pub panel: Rect,
    pub tabs: [Rect; 3],
    pub chart: Rect,
    pub legend: Rect,
    /// The battles column, heading included.
    pub battles: Rect,
    pub rows: Vec<RowRects>,
    pub stats: Rect,
    pub back: Rect,
    pub menu: Rect,
    /// The next round's button, left of Back to the field.
    pub next: Rect,
    /// The War scroll button's place.
    pub scroll: Rect,
}

/// The head of the panel where the window has the height for a great title.
const TALL_HEAD: i32 = 68;

/// The layout for `rows` battle rows (as many as fit are kept).
pub fn layout(screen: (i32, i32), rows: usize) -> Layout {
    let w = (screen.0 - 32).clamp(320, 1100);
    let h = (screen.1 - 40).clamp(300, 700);
    let panel = Rect::new((screen.0 - w) / 2, (screen.1 - h) / 2 + 10, w, h);
    let x0 = panel.x + 24;
    let right = panel.right() - 24;
    let inner_w = right - x0;

    let buttons_y = panel.bottom() - 24 - BUTTON_H;
    let menu = Rect::new(right - 140, buttons_y, 140, BUTTON_H);
    let back = Rect::new(menu.x - 12 - 200, buttons_y, 200, BUTTON_H);
    let next = Rect::new(back.x - 12 - 220, buttons_y, 220, BUTTON_H);
    let scroll = Rect::new(x0, buttons_y, (next.x - 12 - x0).min(140), BUTTON_H);
    let stats = Rect::new(x0, buttons_y - 10 - STATS_H, inner_w, STATS_H);

    let top = panel.y + if h >= 640 { TALL_HEAD } else { 52 };
    let bottom = stats.y - 10;
    let col_h = (bottom - top).max(0);
    let left_w = (inner_w - GAP) * 45 / 100;
    let left = Rect::new(x0, top, left_w, col_h);
    let battles = Rect::new(left.right() + GAP, top, right - left.right() - GAP, col_h);

    let tab_w = (left.w - 2 * 6) / 3;
    let tabs = std::array::from_fn(|i| Rect::new(left.x + i as i32 * (tab_w + 6), top, tab_w, 30));
    let legend = Rect::new(left.x, bottom - LEGEND_H, left.w, LEGEND_H);
    let chart_top = top + 30 + 8;
    let chart = Rect::new(left.x, chart_top, left.w, (legend.y - 6 - chart_top).max(0));

    // Rows under the heading, as many as fit.
    let rows_top = battles.y + 24;
    let fit_rows = ((battles.bottom() - rows_top) / ROW_H).max(0) as usize;
    let rows = (0..rows.min(MAX_BATTLES).min(fit_rows))
        .map(|i| {
            let row = Rect::new(battles.x, rows_top + i as i32 * ROW_H, battles.w, ROW_H - 4);
            let watch = Rect::new(row.right() - 6 - WATCH_W, row.y + 4, WATCH_W, 22);
            let extra = Rect::new(watch.x, watch.bottom() + 4, WATCH_W, 22);
            let text = Rect::new(
                row.x + 8,
                row.y + 3,
                (watch.x - 8 - (row.x + 8)).max(0),
                row.h - 6,
            );
            RowRects {
                row,
                text,
                watch,
                extra,
            }
        })
        .collect();

    Layout {
        panel,
        tabs,
        chart,
        legend,
        battles,
        rows,
        stats,
        back,
        menu,
        next,
        scroll,
    }
}

/// The post-game screen's state: which graph is showing.
pub struct PostGameScreen {
    data: PostGame,
    tab: usize,
    press: Press,
}

impl PostGameScreen {
    pub fn new(data: PostGame) -> PostGameScreen {
        let tab = if data.tale.is_some() { TALE_TAB } else { 0 };
        PostGameScreen {
            data,
            tab,
            press: Press::default(),
        }
    }

    /// The tabs there are, left to right.
    fn tabs(&self) -> &'static [usize] {
        if self.data.tale.is_some() {
            &[TALE_TAB, 0, 1, 2]
        } else {
            &[0, 1, 2]
        }
    }

    pub fn data(&self) -> &PostGame {
        &self.data
    }

    /// The tab showing (0 income, 1 army value, 2 supply, or
    /// [`TALE_TAB`]).
    pub fn tab(&self) -> usize {
        self.tab
    }

    pub fn select_tab(&mut self, tab: usize) {
        if self.tabs().contains(&tab) {
            self.tab = tab;
        }
    }

    /// Draw the screen and handle this frame's input (`ui.input`).
    pub fn frame(&mut self, ui: &mut Ui) -> PostGameEvent {
        let shown = self.data.battles.len().min(MAX_BATTLES);
        let l = layout(ui.screen, shown);
        let mut event = PostGameEvent::None;
        if ui.input.escape {
            event = PostGameEvent::Back;
        }
        let tabs = self.tabs();
        let at = tabs.iter().position(|&t| t == self.tab).unwrap_or(0);
        if ui.input.left {
            self.tab = tabs[(at + tabs.len() - 1) % tabs.len()];
        } else if ui.input.right {
            self.tab = tabs[(at + 1) % tabs.len()];
        }

        ui.draw
            .rect(Rect::new(0, 0, ui.screen.0, ui.screen.1), theme::SCRIM);
        ui.panel(l.panel);
        let p = l.panel;
        let ink = match self.data.won {
            Some(won) => {
                let light = if won {
                    [128, 78, 18, 120]
                } else {
                    [120, 20, 10, 170]
                };
                let head = Rect::new(p.x + 4, p.y + 4, p.w - 8, l.tabs[0].y - p.y + 40);
                ui.draw.fade(head, Fade::Down, light);
                if won { theme::GOLD } else { theme::LINEN }
            }
            None => theme::GOLD,
        };
        // Room for the title: the panel less the length text on the right.
        let room = (p.w - 48 - 160 - 40).max(64);
        let great = l.tabs[0].y - p.y >= TALL_HEAD;
        let scale = if great && text_width(&self.data.headline, 3) <= room {
            3
        } else {
            2
        };
        let title = fit(&self.data.headline, scale, room);
        ui.banner_in(p.x + 8, p.y + 6, scale, &title, ink);
        let length = format!("Match length {}", clock(self.data.length_secs));
        let room = (l.panel.w - 48) / 3;
        ui.label_right(
            l.panel.right() - 24,
            l.panel.y + 14,
            1,
            if self.data.won.is_some() {
                theme::INK
            } else {
                theme::INK_MUTED
            },
            &fit(&length, 1, room),
        );

        let left = Rect::new(l.tabs[0].x, l.tabs[0].y, l.legend.w, l.tabs[0].h);
        let n = tabs.len() as i32;
        let tab_w = (left.w - (n - 1) * 6) / n;
        for (k, &i) in tabs.iter().enumerate() {
            let style = if self.tab == i {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Normal
            };
            let r = Rect::new(left.x + k as i32 * (tab_w + 6), left.y, tab_w, left.h);
            let name = GRAPH_NAMES.get(i).copied().unwrap_or(TALE_NAME);
            if ui.button(r, &fit(name, 1, tab_w - 8), style, true) {
                self.tab = i;
            }
        }
        if let (TALE_TAB, Some(tale)) = (self.tab, &self.data.tale) {
            let area = Rect::new(
                l.chart.x,
                l.chart.y,
                l.chart.w,
                l.legend.bottom() - l.chart.y,
            );
            retelling(ui, area, tale);
        } else {
            self.chart(ui, l.chart);
            self.legend(ui, l.legend);
        }
        if let Some(e) = self.battles(ui, &l) {
            event = e;
        }
        self.stats(ui, l.stats);

        if ui.button(l.back, "Back to the field", ButtonStyle::Primary, true) {
            event = PostGameEvent::Back;
        }
        if ui.button(l.menu, "Main menu", ButtonStyle::Normal, true) {
            event = PostGameEvent::MainMenu;
        }
        if self.data.scroll && ui.button(l.scroll, "War scroll", ButtonStyle::Normal, true) {
            event = PostGameEvent::Scroll;
        }
        if let Some(label) = self.data.rounds.as_ref().and_then(|r| r.next.as_ref())
            && ui.button(l.next, label, ButtonStyle::Primary, true)
        {
            event = PostGameEvent::NextRound;
        }
        self.press.end_frame(ui.input.released);
        event
    }

    /// The line chart of the showing graph.
    fn chart(&self, ui: &mut Ui, area: Rect) {
        let d = &self.data;
        ui.draw.boxed(area, theme::FIELD_CLOTH, 2);
        ui.label(
            area.x + 8,
            area.y + 5,
            1,
            theme::INK_MUTED,
            &fit(GRAPH_CAPTIONS[self.tab], 1, area.w - 16),
        );
        let series = &d.graphs[self.tab];
        let peak = series.iter().flatten().copied().max().unwrap_or(0).max(1);
        let peak_text = peak.to_string();
        let left_margin = (text_width(&peak_text, 1) + 14).min(area.w / 3);
        let plot = Rect::new(
            area.x + left_margin,
            area.y + 28,
            (area.w - left_margin - 12).max(0),
            (area.h - 28 - 24).max(0),
        );
        if plot.w < 24 || plot.h < 24 {
            return;
        }
        let total = d
            .length_secs
            .max(d.sample_secs.last().copied().unwrap_or(0))
            .max(1);

        // Grid: top, middle and bottom lines, and a tick for each step of
        // minutes along the bottom.
        let grid = theme::LINE;
        for k in 0..=2 {
            let y = plot.y + (plot.h - 1) * k / 2;
            ui.draw.rect(Rect::new(plot.x, y, plot.w, 1), grid);
        }
        ui.draw
            .rect(Rect::new(plot.x, plot.y, 1, plot.h), theme::INK_MUTED);
        ui.draw.rect(
            Rect::new(plot.x, plot.bottom() - 1, plot.w, 1),
            theme::INK_MUTED,
        );
        ui.label_right(
            plot.x - 4,
            plot.y - 4,
            1,
            theme::INK,
            &fit(&peak_text, 1, left_margin),
        );
        ui.label_right(plot.x - 4, plot.bottom() - 12, 1, theme::INK, "0");
        let minutes = total / 60;
        let step = [1u32, 2, 5, 10, 15, 30, 60, 120]
            .into_iter()
            .find(|s| (minutes / s + 1) as i32 * 40 <= plot.w)
            .unwrap_or(240);
        let mut m = 0;
        while m * 60 <= total {
            let x = plot.x + (m * 60) as i32 * (plot.w - 1) / total as i32;
            ui.draw
                .rect(Rect::new(x, plot.bottom(), 1, 4), theme::INK_MUTED);
            let label = format!("{m}m");
            let lw = text_width(&label, 1);
            let lx = (x - lw / 2).clamp(area.x + 2, area.right() - 2 - lw);
            ui.label(lx, plot.bottom() + 6, 1, theme::INK, &label);
            m += step;
        }

        // The lines, one per player, three pixels at a time.
        for (p, values) in series.iter().enumerate() {
            let Some(player) = d.players.get(p) else {
                continue;
            };
            let color = rgb(player.color);
            let y_at = |secs: f32| -> Option<i32> {
                let first = *d.sample_secs.first()? as f32;
                let last = *d.sample_secs.last()? as f32;
                if secs < first - 0.01 || secs > last + 0.01 {
                    return None;
                }
                let k = d.sample_secs.partition_point(|&s| (s as f32) <= secs);
                let n = values.len().min(d.sample_secs.len());
                if n == 0 {
                    return None;
                }
                let hi = k.min(n - 1);
                let lo = k.saturating_sub(1).min(hi);
                let (t0, t1) = (d.sample_secs[lo] as f32, d.sample_secs[hi] as f32);
                let (v0, v1) = (values[lo] as f32, values[hi] as f32);
                let v = if t1 > t0 {
                    v0 + (v1 - v0) * ((secs - t0) / (t1 - t0)).clamp(0.0, 1.0)
                } else {
                    v1
                };
                Some(plot.bottom() - 2 - ((plot.h - 4) as f32 * v / peak as f32) as i32)
            };
            let secs_at = |x: i32| x as f32 * total as f32 / (plot.w - 1).max(1) as f32;
            if d.sample_secs.len() == 1 {
                if let Some(y) = y_at(d.sample_secs[0] as f32) {
                    let x = plot.x + (d.sample_secs[0] as i32 * (plot.w - 1) / total as i32);
                    ui.draw.rect(Rect::new(x - 2, y - 2, 4, 4), color);
                }
                continue;
            }
            let mut x = 0;
            while x + 3 <= plot.w {
                if let (Some(y0), Some(y1)) = (y_at(secs_at(x)), y_at(secs_at(x + 3))) {
                    let top = y0.min(y1) - 1;
                    let seg = Rect::new(plot.x + x, top, 3, (y0 - y1).abs() + 3);
                    if let Some(seg) = seg.intersect(plot) {
                        ui.draw.rect(seg, color);
                    }
                }
                x += 3;
            }
        }
    }

    /// A swatch and name for each player, in lines as wide as the chart.
    fn legend(&self, ui: &mut Ui, area: Rect) {
        let (mut x, mut y) = (area.x, area.y);
        let name_room = (area.w - 20).clamp(32, 128);
        for p in &self.data.players {
            let name = fit(&p.name, 1, name_room);
            let w = 14 + text_width(&name, 1) + 14;
            if x > area.x && x + w > area.right() {
                x = area.x;
                y += LINE_H + 2;
            }
            if y + LINE_H > area.bottom() {
                break;
            }
            ui.draw.rect(Rect::new(x, y + 3, 10, 10), theme::EDGE);
            ui.draw.rect(Rect::new(x + 1, y + 4, 8, 8), rgb(p.color));
            ui.label(x + 14, y, 1, theme::INK, &name);
            x += w;
        }
    }

    /// The battles column. Returns a Watch click.
    fn battles(&mut self, ui: &mut Ui, l: &Layout) -> Option<PostGameEvent> {
        ui.draw.text_bold(
            l.battles.x,
            l.battles.y + 2,
            1,
            theme::GOLD,
            "Biggest battles",
        );
        let mut event = None;
        if self.data.battles.is_empty() {
            let r = Rect::new(l.battles.x, l.battles.y + 24, l.battles.w, 40);
            ui.draw.boxed(r, theme::FIELD_CLOTH, 2);
            let line = "No battle was big enough to list.";
            ui.label(
                r.x + 8,
                r.y + 12,
                1,
                theme::INK_MUTED,
                &fit(line, 1, r.w - 16),
            );
        }
        // Buttons keep their ids when fewer than MAX_BATTLES rows show.
        let before = self.data.battles.len().min(MAX_BATTLES).min(l.rows.len());
        for (i, r) in l.rows.iter().enumerate() {
            let b = &self.data.battles[i];
            ui.draw.boxed(r.row, theme::FIELD_CLOTH, 2);
            let tw = r.text.w;
            ui.label(
                r.text.x,
                r.text.y,
                1,
                theme::INK,
                &fit(&b.headline(), 1, tw),
            );
            let lines = wrap(&b.losses_text(), 1, tw);
            for (k, line) in lines.iter().take(2).enumerate() {
                let line = if k == 1 && lines.len() > 2 {
                    fit(&format!("{line} ..."), 1, tw)
                } else {
                    line.clone()
                };
                ui.label(
                    r.text.x,
                    r.text.y + (LINE_H + 1) * (k as i32 + 1),
                    1,
                    theme::INK_MUTED,
                    &line,
                );
            }
            if ui.button(r.watch, "Watch", ButtonStyle::Normal, true) {
                event = Some(PostGameEvent::Watch(i));
            }
            if b.restage {
                if ui.button(r.extra, "Restage", ButtonStyle::Normal, true) {
                    event = Some(PostGameEvent::Restage(i));
                }
            } else {
                ui.reserve_ids(1);
            }
        }
        ui.reserve_ids(2 * (MAX_BATTLES - before));
        event
    }

    /// The deadliest regiment and the funny stat.
    fn stats(&self, ui: &mut Ui, area: Rect) {
        // Play both sides: the rounds take the room of the two stats.
        if let Some(rounds) = &self.data.rounds {
            ui.draw
                .text_bold(area.x, area.y, 1, theme::GOLD, "Both sides");
            for (k, line) in rounds.lines.iter().take(3).enumerate() {
                let y = area.y + LINE_H + 4 + k as i32 * (LINE_H + 4);
                ui.label(area.x, y, 1, theme::INK, &fit(line, 1, area.w));
            }
            return;
        }
        let none_d = "No regiment made a kill.".to_string();
        let none_f = "Nothing odd happened.".to_string();
        let stats = [
            (
                "Deadliest regiment",
                self.data.deadliest.as_ref().unwrap_or(&none_d),
            ),
            (
                "One more thing",
                self.data.funny.as_ref().unwrap_or(&none_f),
            ),
        ];
        for (k, (title, text)) in stats.into_iter().enumerate() {
            let y = area.y + k as i32 * (STATS_H / 2);
            ui.draw.text_bold(area.x, y, 1, theme::GOLD, title);
            ui.label(area.x, y + LINE_H + 2, 1, theme::INK, &fit(text, 1, area.w));
        }
    }
}

/// The Siege's verdict and under it its moments down a thread of bronze,
/// each with its time, the ending in gold.
fn retelling(ui: &mut Ui, area: Rect, tale: &SiegeTale) {
    const THREAD: i32 = 18;
    ui.draw.sunk(area, false);
    let x = area.x + 12;
    let room = (area.w - 24).max(0);
    let mut y = area.y + 8;
    // The headline's size where it fits on a line, else body text on two.
    if text_width(&tale.verdict, HEAD) <= room {
        ui.label(x, y, HEAD, theme::GOLD, &tale.verdict);
        y += HEAD_H + 4;
    } else {
        for line in wrap(&tale.verdict, 1, room).iter().take(2) {
            ui.draw.text_bold(x, y, 1, theme::GOLD, line);
            y += LINE_H + 2;
        }
    }
    let rule = Rect::new(x, y, room, 1);
    ui.draw.fade(rule, Fade::Right, theme::BRONZE);
    y += 8;
    if tale.moments.is_empty() {
        ui.label(x, y, 1, theme::INK_MUTED, "Nothing to tell yet.");
        return;
    }
    let time_w = (tale.moments.iter())
        .map(|(secs, _)| text_width(&clock(*secs), 1))
        .max()
        .unwrap_or(0);
    let words_x = x + time_w + THREAD;
    let words = (x + room - words_x).max(0);
    // Sentences wrap where all of them have the room to; else each is cut
    // to its line.
    let wrapped: Vec<Vec<String>> = (tale.moments.iter())
        .map(|(_, text)| wrap(text, 1, words))
        .collect();
    let lines: usize = wrapped.iter().map(Vec::len).sum();
    let count = tale.moments.len() as i32;
    let spare = area.bottom() - 6 - y - lines as i32 * LINE_H;
    let fits = spare >= count * 3;
    let gap = if fits { (spare / count).min(8) } else { 3 };
    let mut above: Option<i32> = None;
    for (k, ((secs, text), parts)) in tale.moments.iter().zip(wrapped).enumerate() {
        let parts = if fits {
            parts
        } else {
            vec![fit(text, 1, words)]
        };
        if y + parts.len() as i32 * LINE_H > area.bottom() - 2 {
            break;
        }
        let last = k + 1 == tale.moments.len();
        let ink = if last { theme::GOLD } else { theme::INK };
        ui.label_right(x + time_w, y, 1, theme::INK_MUTED, &clock(*secs));
        let bead = Rect::new(x + time_w + THREAD / 2 - 3, y + 5, 7, 7);
        if let Some(from) = above {
            let thread = Rect::new(bead.x + 3, from, 1, bead.y - from);
            ui.draw.rect(thread, theme::LINE);
        }
        above = Some(bead.bottom());
        let fill = if last { theme::WELD_HI } else { theme::BRONZE };
        ui.draw.fill(bead, 3, 0, fill);
        for part in parts {
            ui.label(words_x, y, 1, ink, &part);
            y += LINE_H;
        }
        y += gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{Quad, SOLID};
    use crate::ui::UiInput;

    const SCREENS: [(i32, i32); 5] = [
        (800, 600),
        (1024, 768),
        (1280, 720),
        (1920, 1080),
        (2560, 1440),
    ];

    fn data() -> PostGame {
        let players: Vec<PostPlayer> = (0..6)
            .map(|i| PostPlayer {
                name: ["Mario", "Brood", "Luigi", "Choir", "Wario", "Peach"][i].into(),
                color: [40 * i as u8, 255 - 40 * i as u8, 90],
            })
            .collect();
        let sample_secs: Vec<u32> = (1..=90).map(|i| i * 10).collect();
        let graph = |scale: u32| -> Vec<Vec<u32>> {
            (0..6u32)
                .map(|p| {
                    (0..90u32)
                        .map(|i| (i * (p + 1) * scale) % 5000 + p * 100)
                        .collect()
                })
                .collect()
        };
        PostGame {
            headline: "Victory".into(),
            won: Some(true),
            length_secs: 905,
            players,
            sample_secs,
            graphs: [graph(7), graph(13), graph(3)],
            battles: (0..5)
                .map(|i| BattleRow {
                    start_secs: 100 + i * 61,
                    killed: 60 - i * 7,
                    losses: vec![
                        ("Mario".into(), 20),
                        ("Brood".into(), 22),
                        ("Titan-spawn".into(), 7),
                        ("Grubfolk".into(), 11),
                    ],
                    restage: i == 0,
                })
                .collect(),
            deadliest: Some("Ashigaru of Mario: 51 kills".into()),
            funny: Some("The Skitterlings of Brood broke and ran 4 times and lived.".into()),
            rounds: None,
            tale: None,
            scroll: true,
        }
    }

    #[test]
    fn a_sieges_screen_opens_on_its_retelling() {
        let mut d = data();
        d.tale = Some(SiegeTale {
            verdict: "Held to the last minute".into(),
            moments: (0..12)
                .map(|i| (i * 70, format!("The holding {i} fell.")))
                .collect(),
        });
        let mut s = PostGameScreen::new(d);
        let mut ui = Ui::new();
        assert_eq!(s.tab(), TALE_TAB);
        for screen in SCREENS {
            frame(&mut s, &mut ui, screen, UiInput::default());
            let t = text_of(&ui);
            for want in [
                "The siege",
                "Held to the last minute",
                "The holding 11 fell.",
            ] {
                assert!(t.contains(want), "missing {want:?} at {screen:?} in\n{t}");
            }
        }
        key(&mut s, &mut ui, |i| i.right = true);
        assert_eq!(s.tab(), 0);
        key(&mut s, &mut ui, |i| i.left = true);
        assert_eq!(s.tab(), TALE_TAB);
    }

    fn frame(
        s: &mut PostGameScreen,
        ui: &mut Ui,
        screen: (i32, i32),
        input: UiInput,
    ) -> PostGameEvent {
        ui.begin_frame(input, screen);
        let e = s.frame(ui);
        ui.end_frame();
        e
    }

    fn click(s: &mut PostGameScreen, ui: &mut Ui, screen: (i32, i32), r: Rect) -> PostGameEvent {
        let at = (r.x + r.w / 2, r.y + r.h / 2);
        let down = UiInput {
            mouse: at,
            pressed: true,
            ..UiInput::default()
        };
        frame(s, ui, screen, down);
        let up = UiInput {
            mouse: at,
            released: true,
            ..UiInput::default()
        };
        frame(s, ui, screen, up)
    }

    fn key(s: &mut PostGameScreen, ui: &mut Ui, f: impl Fn(&mut UiInput)) -> PostGameEvent {
        let mut input = UiInput::default();
        f(&mut input);
        frame(s, ui, (1280, 720), input)
    }

    /// The glyphs drawn, bold and shadowed text counted once.
    fn glyphs(ui: &Ui) -> Vec<Quad> {
        let mut out: Vec<Quad> = Vec::new();
        for q in ui.draw.quads.iter().filter(|q| q.ch().is_some()) {
            let again = out.iter().any(|o| {
                o.ch() == q.ch()
                    && o.size[1] == q.size[1]
                    && (i32::from(o.pos[0]) - i32::from(q.pos[0])).abs() <= 1
                    && (i32::from(o.pos[1]) - i32::from(q.pos[1])).abs() <= 1
            });
            if !again {
                out.push(*q);
            }
        }
        out
    }

    fn text_of(ui: &Ui) -> String {
        let mut g = glyphs(ui);
        g.sort_by_key(|q| (q.pos[1], q.pos[0]));
        let mut out = String::new();
        let mut last = (u16::MAX, 0u16);
        for q in g {
            let Some(ch) = q.ch() else {
                continue;
            };
            // A space has no quad: a gap after the last glyph's end is one.
            if q.pos[1] != last.0 {
                out.push('\n');
            } else if q.pos[0] > last.1 + 1 {
                out.push(' ');
            }
            out.push(ch);
            last = (q.pos[1], q.pos[0] + q.size[0]);
        }
        out
    }

    fn quad_rect(q: &Quad) -> Rect {
        Rect::new(
            i32::from(q.pos[0]),
            i32::from(q.pos[1]),
            i32::from(q.size[0]),
            i32::from(q.size[1]),
        )
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.intersect(b).is_some()
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.right() <= outer.right()
            && inner.bottom() <= outer.bottom()
    }

    #[test]
    fn the_clock_is_minutes_and_seconds() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(65), "1:05");
        assert_eq!(clock(3600 + 9), "1:00:09");
    }

    #[test]
    fn a_battle_row_reads_as_plain_sentences() {
        let b = &data().battles[0];
        assert_eq!(b.headline(), "1:40  60 soldiers killed");
        assert_eq!(
            b.losses_text(),
            "Mario lost 20, Brood lost 22, Titan-spawn lost 7, Grubfolk lost 11"
        );
        let one = BattleRow {
            killed: 1,
            ..BattleRow::default()
        };
        assert!(one.headline().ends_with("1 soldier killed"));
    }

    #[test]
    fn it_shows_the_headline_length_and_stats() {
        let mut s = PostGameScreen::new(data());
        let mut ui = Ui::new();
        frame(&mut s, &mut ui, (1280, 720), UiInput::default());
        let t = text_of(&ui);
        for want in [
            "Victory",
            "Match length 15:05",
            "Income",
            "Army value",
            "Supply",
            "Biggest battles",
            "Deadliest regiment",
            "Ashigaru of Mario: 51 kills",
            "broke and ran 4 times and lived.",
            "Watch",
            "Back to the field",
            "Main menu",
            "Titan-spawn lost 7",
            "1:40",
            "14m",
        ] {
            assert!(t.contains(want), "missing {want:?} in\n{t}");
        }
    }

    #[test]
    fn the_next_round_button_shows_only_with_rounds_that_offer_one() {
        let screen = (1280, 720);
        let l = layout(screen, 5);
        let mut ui = Ui::new();
        // Without Play both sides there is no such button to click.
        let mut s = PostGameScreen::new(data());
        assert_eq!(click(&mut s, &mut ui, screen, l.next), PostGameEvent::None);
        // After round 1 it offers round 2 and says how round 1 went.
        let mut d = data();
        d.rounds = Some(RoundsCard {
            lines: vec!["Round 1: Mario took the keep in 7:12.".into()],
            next: Some("Round 2: swap sides".into()),
        });
        let mut s = PostGameScreen::new(d);
        assert_eq!(
            click(&mut s, &mut ui, screen, l.next),
            PostGameEvent::NextRound
        );
        assert!(text_of(&ui).contains("Round 2: swap sides"));
        assert!(text_of(&ui).contains("Mario took the keep in 7:12"));
        // After round 2 the lines are all there is.
        let mut d = data();
        d.rounds = Some(RoundsCard {
            lines: vec!["Mario wins.".into()],
            next: None,
        });
        let mut s = PostGameScreen::new(d);
        assert_eq!(click(&mut s, &mut ui, screen, l.next), PostGameEvent::None);
    }

    #[test]
    fn layout_fits_every_window_without_overlap() {
        for screen in SCREENS {
            let l = layout(screen, 5);
            let whole = Rect::new(0, 0, screen.0, screen.1);
            assert!(inside(l.panel, whole), "{screen:?}");
            assert_eq!(l.rows.len(), 5, "{screen:?}");
            let mut parts = vec![
                l.chart, l.legend, l.battles, l.stats, l.back, l.menu, l.next, l.scroll,
            ];
            parts.extend(l.tabs);
            for p in &parts {
                assert!(inside(*p, l.panel), "{screen:?} {p:?}");
            }
            // The left column's parts, the battles column, the stats and
            // the buttons never overlap one another.
            for (i, a) in parts.iter().enumerate() {
                for b in &parts[i + 1..] {
                    assert!(!overlaps(*a, *b), "{screen:?} {a:?} {b:?}");
                }
            }
            for (i, r) in l.rows.iter().enumerate() {
                assert!(inside(r.row, l.battles), "{screen:?} row {i}");
                for p in [r.text, r.watch, r.extra] {
                    assert!(inside(p, r.row), "{screen:?} row {i} {p:?}");
                }
                assert!(!overlaps(r.text, r.watch) && !overlaps(r.watch, r.extra));
                if let Some(next) = l.rows.get(i + 1) {
                    assert!(!overlaps(r.row, next.row));
                }
            }
        }
    }

    #[test]
    fn all_text_lies_inside_the_panel_and_never_collides() {
        for screen in SCREENS {
            let mut s = PostGameScreen::new(data());
            let mut ui = Ui::new();
            for tab in 0..3 {
                s.select_tab(tab);
                frame(&mut s, &mut ui, screen, UiInput::default());
                let l = layout(screen, 5);
                let banner_w = text_width("Victory", 3) + 40;
                let banner = Rect::new(l.panel.x + 8, 0, banner_w, l.tabs[0].y - 2);
                let g: Vec<Rect> = glyphs(&ui)
                    .iter()
                    .map(quad_rect)
                    .filter(|r| !overlaps(*r, banner))
                    .collect();
                assert!(g.len() > 200, "{screen:?}");
                for r in &g {
                    assert!(inside(*r, l.panel), "{screen:?} tab {tab} {r:?}");
                }
                for (i, a) in g.iter().enumerate() {
                    for b in &g[i + 1..] {
                        assert!(!overlaps(*a, *b), "{screen:?} tab {tab} {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_long_headline_is_smaller_rather_than_cut() {
        for headline in ["Victory", "Victory - The attackers held the keep"] {
            let mut d = data();
            d.headline = headline.into();
            let mut s = PostGameScreen::new(d);
            let mut ui = Ui::new();
            frame(&mut s, &mut ui, (1024, 768), UiInput::default());
            assert!(text_of(&ui).contains(headline), "{headline}");
        }
    }

    #[test]
    fn the_longest_lines_still_fit_at_the_smallest_window() {
        let mut d = data();
        d.deadliest = Some("A".repeat(200));
        d.funny = Some("B".repeat(200));
        d.headline = "Choir of the Long Name wins".into();
        d.battles[0].losses = (0..6)
            .map(|i| (format!("Player number {i}"), 100))
            .collect();
        for p in &mut d.players {
            p.name = "A very long player name".into();
        }
        let mut s = PostGameScreen::new(d);
        let mut ui = Ui::new();
        let screen = (800, 600);
        frame(&mut s, &mut ui, screen, UiInput::default());
        let l = layout(screen, 5);
        for q in glyphs(&ui) {
            let r = quad_rect(&q);
            if r.y > l.panel.y {
                assert!(inside(r, l.panel), "{r:?}");
            }
        }
    }

    #[test]
    fn clicking_the_buttons_asks_for_the_right_thing() {
        let screen = (1280, 720);
        let l = layout(screen, 5);
        let mut s = PostGameScreen::new(data());
        let mut ui = Ui::new();
        assert_eq!(click(&mut s, &mut ui, screen, l.back), PostGameEvent::Back);
        assert_eq!(
            click(&mut s, &mut ui, screen, l.menu),
            PostGameEvent::MainMenu
        );
        for i in 0..5 {
            assert_eq!(
                click(&mut s, &mut ui, screen, l.rows[i].watch),
                PostGameEvent::Watch(i)
            );
        }
        // Restage under Watch, where the battle can be restaged.
        assert_eq!(
            click(&mut s, &mut ui, screen, l.rows[0].extra),
            PostGameEvent::Restage(0)
        );
        assert_eq!(
            click(&mut s, &mut ui, screen, l.rows[1].extra),
            PostGameEvent::None
        );
        assert_eq!(
            key(&mut s, &mut ui, |i| i.escape = true),
            PostGameEvent::Back
        );
    }

    #[test]
    fn a_press_released_elsewhere_does_nothing() {
        let screen = (1280, 720);
        let l = layout(screen, 5);
        let mut s = PostGameScreen::new(data());
        let mut ui = Ui::new();
        let on = |r: Rect| (r.x + 4, r.y + 4);
        frame(
            &mut s,
            &mut ui,
            screen,
            UiInput {
                mouse: on(l.rows[1].watch),
                pressed: true,
                ..UiInput::default()
            },
        );
        let e = frame(
            &mut s,
            &mut ui,
            screen,
            UiInput {
                mouse: on(l.back),
                released: true,
                ..UiInput::default()
            },
        );
        assert_eq!(e, PostGameEvent::None);
    }

    #[test]
    fn tabs_switch_by_click_and_by_arrow_keys() {
        let screen = (1280, 720);
        let l = layout(screen, 5);
        let mut s = PostGameScreen::new(data());
        let mut ui = Ui::new();
        assert_eq!(s.tab(), 0);
        click(&mut s, &mut ui, screen, l.tabs[2]);
        assert_eq!(s.tab(), 2);
        click(&mut s, &mut ui, screen, l.tabs[1]);
        assert_eq!(s.tab(), 1);
        key(&mut s, &mut ui, |i| i.right = true);
        assert_eq!(s.tab(), 2);
        key(&mut s, &mut ui, |i| i.right = true);
        assert_eq!(s.tab(), 0);
        key(&mut s, &mut ui, |i| i.left = true);
        assert_eq!(s.tab(), 2);
    }

    #[test]
    fn each_tab_draws_its_own_lines_and_the_peak_on_the_left() {
        let mut s = PostGameScreen::new(data());
        let mut ui = Ui::new();
        let mut seen = Vec::new();
        for tab in 0..3 {
            s.select_tab(tab);
            frame(&mut s, &mut ui, (1280, 720), UiInput::default());
            let peak = s.data().graphs[tab].iter().flatten().max().unwrap();
            assert!(text_of(&ui).contains(&peak.to_string()), "tab {tab}");
            // One colour of line per player is on the chart.
            let l = layout((1280, 720), 5);
            for p in &s.data().players {
                let c = rgb(p.color);
                assert!(
                    ui.draw.quads.iter().any(|q| q.glyph == SOLID
                        && q.color == c
                        && overlaps(quad_rect(q), l.chart)),
                    "{} on tab {tab}",
                    p.name
                );
            }
            seen.push(ui.draw.quads.clone());
        }
        assert_ne!(seen[0], seen[1]);
        assert_ne!(seen[1], seen[2]);
    }

    #[test]
    fn six_players_over_a_long_match_stay_under_the_quad_limit() {
        let mut d = data();
        let n = 360;
        d.sample_secs = (1..=n).map(|i| i * 10).collect();
        d.length_secs = n * 10;
        d.graphs = std::array::from_fn(|_| {
            (0..6u32)
                .map(|p| (0..n).map(|i| (i * 31 + p * 977) % 9000).collect())
                .collect()
        });
        let mut s = PostGameScreen::new(d);
        let mut ui = Ui::new();
        frame(&mut s, &mut ui, (2560, 1440), UiInput::default());
        assert!(ui.draw.quads.len() < crate::draw::MAX_QUADS / 2);
        assert!(text_of(&ui).contains("60m"));
    }

    #[test]
    fn it_copes_with_no_data_and_tiny_windows() {
        let mut s = PostGameScreen::new(PostGame::default());
        let mut ui = Ui::new();
        frame(&mut s, &mut ui, (800, 600), UiInput::default());
        let t = text_of(&ui);
        assert!(t.contains("No battle was big enough to list."), "{t}");
        assert!(t.contains("No regiment made a kill."));
        for screen in [(640, 400), (320, 240), (2560, 1440)] {
            for data in [PostGame::default(), data()] {
                let mut s = PostGameScreen::new(data);
                frame(&mut s, &mut ui, screen, UiInput::default());
                assert!(!ui.draw.quads.is_empty());
            }
        }
        // One sample is a dot, and an empty series draws nothing.
        let mut d = data();
        d.sample_secs = vec![10];
        d.graphs = std::array::from_fn(|_| vec![vec![5], vec![], vec![9]]);
        let mut s = PostGameScreen::new(d);
        frame(&mut s, &mut ui, (1280, 720), UiInput::default());
    }

    #[test]
    fn fewer_battles_keep_the_other_buttons_working() {
        let screen = (1280, 720);
        let mut d = data();
        d.battles.truncate(2);
        let mut s = PostGameScreen::new(d);
        let mut ui = Ui::new();
        let l = layout(screen, 2);
        assert_eq!(l.rows.len(), 2);
        assert_eq!(
            click(&mut s, &mut ui, screen, l.rows[1].watch),
            PostGameEvent::Watch(1)
        );
        assert_eq!(click(&mut s, &mut ui, screen, l.back), PostGameEvent::Back);
        assert_eq!(
            click(&mut s, &mut ui, screen, l.menu),
            PostGameEvent::MainMenu
        );
    }

    #[test]
    fn text_keeps_to_its_place_at_every_scale() {
        let mut long = data();
        long.players[0].name = "Violet (Marshal Ana of the Marrow)".into();
        long.battles[0].losses[0].0 = long.players[0].name.clone();
        for screen in crate::text_check::screens() {
            let mut s = PostGameScreen::new(long.clone());
            let mut ui = Ui::new();
            frame(&mut s, &mut ui, screen, UiInput::default());
            crate::text_check::text_keeps_to_its_place("the report", &ui.draw, screen);
        }
    }
}
