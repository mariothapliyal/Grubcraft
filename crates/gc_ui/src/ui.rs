//! Immediate-mode widgets: call `button(..)` each frame, get back whether it
//! was clicked. Widget identity is the order of calls within a frame, so a
//! screen must lay out its widgets the same way every frame: a list whose
//! length changes under the player (games found on the network) calls
//! `reserve_ids` for the rows it does not draw.

use crate::draw::{
    Color, DrawList, HEAD, HEADLET, Rect, fit, tail, text_height, text_width, typable,
};
use crate::icons::{Icon, icon};
use crate::skin::{Fade, PLAIN, Part};

pub mod theme {
    use crate::draw::Color;

    // Dark leather and iron in worn bronze, pale text, and one warm gold for
    // what is active. Docs: docs/08-ui-ux.md#visual-style.
    /// Text.
    pub const INK: Color = [232, 222, 200, 255];
    /// Text on a coloured ground, and the brightest text elsewhere.
    pub const LINEN: Color = [248, 240, 220, 255];
    pub const INK_MUTED: Color = [172, 159, 134, 255];
    pub const DISABLED_INK: Color = [118, 108, 94, 255];
    pub const PLACEHOLDER: Color = [138, 126, 106, 255];
    /// Headings and what is chosen.
    pub const GOLD: Color = [236, 192, 112, 255];
    pub const GOOD_INK: Color = [150, 200, 104, 255];
    pub const BAD_INK: Color = [240, 116, 88, 255];
    /// Weld, for text that warns.
    pub const WAVER_INK: Color = [238, 178, 78, 255];
    /// Madder and woad as text.
    pub const MADDER_INK: Color = [240, 142, 96, 255];
    pub const WOAD_INK: Color = [142, 184, 224, 255];

    /// The two resources, wherever they are written: Grub the amber of its
    /// seeps, Marrow the white of bone.
    pub const GRUB: Color = [255, 190, 64, 255];
    pub const MARROW: Color = [236, 236, 244, 255];

    // Grounds and lines.
    /// The dark round everything.
    pub const EDGE: Color = [9, 8, 8, 255];
    /// A panel's leather, before its grain.
    pub const LEATHER: Color = [50, 42, 36, 255];
    /// Flat ground inside a panel.
    pub const GROUND: Color = [32, 27, 24, 255];
    /// Dividers on it.
    pub const LINE: Color = [84, 70, 50, 255];
    /// The thread of light inside an edge.
    pub const LIT_EDGE: Color = [255, 226, 176, 34];
    pub const BRONZE: Color = [168, 122, 70, 255];
    pub const SCRIM: Color = [6, 6, 8, 170];
    pub const PANEL: Color = [22, 19, 18, 238];
    pub const TEXT: Color = INK;
    pub const MUTED: Color = INK_MUTED;
    /// A sunk field: text boxes, slider tracks, check boxes.
    pub const FIELD: Color = [15, 13, 12, 255];
    pub const FIELD_CLOTH: Color = FIELD;
    pub const SHADOW: Color = [0, 0, 0, 130];

    // Fills.
    pub const LINEN_HI: Color = [104, 78, 44, 255];
    pub const LINEN_DK: Color = [72, 60, 46, 255];
    pub const CLOTH: Color = [58, 49, 41, 255];
    pub const CLOTH_HOT: Color = [86, 69, 48, 255];
    /// What is chosen, or waits for a click.
    pub const CHOSEN: Color = [128, 84, 34, 255];
    pub const CLOTH_DOWN: Color = [34, 29, 25, 255];
    pub const CLOTH_OFF: Color = [38, 35, 32, 255];
    pub const OFF_EDGE: Color = [70, 64, 56, 255];

    // The four colours the game has always meant things by.
    pub const MADDER: Color = [150, 48, 32, 255];
    pub const WOAD: Color = [48, 88, 134, 255];
    pub const WELD: Color = [222, 170, 82, 255];
    pub const WELD_HI: Color = [250, 208, 126, 255];
    pub const WODE: Color = [92, 116, 56, 255];
    pub const PRIMARY: Color = [142, 46, 26, 255];
    pub const PRIMARY_HOT: Color = [184, 66, 36, 255];
    pub const PRIMARY_DOWN: Color = [98, 32, 20, 255];

    /// A faction's colour on cards and panels.
    pub fn faction_dye(f: gc_data::Faction) -> Color {
        match f {
            gc_data::Faction::EmberClans => MADDER,
            gc_data::Faction::Brood => WODE,
            gc_data::Faction::Choir => WOAD,
            gc_data::Faction::CarrionConcord => [116, 80, 134, 255],
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct UiInput {
    /// Mouse position in UI pixels.
    pub mouse: (i32, i32),
    /// Left button went down / came up since the last frame.
    pub pressed: bool,
    pub released: bool,
    /// Characters typed since the last frame.
    pub typed: String,
    pub backspace: bool,
    pub enter: bool,
    pub escape: bool,
    /// An arrow key went down since the last frame.
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// The key that went down since the last frame, while the Controls page
    /// is waiting for one: its `KeyCode` name, or `None` inside for a key
    /// nothing can be put on.
    pub key: Option<Option<&'static str>>,
}

impl UiInput {
    /// Forget one-shot events; keep the mouse position.
    pub fn clear_events(&mut self) {
        self.pressed = false;
        self.released = false;
        self.typed.clear();
        self.backspace = false;
        self.enter = false;
        self.escape = false;
        self.up = false;
        self.down = false;
        self.left = false;
        self.right = false;
        self.key = None;
    }
}

/// The rule for a click, shared by the menu widgets and the HUD: pressing
/// on a widget arms it, and releasing on that same widget is the click.
/// Releasing anywhere else cancels it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Press {
    armed: Option<u32>,
}

impl Press {
    /// Widget `id` over `r`, given the mouse and this frame's button events.
    /// Returns (clicked, held down). Widgets drawn later win a press they
    /// overlap, so the top one takes the click.
    pub fn widget(
        &mut self,
        id: u32,
        r: Rect,
        mouse: (i32, i32),
        pressed: bool,
        released: bool,
    ) -> (bool, bool) {
        let hot = r.contains(mouse.0, mouse.1);
        if hot && pressed {
            self.armed = Some(id);
        }
        let held = self.armed == Some(id) && hot;
        (released && held, held)
    }

    /// Call once per frame, after every widget: a release ends any press.
    pub fn end_frame(&mut self, released: bool) {
        if released {
            self.armed = None;
        }
    }

    fn arm(&mut self, id: u32) {
        self.armed = Some(id);
    }

    fn is(&self, id: u32) -> bool {
        self.armed == Some(id)
    }

    fn clear(&mut self) {
        self.armed = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonStyle {
    Normal,
    /// The one thing to do on this screen; Enter presses it.
    Primary,
}

pub struct Ui {
    pub draw: DrawList,
    pub input: UiInput,
    /// Screen size in UI pixels.
    pub screen: (i32, i32),
    active: Press,
    focus: Option<u32>,
    next_id: u32,
    enter_taken: bool,
    /// A text field drew this frame with the focus.
    focus_claimed: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Ui::new()
    }
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            draw: DrawList::default(),
            input: UiInput::default(),
            screen: (1280, 760),
            active: Press::default(),
            focus: None,
            next_id: 0,
            enter_taken: false,
            focus_claimed: false,
        }
    }

    pub fn begin_frame(&mut self, input: UiInput, screen: (i32, i32)) {
        self.input = input;
        self.screen = screen;
        self.draw.clear();
        self.next_id = 0;
        self.enter_taken = false;
        self.focus_claimed = false;
    }

    pub fn end_frame(&mut self) {
        self.active.end_frame(self.input.released);
        // The field that had the focus is gone (the screen changed under
        // it): don't leave typing and Enter pointed at nothing.
        if !self.focus_claimed {
            self.focus = None;
        }
    }

    /// Drop keyboard focus and any half-finished click, e.g. on a new screen.
    pub fn reset(&mut self) {
        self.active.clear();
        self.focus = None;
    }

    pub fn text_focused(&self) -> bool {
        self.focus.is_some()
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// Skip `n` ids, so widgets after a list that can be shorter than its
    /// maximum keep the ids they have when it is full.
    pub fn reserve_ids(&mut self, n: usize) {
        self.next_id += n as u32;
    }

    fn hovered(&self, r: Rect) -> bool {
        r.contains(self.input.mouse.0, self.input.mouse.1)
    }

    /// Press and release handling shared by clickable widgets.
    fn click(&mut self, id: u32, r: Rect) -> (bool, bool) {
        let (mouse, pressed, released) =
            (self.input.mouse, self.input.pressed, self.input.released);
        if self.hovered(r) && pressed {
            self.focus = None;
        }
        self.active.widget(id, r, mouse, pressed, released)
    }

    /// A panel: a soft shadow, dark leather with a warm light at its head,
    /// and the great bronze frame. A small one gets the light frame. The
    /// great frame stands a little outside `r`, clear of the buttons along
    /// its foot, where the screen has room.
    pub fn panel(&mut self, r: Rect) {
        let great = r.w >= 200 && r.h >= 120;
        let room = r.x.min(r.y).clamp(0, 6);
        let r = if great { r.inset(-room) } else { r };
        let d = &mut self.draw;
        d.shade(Rect::new(r.x, r.y + 8, r.w, r.h), 34, [0, 0, 0, 210]);
        d.leather(r.inset(3), 8, theme::LEATHER);
        d.inner(r.inset(4), 90, [0, 0, 0, 120]);
        let head = Rect::new(r.x + 8, r.y + 8, r.w - 16, (r.h / 2).min(130));
        d.fade(head, Fade::Down, [255, 190, 110, 20]);
        let part = if great { Part::Panel } else { Part::Tip };
        d.frame(r, part, PLAIN);
    }

    /// `title` in gold at text scale `scale`, with its shadow: the head of
    /// a panel. Returns the room it takes, from `(x, y)`.
    pub fn banner(&mut self, x: i32, y: i32, scale: i32, title: &str) -> Rect {
        self.banner_in(x, y, scale, title, theme::GOLD)
    }

    /// [`Ui::banner`] in another colour.
    pub fn banner_in(&mut self, x: i32, y: i32, scale: i32, title: &str, ink: Color) -> Rect {
        let h = text_height(scale);
        let body = Rect::new(x, y, text_width(title, scale) + 40, h + 12);
        let (x, ty) = (x + 20, y + 6);
        self.draw.text(x + 1, ty + 2, scale, [0, 0, 0, 200], title);
        self.draw.text(x, ty, scale, ink, title);
        body
    }

    /// The header every screen shares: the title in gold along the panel's
    /// top, a one-line hint saying what to do here beside it, and a thin
    /// bronze line under both. Returns the title's room.
    pub fn header(&mut self, panel: Rect, title: &str, hint: &str) -> Rect {
        let banner = self.banner(panel.x + 8, panel.y + 6, 2, title);
        let line = Rect::new(panel.x + 26, banner.bottom() - 3, panel.w - 52, 1);
        self.draw.fade(line, Fade::Right, theme::BRONZE);
        if !hint.is_empty() {
            let x = banner.right();
            let room = panel.right() - 30 - x;
            self.draw
                .text(x, panel.y + 23, 1, theme::INK_MUTED, &fit(hint, 1, room));
        }
        banner
    }

    pub fn label(&mut self, x: i32, y: i32, scale: i32, color: Color, text: &str) {
        self.draw.text(x, y, scale, color, text);
    }

    pub fn label_centered(&mut self, r: Rect, scale: i32, color: Color, text: &str) {
        self.draw.text_centered(r, scale, color, text);
    }

    /// Text right-aligned to `right`.
    pub fn label_right(&mut self, right: i32, y: i32, scale: i32, color: Color, text: &str) {
        self.draw
            .text(right - text_width(text, scale), y, scale, color, text);
    }

    /// A small heading over a group of widgets, with a line running out of
    /// it.
    pub fn section(&mut self, x: i32, y: i32, w: i32, text: &str) {
        self.draw.text(x, y - 3, HEAD, theme::GOLD, text);
        let from = x + text_width(text, HEAD) + 10;
        let line = Rect::new(from, y + 8, x + w - from, 1);
        self.draw.fade(line, Fade::Right, theme::BRONZE);
    }

    pub fn button(&mut self, r: Rect, label: &str, style: ButtonStyle, enabled: bool) -> bool {
        let id = self.id();
        let (clicked, down) = if enabled {
            self.click(id, r)
        } else {
            (false, false)
        };
        let hot = enabled && self.hovered(r);
        let primary = style == ButtonStyle::Primary;
        let (fill, text) = match (enabled, down, hot, primary) {
            (false, ..) => (theme::CLOTH_OFF, theme::DISABLED_INK),
            (_, true, _, false) => (theme::CLOTH_DOWN, theme::INK),
            (_, true, _, true) => (theme::PRIMARY_DOWN, theme::LINEN),
            (_, _, true, false) => (theme::CLOTH_HOT, theme::LINEN),
            (_, _, true, true) => (theme::PRIMARY_HOT, theme::LINEN),
            (_, _, _, false) => (theme::CLOTH, theme::INK),
            (_, _, _, true) => (theme::PRIMARY, theme::LINEN),
        };
        self.draw.plaque(r, fill, enabled, hot && !down, primary);
        let room = r.w - 12;
        let scale = match r.h {
            44.. if text_width(label, 2) <= room => 2,
            30.. if text_width(label, HEAD) <= room => HEAD,
            26.. if text_width(label, HEADLET) <= room => HEADLET,
            _ => 1,
        };
        let label = fit(label, scale, room);
        let text_r = Rect::new(r.x, r.y + i32::from(down), r.w, r.h);
        let under = Rect::new(text_r.x, text_r.y + 1, r.w, r.h);
        (self.draw).text_centered(under, scale, [0, 0, 0, 170], &label);
        self.draw.text_centered(text_r, scale, text, &label);
        let by_enter =
            primary && enabled && self.input.enter && !self.enter_taken && self.focus.is_none();
        if by_enter {
            self.enter_taken = true;
        }
        clicked || by_enter
    }

    /// An entry of the main menu: its word alone, lit by a band of light
    /// while the mouse is on it. The primary one stands on a band of its own.
    pub fn menu_item(&mut self, r: Rect, label: &str, style: ButtonStyle, enabled: bool) -> bool {
        let id = self.id();
        let (clicked, down) = if enabled {
            self.click(id, r)
        } else {
            (false, false)
        };
        let hot = enabled && self.hovered(r);
        let primary = style == ButtonStyle::Primary && enabled;
        let band = Rect::new(r.x - 22, r.y, r.w + 22, r.h);
        if primary {
            let ember = if hot {
                theme::PRIMARY_HOT
            } else {
                theme::PRIMARY
            };
            self.draw.fade(band, Fade::Right, ember);
        }
        if hot {
            self.draw.fade(band, Fade::Right, [255, 176, 84, 90]);
        }
        if primary || hot {
            for y in [band.y, band.bottom() - 1] {
                let line = Rect::new(band.x, y, band.w, 1);
                self.draw.fade(line, Fade::Right, theme::WELD);
            }
            let bar = Rect::new(band.x, band.y, 3, band.h);
            self.draw.fill(bar, 1, 0, theme::WELD_HI);
        }
        let scale = match r.h {
            36.. if text_width(label, 2) <= r.w => 2,
            _ => HEAD,
        };
        let ink = match (enabled, hot, primary) {
            (false, ..) => theme::DISABLED_INK,
            (_, true, _) => theme::WELD_HI,
            (_, _, true) => theme::LINEN,
            _ => theme::INK,
        };
        let label = fit(label, scale, r.w);
        let x = r.x + if hot && !down { 6 } else { 0 };
        let y = r.y + (r.h - text_height(scale)) / 2;
        self.draw.text(x + 1, y + 2, scale, [0, 0, 0, 220], &label);
        self.draw.text(x, y, scale, ink, &label);
        let by_enter = primary && self.input.enter && !self.enter_taken && self.focus.is_none();
        if by_enter {
            self.enter_taken = true;
        }
        clicked || by_enter
    }

    /// A check box with a label to its right. True when it was toggled.
    pub fn toggle(&mut self, r: Rect, label: &str, value: &mut bool) -> bool {
        let id = self.id();
        let (clicked, _) = self.click(id, r);
        let hot = self.hovered(r);
        let boxr = Rect::new(r.x, r.y + (r.h - 22) / 2, 22, 22);
        self.draw.sunk(boxr, hot);
        if *value {
            icon(&mut self.draw, boxr.inset(3), Icon::Check, theme::WELD_HI);
        }
        self.draw
            .text(r.x + 32, r.y + (r.h - 16) / 2, 1, theme::INK, label);
        if clicked {
            *value = !*value;
        }
        clicked
    }

    /// A horizontal slider holding 0..=100 with the label left and the
    /// value right. True when the value changed.
    pub fn slider(&mut self, r: Rect, label: &str, value: &mut u8) -> bool {
        let id = self.id();
        let hot = self.hovered(r);
        if hot && self.input.pressed {
            self.active.arm(id);
            self.focus = None;
        }
        let track = Rect::new(
            r.x + 150,
            r.y + (r.h - 10) / 2,
            (r.w - 150 - 56).max(10),
            10,
        );
        let mut changed = false;
        if self.active.is(id) {
            let t = (self.input.mouse.0 - track.x) as f32 / track.w as f32;
            let v = (t.clamp(0.0, 1.0) * 100.0).round() as u8;
            if v != *value {
                *value = v;
                changed = true;
            }
        }
        self.draw
            .text(r.x, r.y + (r.h - 16) / 2, 1, theme::INK, label);
        self.draw.sunk(track.inset(-2), false);
        let filled = Rect::new(track.x, track.y, track.w * i32::from(*value) / 100, track.h);
        self.draw.gloss(filled, 3, theme::BRONZE);
        let knob_x = track.x + track.w * i32::from(*value) / 100;
        let knob = Rect::new(knob_x - 7, r.y + (r.h - 24) / 2, 14, 24);
        let lit = hot || self.active.is(id);
        self.draw.shade(knob, 5, theme::SHADOW);
        self.draw.fill(knob, 4, 0, theme::EDGE);
        let metal = if lit { theme::WELD_HI } else { theme::WELD };
        self.draw.gloss(knob.inset(1), 3, metal);
        self.label_right(
            r.right(),
            r.y + (r.h - 16) / 2,
            1,
            theme::INK_MUTED,
            &format!("{}%", *value),
        );
        changed
    }

    /// `< value >`: clicking the left arrow steps back, anywhere else
    /// steps forward, wrapping. Returns true when the index changed.
    pub fn stepper(&mut self, r: Rect, label: &str, index: &mut usize, options: &[&str]) -> bool {
        if options.is_empty() {
            return false;
        }
        let id = self.id();
        let (clicked, down) = self.click(id, r);
        let hot = self.hovered(r);
        let n = options.len();
        *index = (*index).min(n - 1);
        let fill = if down {
            theme::CLOTH_DOWN
        } else if hot {
            theme::CLOTH_HOT
        } else {
            theme::CLOTH
        };
        self.draw.plaque(r, fill, true, hot && !down, false);
        let arrow = r.h.min(36);
        // Which arrow the mouse is over lights up.
        let over_back = hot && self.input.mouse.0 < r.x + arrow;
        let over_next = hot && self.input.mouse.0 >= r.right() - arrow;
        for (box_r, back, lit) in [
            (Rect::new(r.x, r.y, arrow, r.h), true, over_back),
            (
                Rect::new(r.right() - arrow, r.y, arrow, r.h),
                false,
                over_next,
            ),
        ] {
            let c = if lit { theme::WELD_HI } else { theme::WELD };
            let (cx, cy) = (box_r.x + box_r.w / 2, box_r.y + box_r.h / 2);
            // A small triangle: its tip points the way the arrow steps.
            for i in 0..5 {
                let h = if back { 2 + 2 * i } else { 10 - 2 * i };
                self.draw
                    .rect(Rect::new(cx - 4 + i * 2, cy - h / 2, 2, h), c);
            }
        }
        let mid = Rect::new(r.x + arrow, r.y, r.w - 2 * arrow, r.h);
        let value = options[*index];
        let ty = mid.y + (mid.h - 16) / 2;
        let lab = format!("{label}: ");
        // A long value drops its label rather than be cut short.
        if label.is_empty() || text_width(&lab, 1) + text_width(value, 1) > mid.w {
            let text = fit(value, 1, mid.w);
            self.draw.text_centered(mid, 1, theme::INK, &text);
        } else {
            // The label in the muted ink, the value in the strong one.
            let total = fit(&format!("{lab}{value}"), 1, mid.w);
            let x = mid.x + (mid.w - text_width(&total, 1)) / 2;
            let split = lab.chars().count().min(total.chars().count());
            let (a, b): (String, String) = (
                total.chars().take(split).collect(),
                total.chars().skip(split).collect(),
            );
            self.draw.text(x, ty, 1, theme::INK_MUTED, &a);
            self.draw.text(x + text_width(&a, 1), ty, 1, theme::INK, &b);
        }
        if !clicked {
            return false;
        }
        let back = self.input.mouse.0 < r.x + arrow;
        *index = if back {
            (*index + n - 1) % n
        } else {
            (*index + 1) % n
        };
        true
    }

    /// A one-line text box for anything the body face can show. True when
    /// the text changed.
    pub fn text_field(
        &mut self,
        r: Rect,
        value: &mut String,
        max_chars: usize,
        placeholder: &str,
    ) -> bool {
        self.field(r, value, max_chars, placeholder, false).0
    }

    /// [`Ui::text_field`] for a box whose text is submitted: also true when
    /// Enter was pressed in it. That Enter is used up, so it doesn't press
    /// the screen's primary button too.
    pub fn text_entry(
        &mut self,
        r: Rect,
        value: &mut String,
        max_chars: usize,
        placeholder: &str,
    ) -> (bool, bool) {
        self.field(r, value, max_chars, placeholder, true)
    }

    /// The text box behind [`Ui::text_field`] and [`Ui::text_entry`]:
    /// `(changed, submitted)`. With `owns_enter`, a submitting Enter is not
    /// left for the primary button.
    fn field(
        &mut self,
        r: Rect,
        value: &mut String,
        max_chars: usize,
        placeholder: &str,
        owns_enter: bool,
    ) -> (bool, bool) {
        let id = self.id();
        let hot = self.hovered(r);
        if hot && self.input.pressed {
            self.focus = Some(id);
            self.active.clear();
        } else if self.input.pressed && self.focus == Some(id) {
            self.focus = None;
        }
        let focused = self.focus == Some(id);
        self.focus_claimed |= focused;
        let mut changed = false;
        let mut submitted = false;
        if focused {
            for ch in self.input.typed.chars() {
                if typable(ch) && value.chars().count() < max_chars {
                    value.push(ch);
                    changed = true;
                }
            }
            if self.input.backspace && value.pop().is_some() {
                changed = true;
            }
            if self.input.enter {
                self.focus = None;
                submitted = true;
                self.enter_taken |= owns_enter;
            }
        }
        self.draw.sunk(r, hot || focused);
        if focused {
            self.draw.shade(r, 6, [250, 190, 100, 46]);
            self.draw.outline(r, 4, 3, theme::WELD);
        }
        let y = r.y + (r.h - 16) / 2;
        let visible = r.w - 20;
        if value.is_empty() && !focused {
            self.draw.text(
                r.x + 10,
                y,
                1,
                theme::PLACEHOLDER,
                &fit(placeholder, 1, visible),
            );
        } else {
            // Show the tail so the cursor end is always visible.
            // With room left for the cursor itself.
            let shown = tail(value, 1, visible - 2);
            self.draw.text(r.x + 10, y, 1, theme::INK, shown);
            if focused {
                let cursor_x = r.x + 10 + text_width(shown, 1);
                self.draw
                    .rect(Rect::new(cursor_x, y, 2, 16), theme::WELD_HI);
            }
        }
        (changed, submitted)
    }

    /// A selectable row in a list.
    pub fn row(&mut self, r: Rect, selected: bool) -> bool {
        let id = self.id();
        let (clicked, _) = self.click(id, r);
        let hot = self.hovered(r);
        let fill = if selected {
            theme::LINEN_HI
        } else if hot {
            theme::CLOTH_HOT
        } else {
            theme::CLOTH
        };
        self.draw.boxed(r, fill, 1);
        if selected {
            self.draw.fade(r.inset(2), Fade::Right, [250, 190, 100, 40]);
            self.draw.outline(r, 3, 3, theme::WELD);
            let mark = Rect::new(r.x + 3, r.y + 3, 4, r.h - 6);
            self.draw.fill(mark, 1, 0, theme::WELD_HI);
        } else if hot {
            self.draw.outline(r, 3, 2, theme::BRONZE);
        }
        clicked
    }

    /// A small colour square; clicking it returns true.
    pub fn swatch(&mut self, r: Rect, color: Color, clickable: bool) -> bool {
        let id = self.id();
        let (clicked, _) = if clickable {
            self.click(id, r)
        } else {
            (false, false)
        };
        let hot = clickable && self.hovered(r);
        let edge = if hot { theme::WELD } else { theme::EDGE };
        self.draw.fill(r, 3, 0, edge);
        self.draw.gloss(r.inset(2), 2, color);
        clicked
    }
}

impl DrawList {
    /// A button's face in its metal frame.
    pub fn plaque(&mut self, r: Rect, fill: Color, enabled: bool, hot: bool, primary: bool) {
        if hot {
            self.shade(r, 9, [255, 176, 84, 90]);
        } else if enabled {
            self.shade(Rect::new(r.x, r.y + 2, r.w, r.h), 6, [0, 0, 0, 150]);
        }
        self.fill(r.inset(2), 4, 3, fill);
        if primary && enabled {
            let glow = Rect::new(r.x + 3, r.y + r.h / 3, r.w - 6, r.h - r.h / 3 - 3);
            self.fade(glow, Fade::Up, [255, 150, 60, 70]);
        }
        let part = if hot || (primary && enabled) {
            Part::ButtonHot
        } else {
            Part::Button
        };
        let tint = if enabled { PLAIN } else { [150, 150, 150, 200] };
        self.frame(r, part, tint);
    }

    /// A sunk field with its shadow falling in from above.
    pub fn sunk(&mut self, r: Rect, hot: bool) {
        self.fill(r, 4, 0, theme::FIELD);
        let top = Rect::new(r.x + 1, r.y + 1, r.w - 2, (r.h / 2).min(8));
        self.fade(top, Fade::Down, [0, 0, 0, 200]);
        let edge = if hot { theme::WELD } else { theme::LINE };
        self.outline(r, 4, 2, edge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click_at(ui: &mut Ui, x: i32, y: i32, f: impl FnMut(&mut Ui) -> bool) -> bool {
        let mut f = f;
        let mut input = UiInput {
            mouse: (x, y),
            pressed: true,
            released: true,
            ..Default::default()
        };
        ui.begin_frame(input.clone(), (800, 600));
        let hit = f(ui);
        ui.end_frame();
        input.clear_events();
        hit
    }

    #[test]
    fn button_click_inside_and_outside() {
        let mut ui = Ui::new();
        let r = Rect::new(10, 10, 100, 40);
        assert!(click_at(&mut ui, 20, 20, |ui| ui.button(
            r,
            "Go",
            ButtonStyle::Normal,
            true
        )));
        assert!(!click_at(&mut ui, 200, 20, |ui| ui.button(
            r,
            "Go",
            ButtonStyle::Normal,
            true
        )));
        assert!(!click_at(&mut ui, 20, 20, |ui| ui.button(
            r,
            "Go",
            ButtonStyle::Normal,
            false
        )));
    }

    #[test]
    fn press_then_release_across_frames_clicks() {
        let mut ui = Ui::new();
        let r = Rect::new(0, 0, 50, 50);
        let down = UiInput {
            mouse: (5, 5),
            pressed: true,
            ..Default::default()
        };
        ui.begin_frame(down, (800, 600));
        assert!(!ui.button(r, "x", ButtonStyle::Normal, true));
        ui.end_frame();
        let up = UiInput {
            mouse: (5, 5),
            released: true,
            ..Default::default()
        };
        ui.begin_frame(up, (800, 600));
        assert!(ui.button(r, "x", ButtonStyle::Normal, true));
    }

    #[test]
    fn release_elsewhere_cancels_the_click() {
        let mut ui = Ui::new();
        let r = Rect::new(0, 0, 50, 50);
        ui.begin_frame(
            UiInput {
                mouse: (5, 5),
                pressed: true,
                ..Default::default()
            },
            (800, 600),
        );
        ui.button(r, "x", ButtonStyle::Normal, true);
        ui.end_frame();
        ui.begin_frame(
            UiInput {
                mouse: (300, 5),
                released: true,
                ..Default::default()
            },
            (800, 600),
        );
        assert!(!ui.button(r, "x", ButtonStyle::Normal, true));
    }

    #[test]
    fn press_clicks_only_on_release_over_the_same_widget() {
        let r = Rect::new(0, 0, 50, 50);
        let other = Rect::new(100, 0, 50, 50);
        let mut p = Press::default();
        assert_eq!(p.widget(1, r, (5, 5), true, false), (false, true));
        assert_eq!(p.widget(1, r, (5, 5), false, false), (false, true));
        assert_eq!(p.widget(1, r, (5, 5), false, true), (true, true));
        p.end_frame(true);
        // Released on another widget, or off the first one: no click.
        p.widget(1, r, (5, 5), true, false);
        assert!(!p.widget(2, other, (105, 5), false, true).0);
        assert!(!p.widget(1, r, (200, 5), false, true).0);
        p.end_frame(true);
        assert!(!p.widget(1, r, (5, 5), false, true).0, "press was cleared");
        // Overlapping widgets: the one asked last takes the press.
        p.widget(1, r, (5, 5), true, false);
        p.widget(2, r, (5, 5), true, false);
        assert!(!p.widget(1, r, (5, 5), false, true).0);
        assert!(p.widget(2, r, (5, 5), false, true).0);
    }

    #[test]
    fn enter_presses_the_primary_button_once() {
        let mut ui = Ui::new();
        ui.begin_frame(
            UiInput {
                enter: true,
                ..Default::default()
            },
            (800, 600),
        );
        let a = ui.button(Rect::new(0, 0, 50, 50), "a", ButtonStyle::Primary, true);
        let b = ui.button(Rect::new(60, 0, 50, 50), "b", ButtonStyle::Primary, true);
        assert!(a && !b);
    }

    #[test]
    fn enter_in_a_text_entry_submits_it_and_not_the_primary_button() {
        let mut ui = Ui::new();
        let r = Rect::new(0, 0, 300, 30);
        let mut s = String::from("abc");
        let click = UiInput {
            mouse: (5, 5),
            pressed: true,
            released: true,
            ..Default::default()
        };
        ui.begin_frame(click.clone(), (800, 600));
        assert_eq!(ui.text_entry(r, &mut s, 8, ""), (false, false));
        ui.end_frame();
        let enter = UiInput {
            enter: true,
            ..Default::default()
        };
        ui.begin_frame(enter.clone(), (800, 600));
        assert_eq!(ui.text_entry(r, &mut s, 8, ""), (false, true));
        let go = ui.button(Rect::new(0, 40, 50, 50), "go", ButtonStyle::Primary, true);
        assert!(!go, "the Enter was used up by the text box");
        ui.end_frame();
        // A plain text field leaves its Enter for the primary button.
        ui.begin_frame(click, (800, 600));
        ui.text_field(r, &mut s, 8, "");
        ui.end_frame();
        ui.begin_frame(enter, (800, 600));
        ui.text_field(r, &mut s, 8, "");
        assert!(ui.button(Rect::new(0, 40, 50, 50), "go", ButtonStyle::Primary, true));
    }

    #[test]
    fn stepper_wraps_both_ways() {
        let mut ui = Ui::new();
        let r = Rect::new(0, 0, 200, 30);
        let mut i = 0usize;
        let opts = ["a", "b", "c"];
        assert!(click_at(&mut ui, 5, 10, |ui| ui.stepper(r, "", &mut i, &opts)));
        assert_eq!(i, 2);
        assert!(click_at(&mut ui, 150, 10, |ui| ui.stepper(r, "", &mut i, &opts)));
        assert_eq!(i, 0);
    }

    #[test]
    fn toggle_flips() {
        let mut ui = Ui::new();
        let mut v = false;
        click_at(&mut ui, 5, 5, |ui| {
            ui.toggle(Rect::new(0, 0, 200, 30), "x", &mut v)
        });
        assert!(v);
    }

    #[test]
    fn slider_follows_the_mouse() {
        let mut ui = Ui::new();
        let r = Rect::new(0, 0, 400, 30);
        let mut v = 0u8;
        // Track runs from x=150 to x=150+194.
        click_at(&mut ui, 150 + 97, 10, |ui| ui.slider(r, "Vol", &mut v));
        assert_eq!(v, 50);
        click_at(&mut ui, 5000, 10, |ui| ui.slider(r, "Vol", &mut v));
        assert_eq!(v, 50, "a click outside the slider does not move it");
    }

    #[test]
    fn text_field_takes_focus_and_types() {
        let mut ui = Ui::new();
        let r = Rect::new(0, 0, 300, 30);
        let mut s = String::new();
        ui.begin_frame(
            UiInput {
                mouse: (5, 5),
                pressed: true,
                released: true,
                ..Default::default()
            },
            (800, 600),
        );
        ui.text_field(r, &mut s, 8, "hint");
        ui.end_frame();
        assert!(ui.text_focused());
        ui.begin_frame(
            UiInput {
                typed: "abc\u{e9}\u{4e2d}\n".into(),
                ..Default::default()
            },
            (800, 600),
        );
        assert!(ui.text_field(r, &mut s, 8, "hint"));
        assert_eq!(s, "abc\u{e9}");
        s.pop();
        ui.begin_frame(
            UiInput {
                backspace: true,
                ..Default::default()
            },
            (800, 600),
        );
        ui.text_field(r, &mut s, 8, "hint");
        assert_eq!(s, "ab");
        ui.begin_frame(
            UiInput {
                typed: "123456789".into(),
                ..Default::default()
            },
            (800, 600),
        );
        ui.text_field(r, &mut s, 8, "hint");
        assert_eq!(s.chars().count(), 8);
    }

    #[test]
    fn clicking_away_drops_text_focus() {
        let mut ui = Ui::new();
        let r = Rect::new(0, 0, 300, 30);
        let mut s = String::new();
        ui.begin_frame(
            UiInput {
                mouse: (5, 5),
                pressed: true,
                ..Default::default()
            },
            (800, 600),
        );
        ui.text_field(r, &mut s, 8, "");
        assert!(ui.text_focused());
        ui.begin_frame(
            UiInput {
                mouse: (500, 500),
                pressed: true,
                ..Default::default()
            },
            (800, 600),
        );
        ui.text_field(r, &mut s, 8, "");
        assert!(!ui.text_focused());
    }

    /// WCAG relative luminance contrast of two colours.
    fn contrast(a: Color, b: Color) -> f32 {
        let lum = |c: Color| {
            let f = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn a_panel_is_leather_in_a_frame_and_only_its_shadow_leaves_it() {
        let mut ui = Ui::new();
        ui.begin_frame(UiInput::default(), (800, 600));
        let r = Rect::new(60, 60, 400, 300);
        ui.panel(r);
        let quads = &ui.draw.quads;
        assert!(quads.iter().any(super::super::draw::Quad::is_filled));
        for q in quads.iter().filter(|q| !q.is_soft()) {
            let at = Rect::new(
                q.pos[0].into(),
                q.pos[1].into(),
                q.size[0].into(),
                q.size[1].into(),
            );
            // The great frame stands six pixels out.
            assert_eq!(at.intersect(r.inset(-6)), Some(at));
        }
    }

    #[test]
    fn a_banner_holds_the_title_in_gold() {
        let mut ui = Ui::new();
        ui.begin_frame(UiInput::default(), (800, 600));
        let body = ui.banner(50, 40, 2, "Lobby");
        assert_eq!((body.x, body.y), (50, 40));
        assert!(body.w >= text_width("Lobby", 2));
        let gold = |q: &&crate::draw::Quad| q.ch().is_some() && q.color == theme::GOLD;
        assert_eq!(ui.draw.quads.iter().filter(gold).count(), "Lobby".len());
        for q in &ui.draw.quads {
            assert!(body.contains(q.pos[0].into(), q.pos[1].into()));
        }
    }

    #[test]
    fn the_header_puts_a_hint_beside_the_title() {
        let mut ui = Ui::new();
        ui.begin_frame(UiInput::default(), (1280, 720));
        let panel = Rect::new(100, 80, 800, 500);
        let title = ui.header(panel, "Settings", "Changes are saved when you go back.");
        assert!(panel.contains(title.x, title.y));
        let hint_x = ui
            .draw
            .quads
            .iter()
            .filter(|q| q.ch().is_some() && q.color == theme::INK_MUTED)
            .map(|q| i32::from(q.pos[0]))
            .min()
            .expect("a hint");
        assert!(hint_x >= title.right());
    }

    #[test]
    fn button_states_read_differently() {
        let draw = |enabled: bool, style: ButtonStyle, mouse: (i32, i32), down: bool| {
            let mut ui = Ui::new();
            ui.begin_frame(
                UiInput {
                    mouse,
                    pressed: down,
                    ..Default::default()
                },
                (800, 600),
            );
            ui.button(Rect::new(10, 10, 140, 44), "Go", style, enabled);
            ui.draw.quads
        };
        let away = (500, 500);
        let normal = draw(true, ButtonStyle::Normal, away, false);
        let hot = draw(true, ButtonStyle::Normal, (20, 20), false);
        let down = draw(true, ButtonStyle::Normal, (20, 20), true);
        let off = draw(false, ButtonStyle::Normal, (20, 20), false);
        let primary = draw(true, ButtonStyle::Primary, away, false);
        assert_ne!(normal, hot);
        assert_ne!(hot, down);
        assert_ne!(normal, off);
        let fills = |q: &[crate::draw::Quad]| -> Vec<Color> {
            q.iter()
                .filter(|q| q.is_filled())
                .map(|q| q.color)
                .collect()
        };
        assert!(fills(&hot).contains(&theme::CLOTH_HOT), "hover lights it");
        assert!(fills(&primary).contains(&theme::PRIMARY));
        assert!(!fills(&normal).contains(&theme::PRIMARY));
        // Text is pale on cloth (readable), and dim when disabled.
        let ink = |q: &[crate::draw::Quad], c: Color| {
            q.iter()
                .any(|q| q.glyph != crate::draw::SOLID && q.color == c)
        };
        assert!(ink(&normal, theme::INK) && ink(&off, theme::DISABLED_INK));
        assert!(ink(&primary, theme::LINEN));
        assert!(contrast(theme::INK, theme::CLOTH) > 7.0);
        assert!(contrast(theme::LINEN, theme::PRIMARY) > 4.5);
        assert!(contrast(theme::INK_MUTED, theme::PANEL) > 4.5);
    }
}
