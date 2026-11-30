//! The first-person screen's extra pieces (docs/46, section 10): the stamina
//! bar and guard mark under the crosshair, the status line for what an army
//! order came to, and the strip of control-group tiles. The pure half: where
//! things go, what they say, and whether they fit. `take_command.rs` reads
//! the world and draws them.
//!
//! Everything is laid out in UI pixels (`ui_screen`), so the UI scale and
//! the larger-text setting move it all together, and in the same ink on
//! linen boxes as the hero panel, which stays readable in high contrast.
//! Nothing here moves or shakes, so reduced shake needs nothing from it.

use gc_ui::Rect;
use gc_ui::draw::{CELL_W, fit, text_height, text_width};

/// A stamina at or under this cannot pay a dodge (20): the bar turns red.
pub const LOW_STAMINA: u8 = 20;
/// The most control groups the strip shows.
pub const MAX_TILES: usize = 9;
/// Space round the UI's edge and between the strip's tiles.
const MARGIN: i32 = 8;
const TILE_GAP: i32 = 2;
/// The hero panel's width, which the strip keeps clear of (gc_ui::hero).
pub const PANEL_W: i32 = 284;

/// One control group on the strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// The key label, 1 to 10.
    pub label: usize,
    /// Regiments alive in it (shown as "9+" past nine).
    pub regiments: usize,
    /// Health left, 0 to 1.
    pub hp: f32,
    /// Morale, 0 to 1.
    pub morale: f32,
}

/// The hero's guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Down,
    /// A blocking guard.
    Up,
    /// A ranged hero's steadying crouch (no block).
    Crouch,
}

impl Guard {
    /// The mark's word, if any.
    pub fn word(self) -> Option<&'static str> {
        match self {
            Guard::Down => None,
            Guard::Up => Some("GUARD"),
            Guard::Crouch => Some("CROUCH"),
        }
    }
}

/// The word on the stamina bar.
pub fn stamina_text(stamina: u8) -> String {
    format!("Stamina {stamina}")
}

/// Whether the stamina bar warns (turns red).
pub fn stamina_low(stamina: u8) -> bool {
    stamina < LOW_STAMINA
}

/// The stamina bar's box, below the crosshair at (`cx`, `cy`).
pub fn stamina_rect(cx: i32, cy: i32) -> Rect {
    Rect::new(cx - 45, cy + 22, 90, 8)
}

/// The guard mark's box, centred under the stamina bar.
pub fn guard_rect(cx: i32, cy: i32, word: &str) -> Rect {
    let w = text_width(word, 1) + 12;
    // Under the bar and the number written below it.
    Rect::new(
        cx - w / 2,
        cy + 22 + 8 + 1 + text_height(1) + 3,
        w,
        text_height(1) + 6,
    )
}

/// The status line's box: centred, under the stamina and guard marks, and
/// no wider than the screen less a margin each side (text cut to fit, so
/// the line is `fit`ted by [`status_text`]).
pub fn status_rect(screen: (i32, i32), text: &str) -> Rect {
    let (cx, cy) = (screen.0 / 2, screen.1 / 2);
    let w = text_width(text, 1) + 16;
    let y = guard_rect(cx, cy, "CROUCH").bottom() + 6;
    Rect::new(cx - w / 2, y, w, text_height(1) + 8)
}

/// `message` cut so its box fits a screen `screen_w` wide.
pub fn status_text(message: &str, screen_w: i32) -> String {
    let chars = ((screen_w - 2 * MARGIN - 16) / CELL_W).max(1) as usize;
    fit(message, chars)
}

/// Where the wheel's slice centres lie from the crosshair, in UI pixels.
const WHEEL_X: f32 = 190.0;
const WHEEL_Y: f32 = 105.0;
/// Space inside a slice's box, left and right.
pub const WHEEL_PAD: i32 = 6;

/// Slice `i`'s box, labelled `label`, kept inside the screen.
pub fn wheel_slice_rect(screen: (i32, i32), i: usize, label: &str) -> Rect {
    let d = crate::army_wheel::slice_dir(i);
    let (mx, my) = (
        screen.0 / 2 + (d.x * WHEEL_X) as i32,
        screen.1 / 2 + (d.y * WHEEL_Y) as i32,
    );
    let w = text_width(label, 1) + 2 * WHEEL_PAD;
    let h = text_height(1) + WHEEL_PAD;
    let x = (mx - w / 2).min(screen.0 - MARGIN - w).max(MARGIN);
    let y = (my - h / 2).min(screen.1 - MARGIN - h).max(MARGIN);
    Rect::new(x, y, w, h)
}

/// The line saying which group the wheel orders, cut to fit a screen
/// `screen_w` wide.
pub fn wheel_line(picked: Option<usize>, screen_w: i32) -> String {
    let full = match picked {
        Some(n) => format!("Group {n} (digits 1 to 9 pick another)"),
        None => "Last recalled group, else your regiments near you (digits 1 to 9 pick)".into(),
    };
    // Shorter wording first, so a narrow screen loses no words.
    let short = match picked {
        Some(n) => format!("Group {n} (1 to 9 pick)"),
        None => "Recalled group, else near you (1 to 9)".into(),
    };
    let chars = ((screen_w - 2 * MARGIN - 16) / CELL_W).max(1) as usize;
    if full.chars().count() <= chars {
        full
    } else {
        fit(&short, chars)
    }
}

/// The group line's box: centred under the slices, on the same linen as
/// the rest so it reads over any ground, and inside the screen.
pub fn wheel_line_rect(screen: (i32, i32), text: &str) -> Rect {
    let w = text_width(text, 1) + 16;
    let h = text_height(1) + 8;
    let y = screen.1 / 2 + WHEEL_Y as i32 + 2 * text_height(1);
    let x = ((screen.0 - w) / 2).max(MARGIN);
    Rect::new(x, y.min(screen.1 - MARGIN - h).max(MARGIN), w, h)
}

/// The width of one tile: "9 9+" at most, in the cell font, and padded.
pub fn tile_width() -> i32 {
    text_width("9 9+", 1) + 4
}

/// A tile's height: the label row and two thin meters.
pub fn tile_height() -> i32 {
    text_height(1) + 2 + 5 + 2 + 5 + 4
}

/// The rectangles of `n` tiles (at most [`MAX_TILES`]) along the foot of a
/// screen, right of the hero panel, left to right. Empty if they would not
/// all fit between the panel and the screen's right edge.
pub fn tile_rects(screen: (i32, i32), n: usize) -> Vec<Rect> {
    let n = n.min(MAX_TILES);
    let (w, h) = (tile_width(), tile_height());
    let first = MARGIN + PANEL_W + MARGIN;
    let room = screen.0 - first - MARGIN;
    let need = n as i32 * (w + TILE_GAP) - TILE_GAP;
    if n == 0 || need > room {
        return Vec::new();
    }
    let y = screen.1 - MARGIN - h;
    (0..n as i32)
        .map(|i| Rect::new(first + i * (w + TILE_GAP), y, w, h))
        .collect()
}

/// The tile for a group, from its regiments' `(hp, full hp, morale points)`.
/// `None` when it holds none.
pub fn tile_of(label: usize, members: &[(u32, u32, u8)]) -> Option<Tile> {
    if members.is_empty() {
        return None;
    }
    let hp: u32 = members.iter().map(|m| m.0).sum();
    let full: u32 = members.iter().map(|m| m.1).sum();
    let morale: u32 = members.iter().map(|m| u32::from(m.2)).sum();
    Some(Tile {
        label,
        regiments: members.len(),
        hp: (hp as f32 / full.max(1) as f32).clamp(0.0, 1.0),
        morale: (morale as f32 / (100 * members.len() as u32) as f32).clamp(0.0, 1.0),
    })
}

/// A tile's text: its key and how many regiments are in it.
pub fn tile_text(t: &Tile) -> String {
    if t.regiments > 9 {
        format!("{} 9+", t.label)
    } else {
        format!("{} {}", t.label, t.regiments)
    }
}

/// What the status line says of an order, in one place. `n` is how many
/// regiments it went to.
pub fn order_notice(what: Notice, n: usize) -> String {
    let regs = format!("{n} {}", if n == 1 { "regiment" } else { "regiments" });
    match what {
        Notice::Follows => format!("Army follows you ({regs})"),
        Notice::Runs => format!("Army runs to you ({regs})"),
        Notice::Advances => format!("Army advances to your sight ({regs})"),
        Notice::Charges => format!("Army charges ({regs})"),
        Notice::NoGround => "Advance: no ground under the crosshair".into(),
        Notice::NoEnemy => "Charge: no enemy under the crosshair".into(),
    }
}

/// The orders that say something of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Follows,
    Runs,
    Advances,
    Charges,
    NoGround,
    NoEnemy,
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_ui::settings::Settings;

    /// The screens the UI can come out as at 720p: standard, and the
    /// largest UI scale with larger text.
    fn screens_at_720p() -> Vec<(i32, i32)> {
        [(100, false), (150, true)]
            .iter()
            .map(|&(ui_scale, larger_text)| {
                let s = Settings {
                    ui_scale,
                    larger_text,
                    ..Settings::default()
                }
                .effective_ui_scale();
                ((1280.0 / s) as i32, (720.0 / s) as i32)
            })
            .collect()
    }

    #[test]
    fn nine_tiles_fit_beside_the_hero_panel_at_720p_at_every_scale() {
        for screen in screens_at_720p() {
            let rects = tile_rects(screen, MAX_TILES);
            assert_eq!(rects.len(), MAX_TILES, "{screen:?}");
            for (i, r) in rects.iter().enumerate() {
                assert!(
                    r.x >= MARGIN + PANEL_W,
                    "{screen:?} tile {i} over the panel"
                );
                assert!(
                    r.right() <= screen.0 - MARGIN,
                    "{screen:?} tile {i} off right"
                );
                assert!(r.bottom() <= screen.1, "{screen:?} tile {i} off the bottom");
                // The widest text a tile holds fits in it.
                let t = tile_text(&Tile {
                    label: 9,
                    regiments: 40,
                    hp: 1.0,
                    morale: 1.0,
                });
                assert!(text_width(&t, 1) <= r.w, "{t:?} wider than {}", r.w);
            }
            for pair in rects.windows(2) {
                assert!(pair[0].right() <= pair[1].x, "tiles overlap");
            }
        }
    }

    #[test]
    fn the_wheel_and_its_group_line_fit_every_screen_from_720p_down() {
        let mut screens = screens_at_720p();
        screens.push((530, 320));
        for screen in screens {
            let inside = |r: Rect, what: &str| {
                assert!(
                    r.x >= 0 && r.y >= 0 && r.right() <= screen.0 && r.bottom() <= screen.1,
                    "{what} {r:?} off a {screen:?} screen"
                );
            };
            for (i, slice) in crate::army_wheel::SLICES.iter().enumerate() {
                inside(wheel_slice_rect(screen, i, slice.label()), slice.label());
            }
            for picked in [None, Some(3)] {
                let line = wheel_line(picked, screen.0);
                let r = wheel_line_rect(screen, &line);
                inside(r, &line);
                assert!(!line.is_empty());
            }
        }
        // The wide screen keeps the full wording.
        assert!(wheel_line(None, 1280).starts_with("Last recalled group, else"));
    }

    #[test]
    fn tiles_that_would_not_fit_are_left_out_not_squeezed() {
        assert!(tile_rects((400, 300), MAX_TILES).is_empty());
        assert!(tile_rects((1280, 720), 0).is_empty());
    }

    #[test]
    fn the_marks_sit_under_the_crosshair_and_clear_of_each_other_and_the_edges() {
        for screen in screens_at_720p() {
            let (cx, cy) = (screen.0 / 2, screen.1 / 2);
            let bar = stamina_rect(cx, cy);
            let guard = guard_rect(cx, cy, "CROUCH");
            let line = status_text(
                "Advance to my sight: 12 regiments advance, fighting",
                screen.0,
            );
            let status = status_rect(screen, &line);
            assert!(bar.bottom() <= guard.y, "bar over the guard mark");
            assert!(
                guard.bottom() <= status.y,
                "guard mark over the status line"
            );
            assert!(
                status.x >= 0 && status.right() <= screen.0,
                "{screen:?} status off"
            );
            // And all of it above the hero panel's and tiles' row.
            let tiles = tile_rects(screen, 1);
            assert!(
                status.bottom() < tiles[0].y,
                "{screen:?} status on the tiles"
            );
        }
    }

    #[test]
    fn a_long_message_is_cut_to_the_screen() {
        let long = "x".repeat(300);
        for screen in screens_at_720p() {
            let t = status_text(&long, screen.0);
            assert!(status_rect(screen, &t).w <= screen.0 - 2 * MARGIN);
            assert!(t.ends_with(".."));
        }
        assert_eq!(status_text("Army follows you", 600), "Army follows you");
    }

    #[test]
    fn stamina_warns_when_a_dodge_cannot_be_paid() {
        assert!(stamina_low(19));
        assert!(!stamina_low(20));
        assert_eq!(stamina_text(73), "Stamina 73");
        assert_eq!(Guard::Down.word(), None);
        assert_eq!(Guard::Up.word(), Some("GUARD"));
        assert_eq!(Guard::Crouch.word(), Some("CROUCH"));
    }

    #[test]
    fn a_tile_sums_health_and_averages_morale() {
        assert_eq!(tile_of(1, &[]), None);
        let t = tile_of(2, &[(50, 100, 100), (100, 100, 50)]).unwrap();
        assert_eq!(t.regiments, 2);
        assert!((t.hp - 0.75).abs() < 1e-5);
        assert!((t.morale - 0.75).abs() < 1e-5);
        assert_eq!(tile_text(&t), "2 2");
        // A group that is all dead strength shows an empty meter, not NaN.
        let dead = tile_of(3, &[(0, 0, 0)]).unwrap();
        assert_eq!((dead.hp, dead.morale), (0.0, 0.0));
    }

    #[test]
    fn the_order_notices_say_what_happened() {
        assert_eq!(
            order_notice(Notice::NoEnemy, 0),
            "Charge: no enemy under the crosshair"
        );
        assert_eq!(
            order_notice(Notice::Follows, 1),
            "Army follows you (1 regiment)"
        );
        assert_eq!(
            order_notice(Notice::Charges, 3),
            "Army charges (3 regiments)"
        );
    }
}
