//! The whole scroll: what stands where on it, and its painting.
//!
//! [`Scroll::new`] writes everything but the battle scenes, whose places it
//! leaves bare; [`Scroll::scene`] paints one into its place when its
//! photograph is there. So a scroll can hang on the wall while its scenes are
//! still being painted.

use gc_type::Face;
use glam::Vec2;

use crate::canvas::{Area, CINNABAR, Canvas, Hand, Ink, SEPIA, SUMI, Side, pigment};
use crate::noise::{fbm, hash, mix, smoothstep};
use crate::scene::{Manner, paint};
use crate::{Dye, Photo, Tale, Weave, chart, jpeg};

/// The picture's width, in pixels.
pub const SHEET: usize = 1440;
/// The paper's left and right edges on it: silk either side.
const PAPER: (i32, i32) = (112, SHEET as i32 - 112);
/// The silk's own edges: the rollers stick out past it.
pub const SILK: (i32, i32) = (44, SHEET as i32 - 44);
/// How tall the roller at the foot is, with the silk below the paper.
pub const ROLLER: i32 = 92;
const SILK_TOP: i32 = 190;
const SILK_FOOT: i32 = 150;
/// A battle scene's size.
pub const SCENE: (i32, i32) = (1180, 610);
/// Writing's left and right edges.
const TEXT: (f32, f32) = (196.0, SHEET as f32 - 196.0);
const MIDDLE: f32 = SHEET as f32 * 0.5;
/// The writing: pixels to the em, and from line to line.
const BOOK: f32 = 37.0;
const LINE: f32 = 50.0;
/// The most standards drawn for one player's fallen.
const MOST_STANDARDS: usize = 90;

/// A finished (or nearly finished) scroll.
pub struct Scroll {
    pub canvas: Canvas,
    /// Where each battle's scene goes, and after them the last scene's.
    pub scenes: Vec<Area>,
    seed: u32,
}

/// Lays out down the sheet. With no canvas it only measures.
struct Desk<'a> {
    canvas: Option<&'a mut Canvas>,
    y: f32,
    scenes: Vec<Area>,
    seed: u32,
    /// Counts what has been drawn, so no two strokes are alike.
    made: u32,
}

impl Scroll {
    /// The scroll of `tale`, with its scenes' places bare.
    pub fn new(tale: &Tale) -> Scroll {
        let mut desk = Desk::new(None, tale.seed);
        desk.all(tale);
        let foot = desk.y as i32;
        let height = foot + SILK_FOOT + ROLLER;
        let mut canvas = Canvas::new(SHEET, height as usize, [21, 17, 15]);
        mount(&mut canvas, foot, tale);
        let mut desk = Desk::new(Some(&mut canvas), tale.seed);
        desk.all(tale);
        let scenes = desk.scenes;
        Scroll {
            canvas,
            scenes,
            seed: tale.seed,
        }
    }

    /// Paint `photo` into the place of scene `k`.
    pub fn scene(&mut self, k: usize, photo: &Photo) {
        let Some(&a) = self.scenes.get(k) else {
            return;
        };
        let how = Manner {
            patch: 5,
            ragged: 26.0,
            colour: 0.95,
            seed: self.seed ^ (k as u32 * 977),
        };
        let painting = paint(photo, a.w as usize, a.h as usize, how);
        self.canvas.lay(&painting, a.x, a.y);
    }

    /// The scroll as a JPEG file.
    pub fn file(&self) -> Option<Vec<u8>> {
        jpeg::encode(&self.canvas.rgb, self.canvas.width, 88)
    }
}

/// The silk, the paper pasted on it, and the rollers at the head and foot.
fn mount(canvas: &mut Canvas, foot: i32, tale: &Tale) {
    let height = canvas.height as i32;
    let seed = tale.seed;
    // The silk is the winner's dye, deepened; the pattern a paler thread.
    let base = tale.silk.map(|v| f32::from(v) / 255.0);
    let grey = 0.3 * base[0] + 0.59 * base[1] + 0.11 * base[2];
    let deep: [f32; 3] = base.map(|v| (mix(grey, v, 0.72) * 92.0 + 16.0).min(120.0));
    let gold = [196.0, 158.0, 92.0];
    let silk = |x: i32, y: i32| {
        let thread = 0.93 + 0.07 * ((x + y) & 1) as f32 + 0.06 * (hash(x, y / 3, seed) - 0.5);
        let worn = 0.90 + 0.2 * fbm(x as f32 * 0.01, y as f32 * 0.01, 3, seed ^ 9);
        let figure = woven(tale.weave, x as f32, y as f32) * 0.52;
        // Shade where the paper is pasted over it, and at its own edges.
        let side = (x - SILK.0).min(SILK.1 - 1 - x) as f32;
        let hem = mix(0.55, 1.0, smoothstep(0.0, 9.0, side));
        let near = (PAPER.0 - x)
            .max(x - PAPER.1)
            .max(SILK_TOP - y)
            .max(y - foot);
        let under = mix(0.62, 1.0, smoothstep(0.0, 12.0, near as f32));
        std::array::from_fn(|i| mix(deep[i], gold[i], figure) * thread * worn * hem * under)
    };
    // All round the paper, but not where the paper will hide it.
    let (l, r) = PAPER;
    let end = height - ROLLER / 2;
    let wide = SILK.1 - SILK.0;
    let sides =
        [(SILK.0, l), (r, SILK.1)].map(|(x, to)| Area::new(x, SILK_TOP, to - x, foot - SILK_TOP));
    canvas.fill(Area::new(SILK.0, 0, wide, SILK_TOP), silk);
    canvas.fill(Area::new(SILK.0, foot, wide, end - foot), silk);
    for a in sides {
        canvas.fill(a, silk);
    }
    // A narrow gold ribbon round the paper.
    let band = Area::new(l - 9, SILK_TOP - 9, r - l + 18, foot - SILK_TOP + 18);
    canvas.fill(band, |x, y| {
        let k = 0.80 + 0.2 * (((x + y) / 3) & 1) as f32;
        [186.0 * k, 148.0 * k, 84.0 * k]
    });
    let paper = Area::new(l, SILK_TOP, r - l, foot - SILK_TOP);
    canvas.paper(paper, seed);
    // Old paper is browner towards its edges.
    canvas.glaze(paper, |x, y| {
        let rim = (x - l).min(r - 1 - x).min(y - SILK_TOP).min(foot - 1 - y) as f32;
        if rim >= 94.0 {
            return (0.0, [1.0; 3]);
        }
        let wob = fbm(x as f32 * 0.02, y as f32 * 0.02, 3, seed ^ 15) * 60.0;
        (
            0.30 * smoothstep(70.0, 0.0, rim + wob - 24.0),
            [0.70, 0.54, 0.36],
        )
    });
    // The rod at the head, with its two cords.
    let rod = Area::new(20, 0, SHEET as i32 - 40, 40);
    canvas.fill(rod, |x, y| wood(x, (y as f32 + 0.5) / 40.0, 20, seed));
    // The roller at the foot.
    roller(canvas, height - ROLLER, seed);
}

/// Dark lacquered wood, `v` across the roller, with bone knobs `knob` wide
/// at the ends.
fn wood(x: i32, v: f32, knob: i32, seed: u32) -> [f32; 3] {
    let round = (1.0 - (2.0 * v - 1.0).powi(2)).max(0.0).sqrt();
    let shine = smoothstep(0.10, 0.0, (v - 0.30).abs()) * 0.55;
    let light = 0.16 + 0.84 * round * mix(1.0, 0.45, v) + shine;
    let grain = 0.85 + 0.3 * fbm(x as f32 * 0.01, v * 9.0, 3, seed ^ 17);
    let end = x.min(SHEET as i32 - 1 - x) - 20;
    if end < knob {
        [226.0 * light, 210.0 * light, 176.0 * light]
    } else {
        [
            92.0 * light * grain,
            44.0 * light * grain,
            30.0 * light * grain,
        ]
    }
}

/// The roller at the foot of the scroll, its top at `y`.
fn roller(canvas: &mut Canvas, y: i32, seed: u32) {
    let all = Area::new(0, y, SHEET as i32, ROLLER);
    canvas.fill(all, |_, _| [21.0, 17.0, 15.0]);
    canvas.fill(Area::new(8, y, SHEET as i32 - 16, ROLLER), |x, py| {
        wood(x, ((py - y) as f32 + 0.5) / ROLLER as f32, 26, seed)
    });
}

/// How much gold thread shows at a place on the silk, 0 to 1.
fn woven(weave: Weave, x: f32, y: f32) -> f32 {
    let line = |d: f32, w: f32| smoothstep(w + 0.9, w - 0.3, d.abs());
    match weave {
        Weave::Waves => {
            // Rows of fans, each row over the one above it.
            let r = 34.0;
            let row = (y / (r * 0.5)).floor();
            let mut found = 0.0;
            for k in 0..3 {
                let row = row + 2.0 - k as f32;
                let cy = row * r * 0.5 + r * 0.5;
                let shift = if row.rem_euclid(2.0) < 1.0 { 0.0 } else { r };
                let cx = ((x - shift) / (2.0 * r)).round() * 2.0 * r + shift;
                let d = Vec2::new(x - cx, y - cy).length();
                if d < r && y <= cy {
                    found = [1.0, 0.66, 0.33]
                        .map(|k| line(d - r * k + 1.5, 0.8))
                        .into_iter()
                        .fold(0.0, f32::max);
                    break;
                }
            }
            found
        }
        Weave::Scales => {
            // Hexagons: the nearest two centres of a leaning grid.
            let s = 30.0;
            let (qx, qy) = (x / s, y / (s * 0.866));
            let row = qy.round();
            let (mut a, mut b) = (f32::MAX, f32::MAX);
            for j in -1..=1 {
                let row = row + j as f32;
                let shift = 0.5 * (row.rem_euclid(2.0));
                let col = (qx - shift).round();
                for i in -1..=1 {
                    let c = Vec2::new((col + i as f32 + shift) * s, row * s * 0.866);
                    let d = c.distance(Vec2::new(x, y));
                    (a, b) = if d < a { (d, a) } else { (a, b.min(d)) };
                }
            }
            line((b - a) * 0.5, 1.0).max(line(a - 5.0, 0.7) * 0.8)
        }
        Weave::Crystals => {
            let (w, h) = (26.0, 40.0);
            let d = ((x / w).rem_euclid(2.0) - 1.0).abs() + ((y / h).rem_euclid(2.0) - 1.0).abs();
            let near = |k: f32| line((d - k) * 18.0, 0.9);
            near(1.0)
                .max(near(0.55))
                .max(near(1.45))
                .max(near(0.18) * 0.7)
        }
        Weave::Coins => {
            let r = 27.0;
            let row = (y / (2.0 * r)).floor();
            let shift = if row.rem_euclid(2.0) < 1.0 { 0.0 } else { r };
            let p = Vec2::new(
                (x + shift).rem_euclid(2.0 * r) - r,
                y.rem_euclid(2.0 * r) - r,
            );
            let ring = line(p.length() - 21.0, 0.9).max(line(p.length() - 17.5, 0.5) * 0.7);
            let hole = p.abs().max_element();
            ring.max(line(hole - 6.0, 0.9))
        }
    }
}

impl<'a> Desk<'a> {
    fn new(canvas: Option<&'a mut Canvas>, seed: u32) -> Desk<'a> {
        Desk {
            canvas,
            y: SILK_TOP as f32,
            scenes: Vec::new(),
            seed,
            made: 0,
        }
    }

    fn next(&mut self) -> u32 {
        self.made += 1;
        self.seed ^ (self.made * 7919)
    }

    fn all(&mut self, tale: &Tale) {
        self.head(tale);
        self.passage(&tale.opening);
        self.y += 34.0;
        let side = 1090;
        let a = Area::new((SHEET as i32 - side) / 2, self.y as i32, side, side);
        if let Some(c) = &mut self.canvas {
            chart::draw(c, a, tale);
        }
        self.y += side as f32 + 10.0;
        for (k, b) in tale.battles.iter().enumerate() {
            self.heading(Some(k + 1), &b.heading, &b.when);
            if tale.pictured {
                self.bare_scene();
            }
            self.passage(&b.words);
        }
        if !tale.chances.is_empty() {
            self.heading(None, "What Else Befell", "");
            for line in &tale.chances {
                self.item(line);
            }
        }
        if !tale.heroes.is_empty() {
            self.heading(None, "The Deeds of Heroes", "");
            for (k, h) in tale.heroes.iter().enumerate() {
                self.hero(h, k % 2 == 1);
            }
        }
        if !tale.honours.is_empty() {
            self.heading(None, "Worthy of Mention", "");
            for (title, words) in &tale.honours {
                self.honour(title, words);
            }
        }
        if !tale.lost.is_empty() {
            self.heading(None, "The Fallen Standards", "");
            for lost in &tale.lost {
                self.fallen(lost);
            }
        }
        self.heading(None, "The End of It", "");
        if tale.pictured {
            self.bare_scene();
        }
        self.passage(&tale.ending);
        self.foot(tale);
    }

    fn write(&mut self, hand: Hand, x: f32, y: f32, side: Side, text: &str) {
        if let Some(c) = &mut self.canvas {
            c.write(hand, x, y, side, text);
        }
    }

    fn stroke(&mut self, way: &[Vec2], width: impl Fn(f32) -> f32, ink: Ink, much: f32, dry: f32) {
        let seed = self.next();
        if let Some(c) = &mut self.canvas {
            c.stroke(way, width, ink, much, dry, seed);
        }
    }

    /// The largest size up to `size` at which `text` fits `room`.
    fn fit(face: Face, size: f32, ink: Ink, text: &str, room: f32) -> Hand {
        let hand = Hand::new(face, size, ink);
        let wide = hand.width(text);
        Hand::new(face, size * (room / wide.max(1.0)).min(1.0), ink)
    }

    fn head(&mut self, tale: &Tale) {
        self.y += 150.0;
        let room = TEXT.1 - TEXT.0 - 10.0;
        // The title in one line, or two when it is long.
        let hand = Hand::new(Face::Title, 104.0, SUMI);
        let lines = hand.wrap(&tale.title, room);
        for line in &lines {
            let hand = Self::fit(Face::Title, 104.0, SUMI, line, room);
            self.write(hand, MIDDLE, self.y, Side::Middle, line);
            self.y += 104.0;
        }
        self.y -= 34.0;
        let hand = Self::fit(Face::Book, 38.0, SEPIA, &tale.subtitle, room);
        self.write(hand, MIDDLE, self.y, Side::Middle, &tale.subtitle);
        self.y += 44.0;
        // One broad stroke of the brush under it.
        let way: Vec<Vec2> = (0..=10)
            .map(|k| {
                let t = k as f32 / 10.0;
                Vec2::new(
                    MIDDLE - 300.0 + 600.0 * t,
                    self.y + 5.0 * (t * 5.0).sin() - 4.0 * t,
                )
            })
            .collect();
        self.stroke(
            &way,
            |t| 3.0 + 9.0 * (t * 2.6).sin().max(0.0),
            SUMI,
            0.86,
            0.62,
        );
        self.y += 38.0;
        self.press(&tale.seal, 150);
        self.y += 60.0;
    }

    /// The seal, in the middle, with what follows below it.
    fn press(&mut self, word: &str, size: i32) {
        if word.is_empty() {
            return;
        }
        let (w, h) = (size * 17 / 10, size * 7 / 10);
        let a = Area::new((SHEET as i32 - w) / 2, self.y as i32, w, h);
        let seed = self.next();
        let hand = Self::fit(Face::Title, h as f32 * 0.50, SUMI, word, w as f32 - 44.0);
        if let Some(c) = &mut self.canvas {
            c.seal(a, &[word], hand.size, false, seed);
        }
        self.y += h as f32;
    }

    /// The name of a part of the tale, with a battle's number in a seal.
    fn heading(&mut self, number: Option<usize>, title: &str, under: &str) {
        self.y += 112.0;
        let room = TEXT.1 - TEXT.0;
        if let Some(n) = number {
            let a = Area::new(SHEET as i32 / 2 - 34, self.y as i32 - 62, 68, 68);
            let seed = self.next();
            if let Some(c) = &mut self.canvas {
                c.seal(a, &[&n.to_string()], 42.0, true, seed);
            }
            self.y += 72.0;
        }
        let hand = Self::fit(Face::Title, 66.0, SUMI, title, room);
        self.write(hand, MIDDLE, self.y, Side::Middle, title);
        // A flick of the brush either side of it.
        let half = hand.width(title) * 0.5 + 34.0;
        let long = (room * 0.5 - half + 40.0).clamp(0.0, 170.0);
        if long > 40.0 {
            for side in [-1.0, 1.0] {
                let from = Vec2::new(MIDDLE + side * half, self.y - 19.0);
                let way = [
                    from,
                    from + Vec2::new(side * long * 0.5, 4.0),
                    from + Vec2::new(side * long, -2.0),
                ];
                self.stroke(&way, |t| 5.5 * (1.0 - 0.85 * t), SUMI, 0.80, 0.55);
            }
        }
        if !under.is_empty() {
            self.y += 46.0;
            let hand = Self::fit(Face::Book, 33.0, SEPIA, under, room);
            self.write(hand, MIDDLE, self.y, Side::Middle, under);
        }
        self.y += 30.0;
    }

    /// Leave a scene's place bare.
    fn bare_scene(&mut self) {
        let (w, h) = SCENE;
        self.scenes
            .push(Area::new((SHEET as i32 - w) / 2, self.y as i32, w, h));
        self.y += h as f32 + 8.0;
    }

    /// A paragraph, begun with a tall red letter.
    fn passage(&mut self, text: &str) {
        let mut chars = text.chars();
        let Some(first) = chars.next() else {
            return;
        };
        self.y += 58.0;
        let tall = Hand::new(Face::Title, 128.0, CINNABAR);
        let letter = first.to_string();
        let inset = tall.width(&letter) + 14.0;
        let hand = Hand::new(Face::Book, BOOK, SUMI);
        let lines = hand.wrap_round(chars.as_str(), TEXT.1 - TEXT.0, inset, 2);
        let top = self.y;
        self.write(tall, TEXT.0 - 4.0, top + LINE + 1.0, Side::Left, &letter);
        let last = lines.len().saturating_sub(1);
        for (k, line) in lines.iter().enumerate() {
            let x = TEXT.0 + if k < 2 { inset } else { 0.0 };
            // Both margins kept even, but for the last line.
            if k == last {
                self.write(hand, x, self.y, Side::Left, line);
            } else {
                self.spread(hand, x, self.y, TEXT.1 - x, line);
            }
            self.y += LINE;
        }
        self.y = self.y.max(top + 2.0 * LINE) - 14.0;
    }

    /// `text` in as many lines as it takes.
    fn lines(&mut self, hand: Hand, x: f32, side: Side, room: f32, text: &str) {
        for line in hand.wrap(text, room) {
            self.write(hand, x, self.y, side, &line);
            self.y += LINE;
        }
    }

    /// A line stretched to `room` between its words.
    fn spread(&mut self, hand: Hand, x: f32, y: f32, room: f32, line: &str) {
        let words: Vec<&str> = line.split(' ').collect();
        let wide: f32 = words.iter().map(|w| hand.width(w)).sum();
        let gap = (room - wide) / (words.len().max(2) - 1) as f32;
        // (A line of a few long words is left as it is.)
        let gap = if gap > hand.size {
            hand.width(" ")
        } else {
            gap
        };
        let mut at = x;
        for w in words {
            self.write(hand, at, y, Side::Left, w);
            at += hand.width(w) + gap;
        }
    }

    /// One thing in a list, with a dab of ink before it.
    fn item(&mut self, text: &str) {
        self.y += 44.0;
        let hand = Hand::new(Face::Book, BOOK, SUMI);
        let seed = self.next();
        let at = Vec2::new(TEXT.0 + 14.0, self.y - 11.0);
        if let Some(c) = &mut self.canvas {
            c.blot(at, 8.0, CINNABAR, 0.9, seed);
        }
        self.lines(
            hand,
            TEXT.0 + 46.0,
            Side::Left,
            TEXT.1 - TEXT.0 - 46.0,
            text,
        );
        self.y -= 30.0;
    }

    /// A hero: a portrait in ink on a wash of the side's dye, and the words
    /// beside it (`right`: the portrait on the right).
    fn hero(&mut self, hero: &crate::Hero, right: bool) {
        self.y += 36.0;
        let side = 280;
        let top = self.y;
        let x = if right {
            TEXT.1 as i32 - side
        } else {
            TEXT.0 as i32
        };
        let a = Area::new(x, top as i32, side, side);
        let seed = self.next();
        if let Some(c) = &mut self.canvas {
            let mid = Vec2::new((a.x + side / 2) as f32, (a.y + side / 2) as f32);
            c.blot(mid, side as f32 * 0.50, pigment(hero.dye), 0.42, seed);
            if let Some(photo) = &hero.portrait {
                let how = Manner {
                    patch: 3,
                    ragged: 0.0,
                    colour: 0.75,
                    seed,
                };
                let mut painting = paint(photo, side as usize, side as usize, how);
                // The picture's own ground fades out into the wash.
                for (k, px) in painting.glaze.iter_mut().enumerate() {
                    let (px_x, px_y) = (k as i32 % side, k as i32 / side);
                    let p = Vec2::new(px_x as f32, px_y as f32) - side as f32 * 0.5;
                    let wob = 24.0 * fbm(px_x as f32 * 0.03, px_y as f32 * 0.03, 3, seed);
                    let on = smoothstep(136.0, 116.0, p.length() + wob - 8.0);
                    *px = px.map(|v| mix(1.0, v, on));
                }
                c.lay(&painting, a.x, a.y);
            }
            if hero.dead {
                // Struck through once, as the dead are in the rolls.
                let (p, q) = (Vec2::new(-0.42, 0.40), Vec2::new(0.42, -0.40));
                let way = [mid + p * side as f32, mid + q * side as f32];
                c.stroke(&way, |t| 6.0 - 3.0 * t, CINNABAR, 0.85, 0.55, seed ^ 3);
            }
        }
        let gap = 40.0;
        let from = if right {
            TEXT.0
        } else {
            TEXT.0 + side as f32 + gap
        };
        let room = TEXT.1 - TEXT.0 - side as f32 - gap;
        let hand = Self::fit(Face::Title, 54.0, SUMI, &hero.name, room);
        self.y += 72.0;
        self.write(hand, from, self.y, Side::Left, &hero.name);
        self.y += 56.0;
        let hand = Hand::new(Face::Book, BOOK, SUMI);
        self.lines(hand, from, Side::Left, room, &hero.words);
        self.y = self.y.max(top + side as f32);
    }

    fn honour(&mut self, title: &str, words: &str) {
        self.y += 58.0;
        let hand = Hand::new(Face::Title, 40.0, CINNABAR);
        self.write(hand, MIDDLE, self.y, Side::Middle, title);
        self.y += 46.0;
        let hand = Hand::new(Face::Book, BOOK, SUMI);
        self.lines(hand, MIDDLE, Side::Middle, TEXT.1 - TEXT.0 - 80.0, words);
        self.y -= 34.0;
    }

    /// One player's lost regiments: a standard for each, broken or bowed.
    fn fallen(&mut self, lost: &crate::Lost) {
        self.y += 66.0;
        let hand = Self::fit(Face::Title, 44.0, SUMI, &lost.name, TEXT.1 - TEXT.0);
        self.write(hand, MIDDLE, self.y, Side::Middle, &lost.name);
        self.y += 24.0;
        let shown = lost.regiments.min(MOST_STANDARDS);
        let across = 15usize;
        let gap = (TEXT.1 - TEXT.0) / across as f32;
        for row in 0..shown.div_ceil(across) {
            let n = (shown - row * across).min(across);
            let from = MIDDLE - gap * (n as f32 - 1.0) * 0.5;
            for k in 0..n {
                let lean = hash((row * across + k) as i32, 5, self.seed ^ self.made);
                let at = Vec2::new(from + gap * k as f32, self.y + 112.0 + 8.0 * lean);
                self.standard(at, lost.dye);
            }
            self.y += 118.0;
        }
        self.y += 62.0;
        let hand = Hand::new(Face::Book, BOOK, SUMI);
        self.lines(
            hand,
            MIDDLE,
            Side::Middle,
            TEXT.1 - TEXT.0 - 60.0,
            &lost.words,
        );
        self.y -= 36.0;
    }

    /// A standard with its foot at `at`: leaning, its cloth torn, and every
    /// third one with its pole snapped.
    fn standard(&mut self, at: Vec2, dye: Dye) {
        let seed = self.next();
        let r = |n| hash(n, 3, seed);
        let lean = (r(1) - 0.5) * 0.62;
        let up = Vec2::from_angle(-std::f32::consts::FRAC_PI_2 + lean);
        let tall = 86.0 + 14.0 * r(2);
        let head = at + up * tall;
        let snapped = r(3) < 0.34;
        let ink = pigment(dye);
        let top = if snapped {
            // The upper half hangs from the break.
            let knee = at + up * tall * 0.55;
            let turn = if lean > 0.0 { 1.0 } else { -1.0 };
            let hang = knee + Vec2::new(turn * 25.0, 12.0 + 16.0 * r(4));
            self.stroke(&[at, knee], |_| 1.9, SUMI, 0.92, 0.1);
            self.stroke(&[knee, hang], |_| 1.7, SUMI, 0.92, 0.1);
            hang
        } else {
            self.stroke(&[at, head], |t| 2.2 - 0.6 * t, SUMI, 0.92, 0.1);
            head
        };
        // The cloth hangs down its pole from a short arm, in strokes side by
        // side, each torn at its own length.
        let side = if r(5) < 0.5 { 1.0 } else { -1.0 };
        let along = (at - top).normalize_or(Vec2::Y);
        let arm = Vec2::new(side * 25.0, -2.0);
        let top = top + along * 5.0;
        self.stroke(&[top, top + arm], |_| 1.5, SUMI, 0.92, 0.1);
        for k in 0..4 {
            let from = top + arm * (0.18 + 0.25 * k as f32) + along * 1.5;
            let long = (30.0 + 30.0 * r(10 + k)) * if snapped { 0.55 } else { 1.0 };
            let sway = Vec2::new(side * (r(20 + k) * 6.0 - 2.0), 0.0);
            let way = [from, from + along * long * 0.5, from + along * long + sway];
            self.stroke(&way, |t| 4.4 * (1.0 - 0.35 * t), ink, 0.88, 0.30);
        }
    }

    fn foot(&mut self, tale: &Tale) {
        self.y += 52.0;
        self.press(&tale.seal, 170);
        self.y += 62.0;
        let hand = Self::fit(Face::Book, 28.0, SEPIA, &tale.colophon, TEXT.1 - TEXT.0);
        self.write(hand, MIDDLE, self.y, Side::Middle, &tale.colophon);
        self.y += 84.0;
    }
}
