//! A photograph of the battlefield, painted over in ink.
//!
//! The steps are the painter's own. The view is flattened into patches of
//! one tone (a Kuwahara filter: each pixel takes the calmest corner round
//! it), the tones are laid as a few washes that pool at their edges, the
//! outlines are drawn with a dry brush, what is far off is left to the mist,
//! and colour is kept only where it speaks: banners, fire and blood.

use crate::Photo;
use crate::canvas::{Area, Canvas, Ink};
use crate::noise::{by_rows, fbm, mix, noise, smoothstep};

/// How a picture is painted.
#[derive(Clone, Copy, Debug)]
pub struct Manner {
    /// How far a patch of one tone reaches, in pixels.
    pub patch: i32,
    /// How ragged the painting's edges are, in pixels.
    pub ragged: f32,
    /// How much of the colours is kept, 0 to 1.
    pub colour: f32,
    pub seed: u32,
}

/// A painting: how much of each colour every pixel lets the paper give back.
pub struct Painted {
    pub width: usize,
    pub height: usize,
    pub glaze: Vec<Ink>,
}

type Px = [f32; 3];

fn luma(c: Px) -> f32 {
    0.30 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// `photo` cut to the shape of `w` by `h` and brought to that size.
fn fitted(photo: &Photo, w: usize, h: usize) -> Vec<Px> {
    let (pw, ph) = (photo.width as f32, photo.height as f32);
    let k = (pw / w as f32).min(ph / h as f32);
    let (x0, y0) = ((pw - w as f32 * k) * 0.5, (ph - h as f32 * k) * 0.5);
    // Averaged over the pixels each new one covers.
    let n = (k.ceil() as i32).clamp(1, 4);
    let mut out = vec![[0.0; 3]; w * h];
    by_rows(&mut out, w, |y, row| {
        for (x, px) in row.iter_mut().enumerate() {
            let mut sum = [0.0; 3];
            for sy in 0..n {
                for sx in 0..n {
                    let fx = x0 + (x as f32 + (sx as f32 + 0.5) / n as f32) * k - 0.5;
                    let fy = y0 + (y as f32 + (sy as f32 + 0.5) / n as f32) * k - 0.5;
                    let c = sample(photo, fx, fy);
                    for i in 0..3 {
                        sum[i] += c[i];
                    }
                }
            }
            *px = sum.map(|v| v / (n * n) as f32 / 255.0);
        }
    });
    out
}

fn sample(photo: &Photo, x: f32, y: f32) -> Px {
    let x = x.clamp(0.0, photo.width as f32 - 1.0);
    let y = y.clamp(0.0, photo.height as f32 - 1.0);
    let (ix, iy) = (x as usize, y as usize);
    let (jx, jy) = (
        (ix + 1).min(photo.width - 1),
        (iy + 1).min(photo.height - 1),
    );
    let (u, v) = (x - ix as f32, y - iy as f32);
    let at = |x: usize, y: usize, i: usize| f32::from(photo.rgba[(y * photo.width + x) * 4 + i]);
    std::array::from_fn(|i| {
        let top = mix(at(ix, iy, i), at(jx, iy, i), u);
        let foot = mix(at(ix, jy, i), at(jx, jy, i), u);
        mix(top, foot, v)
    })
}

/// A blur of about `r` pixels, twice over a box.
fn blurred(src: &[f32], w: usize, r: usize) -> Vec<f32> {
    let h = src.len() / w;
    let mut a = src.to_vec();
    for _ in 0..2 {
        // Along the rows, then (turned over) along the columns.
        for (w, h) in [(w, h), (h, w)] {
            let mut out = vec![0.0; a.len()];
            for y in 0..h {
                let row = &a[y * w..(y + 1) * w];
                let mut sum = row[0] * (r + 1) as f32;
                for k in 0..r {
                    sum += row[k.min(w - 1)];
                }
                for x in 0..w {
                    sum += row[(x + r).min(w - 1)];
                    sum -= if x > r { row[x - r - 1] } else { row[0] };
                    out[x * h + y] = sum / (2 * r + 1) as f32;
                }
            }
            a = out;
        }
    }
    a
}

/// Sums over every rectangle from the top left corner: of the colours, and
/// of brightness squared.
struct Sums {
    w: usize,
    of: Vec<[f64; 4]>,
}

impl Sums {
    fn new(px: &[Px], w: usize, h: usize) -> Sums {
        let mut of = vec![[0.0; 4]; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = [0.0f64; 4];
            for x in 0..w {
                let c = px[y * w + x];
                let l = luma(c);
                for (sum, v) in row.iter_mut().zip([c[0], c[1], c[2], l * l]) {
                    *sum += f64::from(v);
                }
                let up = of[y * (w + 1) + x + 1];
                of[(y + 1) * (w + 1) + x + 1] = std::array::from_fn(|i| up[i] + row[i]);
            }
        }
        Sums { w: w + 1, of }
    }

    /// The mean colour and the spread of brightness in a rectangle.
    fn over(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> (Px, f32) {
        let n = ((x1 - x0) * (y1 - y0)) as f64;
        let at = |x: usize, y: usize| self.of[y * self.w + x];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let s: [f64; 4] = std::array::from_fn(|i| (d[i] - b[i] - c[i] + a[i]) / n);
        let mean = [s[0] as f32, s[1] as f32, s[2] as f32];
        let l = luma(mean);
        (mean, (s[3] as f32 - l * l).max(0.0))
    }
}

/// Each pixel as the calmest of the four corners round it.
fn patches(px: &[Px], w: usize, h: usize, r: i32) -> Vec<Px> {
    let sums = Sums::new(px, w, h);
    let mut out = vec![[0.0; 3]; w * h];
    by_rows(&mut out, w, |y, row| {
        for (x, px) in row.iter_mut().enumerate() {
            let (mut total, mut weight) = ([0.0; 3], 0.0);
            for (dx, dy) in [(-r, -r), (0, -r), (-r, 0), (0, 0)] {
                let (x, y) = (x as i32 + dx, y as i32 + dy);
                let x0 = x.clamp(0, w as i32 - 1) as usize;
                let y0 = y.clamp(0, h as i32 - 1) as usize;
                let x1 = (x + r + 1).clamp(x0 as i32 + 1, w as i32) as usize;
                let y1 = (y + r + 1).clamp(y0 as i32 + 1, h as i32) as usize;
                let (mean, spread) = sums.over(x0, y0, x1, y1);
                // Not the calmest alone, which leaves blocks, but by far the
                // most of it.
                let k = 1.0 / (1.0 + spread * 900.0).powi(4);
                for i in 0..3 {
                    total[i] += mean[i] * k;
                }
                weight += k;
            }
            *px = total.map(|v| v / weight.max(1e-12));
        }
    });
    out
}

/// The brightness below which a share `k` of the pixels lie.
fn level(luma: &[f32], k: f32) -> f32 {
    let mut count = [0u32; 256];
    for &l in luma {
        count[(l * 255.0).clamp(0.0, 255.0) as usize] += 1;
    }
    let mut left = (k * luma.len() as f32) as u32;
    for (v, &n) in count.iter().enumerate() {
        if n >= left {
            return v as f32 / 255.0;
        }
        left -= n;
    }
    1.0
}

/// A coarse grid laid over the photo, read smoothly at the painting's own
/// pixels (cut as `fitted` cuts it).
struct Overlay<'a, T> {
    cells: &'a [T],
    across: usize,
    down: usize,
    /// Cells a pixel, and the cell of the first one.
    step: (f32, f32),
    from: (f32, f32),
}

impl<'a, T: Copy> Overlay<'a, T> {
    /// None if the grid is too small to be one.
    fn new(cells: &'a [T], across: usize, photo: &Photo, w: usize, h: usize) -> Option<Self> {
        let down = cells.len().checked_div(across)?;
        if across < 2 || down < 2 {
            return None;
        }
        let (pw, ph) = (photo.width as f32, photo.height as f32);
        let k = (pw / w as f32).min(ph / h as f32);
        let (u, v) = (across as f32 / pw, down as f32 / ph);
        Some(Overlay {
            cells,
            across,
            down,
            step: (k * u, k * v),
            from: (
                (pw - w as f32 * k) * 0.5 * u - 0.5,
                (ph - h as f32 * k) * 0.5 * v - 0.5,
            ),
        })
    }

    /// `N` values of a cell, blended between the four about a pixel.
    fn at<const N: usize>(&self, x: usize, y: usize, of: impl Fn(T) -> [f32; N]) -> [f32; N] {
        let fx = (self.from.0 + x as f32 * self.step.0).clamp(0.0, self.across as f32 - 1.0);
        let fy = (self.from.1 + y as f32 * self.step.1).clamp(0.0, self.down as f32 - 1.0);
        let (ix, iy) = (fx as usize, fy as usize);
        let (jx, jy) = ((ix + 1).min(self.across - 1), (iy + 1).min(self.down - 1));
        let cell = |x: usize, y: usize| of(self.cells[y * self.across + x]);
        let (a, b, c, d) = (cell(ix, iy), cell(jx, iy), cell(ix, jy), cell(jx, jy));
        let (s, t) = (fx - ix as f32, fy - iy as f32);
        std::array::from_fn(|i| mix(mix(a[i], b[i], s), mix(c[i], d[i], s), t))
    }
}

/// Paint `photo` in ink, `w` by `h` pixels.
pub fn paint(photo: &Photo, w: usize, h: usize, how: Manner) -> Painted {
    let mut glaze = vec![[1.0; 3]; w * h];
    if w < 8 || h < 8 || photo.rgba.len() < photo.width * photo.height * 4 || photo.width < 2 {
        return Painted {
            width: w,
            height: h,
            glaze,
        };
    }
    let sharp = fitted(photo, w, h);
    let tones: Vec<f32> = sharp.iter().map(|&c| luma(c)).collect();
    let (dark, mid, light) = (level(&tones, 0.02), level(&tones, 0.5), level(&tones, 0.97));
    let span = (light - dark).max(0.08);
    // The middle tone is brought to where paper and ink balance.
    let bend = (0.60f32.ln() / ((mid - dark) / span).clamp(0.05, 0.95).ln()).clamp(0.45, 1.6);
    let level = |l: f32| ((l - dark) / span).clamp(0.0, 1.0).powf(bend);
    let far = Overlay::new(&photo.mist, photo.mist_across, photo, w, h);
    let folk = Overlay::new(&photo.figures, photo.figures_across, photo, w, h);
    // Outlines: where a fine blur is darker than a broad one.
    let r = (how.patch as usize / 3).max(1);
    // A figure is small: its own lines are finer, its shape's the boldest.
    let shape = folk.as_ref().map(|f| {
        let there: Vec<f32> = (0..w * h)
            .map(|k| f.at(k % w, k / w, |c: [u8; 4]| [f32::from(c[3]) / 255.0])[0])
            .collect();
        // Loose specks (the flicker of a shadow's edge) are no figure.
        let about = blurred(&there, w, 6);
        let close = blurred(&there, w, 2);
        (close.iter().zip(&about))
            .map(|(c, a)| c * smoothstep(0.16, 0.34, *a))
            .collect::<Vec<f32>>()
    });
    let (near, broad) = (blurred(&tones, w, r), blurred(&tones, w, r * 3));
    // Broad shapes, so the light of a hillside survives the levelling.
    let seed = how.seed;
    // The ground is laid in with a broad brush, the figures with a fine one.
    let fine = if folk.is_some() {
        how.patch / 2
    } else {
        how.patch
    };
    let flat = patches(&sharp, w, h, fine);
    let ground = (folk.as_ref()).map(|_| patches(&sharp, w, h, how.patch * 2));
    by_rows(&mut glaze, w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let k = y * w + x;
            let (fx, fy) = (x as f32, y as f32);
            // How much of a figure is here, and the colour of its side.
            let [r, g, b, stands] = folk.as_ref().map_or([1.0; 4], |f| {
                f.at(x, y, |c| {
                    let a = f32::from(c[3]) / 255.0;
                    let of = |v: u8| f32::from(v) / 255.0 * a;
                    [of(c[0]), of(c[1]), of(c[2]), a]
                })
            });
            let side = [r, g, b].map(|v| v / stands.max(0.01));
            let c = match &ground {
                Some(g) => {
                    let s = smoothstep(0.1, 0.6, stands);
                    std::array::from_fn(|i| mix(g[k][i], flat[k][i], s))
                }
                None => flat[k],
            };
            let l = level(luma(c));
            // Washes: five depths of ink, their borders wandering and wet.
            let wander = (fbm(fx * 0.028, fy * 0.028, 3, seed) - 0.5) * 0.16
                + (noise(fx * 0.22, fy * 0.22, seed ^ 21) - 0.5) * 0.05;
            let depth = (1.0 - l + wander).clamp(0.0, 1.0) * 5.0;
            let (step, part) = (depth.floor(), depth.fract());
            let wash = (step + smoothstep(0.32, 0.62, part)) / 5.0;
            let pool = smoothstep(0.42, 0.56, part) * smoothstep(0.80, 0.60, part);
            let grain = noise(fx * 0.55, fy * 0.55, seed ^ 31) - 0.5;
            let mut ink = wash.powf(1.25) * 0.90
                + pool * 0.055 * (1.0 - wash)
                + grain * 0.10 * wash * (1.0 - wash) * 2.0;
            // The outlines, drawn over with a drier brush.
            let line = smoothstep(0.012, 0.05, (broad[k] - near[k]) / span.max(0.3));
            let hairs = smoothstep(
                0.18,
                0.55,
                fbm(fx * 0.10 + fy * 0.03, fy * 0.10, 3, seed ^ 41),
            );
            // The ground is a pale wash, with only its strongest lines.
            if let Some(shape) = &shape {
                ink *= mix(0.74, 0.98, stands);
                let within = smoothstep(0.45, 0.9, shape[k]);
                ink = ink.max(line * hairs * mix(0.34, 0.62, within));
                // Round each figure, one dark line.
                let round = smoothstep(0.24, 0.40, shape[k]) * smoothstep(0.62, 0.46, shape[k]);
                ink = ink.max(round * (0.42 + 0.45 * hairs));
            } else {
                ink = ink.max(line * (0.30 + 0.62 * hairs));
            }
            // Far things go into the mist, thickest low down in the valleys.
            let far = far.as_ref().map_or(0.0, |m| m.at(x, y, |v| [v])[0]);
            let drift = fbm(fx * 0.006, fy * 0.018, 4, seed ^ 51);
            let veil = smoothstep(0.10, 1.05, far + (drift - 0.5) * 0.45);
            ink *= 1.0 - if folk.is_some() { 0.72 } else { 0.90 } * veil;
            // Colour: what is strong in the view, thinned; reds and fire most.
            let most = c[0].max(c[1]).max(c[2]).max(0.02);
            let least = c[0].min(c[1]).min(c[2]);
            let strong = (most - least) / most;
            let hot = smoothstep(0.03, 0.20, c[0] - c[1].max(c[2]) * 1.22);
            let cold = smoothstep(0.03, 0.18, c[2] - c[0].max(c[1] * 0.98));
            let keep = how.colour
                * (0.09 * strong + 0.95 * hot * strong + 0.60 * cold * strong)
                * (1.0 - 0.75 * veil)
                * smoothstep(0.04, 0.22, most);
            // Armies in their own colours, the land in a breath of its.
            let keep = if folk.is_some() {
                let tint = mix(0.13, 0.50, stands) * smoothstep(0.03, 0.16, most);
                keep.max(tint * (1.0 - 0.7 * veil) * smoothstep(0.05, 0.35, strong))
            } else {
                keep
            };
            let dye: Px = c.map(|v| (v / most).powf(1.25).max(0.03));
            // A wash of their side's colour over the figures.
            let worn = if folk.is_some() {
                0.16 * smoothstep(0.35, 0.8, stands) * (1.0 - 0.6 * veil)
            } else {
                0.0
            };
            // Brown-black ink, a little blue where it is thin and far.
            let body = [mix(0.10, 0.12, veil), 0.095, mix(0.09, 0.12, veil)];
            let edge = rim(fx, fy, w as f32, h as f32, how.ragged, seed);
            for i in 0..3 {
                let inked = mix(1.0, body[i], ink.clamp(0.0, 0.97));
                let dyed = mix(1.0, dye[i], (keep * 1.5).min(0.92));
                let sided = mix(1.0, side[i].max(0.06), worn);
                out[i] = mix(1.0, inked * dyed * sided, edge);
            }
        }
    });
    Painted {
        width: w,
        height: h,
        glaze,
    }
}

/// How much of the painting there is at a place: all of it inside, and
/// fraying to nothing at the edges as a broad brush leaves them.
fn rim(x: f32, y: f32, w: f32, h: f32, ragged: f32, seed: u32) -> f32 {
    if ragged <= 0.0 {
        return 1.0;
    }
    let side = x.min(w - x);
    let foot = y.min(h - y);
    // The brush went across: long streaks at the sides, waves above and below.
    let streaks = fbm(x * 0.012, y * 0.16, 3, seed ^ 61);
    let waves = fbm(x * 0.013, y * 0.03, 4, seed ^ 71);
    let a = side - ragged * (0.1 + 2.4 * (streaks - 0.18).max(0.0));
    let b = foot - ragged * (0.1 + 2.1 * (waves - 0.15).max(0.0));
    let fine = (noise(x * 0.35, y * 0.35, seed ^ 81) - 0.5) * 8.0;
    smoothstep(-2.0, 16.0, a.min(b) + fine)
}

impl Canvas {
    /// Lay a painting on the paper with its top left corner at `x`, `y`.
    pub fn lay(&mut self, painting: &Painted, x: i32, y: i32) {
        let (w, h) = (painting.width as i32, painting.height as i32);
        self.glaze(Area::new(x, y, w, h), |px, py| {
            let k = (py - y) as usize * painting.width + (px - x) as usize;
            (1.0, painting.glaze[k])
        });
    }
}
