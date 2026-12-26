//! The Siege on screen (docs/48-siege.md, "Presentation"): a panel with the
//! side the viewer is on and each holding with its holder and how far it is
//! taken, a ring on the ground at each holding, and the news of holdings
//! changing hands. The clock and the keep's count are on the banners
//! (`objectives`). All of it is read from the world; none of it changes play.

use gc_data::Faction;
use gc_render::BoxInstance;
use gc_sim::events::Event;
use gc_sim::siege::{Holding, HoldingKind, TAKE_SECS, TAKE_TILES};
use gc_sim::{PlayerId, TICKS_PER_SECOND};
use gc_ui::council::Form;
use gc_ui::draw::{Color, HEADLET, SMALL, fit, text_height, text_width};
use gc_ui::icons::{Icon, icon};
use gc_ui::news::News;
use gc_ui::skin::Fade;
use gc_ui::ui::theme;
use glam::{Vec2, Vec3};

use crate::camp_marks::push_dashed_ring;
use crate::siege_names::{holding_names, mid};
use crate::{Running, color_of, from_fx_vec};

/// A holding nobody holds: grey, as a Shrine nobody holds.
pub use crate::titan_ui::NEUTRAL;

/// The dashes of a holding's outer ring; the inner one that fills as it
/// is taken has a Shrine's (holdings are taken as Shrines are).
const RING_DASHES: usize = 16;
/// How high a beacon's basket of coals is, its fire's colour, and how far
/// its light reaches (tiles).
const BEACON_COALS: f32 = 3.0;
const BEACON_FIRE: [u8; 3] = [255, 150, 60];
const BEACON_LIGHT: f32 = 16.0;
/// How much taller a holding's standard is than the post it stands in for.
const STANDARD_TALLER: f32 = 1.6;
use crate::props::{self, Prop};
use crate::titan_ui::{FILL_DASHES, fill_dashes};

/// The holdings' places in the panel: by act, the last objective at the
/// end, ties in the map's order.
pub fn panel_order(holdings: &[Holding]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..holdings.len()).collect();
    order.sort_by_key(|&i| (holdings[i].last, holdings[i].act, i));
    order
}

/// "taking 12/20 s".
pub fn taking_text(secs: u8) -> String {
    format!("taking {}/{TAKE_SECS} s", secs.min(TAKE_SECS))
}

/// The news line for a holding taken: `by_me` when the viewer took it,
/// `lost` when it was theirs, else by which side (`attackers`) took it and
/// whether from someone (`held`).
pub fn news_line(name: &str, by_me: bool, lost: bool, attackers: bool, held: bool) -> String {
    let name = mid(name);
    match (by_me, lost, attackers) {
        (true, _, _) => format!("You took {name}"),
        (false, true, _) => format!("You lost {name}"),
        (false, false, true) => format!("The attackers took {name}"),
        (false, false, false) if held => format!("The defenders retook {name}"),
        (false, false, false) => format!("The defenders took {name}"),
    }
}

/// The Light the beacon button's tip ([`BEACON_DELAY_SECS`], in minutes).
pub const BEACON_TIP: &str =
    "Light the beacon you hold. A relief army comes about 6 minutes later.";

/// A line of the panel under the holdings: what it is about on the left,
/// how it stands on the right.
pub struct Beat {
    pub icon: Icon,
    pub label: &'static str,
    pub value: String,
    pub ink: Color,
}

impl Beat {
    pub fn new(icon: Icon, label: &'static str, value: impl Into<String>, ink: Color) -> Beat {
        Beat {
            icon,
            label,
            value: value.into(),
            ink,
        }
    }
}

/// What is left of the defenders' stores.
fn stores_beat(percent: u32) -> Beat {
    let ink = if percent > 75 {
        theme::INK
    } else {
        theme::WAVER_INK
    };
    Beat::new(
        Icon::Supply,
        "Defenders' stores",
        format!("{percent}%"),
        ink,
    )
}

/// A beacon's line in the panel: its relief army is "not called", comes "in
/// 3:12" (`left` ticks to go), "has come", or "never came" (`came`: how many
/// of its regiments came, once its time came).
pub fn relief_beat(lit: bool, came: Option<u8>, left: u32) -> Beat {
    let (value, ink) = if came == Some(0) {
        ("never came".to_string(), theme::INK_MUTED)
    } else if came.is_some() {
        ("has come".to_string(), theme::INK)
    } else if lit {
        let clock = crate::company_ui::clock(left);
        (format!("in {clock}"), theme::WAVER_INK)
    } else {
        ("not called".to_string(), theme::INK_MUTED)
    };
    Beat::new(Icon::Torch, "Relief army", value, ink)
}

/// A hidden way's line in the panel.
pub fn way_beat(open: bool) -> Beat {
    let (value, ink) = if open {
        ("found", theme::WAVER_INK)
    } else {
        ("shut", theme::INK_MUTED)
    };
    Beat::new(Icon::Compass, "Hidden way", value, ink)
}

/// The news of a beacon lit, with `left` ticks until its relief, or
/// (`dawn`) with its relief waiting for the dawn hour instead of a delay.
/// The attackers hear that the defenders lit it.
pub fn beacon_lit_news(attacker: bool, left: u32, dawn: bool) -> String {
    let clock = crate::company_ui::clock(left);
    match (attacker, dawn) {
        (true, false) => format!("The defenders lit a beacon. Their relief comes in {clock}."),
        (true, true) => "The defenders lit a beacon. Their relief comes at dawn.".to_string(),
        (false, false) => format!("The beacon is lit. Relief comes in {clock}."),
        (false, true) => "The beacon is lit. Relief at dawn.".to_string(),
    }
}

/// The news of a wall stretch felled.
pub fn breach_news(attacker: bool) -> &'static str {
    if attacker {
        "Breach! The wall is open."
    } else {
        "Breach! They are through the wall."
    }
}

/// The news of a gate or gatehouse destroyed.
pub fn gate_news(attacker: bool) -> &'static str {
    if attacker {
        "The gate is down."
    } else {
        "Our gate is down!"
    }
}

/// How close in tiles, and how soon in ticks, a second wall or gate falling
/// counts as the same breach: a stretch under fire falls a tile at a time,
/// and only the first hole in it is news.
pub const BREACH_RADIUS: f32 = 20.0;
pub const BREACH_GAP_TICKS: u32 = 60 * TICKS_PER_SECOND;

/// The breaches and gates told lately, so a run of falling tiles is told once.
#[derive(Default)]
pub struct Breaches {
    /// What was told: whether it was a gate, the tick, and where.
    told: Vec<(bool, u32, Vec2)>,
}

impl Breaches {
    /// Whether a wall (`gate` false) or gate falling at `at` on `tick` is
    /// news: not when one of its kind was told within [`BREACH_GAP_TICKS`]
    /// and [`BREACH_RADIUS`] tiles. Telling it notes it.
    pub fn admit(&mut self, gate: bool, tick: u32, at: Vec2) -> bool {
        self.told
            .retain(|&(_, t, _)| tick.saturating_sub(t) < BREACH_GAP_TICKS);
        if self
            .told
            .iter()
            .any(|&(g, _, p)| g == gate && p.distance(at) < BREACH_RADIUS)
        {
            return false;
        }
        self.told.push((gate, tick, at));
        true
    }
}

/// The act the siege has reached, 1 to 3, for its music: one past the
/// highest act among the ground holdings the attackers hold (`attacks` says
/// who they are), the last objective counting as act 3, and none above 3.
/// A hut raises nothing and does not count: it pays and shakes nobody.
pub fn siege_act(holdings: &[Holding], attacks: impl Fn(PlayerId) -> bool) -> u8 {
    let reached = holdings
        .iter()
        .filter(|h| h.kind.is_ground() && h.holder.is_some_and(&attacks))
        .map(|h| if h.last { 3 } else { h.act })
        .max()
        .unwrap_or(0);
    (reached + 1).min(3)
}

/// The news of a relief army come: `regiments` of it.
pub fn relief_news(attacker: bool, regiments: u8) -> String {
    if regiments == 0 {
        return if attacker {
            "The defenders' relief never came".to_string()
        } else {
            "The relief never came".to_string()
        };
    }
    let n = format!(
        "{regiments} {}",
        crate::buildings::plural(usize::from(regiments), "regiment", "regiments")
    );
    if attacker {
        format!("The defenders' relief has come: {n}")
    } else {
        format!("Relief has come: {n}")
    }
}

/// The news of the hidden way found.
pub fn way_found_news(attacker: bool) -> String {
    if attacker {
        "You found the hidden way".to_string()
    } else {
        "The attackers found the hidden way".to_string()
    }
}

/// The room between the panel's edge and what is in it.
const PAD: i32 = 10;
/// The panel's heading with the rule under it, and the council's heading.
const HEAD_ROOM: i32 = 24;
const COUNCIL_ROOM: i32 = 24;
/// The widest a holder's name is written.
const HOLDER_W: i32 = 116;

/// Where the Siege panel stands and how it is set.
struct Place {
    panel: gc_ui::Rect,
    /// How far apart its lines are.
    line: i32,
    /// How many lines there is room for.
    shown: usize,
    /// How the council's buttons are set. Only in full do they have a
    /// heading, and on the least window the panel has none either.
    form: Form,
}

/// Where the Siege panel stands, `w` wide with `lines` lines under its
/// heading and `buttons` council buttons under those: at the field's top
/// right, under the `powers` power buttons where those reach that far. It
/// closes up where a button of `over`, the HUD's other panels, stands low
/// in that corner, and shows fewer lines rather than run under one. `None`
/// where there is no room for the buttons.
fn panel_place(
    screen: (i32, i32),
    w: i32,
    (lines, buttons): (usize, usize),
    powers: usize,
    over: &[gc_ui::Rect],
) -> Option<Place> {
    const OFF: i32 = 8;
    let field = gc_ui::hud::HudLayout::new(screen).field;
    let x = screen.0 - w - OFF;
    let row = gc_ui::powers::row_rect(field, powers).filter(|r| r.right() > x);
    let y = row.map_or(gc_ui::hud::TOP_BAR_HEIGHT + OFF, |r| r.bottom());
    // Under a panel hanging from the top bar (the prisoners').
    let y = (over.iter())
        .filter(|r| r.right() > x && r.y > 0 && r.y <= field.y + OFF)
        .map(|r| r.bottom() + 4)
        .fold(y, i32::max);
    let foot = (over.iter())
        .filter(|r| r.right() > x && r.y > field.y + field.h / 2)
        .map(|r| r.y)
        .fold(field.bottom(), i32::min);
    let rest = |form: Form| {
        let heads = match form {
            Form::Full if buttons > 0 => HEAD_ROOM + COUNCIL_ROOM,
            Form::Full | Form::Small => HEAD_ROOM,
            Form::Tight => 0,
        };
        2 * PAD + heads + form.height(buttons)
    };
    let h = text_height(1);
    let room = foot - y - 2;
    let count = lines.max(1) as i32;
    let form = [(Form::Full, h + 1), (Form::Small, h - 1)]
        .into_iter()
        .find(|&(form, line)| count * line + rest(form) <= room)
        .map_or(Form::Tight, |(form, _)| form);
    // Letters are 12 tall, so lines may close up a little under their height.
    let line = ((room - rest(form)) / count).clamp(h - 4, h + 5);
    let shown = usize::try_from((room - rest(form)) / line).unwrap_or(0);
    let shown = shown.min(lines);
    let tall = shown as i32 * line + rest(form);
    (tall <= room).then(|| Place {
        panel: gc_ui::Rect::new(x, y, w, tall),
        line,
        shown,
        form,
    })
}

/// Which of `lines` lines are shown where there is room for `room`: those
/// `settled` go first, then the earliest, the last ones standing longest.
fn lines_kept(settled: &[bool], lines: usize, room: usize) -> Vec<bool> {
    let mut kept = vec![true; lines];
    let mut over = lines.saturating_sub(room);
    let done = (0..lines).filter(|&i| settled.get(i) == Some(&true));
    let rest = (0..lines).filter(|&i| settled.get(i) != Some(&true));
    for i in done.chain(rest) {
        if over == 0 {
            break;
        }
        kept[i] = false;
        over -= 1;
    }
    kept
}

impl Running {
    /// Whether beacon `beacon`'s relief, due on tick `comes`, is waiting
    /// for the dawn hour rather than its delay. Lit after the hour has
    /// passed, it comes after its delay.
    pub(crate) fn waits_for_dawn(&self, beacon: u8, comes: u32) -> bool {
        let now = self.world.tick_count();
        (self.world.siege_beacons().get(usize::from(beacon))).is_some_and(|b| {
            b.setup.hour.is_some() && comes.saturating_sub(now) > b.setup.delay_ticks
        })
    }

    /// The names of this Siege's holdings (see [`crate::siege_names`]).
    /// They hang on the land alone, so they are made once a match.
    pub(crate) fn siege_names(&self) -> &[String] {
        (self.holding_names)
            .get_or_init(|| holding_names(self.world.holdings(), self.heightmap.siege.as_ref()))
    }

    /// The last objective's name, as it reads inside a sentence.
    pub(crate) fn last_objective_name(&self) -> String {
        let names = self.siege_names();
        let last = self.world.holdings().iter().position(|h| h.last);
        last.and_then(|i| names.get(i))
            .map_or_else(|| "the Keep".to_string(), |n| mid(n))
    }

    /// The hover tip of the holding at `p`, if one is there: its name, and
    /// who holds it.
    pub(crate) fn holding_tip(&self, p: Vec2) -> Option<(usize, String, Vec<String>)> {
        let (i, h) = (self.world.holdings().iter().enumerate())
            .find(|(_, h)| from_fx_vec(h.at).distance(p) <= TAKE_TILES as f32)?;
        let name = self.siege_names()[i].clone();
        let holder = match h.holder {
            Some(p) => format!("Held by {}", gc_match::battle::party_name(&self.parties, p)),
            None => "Held by nobody".to_string(),
        };
        let what = if h.last {
            "The last objective".to_string()
        } else {
            format!("Act {}", h.act)
        };
        Some((i, name, vec![what, holder]))
    }

    /// The first beacon the viewer may light now, if any.
    pub(crate) fn lightable_beacon(&self) -> Option<u8> {
        if self.watching.is_some() {
            return None;
        }
        let side = self.sandbox.side;
        (0..self.world.siege_beacons().len())
            .find(|&k| self.world.may_light(side, k))
            .map(|k| k as u8)
    }

    /// The Light the beacon button's tip, while the viewer may light one.
    pub(crate) fn beacon_button(&self) -> Option<&'static str> {
        self.lightable_beacon().map(|_| BEACON_TIP)
    }

    /// The Light the beacon button: ask the sim to light the beacon.
    pub(crate) fn light_beacon(&mut self) {
        if let Some(beacon) = self.lightable_beacon() {
            self.orders([gc_sim::Command::LightBeacon { beacon }]);
        }
    }

    /// The Siege panel: the viewer's side and each holding, at the top right
    /// under the top bar, and where it is. Nothing outside a Siege.
    /// The war council's buttons stand under its lines and take `input`.
    pub(crate) fn draw_siege_panel(
        &mut self,
        screen: (i32, i32),
        input: gc_ui::hud::HudInput,
    ) -> Option<gc_ui::Rect> {
        let Some(view) = self.world.siege_view() else {
            self.hud.council.hide();
            return None;
        };
        let side = self.sandbox.side;
        let holdings = self.world.holdings();
        let names = self.siege_names();
        let who = |p: Option<PlayerId>| match p {
            Some(p) => gc_match::battle::party_name(&self.parties, p),
            None => "nobody".to_string(),
        };

        // A watcher outside the Siege sees no side of its own.
        let (sign, head) = if view.attacks(side) {
            (Icon::Sword, "You attack")
        } else if view.defends(side) {
            (Icon::Castle, "You defend")
        } else {
            (Icon::Eye, "The siege")
        };
        // Each row: the holder's colour, the name, and who holds it or how
        // far a taking has got, which also fills the row.
        struct Row {
            name: String,
            swatch: [u8; 3],
            holder: String,
            taking: Option<(u8, [u8; 3])>,
            last: bool,
            /// Held for good: nothing more happens there.
            settled: bool,
        }
        let mut rows: Vec<Row> = panel_order(holdings)
            .into_iter()
            .map(|i| {
                let h = &holdings[i];
                let mut holder = match h.holder {
                    Some(p) if p == side && self.watching.is_none() => "You".to_string(),
                    p => fit(&who(p), 1, HOLDER_W),
                };
                if h.locked {
                    holder += ", for good";
                }
                Row {
                    name: match h.kind {
                        HoldingKind::Hut { .. } => format!("{} (hidden way)", names[i]),
                        _ => names[i].clone(),
                    },
                    swatch: h.holder.map_or(NEUTRAL, |p| color_of(&self.parties, p)),
                    holder: h.taking.map_or(holder, |(_, s)| taking_text(s)),
                    taking: h.taking.map(|(p, s)| (s, color_of(&self.parties, p))),
                    last: h.last,
                    settled: h.locked,
                }
            })
            .collect();
        let now = self.world.tick_count();
        let mut beats = vec![stores_beat(view.stores)];
        for b in self.world.siege_beacons() {
            let left = b.lit.map_or(0, |(_, comes)| comes.saturating_sub(now));
            beats.push(relief_beat(b.lit.is_some(), b.came, left));
        }
        for w in self.world.siege_ways() {
            beats.push(way_beat(w.open));
        }
        for u in self.world.council_under_way() {
            beats.push(crate::council_ui::under_way_beat(u, now));
        }

        // Two columns: what, and how it stands.
        const MARK: i32 = 20;
        const GAP: i32 = 16;
        const CROWN: i32 = 18;
        let wide = |s: &str| text_width(s, 1);
        let mut w = MARK + text_width(head, HEADLET);
        for r in &rows {
            let crown = if r.last { CROWN } else { 0 };
            w = w.max(MARK + wide(&r.name) + crown + GAP + wide(&r.holder));
        }
        for b in &beats {
            w = w.max(MARK + wide(b.label) + GAP + wide(&b.value));
        }
        let buttons = self.council_buttons();
        if buttons > 0 {
            w = w.max(gc_ui::council::BUTTON_W);
        }
        let lines = rows.len() + beats.len();
        let over: Vec<gc_ui::Rect> = self.hud.covered().collect();
        let powers = self.offered_powers().count();
        let place = panel_place(screen, w + 2 * PAD, (lines, buttons), powers, &over);
        let Some(place) = place else {
            self.hud.council.hide();
            return None;
        };
        let Place {
            panel, line, form, ..
        } = place;
        // On a very small window the holdings lost or won for good go first.
        let settled: Vec<bool> = rows.iter().map(|r| r.settled).collect();
        let mut kept = lines_kept(&settled, lines, place.shown).into_iter();
        rows.retain(|_| kept.next() == Some(true));
        beats.retain(|_| kept.next() == Some(true));
        let draw = &mut self.hud.draw;
        draw.plate(panel, theme::GROUND);
        let (x, right) = (panel.x + PAD, panel.right() - PAD);
        let mut y = panel.y + PAD;
        if form != Form::Tight {
            icon(draw, gc_ui::Rect::new(x, y, 16, 16), sign, theme::GOLD);
            draw.text(x + MARK, y - 1, HEADLET, theme::GOLD, head);
            let rule = gc_ui::Rect::new(x, y + HEAD_ROOM - 6, right - x, 1);
            draw.fade(rule, Fade::Right, theme::BRONZE);
            y += HEAD_ROOM;
        }
        // Lines closer than body text's take the caption's.
        let scale = if line < text_height(1) { SMALL } else { 1 };
        let up = (line - text_height(scale)) / 2;
        let mark = (line - 1).min(13);
        // Where a mark `side` across stands in the middle of the line at `y`.
        let middle = |y: i32, side: i32| y + (line - side) / 2;
        for r in &rows {
            if let Some((secs, [cr, cg, cb])) = r.taking {
                let bar = gc_ui::Rect::new(x - 3, y, right - x + 6, line - 1);
                let done = bar.w * i32::from(secs.min(TAKE_SECS)) / i32::from(TAKE_SECS);
                draw.fill(bar, 2, 0, theme::FIELD);
                draw.fill(
                    gc_ui::Rect::new(bar.x, bar.y, done, bar.h),
                    2,
                    2,
                    [cr, cg, cb, 150],
                );
            }
            let ty = y + up;
            let swatch = gc_ui::Rect::new(x + 1, middle(y, mark), mark, mark);
            draw.fill(swatch, 3, 0, theme::EDGE);
            let [cr, cg, cb] = r.swatch;
            draw.gloss(swatch.inset(1), 2, [cr, cg, cb, 255]);
            let ink = if r.last { theme::GOLD } else { theme::INK };
            draw.text(x + MARK, ty, scale, ink, &r.name);
            if r.last {
                let at = x + MARK + text_width(&r.name, scale) + 4;
                icon(
                    draw,
                    gc_ui::Rect::new(at, middle(y, mark), mark, mark),
                    Icon::Crown,
                    ink,
                );
            }
            let ink = match r.taking {
                Some(_) => theme::LINEN,
                None => theme::INK_MUTED,
            };
            draw.text_right(right, ty, scale, ink, &r.holder);
            y += line;
        }
        for b in &beats {
            let ty = y + up;
            icon(
                draw,
                gc_ui::Rect::new(x, middle(y, mark + 2), mark + 2, mark + 2),
                b.icon,
                theme::INK_MUTED,
            );
            draw.text(x + MARK, ty, scale, theme::INK, b.label);
            draw.text_right(right, ty, scale, b.ink, &b.value);
            y += line;
        }
        if buttons > 0 {
            if form == Form::Full {
                let rule = gc_ui::Rect::new(x, y + 2, right - x, 1);
                draw.fade(rule, Fade::Right, theme::BRONZE);
                draw.text(x, y + 5, HEADLET, theme::GOLD, "War council");
                y += COUNCIL_ROOM;
            }
            self.run_council((x, y, right - x), form, input);
        } else {
            self.hud.council.hide();
        }
        Some(panel)
    }

    /// The model that stands at holding `n`, and how big it is drawn: a
    /// beacon, a hut, or on other ground its holder's own standard (the
    /// banner and drum where nobody or the Clans hold it, whose cloth it is).
    fn holding_model(&self, n: usize, h: &Holding, height: f32) -> Option<(usize, f32)> {
        let props = &self.art.as_ref()?.props;
        let faction = || h.holder.map(|p| self.faction_of(p));
        let own = match h.kind {
            HoldingKind::Beacon => {
                let lit = (self.world.siege_beacons().iter())
                    .any(|b| usize::from(b.setup.holding) == n && b.lit.is_some());
                props.beacons[usize::from(lit)]
            }
            HoldingKind::Hut { .. } => props.hut,
            HoldingKind::Ground | HoldingKind::Dam { .. } => {
                (props.holding).filter(|_| faction().is_none_or(|f| f == Faction::EmberClans))
            }
        };
        own.map(|model| (model, 1.0)).or_else(|| {
            let model = props.standards[faction()?.index()]?;
            Some((model, height * STANDARD_TALLER / props::STANDARD_POLE))
        })
    }

    /// The fires of the lit beacons on screen, for `dt` seconds: high while
    /// the relief army is on its way, and embers once it has come.
    pub(crate) fn tend_beacons(&mut self, dt: f32, cull: &gc_render::Cull) {
        if dt <= 0.0 {
            return;
        }
        for b in self.world.siege_beacons() {
            let holding = self.world.holdings().get(usize::from(b.setup.holding));
            let (Some(h), true) = (holding, b.lit.is_some()) else {
                continue;
            };
            let at = from_fx_vec(h.at);
            let coals = Vec3::new(
                at.x,
                self.heightmap.drawn_height(at.x, at.y) + BEACON_COALS,
                at.y,
            );
            if !cull.in_view(coals, 8.0) {
                continue;
            }
            let fx = &mut self.effects;
            if b.came.is_none() {
                fx.blaze(coals, 1.2, dt);
                fx.regiment_light(coals + Vec3::Y, BEACON_FIRE, BEACON_LIGHT, 1.5, 0);
            } else {
                fx.cinders(coals, 0.3, 2.0 * dt);
                fx.hearth(coals, 0.4, dt);
            }
        }
    }

    /// A ring on the ground at each holding in its holder's colour (grey
    /// while nobody holds it), with an inner ring that fills as it is taken.
    pub fn push_siege_marks(&mut self) {
        for (n, h) in self.world.holdings().iter().enumerate() {
            let at = from_fx_vec(h.at);
            let color = h.holder.map_or(NEUTRAL, |p| color_of(&self.parties, p));
            // A beacon's ring is thin and tall; a hut's is small and has few
            // dashes, so neither reads as ground.
            let (dashes, dash, tall) = match h.kind {
                HoldingKind::Beacon => (RING_DASHES * 2, [0.3, 0.06, 0.2], 3.2),
                HoldingKind::Hut { .. } => (8, [0.6, 0.06, 0.2], 0.8),
                _ => (RING_DASHES, [0.6, 0.06, 0.2], 1.4),
            };
            let height = if h.last { 2.4 } else { tall };
            let model = self.holding_model(n, h, height);
            let out = &mut self.instances;
            push_dashed_ring(out, at, TAKE_TILES as f32, dashes, dash, color);
            let planted = (self.art.as_mut().zip(model)).is_some_and(|(art, (model, scale))| {
                let prop = Prop {
                    scale,
                    color,
                    still: true,
                    ..Prop::at(at)
                };
                props::put(art, model, prop, self.heightmap.drawn_height(at.x, at.y))
            });
            if !planted {
                out.push(BoxInstance {
                    pos: at.to_array(),
                    facing: [0.0, 1.0],
                    size: [0.35, height, 0.35],
                    color: [color[0], color[1], color[2], 0],
                    lift: 0.0,
                });
            }
            if let Some((taker, secs)) = h.taking {
                let c = color_of(&self.parties, taker);
                for k in 0..fill_dashes(secs) {
                    let along =
                        Vec2::from_angle(std::f32::consts::TAU * k as f32 / FILL_DASHES as f32);
                    out.push(BoxInstance {
                        pos: (at + along * (TAKE_TILES as f32 - 1.0)).to_array(),
                        facing: along.to_array(),
                        size: [0.3, 0.06, 0.16],
                        color: [c[0], c[1], c[2], 255],
                        lift: 0.01,
                    });
                }
            }
        }
    }

    /// The news of the last tick's holdings taken.
    pub fn siege_news(&self) -> Vec<News> {
        let taken = |e: &Event| {
            matches!(
                e,
                Event::HoldingTaken { .. }
                    | Event::BeaconLit { .. }
                    | Event::ReliefCame { .. }
                    | Event::WayFound { .. }
            )
        };
        let Some(view) = self.world.siege_view() else {
            return Vec::new();
        };
        if !self.world.events().iter().any(taken) {
            return Vec::new();
        }
        let side = self.sandbox.side;
        let names = self.siege_names();
        let mut lines: Vec<News> = Vec::new();
        let told = |line: String| News::new(gc_ui::alerts::AlertKind::Siege, line);
        let attacker = view.attacks(side);
        let now = self.world.tick_count();
        for &e in self.world.events() {
            match e {
                Event::HoldingTaken { holding, by, from } => {
                    let name = names.get(usize::from(holding)).map_or("a holding", |n| n);
                    let line = news_line(
                        name,
                        by == side,
                        from == Some(side),
                        view.attacks(by),
                        from.is_some(),
                    );
                    let mut news = told(line);
                    news.at = (self.world.holdings().get(usize::from(holding)))
                        .map(|h| from_fx_vec(h.at).to_array());
                    lines.push(news);
                }
                Event::BeaconLit { beacon, comes, .. } => {
                    // A beacon whose relief waits for the dawn hour says so.
                    let dawn = self.waits_for_dawn(beacon, comes);
                    lines.push(told(beacon_lit_news(
                        attacker,
                        comes.saturating_sub(now),
                        dawn,
                    )));
                }
                Event::ReliefCame { regiments, .. } => {
                    lines.push(told(relief_news(attacker, regiments)));
                }
                Event::WayFound { .. } => lines.push(told(way_found_news(attacker))),
                _ => {}
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::FxVec2;

    #[test]
    fn the_panel_keeps_clear_of_the_power_buttons_and_the_idle_button() {
        use gc_ui::hud::HudLayout;
        for screen in [(853, 480), (1280, 720), (1920, 1080)] {
            let field = HudLayout::new(screen).field;
            let powers = gc_ui::powers::row_rect(field, 4).unwrap();
            let idle = gc_ui::Rect::new(field.right() - 120, field.bottom() - 36, 112, 28);
            let place = panel_place(screen, 240, (8, 0), 4, &[idle]).unwrap();
            let panel = place.panel;
            assert!(panel.intersect(powers).is_none(), "{screen:?}: {panel:?}");
            assert!(panel.intersect(idle).is_none(), "{screen:?}: {panel:?}");
            assert!(place.line >= text_height(1) - 4);
        }
        // With room, the corner itself and the lines well apart.
        let place = panel_place((1280, 720), 240, (8, 0), 4, &[]).unwrap();
        assert_eq!(place.panel.y, gc_ui::hud::TOP_BAR_HEIGHT + 8);
        assert_eq!(place.line, text_height(1) + 5);
    }

    #[test]
    fn the_council_closes_up_on_a_small_window_and_stays_on_the_field() {
        use gc_ui::hud::HudLayout;
        for (screen, lines, form) in [
            ((853, 480), 8, Form::Tight),
            ((853, 480), 13, Form::Tight),
            ((800, 600), 8, Form::Small),
            ((800, 600), 10, Form::Tight),
            ((1280, 760), 8, Form::Full),
            ((1920, 1080), 12, Form::Full),
        ] {
            let field = HudLayout::new(screen).field;
            let idle = gc_ui::Rect::new(field.right() - 120, field.bottom() - 36, 112, 28);
            let place = panel_place(screen, 284, (lines, 4), 4, &[idle]).unwrap();
            assert!(place.panel.intersect(idle).is_none(), "{screen:?} {lines}");
            assert!(place.shown >= lines.min(8), "{screen:?} {lines}");
            assert_eq!(place.form, form, "{screen:?}");
            let foot = place.panel.bottom();
            assert!(foot <= field.bottom(), "{screen:?}: {foot}");
            assert!(place.panel.right() < screen.0);
        }
    }

    #[test]
    fn lines_go_settled_ones_first_when_there_is_no_room() {
        let settled = [true, false, true, false];
        let kept = |room| lines_kept(&settled, 6, room);
        assert_eq!(kept(9), [true; 6]);
        assert_eq!(kept(5), [false, true, true, true, true, true]);
        assert_eq!(kept(3), [false, false, false, true, true, true]);
    }

    fn holding(act: u8, last: bool) -> Holding {
        Holding {
            at: FxVec2::default(),
            act,
            last,
            adds_time: false,
            holder: None,
            since: 0,
            taking: None,
            taken_once: false,
            locked: false,
            kind: gc_sim::siege::HoldingKind::Ground,
            dam_at: None,
        }
    }

    #[test]
    fn the_panel_lists_by_act_with_the_last_at_the_end() {
        let hs = [
            holding(2, false),
            holding(1, false),
            holding(2, false),
            holding(3, true),
        ];
        assert_eq!(panel_order(&hs), [1, 0, 2, 3]);
    }

    #[test]
    fn the_progress_lines_count_seconds() {
        assert_eq!(taking_text(12), "taking 12/20 s");
        assert_eq!(taking_text(200), "taking 20/20 s");
    }

    #[test]
    fn the_news_says_who_took_what() {
        assert_eq!(
            news_line("The Old Wall", true, false, true, true),
            "You took the Old Wall"
        );
        assert_eq!(
            news_line("West Farm", false, true, true, true),
            "You lost West Farm"
        );
        assert_eq!(
            news_line("The Keep", false, false, true, true),
            "The attackers took the Keep"
        );
        assert_eq!(
            news_line("The Dyke", false, false, false, true),
            "The defenders retook the Dyke"
        );
        assert_eq!(
            news_line("The Dyke", false, false, false, false),
            "The defenders took the Dyke"
        );
    }

    #[test]
    fn the_beat_lines_say_where_each_stands() {
        let relief = |lit, came, left| relief_beat(lit, came, left).value;
        assert_eq!(relief(false, None, 0), "not called");
        assert_eq!(relief(true, Some(0), 0), "never came");
        assert_eq!(relief_news(false, 0), "The relief never came");
        assert_eq!(
            relief(true, None, TICKS_PER_SECOND * (3 * 60 + 12)),
            "in 3:12"
        );
        assert_eq!(relief(true, Some(3), 0), "has come");
        assert_eq!(way_beat(false).value, "shut");
        assert_eq!(way_beat(true).value, "found");
        let mins = format!("about {} minutes", gc_sim::siege::BEACON_DELAY_SECS / 60);
        assert!(BEACON_TIP.contains(&mins), "{BEACON_TIP}");
    }

    #[test]
    fn a_breach_and_a_gate_are_news_to_each_side() {
        assert_eq!(breach_news(true), "Breach! The wall is open.");
        assert_eq!(breach_news(false), "Breach! They are through the wall.");
        assert_eq!(gate_news(true), "The gate is down.");
        assert_eq!(gate_news(false), "Our gate is down!");
    }

    #[test]
    fn a_run_of_falling_walls_is_one_breach() {
        let mut told = Breaches::default();
        let at = Vec2::new(100.0, 100.0);
        assert!(told.admit(false, 1000, at));
        // The next tiles of the same stretch, a moment later: not again.
        assert!(!told.admit(false, 1010, at + Vec2::new(2.0, 0.0)));
        assert!(!told.admit(
            false,
            1000 + BREACH_GAP_TICKS - 1,
            at + Vec2::new(10.0, 8.0)
        ));
        // A gate is its own news, even beside the breach.
        assert!(told.admit(true, 1020, at));
        assert!(!told.admit(true, 1030, at));
        // Far along the wall, or long after, is another breach.
        assert!(told.admit(false, 1040, at + Vec2::new(40.0, 0.0)));
        assert!(told.admit(false, 1000 + BREACH_GAP_TICKS, at));
    }

    #[test]
    fn the_siege_music_acts_follow_the_ground_the_attackers_hold() {
        let attackers = |p: PlayerId| p == 0;
        let mut hs = [
            holding(1, false),
            holding(2, false),
            holding(3, true),
            holding(2, false),
        ];
        assert_eq!(siege_act(&hs, attackers), 1, "the approach");
        hs[0].holder = Some(0);
        assert_eq!(siege_act(&hs, attackers), 2, "act 1 taken: the outer works");
        // Ground the defenders hold counts for nothing.
        hs[1].holder = Some(1);
        assert_eq!(siege_act(&hs, attackers), 2);
        hs[1].holder = Some(0);
        assert_eq!(siege_act(&hs, attackers), 3, "act 2 taken: the last stand");
        hs[2].holder = Some(0);
        assert_eq!(siege_act(&hs, attackers), 3, "never past act 3");
        // The last objective is act 3 whatever its number, and a hut or a
        // lost holding raises nothing.
        let mut hs = [holding(1, false), holding(1, true), holding(2, false)];
        hs[1].holder = Some(0);
        assert_eq!(siege_act(&hs, attackers), 3);
        hs[1].holder = None;
        hs[2].kind = HoldingKind::Hut { way: 0 };
        hs[2].holder = Some(0);
        assert_eq!(siege_act(&hs, attackers), 1);
        assert_eq!(siege_act(&[], attackers), 1);
    }

    #[test]
    fn the_beat_news_has_each_sides_view() {
        let six = TICKS_PER_SECOND * 360;
        assert_eq!(
            beacon_lit_news(false, six, false),
            "The beacon is lit. Relief comes in 6:00."
        );
        assert_eq!(
            beacon_lit_news(true, six, false),
            "The defenders lit a beacon. Their relief comes in 6:00."
        );
        // A relief that waits for the dawn hour says so, not a delay.
        assert_eq!(
            beacon_lit_news(false, six, true),
            "The beacon is lit. Relief at dawn."
        );
        assert_eq!(
            beacon_lit_news(true, six, true),
            "The defenders lit a beacon. Their relief comes at dawn."
        );
        assert_eq!(relief_news(false, 4), "Relief has come: 4 regiments");
        assert_eq!(relief_news(false, 1), "Relief has come: 1 regiment");
        assert_eq!(
            relief_news(true, 4),
            "The defenders' relief has come: 4 regiments"
        );
        assert_eq!(way_found_news(false), "The attackers found the hidden way");
        assert_eq!(way_found_news(true), "You found the hidden way");
    }
}
