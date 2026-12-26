//! The minimap and its ring.

use crate::draw::{Color, DrawList, Rect};
use crate::hud::data::{HudEvent, HudInput, MinimapData, SlotState};
use crate::hud::slots::slot_face;
use crate::hud::tips::Tip;
use crate::hud::{Hud, map_button};
use crate::keys::Action;
use crate::skin::{PLAIN, Part};
use crate::ui::theme;
use crate::{keys, match_kit};

/// A ring on the minimap where something happens now: it grows and fades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapRing {
    /// Map position, in tiles.
    pub at: [f32; 2],
    pub color: Color,
    /// How far through its beat it is, 0 to 1.
    pub beat: f32,
}

const WIDGET_MAP: u32 = 23 << 24;

const TIP_MAP: u32 = 120;

/// A ring round `at` on a map filling `r`, `beat` of the way through growing
/// and fading.
pub(crate) fn map_ring(draw: &mut DrawList, r: Rect, at: (i32, i32), beat: f32, color: Color) {
    let inner = r.inset(2);
    let radius = 3.0 + 11.0 * beat.clamp(0.0, 1.0);
    let alpha = (f32::from(color[3]) * (1.0 - 0.75 * beat)) as u8;
    let color = [color[0], color[1], color[2], alpha];
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        let x = at.0 + (radius * a.cos()).round() as i32;
        let y = at.1 + (radius * a.sin()).round() as i32;
        if inner.contains(x, y) && inner.contains(x + 1, y + 1) {
            draw.rect(Rect::new(x, y, 2, 2), color);
        }
    }
}

/// A line 2 pixels thick from `a` to `b`, kept inside `clip`: a square
/// every other pixel, those side by side drawn as one.
pub(super) fn line(draw: &mut DrawList, clip: Rect, a: (i32, i32), b: (i32, i32), color: Color) {
    let clip = clip.inset(2);
    let span = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    let mut run: Option<Rect> = None;
    for s in (0..=span).step_by(2) {
        let x = a.0 + (b.0 - a.0) * s / span;
        let y = a.1 + (b.1 - a.1) * s / span;
        if !(clip.contains(x, y) && clip.contains(x + 1, y + 1)) {
            continue;
        }
        let next = Rect::new(x, y, 2, 2);
        run = Some(match run {
            Some(r) if r.y == y && r.h == 2 && (r.right() >= x && r.x <= x + 2) => {
                Rect::new(r.x.min(x), y, r.right().max(x + 2) - r.x.min(x), 2)
            }
            Some(r) if r.x == x && r.w == 2 && (r.bottom() >= y && r.y <= y + 2) => {
                Rect::new(x, r.y.min(y), 2, r.bottom().max(y + 2) - r.y.min(y))
            }
            Some(r) => {
                draw.rect(r, color);
                next
            }
            None => next,
        });
    }
    if let Some(r) = run {
        draw.rect(r, color);
    }
}

impl Hud {
    /// One map, small or large, in `r`: its clicks, its picture, what moves
    /// on it and its corner button.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn map(
        &mut self,
        draw: &mut DrawList,
        r: Rect,
        large: bool,
        input: HudInput,
        m: &MinimapData,
        pings: &[match_kit::PingMark],
        events: &mut Vec<HudEvent>,
    ) {
        let (mx, my) = input.mouse;
        let button = map_button(r);
        let at = |r: Rect| -> [f32; 2] {
            let u = ((mx - r.x) as f32 / r.w as f32).clamp(0.0, 1.0);
            let v = ((my - r.y) as f32 / r.h as f32).clamp(0.0, 1.0);
            [u * m.map_tiles, v * m.map_tiles]
        };
        let on_button = button.contains(mx, my);
        let on_map = r.contains(mx, my) && !on_button;
        if input.left_pressed && on_map {
            if input.alt {
                events.push(HudEvent::MapPing(at(r)));
            } else if m.armed {
                events.push(HudEvent::MapAim(at(r)));
            } else {
                self.dragging = Some(large);
            }
        } else if input.right_pressed && on_map && self.dragging.is_none() {
            events.push(HudEvent::Order(at(r)));
        }
        if self.dragging == Some(large) {
            events.push(HudEvent::Jump(at(r)));
            if input.left_released {
                self.dragging = None;
            }
        }
        let widget = WIDGET_MAP + u32::from(large);
        let (clicked, down) = self.press.widget(
            widget,
            button,
            input.mouse,
            input.left_pressed,
            input.left_released,
        );
        if clicked {
            events.push(HudEvent::ToggleBigMap);
        }

        if large {
            draw.shade(r, 40, [0, 0, 0, 220]);
        }
        draw.rect(r.inset(-3), theme::EDGE);
        draw.picture(r, m.picture);
        draw.inner(r, 22, [0, 0, 0, 120]);

        let to_screen = |p: [f32; 2]| -> (i32, i32) {
            (
                r.x + (p[0] / m.map_tiles * r.w as f32) as i32,
                r.y + (p[1] / m.map_tiles * r.h as f32) as i32,
            )
        };
        for ring in m.rings {
            map_ring(draw, r, to_screen(ring.at), ring.beat, ring.color);
        }
        for p in pings {
            match_kit::map_mark(draw, r, m.map_tiles, p, input.now_ms);
        }
        // The camera's ground: a white outline with a dark edge.
        for (shift, color) in [(1, theme::EDGE), (0, [255, 250, 230, 255])] {
            for (i, &a) in m.view.iter().enumerate() {
                let b = m.view[(i + 1) % m.view.len()];
                let (a, b) = (to_screen(a), to_screen(b));
                line(
                    draw,
                    r,
                    (a.0 + shift, a.1 + shift),
                    (b.0 + shift, b.1 + shift),
                    color,
                );
            }
        }
        draw.frame(r.inset(-6), Part::Map, PLAIN);

        let hot = button.contains(mx, my);
        slot_face(draw, button, SlotState::Ready, hot, down);
        let mark = if large { "x" } else { "+" };
        draw.text_centered(button, 1, theme::LINEN, mark);
        if hot {
            let (name, text) = if large {
                ("Close the large map", "Esc closes it too.")
            } else {
                ("Large map", "Opens the map over the battlefield.")
            };
            self.tip = Some(Tip {
                id: TIP_MAP + u32::from(large),
                anchor: button,
                name: name.to_string(),
                key: keys::label(Action::BigMap),
                text: text.to_string(),
                note: String::new(),
            });
        }
    }
}
