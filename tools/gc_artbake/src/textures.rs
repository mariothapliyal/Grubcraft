//! Material textures: the painted maps a model's UV atlas points into,
//! shrunk to the size its config asks for ([`TEXTURE_SIZE`] unless it says), packed into the three layers the soldier
//! shader reads (see [`gc_assets::model::MaterialLayer`]), each with its mip
//! chain, and BC7-compressed (a quarter of the bytes of RGBA8). A plant may add
//! albedo layers for the seasons, and a Choir model one for its glass
//! ([`gc_assets::material`]).

use std::path::Path;

use gc_assets::detail::mips_of;
use gc_assets::material::{CUTOFF, CUTOUT, GLASS, HALF_GLOW, MaterialRecord, SHADED, Season};
use gc_assets::model::{BLOCK_SIDE, Block, MaterialLayer, TEXTURE_SIZE};
use glam::Vec3;
use serde::Deserialize;

pub(crate) use gc_assets::material::LARGEST_SIDE;

use crate::Image;

/// PNGs painted on the model's UV atlas, as `shared:` or `repo:` paths.
/// Every map must be square, `side` or a power of two larger.
#[derive(Debug, Deserialize)]
pub struct TextureConfig {
    /// Base colour (sRGB).
    pub albedo: String,
    /// White where the team colour replaces the base colour.
    #[serde(default)]
    pub team: Option<String>,
    /// Tangent-space normals, OpenGL convention (green up).
    #[serde(default)]
    pub normal: Option<String>,
    /// Red: ambient occlusion, green: roughness, blue: metalness.
    #[serde(default)]
    pub orm: Option<String>,
    /// Emitted light (sRGB).
    #[serde(default)]
    pub emissive: Option<String>,
    /// Glass (linear). Red: clearness, green: thickness, blue: brightness
    /// within.
    #[serde(default)]
    pub glass: Option<String>,
    /// Texels on a side of each layer in the pack: 512, 1024, 2048 or 4096.
    /// A material takes 1.0, 4.2, 16.8 or 67 MB of the graphics card's memory
    /// (`budget.rs`). Left out, a model with `made_lods` has the side
    /// `assets-src/map-sizes.ron` gives it (`sizes.rs`), any other 512.
    #[serde(default)]
    pub side: u32,
    /// The layer of emitted light and metalness has half that side, where
    /// `side` is over 512 ([`HALF_GLOW`]). `assets-src/map-sizes.ron` says so
    /// for the models it gives their side.
    #[serde(default)]
    pub half_glow: bool,
    /// Leaves cut out of the albedo's alpha, drawn from both sides
    /// ([`CUTOUT`]). There is no team colour then.
    #[serde(default)]
    pub cutout: bool,
    /// The glTF's `COLOR_0` is baked shade and sway ([`SHADED`]).
    #[serde(default)]
    pub shaded: bool,
    /// The [`Season`]s it also has an albedo map for, named as there
    /// (`["Autumn", "Snow"]`), each beside `albedo` with `_autumn` and so on
    /// after its name.
    #[serde(default)]
    pub seasons: Vec<String>,
}

/// What `season`'s albedo map adds to the summer one's name.
pub(crate) fn season_suffix(season: Season) -> String {
    format!("_{season:?}").to_lowercase()
}

/// `side`, if a map in a pack may be that many texels a side.
pub(crate) fn check_side(side: u32) -> Result<u32, String> {
    let sizes = TEXTURE_SIZE..=LARGEST_SIDE;
    if side.is_power_of_two() && sizes.contains(&side) {
        return Ok(side);
    }
    Err(format!(
        "side {side}: maps are 512, 1024, 2048 or 4096 texels a side"
    ))
}

impl TextureConfig {
    /// Its seasons in the order the pack holds them.
    fn seasons(&self) -> Result<Vec<Season>, String> {
        let mut seasons = (self.seasons.iter())
            .map(|s| crate::named(&Season::ALL, s, "season"))
            .collect::<Result<Vec<_>, _>>()?;
        seasons.sort_by_key(|s| *s as u8);
        seasons.dedup();
        Ok(seasons)
    }

    /// `season`'s albedo map.
    fn season_map(&self, season: Season) -> String {
        let stem = self.albedo.strip_suffix(".png").unwrap_or(&self.albedo);
        format!("{stem}{}.png", season_suffix(season))
    }

    /// Whether its glow layer is halved: a pack holds none under 512 a side.
    pub fn halves_glow(&self) -> bool {
        self.half_glow && self.side > TEXTURE_SIZE
    }

    /// Every map it names.
    pub fn sources(&self) -> Result<Vec<String>, String> {
        let named = [
            &self.team,
            &self.normal,
            &self.orm,
            &self.emissive,
            &self.glass,
        ];
        let named = named.into_iter().flatten().cloned();
        let seasons = self.seasons()?;
        Ok(std::iter::once(self.albedo.clone())
            .chain(named)
            .chain(seasons.into_iter().map(|s| self.season_map(s)))
            .collect())
    }

    /// What the pack says of the material, but for where it lies.
    pub fn record(&self) -> Result<MaterialRecord, String> {
        let side = match self.side {
            0 => TEXTURE_SIZE,
            side => check_side(side)?,
        };
        if self.cutout && self.team.is_some() {
            return Err("a cutout has no room for a team map (both are the albedo's alpha)".into());
        }
        let flag = |on: bool, bit: u16| if on { bit } else { 0 };
        Ok(MaterialRecord {
            first_block: 0,
            side,
            seasons: self.seasons()?.iter().map(|s| s.bit()).sum(),
            flags: flag(self.cutout, CUTOUT)
                | flag(self.shaded, SHADED)
                | flag(self.glass.is_some(), GLASS)
                | flag(self.halves_glow(), HALF_GLOW),
        })
    }
}

/// Roughness of a material without an `orm` map.
const DEFAULT_ROUGHNESS: f32 = 0.7;

pub(crate) type Px = [f32; 4];

/// How a map's channels are stored and filtered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Encoding {
    /// Red, green and blue in sRGB; alpha linear.
    Srgb,
    /// The same, alpha being how much of a texel is leaf: colours are
    /// averaged by it, so what is painted in the holes never shows, and every
    /// mip keeps one share of texels over [`CUTOFF`], so leaves do
    /// not thin away with distance.
    Leaf {
        /// That share, in the map as it was painted.
        cover: f32,
    },
    Linear,
    /// Red and green are a tangent-space normal's x and y, averaged as a
    /// vector; blue and alpha linear.
    Normal,
}

/// A square image in linear values (sRGB channels already decoded).
pub(crate) struct Layer {
    pub(crate) side: usize,
    pub(crate) px: Vec<Px>,
}

impl Layer {
    fn filled(px: Px, side: usize) -> Layer {
        Layer {
            side,
            px: vec![px; side * side],
        }
    }

    /// Half the size, averaging 2 × 2 blocks (values are linear already).
    fn half(&self, enc: Encoding) -> Layer {
        let side = (self.side / 2).max(1);
        let leaf = matches!(enc, Encoding::Leaf { .. });
        let mut px = Vec::with_capacity(side * side);
        for y in 0..side {
            for x in 0..side {
                let mut sum = [0.0; 4];
                let mut n = Vec3::ZERO;
                let mut plain = Vec3::ZERO;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (x * 2 + dx).min(self.side - 1);
                    let sy = (y * 2 + dy).min(self.side - 1);
                    let p = self.px[sy * self.side + sx];
                    let share = if leaf { p[3] } else { 1.0 };
                    for c in 0..3 {
                        sum[c] += p[c] * share * 0.25;
                    }
                    plain += Vec3::new(p[0], p[1], p[2]) * 0.25;
                    sum[3] += p[3] * 0.25;
                    if enc == Encoding::Normal {
                        n += decode_normal(p);
                    }
                }
                if enc == Encoding::Normal {
                    let n = n.normalize_or(Vec3::Z);
                    sum[0] = n.x * 0.5 + 0.5;
                    sum[1] = n.y * 0.5 + 0.5;
                }
                if leaf {
                    let alpha = sum[3];
                    let colour = Vec3::new(sum[0], sum[1], sum[2]) / alpha.max(1e-6);
                    let c = if alpha > 0.0 { colour } else { plain };
                    sum = [c.x, c.y, c.z, alpha];
                }
                px.push(sum);
            }
        }
        Layer { side, px }
    }

    /// What to multiply its alphas by for `share` of it to be leaf: 1 if it
    /// is so already, and otherwise as near to it as will do, so solid
    /// leaves stay solid.
    fn cover_scale(&self, share: f32) -> f32 {
        let mut alphas: Vec<f32> = self.px.iter().map(|p| p[3]).collect();
        alphas.sort_by(|a, b| b.total_cmp(a));
        let want = (share * alphas.len() as f32).round() as usize;
        // The last texel that must be leaf, and the first that must not (one
        // as solid as the last is let in: too much leaf, not none).
        let Some(last) = want.checked_sub(1).map(|k| alphas[k]) else {
            return 1.0;
        };
        if last <= 0.0 {
            return 1.0;
        }
        let next = alphas[want..].iter().find(|&&a| a < last).copied();
        // A hair to spare on both sides, for rounding to a byte.
        let least = (CUTOFF + HAIR) / last;
        let most = next.map_or(f32::MAX, |a| (CUTOFF - HAIR) / a.max(1e-6));
        1.0f32.min(most).max(least)
    }
}

const HAIR: f32 = 1.0 / 255.0;

fn decode_normal(p: Px) -> Vec3 {
    let x = p[0] * 2.0 - 1.0;
    let y = p[1] * 2.0 - 1.0;
    Vec3::new(x, y, (1.0 - x * x - y * y).max(0.0).sqrt())
}

pub(crate) fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Read a PNG.
pub fn load_png(path: &Path) -> Result<Image, String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    crate::decode_png(&data).map_err(|e| format!("{}: {e}", path.display()))
}

/// An image's texels in linear values, sRGB channels decoded when `enc` says so.
pub(crate) fn pixels(img: &Image, enc: Encoding) -> Vec<Px> {
    let srgb = matches!(enc, Encoding::Srgb | Encoding::Leaf { .. });
    let decoded: [f32; 256] = core::array::from_fn(|c| {
        let c = c as f32 / 255.0;
        if srgb { srgb_to_linear(c) } else { c }
    });
    img.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| {
            let [r, g, b] = [c[0], c[1], c[2]].map(|c| decoded[usize::from(c)]);
            [r, g, b, f32::from(c[3]) / 255.0]
        })
        .collect()
}

/// The share of a map's texels that are leaf.
fn leaf_share(img: &Image) -> f32 {
    let texels = img.rgba.as_chunks::<4>().0;
    let leaf = |t: &&[u8; 4]| f32::from(t[3]) >= CUTOFF * 255.0;
    texels.iter().filter(leaf).count() as f32 / texels.len() as f32
}

/// Shrink a map to `target` texels a side, decoding sRGB channels to linear.
fn shrink(img: &Image, path: &Path, enc: Encoding, target: usize) -> Result<Layer, String> {
    let side = img.width as usize;
    if img.width != img.height || side < target || !side.is_power_of_two() {
        return Err(format!(
            "{}: {} × {} texels; maps must be square, {target} or a power of two larger",
            path.display(),
            img.width,
            img.height
        ));
    }
    let mut layer = Layer {
        side,
        px: pixels(img, enc),
    };
    while layer.side > target {
        layer = layer.half(enc);
    }
    Ok(layer)
}

/// A map read from `path` and shrunk to [`TEXTURE_SIZE`], in linear values.
pub(crate) fn load_layer(path: &Path, enc: Encoding) -> Result<Layer, String> {
    shrink(&load_png(path)?, path, enc, TEXTURE_SIZE as usize)
}

/// One material: what the pack says of it, and the BC7 blocks of its layers,
/// each with its mips, back to back.
pub fn bake(
    cfg: &TextureConfig,
    resolve: impl Fn(&str) -> Result<std::path::PathBuf, String>,
) -> Result<(MaterialRecord, Vec<Block>), String> {
    let record = cfg.record()?;
    let mut blocks = Vec::with_capacity(record.blocks());
    layers(cfg, resolve, |level, enc| {
        blocks.extend(compress(&whole_chain(level, enc)));
    })?;
    Ok((record, blocks))
}

/// BC7-compress mips from [`mip_chain`], back to back.
pub(crate) fn compress(levels: &[(u32, Vec<u8>)]) -> Vec<Block> {
    let settings = intel_tex_2::bc7::alpha_slow_settings();
    let mut out = Vec::new();
    for (side, rgba) in levels {
        // Blocks do not depend on each other: a level of one colour is one
        // of them over and over, and a big one is cut into bands of whole
        // rows of them, one to a thread.
        let texels = rgba.as_chunks::<4>().0;
        if *side > BLOCK_SIDE && texels.iter().all(|t| *t == texels[0]) {
            let one = compress(&[(BLOCK_SIDE, rgba[..64].to_vec())])[0];
            out.extend(std::iter::repeat_n(
                one,
                (side / BLOCK_SIDE).pow(2) as usize,
            ));
            continue;
        }
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let bands = if *side >= TEXTURE_SIZE { threads } else { 1 };
        let rows = (side / BLOCK_SIDE).div_ceil(bands as u32) as usize * BLOCK_SIDE as usize;
        let band = |rgba: &[u8]| {
            let surface = intel_tex_2::RgbaSurface {
                data: rgba,
                width: *side,
                height: (rgba.len() / (*side as usize * 4)) as u32,
                stride: side * 4,
            };
            intel_tex_2::bc7::compress_blocks(&settings, &surface)
        };
        let bands: Vec<Vec<u8>> = std::thread::scope(|s| {
            let work: Vec<_> = (rgba.chunks(rows * *side as usize * 4))
                .map(|part| s.spawn(move || band(part)))
                .collect();
            (work.into_iter())
                .map(|w| w.join().expect("compressing"))
                .collect()
        });
        for blocks in bands {
            out.extend(blocks.as_chunks::<16>().0);
        }
    }
    out
}

/// A layer and every mip of it down to one block.
fn whole_chain(level: Layer, enc: Encoding) -> Vec<(u32, Vec<u8>)> {
    let mips = mips_of(level.side as u32);
    mip_chain(level, enc, mips)
}

/// A layer and its `mips` levels (each half the one before, the first being
/// `level` itself) as their side and RGBA8 texels.
pub(crate) fn mip_chain(mut level: Layer, enc: Encoding, mips: u32) -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    for mip in 0..mips {
        if mip > 0 {
            level = level.half(enc);
        }
        debug_assert!(level.side >= BLOCK_SIDE as usize);
        let swell = match enc {
            Encoding::Leaf { cover } => level.cover_scale(cover),
            _ => 1.0,
        };
        out.push((
            level.side as u32,
            level
                .px
                .iter()
                .flat_map(|p| {
                    let byte = |c: usize| {
                        let v = if c == 3 {
                            p[c] * swell
                        } else if matches!(enc, Encoding::Srgb | Encoding::Leaf { .. }) {
                            linear_to_srgb(p[c])
                        } else {
                            p[c]
                        };
                        (v.clamp(0.0, 1.0) * 255.0).round() as u8
                    };
                    [byte(0), byte(1), byte(2), byte(3)]
                })
                .collect(),
        ));
    }
    out
}

/// Give `out` each layer of the material at the side it has in the pack, in the pack's order
/// ([`gc_assets::material`]). One at a time: a 4K layer is 256 MB here.
fn layers(
    cfg: &TextureConfig,
    resolve: impl Fn(&str) -> Result<std::path::PathBuf, String>,
    mut out: impl FnMut(Layer, Encoding),
) -> Result<(), String> {
    let record = cfg.record()?;
    let side = record.side as usize;
    let load = |src: &str, enc: Encoding| -> Result<Layer, String> {
        let path = resolve(src)?;
        shrink(&load_png(&path)?, &path, enc, side)
    };
    let map = |src: &Option<String>, enc: Encoding, without: Px| match src {
        Some(src) => load(src, enc),
        None => Ok(Layer::filled(without, side)),
    };
    let albedo = |src: &str| -> Result<(Layer, Encoding), String> {
        let path = resolve(src)?;
        let img = load_png(&path)?;
        let enc = if cfg.cutout {
            Encoding::Leaf {
                cover: leaf_share(&img),
            }
        } else {
            Encoding::Srgb
        };
        Ok((shrink(&img, &path, enc, side)?, enc))
    };

    // Albedo, with the team mask or the leaves' shape.
    let (mut summer, enc) = albedo(&cfg.albedo)?;
    if !cfg.cutout {
        let team = map(&cfg.team, Encoding::Linear, [0.0; 4])?;
        for (a, t) in summer.px.iter_mut().zip(&team.px) {
            a[3] = t[0];
        }
    }
    out(summer, enc);

    // Normal, occlusion, roughness.
    let mut orm = map(
        &cfg.orm,
        Encoding::Linear,
        [1.0, DEFAULT_ROUGHNESS, 0.0, 1.0],
    )?;
    let mut normal = map(&cfg.normal, Encoding::Normal, [0.5, 0.5, 1.0, 1.0])?;
    for (n, o) in normal.px.iter_mut().zip(&orm.px) {
        [n[2], n[3]] = [o[0], o[1]];
    }
    out(normal, Encoding::Normal);

    // Emitted light and metalness.
    let emissive = map(&cfg.emissive, Encoding::Srgb, [0.0; 4])?;
    for (o, e) in orm.px.iter_mut().zip(&emissive.px) {
        *o = [e[0], e[1], e[2], o[2]];
    }
    drop(emissive);
    let glow = MaterialLayer::EmissiveMetal as usize;
    if (record.layer_side(glow) as usize) < side {
        orm = orm.half(Encoding::Srgb);
    }
    out(orm, Encoding::Srgb);

    for season in cfg.seasons()? {
        let (mut look, enc) = albedo(&cfg.season_map(season))?;
        if !cfg.cutout {
            // The team mask is the summer layer's.
            look.px.iter_mut().for_each(|p| p[3] = 0.0);
        }
        out(look, enc);
    }
    if cfg.glass.is_some() {
        let mut glass = map(&cfg.glass, Encoding::Linear, [0.0; 4])?;
        glass.px.iter_mut().for_each(|p| p[3] = 1.0);
        out(glass, Encoding::Linear);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_assets::detail::blocks_per_layer;
    use gc_assets::model::{BLOCKS_PER_MATERIAL, TEXTURE_MIPS};

    fn write_png(path: &Path, side: u32, texel: impl Fn(u32, u32) -> [u8; 4]) {
        let file = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(file, side, side);
        enc.set_color(png::ColorType::Rgba);
        let data: Vec<u8> = (0..side * side)
            .flat_map(|i| texel(i % side, i / side))
            .collect();
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&data).unwrap();
        w.finish().unwrap();
    }

    fn config(ron: &str) -> TextureConfig {
        ron::from_str(ron).unwrap()
    }

    /// `cfg`'s layers with their mips, its maps being in `dir`.
    fn chains(cfg: &TextureConfig, dir: &Path) -> Vec<Vec<(u32, Vec<u8>)>> {
        let mut out = Vec::new();
        let resolve = |s: &str| Ok(dir.join(s));
        layers(cfg, resolve, |l, enc| out.push(whole_chain(l, enc))).unwrap();
        out
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("gc_artbake_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn halving_keeps_normals_unit_and_averages_colour() {
        let side = 4;
        let tilt = 0.5 + 0.5 * 0.6;
        let layer = Layer {
            side,
            px: (0..side * side)
                .map(|i| {
                    if i % 2 == 0 {
                        [tilt, 0.5, 1.0, 0.0]
                    } else {
                        [0.5, 0.5, 1.0, 1.0]
                    }
                })
                .collect(),
        };
        let h = layer.half(Encoding::Normal);
        assert_eq!(h.side, 2);
        let n = decode_normal(h.px[0]);
        assert!((n.length() - 1.0).abs() < 1e-4);
        assert!(n.x > 0.0 && n.x < 0.6);
        assert!((h.px[0][3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn srgb_round_trips() {
        for v in [0.0, 0.002, 0.2, 0.5, 1.0] {
            assert!((linear_to_srgb(srgb_to_linear(v)) - v).abs() < 1e-5);
        }
    }

    #[test]
    fn a_material_is_three_layers_with_mips() {
        let dir = folder("tex");
        write_png(&dir.join("albedo.png"), TEXTURE_SIZE * 2, |_, _| {
            [200, 200, 200, 255]
        });
        let cfg = config("(albedo: \"albedo.png\")");
        let layers = chains(&cfg, &dir);
        let (record, blocks) = bake(&cfg, |s| Ok(dir.join(s))).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(record.is_plain());
        assert_eq!(blocks.len(), BLOCKS_PER_MATERIAL);
        let mips = TEXTURE_MIPS as usize;
        assert_eq!(layers.len(), 3);
        assert!(layers.iter().all(|l| l.len() == mips));
        assert_eq!(layers[0][0].0, TEXTURE_SIZE);
        assert_eq!(layers[0][mips - 1].0, BLOCK_SIDE);
        // Albedo survives shrinking; no team; a flat normal; default roughness.
        assert_eq!(layers[0][0].1[..4], [200, 200, 200, 0]);
        let b = &layers[1][0].1;
        assert_eq!((b[0], b[1], b[2]), (128, 128, 255));
        assert_eq!(b[3], (DEFAULT_ROUGHNESS * 255.0).round() as u8);
        assert_eq!(layers[2][0].1[..4], [0, 0, 0, 0]);
    }

    #[test]
    fn a_plant_has_a_layer_per_season_and_a_bigger_side() {
        let dir = folder("plant");
        for (map, red) in [
            ("albedo", 10),
            ("albedo_autumn", 90),
            ("albedo_snow", 250),
            ("glass", 60),
        ] {
            let path = dir.join(format!("{map}.png"));
            write_png(&path, 1024, |_, _| [red, 0, 0, 255]);
        }
        // Listed in any order, held in the pack's.
        let cfg = config(
            "(albedo: \"albedo.png\", side: 1024, cutout: true, shaded: true,
              glass: Some(\"glass.png\"), seasons: [\"Snow\", \"Autumn\"])",
        );
        let layers = chains(&cfg, &dir);
        let (record, blocks) = bake(&cfg, |s| Ok(dir.join(s))).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(record.flags, CUTOUT | SHADED | GLASS);
        assert_eq!(record.season(Season::Snow), Some(4));
        assert_eq!(record.glass(), Some(5));
        assert_eq!(blocks.len(), 6 * blocks_per_layer(1024));
        let reds: Vec<u8> = layers.iter().map(|l| l[0].1[0]).collect();
        assert_eq!([reds[0], reds[3], reds[4], reds[5]], [10, 90, 250, 60]);
        assert_eq!(
            cfg.sources().unwrap(),
            [
                "albedo.png",
                "glass.png",
                "albedo_autumn.png",
                "albedo_snow.png"
            ]
        );
    }

    #[test]
    fn a_halved_glow_layer_is_the_whole_ones_second_mip() {
        let dir = folder("glow");
        for map in ["albedo", "emissive", "orm"] {
            write_png(&dir.join(format!("{map}.png")), 1024, |x, y| {
                [(x / 4) as u8, (y / 4) as u8, (x ^ y) as u8, 255]
            });
        }
        let made = |more: &str| {
            let cfg = config(&format!(
                r#"(albedo: "albedo.png", emissive: Some("emissive.png"), orm: Some("orm.png"){more})"#
            ));
            bake(&cfg, |s| Ok(dir.join(s))).unwrap()
        };
        let (whole, all) = made(", side: 1024");
        let (half, fewer) = made(", side: 1024, half_glow: true");
        let small = made(", half_glow: true").0;
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((whole.flags, half.flags, small.flags), (0, HALF_GLOW, 0));
        assert_eq!(fewer.len(), half.blocks());
        assert_eq!(fewer[..half.layer(2).start], all[..whole.layer(2).start]);
        let first_mip = (1024 / BLOCK_SIDE as usize).pow(2);
        assert_eq!(fewer[half.layer(2)], all[whole.layer(2)][first_mip..]);
    }

    #[test]
    fn leaves_keep_their_cover_and_colour_in_every_mip() {
        let dir = folder("leaves");
        let path = dir.join("albedo.png");
        // Thin green needles, with white in the holes; and a solid half.
        let needles = |x: u32, y: u32| (x * 7 + y * 3 + (x / 5) * (y / 9)).is_multiple_of(8);
        for (name, solid) in [("needles", false), ("half solid", true)] {
            write_png(&path, 1024, |x, y| {
                if if solid { x < 512 } else { needles(x, y) } {
                    [0, 128, 0, 255]
                } else {
                    [255, 255, 255, 0]
                }
            });
            let share = if solid { 0.5 } else { 0.125 };
            // Shrunk to 512 first, which must not lose any either.
            let cfg = config("(albedo: \"albedo.png\", cutout: true)");
            for (side, rgba) in chains(&cfg, &dir).swap_remove(0) {
                let texels = rgba.as_chunks::<4>().0;
                let cut = (CUTOFF * 255.0) as u8;
                let leaves: Vec<_> = texels.iter().filter(|t| t[3] > cut).collect();
                assert!(leaves.iter().all(|t| t[0] == 0), "white shows at {side}");
                let now = leaves.len() as f32 / texels.len() as f32;
                assert!(now > share * 0.9, "{name}: {now} of the {side} mip is leaf");
                if solid {
                    assert!(now < 0.51, "{now} of the {side} mip is leaf");
                    assert_eq!(texels[0][3], 255, "a solid leaf is worn thin at {side}");
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_colour_compresses_as_every_block_of_it_would() {
        let side = 32u32;
        let flat = [90u8, 140, 20, 77].repeat((side * side) as usize);
        let mut spotted = flat.clone();
        spotted[0] = 91;
        let (flat, spotted) = (compress(&[(side, flat)]), compress(&[(side, spotted)]));
        assert_eq!(flat.len(), spotted.len());
        assert_eq!(flat[1..], spotted[1..]);
    }

    #[test]
    fn a_material_the_pack_cannot_hold_is_refused() {
        let bad = |ron: &str| config(ron).record().unwrap_err();
        assert!(bad("(albedo: \"a.png\", side: 768)").contains("side 768"));
        assert!(bad("(albedo: \"a.png\", side: 8192)").contains("side 8192"));
        assert!(bad("(albedo: \"a.png\", seasons: [\"Summer\"])").contains("Summer"));
        let both = "(albedo: \"a.png\", cutout: true, team: Some(\"t.png\"))";
        assert!(bad(both).contains("team"));
    }
}
