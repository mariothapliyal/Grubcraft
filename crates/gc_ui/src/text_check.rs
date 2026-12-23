//! For the screens' tests: whether text keeps to its place.

use crate::draw::{DrawList, Rect, SOLID};
use crate::settings::{MIN_SCREEN, UI_SCALES, scale_for};

/// The windows the screens are checked in, in UI pixels: common sizes at
/// every UI scale, with and without Larger text, and on a 200% display.
pub(crate) fn screens() -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for (w, h) in [(1280, 720), (1280, 800), (1920, 1080), (3840, 2160)] {
        for percent in UI_SCALES.into_iter().chain([188, 200]) {
            let scale = scale_for(f32::from(percent) / 100.0, (w, h));
            let screen = ((w as f32 / scale) as i32, (h as f32 / scale) as i32);
            assert!(screen.0 >= MIN_SCREEN.0 as i32 && screen.1 >= MIN_SCREEN.1 as i32);
            if !out.contains(&screen) {
                out.push(screen);
            }
        }
    }
    out
}

/// Characters drawn one after another along a line.
struct Run {
    text: String,
    at: Rect,
    /// The first and last of its quads.
    quads: (usize, usize),
}

fn runs(draw: &DrawList) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (i, q) in draw.quads.iter().enumerate() {
        let Some(ch) = q.ch() else { continue };
        let [x, y] = q.pos.map(i32::from);
        let [w, h] = q.size.map(i32::from);
        if let Some(run) = out.last_mut()
            && run.quads.1 + 1 == i
            && (run.at.y, run.at.h) == (y, h)
            && (-1..=h / 3).contains(&(x - run.at.right()))
        {
            run.text.push(ch);
            run.at.w = x + w - run.at.x;
            run.quads.1 = i;
        } else {
            out.push(Run {
                text: ch.to_string(),
                at: Rect::new(x, y, w, h),
                quads: (i, i),
            });
        }
    }
    out
}

/// Quad `i`'s place, if it hides what is under it.
fn solid(draw: &DrawList, i: usize) -> Option<Rect> {
    let q = &draw.quads[i];
    let [x, y] = q.pos.map(i32::from);
    let [w, h] = q.size.map(i32::from);
    (q.glyph == SOLID && q.color[3] > 200).then(|| Rect::new(x, y, w, h))
}

/// Check that no button or panel in `draw` is drawn over part of a line of
/// text, for a page with nothing that opens over it.
pub(crate) fn no_text_is_half_covered(what: &str, draw: &DrawList, screen: (i32, i32)) {
    for a in runs(draw) {
        for r in (a.quads.1 + 1..draw.quads.len()).filter_map(|i| solid(draw, i)) {
            // The empty foot of a line may be covered.
            let over = (r.intersect(a.at)).filter(|o| o.w >= 2 && o.h > a.at.h / 4);
            assert!(
                over.is_none() || r.h < 14 || r.w <= 6,
                "{what} at {screen:?}: {r:?} covers {:?} {:?}",
                a.text,
                a.at
            );
        }
    }
}

/// Check that each line of text in `draw` ends on the `screen`, ends in the
/// panel or button it starts on, and is not over another line.
pub(crate) fn text_keeps_to_its_place(what: &str, draw: &DrawList, screen: (i32, i32)) {
    let solid = |i: usize| solid(draw, i);
    let runs = runs(draw);
    for (i, a) in runs.iter().enumerate() {
        let on_screen = a.at.right() <= screen.0 && a.at.bottom() <= screen.1;
        assert!(on_screen, "{what} at {screen:?}: {:?} is cut off", a.text);
        let boxed = (0..a.quads.0).rev().filter_map(solid).find(|r| {
            // Not a border, a stitch or a meter.
            r.h >= 14 && r.w > 6 && r.contains(a.at.x, a.at.y + a.at.h / 2)
        });
        if let Some(r) = boxed {
            assert!(
                a.at.right() <= r.right() && a.at.bottom() <= r.bottom() + 1,
                "{what} at {screen:?}: {:?} {:?} leaves {r:?}",
                a.text,
                a.at
            );
        }
        for b in &runs[i + 1..] {
            // Bold text and shadows are the same words again.
            let again = b.text.starts_with(&a.text) || a.text.ends_with(&b.text);
            let Some(over) = a.at.intersect(b.at) else {
                continue;
            };
            // The empty foot of one line may touch the next.
            if again || over.w < 2 || over.h < 5 {
                continue;
            }
            let hidden = (a.quads.1..b.quads.0)
                .filter_map(solid)
                .any(|r| r.intersect(over) == Some(over));
            assert!(
                hidden,
                "{what} at {screen:?}: {:?} is over {:?}",
                b.text, a.text
            );
        }
    }
}
