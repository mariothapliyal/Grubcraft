//! A look demo: one battlefield drawn live by a small renderer of its own.
//! Nothing here comes from the game's art, materials or look settings.
mod land;
mod window;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec4, vec2, vec3};
use land::{Land, fbm, hash, ss};
use rayon::prelude::*;
use std::time::Instant;
use wgpu::util::DeviceExt;

/// Big blocks straight from the system, so that freeing one gives it back at once: macOS otherwise
/// keeps half a gigabyte of loading scraps.
struct Direct;
unsafe extern "C" {
    fn mmap(at: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(at: *mut u8, len: usize) -> i32;
}
const BIG: usize = 1 << 20;
// SAFETY: a size alone decides who owns a block, so each is freed by whoever made it; mapped memory
// is page aligned (no type here asks for more) and arrives zeroed.
unsafe impl std::alloc::GlobalAlloc for Direct {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        if l.size() < BIG { return unsafe { std::alloc::System.alloc(l) } }
        // Read and write; private and anonymous.
        let p = unsafe { mmap(std::ptr::null_mut(), l.size(), 3, 0x1002, -1, 0) };
        if p as isize == -1 { std::ptr::null_mut() } else { p }
    }
    unsafe fn alloc_zeroed(&self, l: std::alloc::Layout) -> *mut u8 {
        if l.size() < BIG { unsafe { std::alloc::System.alloc_zeroed(l) } } else { unsafe { self.alloc(l) } }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        if l.size() < BIG { unsafe { std::alloc::System.dealloc(p, l) } } else { unsafe { munmap(p, l.size()) }; }
    }
}
#[global_allocator]
static DIRECT: Direct = Direct;

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Shadow maps: a 16-bit step is under a third of the offset their lookups use.
const SHADOW: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;
const OUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const LODS: usize = 5;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    vp: Mat4,
    ivp: Mat4,
    sh: [Mat4; 3],
    eye: Vec4,
    sun: Vec4,
    sunc: Vec4,
    res: Vec4,
    sph: [Vec4; 9],
    csz: Vec4,
    misc: Vec4,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    p: [f32; 3],
    n: [f32; 3],
    u: [f32; 2],
    a: f32,
    l: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Inst {
    p: Vec3,
    s: f32,
    yaw: f32,
    seed: f32,
    kind: u32,
    up: Vec2,
    /// First bone matrix of the clip, then its frames and (from bit 16) bones; no frames, no movement.
    anim: [u32; 2],
    /// The clip being left (first matrix, frames from bit 24) and how much of it still shows.
    from: [u32; 2],
}
#[derive(serde::Deserialize)]
struct ModelJ {
    name: String,
    kind: String,
    solid: Vec<[u32; 2]>,
    cards: Vec<[u32; 2]>,
    size: [f32; 3],
}
#[derive(serde::Deserialize)]
struct LayerJ {
    alpha: bool,
}
#[derive(serde::Deserialize)]
struct PackJ {
    models: Vec<ModelJ>,
    layers: Vec<LayerJ>,
}
struct Model {
    name: String,
    tree: bool,
    made: bool,
    plant: bool,
    size: Vec3,
    lods: [Vec<[u32; 2]>; LODS],
    /// Standing, marching (two ways) and weapon at the ready, as an instance's `anim`.
    clips: Option<[[u32; 2]; 4]>,
}
/// Which of the two marches a man has: same stride, so either goes with any block.
fn step(seed: f32) -> usize {
    1 + 2 * usize::from((seed * 61.7).fract() < 0.5)
}
#[derive(serde::Deserialize)]
struct MadeJ {
    name: String,
    lods: Vec<Vec<[u32; 2]>>,
    size: [f32; 3],
    #[serde(default)]
    clips: std::collections::HashMap<String, [u32; 2]>,
    #[serde(default)]
    bones: u32,
}
#[derive(serde::Deserialize)]
struct MadePackJ {
    models: Vec<MadeJ>,
    layers: Vec<String>,
}
struct Placed {
    m: u16,
    i: Inst,
    /// Metres a second, for men and banners on the march.
    go: Vec2,
}

/// Reversed depth throughout: 1 at the near plane, 0 far away.
fn persp(fov: f32, asp: f32, near: f32) -> Mat4 {
    let f = 1.0 / (fov * 0.5).tan();
    Mat4::from_cols(Vec4::new(f / asp, 0., 0., 0.), Vec4::new(0., f, 0., 0.), Vec4::new(0., 0., 0., -1.), Vec4::new(0., 0., near, 0.))
}
fn ortho(r: f32, near: f32, far: f32) -> Mat4 {
    let k = 1.0 / (far - near);
    Mat4::from_cols(Vec4::new(1. / r, 0., 0., 0.), Vec4::new(0., 1. / r, 0., 0.), Vec4::new(0., 0., k, 0.), Vec4::new(0., 0., far * k, 1.))
}
fn look_to(eye: Vec3, dir: Vec3, up: Vec3) -> Mat4 {
    let f = dir.normalize();
    let s = f.cross(up).normalize();
    let u = s.cross(f);
    Mat4::from_cols(Vec4::new(s.x, u.x, -f.x, 0.), Vec4::new(s.y, u.y, -f.y, 0.), Vec4::new(s.z, u.z, -f.z, 0.), Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.))
}
fn arg(name: &str) -> Option<String> {
    let mut a = std::env::args();
    a.find(|x| x == name)?;
    a.next()
}
fn nums(name: &str, d: &[f32]) -> Vec<f32> {
    arg(name).map_or(d.to_vec(), |s| s.split(',').map(|x| x.parse().expect("number")).collect())
}

fn mips(w: usize, base: Vec<u8>, cut: Option<f32>) -> Vec<Vec<u8>> {
    let cover = |v: &[u8], k: f32, c: f32| v.chunks_exact(4).filter(|p| f32::from(p[3]) * k > c * 255.0).count() as f32 / (v.len() / 4) as f32;
    let want = cut.map(|c| cover(&base, 1.0, c));
    let (mut out, mut n) = (vec![base], w);
    while n > 1 {
        let (s, m) = (out.last().unwrap(), n / 2);
        let mut d = vec![0u8; m * m * 4];
        for y in 0..m {
            for x in 0..m {
                for c in 0..4 {
                    let g = |i: usize, j: usize| u32::from(s[((y * 2 + j) * n + x * 2 + i) * 4 + c]);
                    d[(y * m + x) * 4 + c] = ((g(0, 0) + g(1, 0) + g(0, 1) + g(1, 1) + 2) / 4) as u8;
                }
            }
        }
        out.push(d);
        n = m;
    }
    if let (Some(c), Some(want)) = (cut, want) {
        for l in out.iter_mut().skip(1) {
            let (mut lo, mut hi) = (1.0, 6.0);
            for _ in 0..8 {
                let k = 0.5 * (lo + hi);
                if cover(l, k, c) < want { lo = k } else { hi = k }
            }
            l.chunks_exact_mut(4).for_each(|p| p[3] = (f32::from(p[3]) * hi).min(255.0) as u8);
        }
    }
    out
}
fn rgba(path: String, w: u32) -> Vec<u8> {
    let i = image::open(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    if i.width() == w { i.to_rgba8().into_raw() } else { i.resize_exact(w, w, image::imageops::FilterType::Triangle).to_rgba8().into_raw() }
}

/// Something slow to make, `size` bytes long, kept in out/bc until a source file changes.
fn kept(root: &str, name: &str, from: &[String], size: usize, make: impl FnOnce() -> Vec<u8>) -> Vec<u8> {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for f in from {
        let m = std::fs::metadata(f).unwrap_or_else(|e| panic!("{f}: {e}"));
        (f, m.len(), m.modified().unwrap()).hash(&mut h);
    }
    let file = format!("{root}/out/bc/{name}_{:016x}", h.finish());
    std::fs::read(&file).ok().filter(|d| d.len() == size).unwrap_or_else(|| {
        let all = make();
        std::fs::create_dir_all(format!("{root}/out/bc")).unwrap();
        std::fs::write(&file, &all).unwrap();
        all
    })
}
/// A picture's whole mip chain in BC7.
fn bc7(root: &str, name: &str, from: &[String], w: usize, make: impl FnOnce() -> Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let sizes = || std::iter::successors(Some(w), |n| (*n > 1).then_some(n / 2)).map(|n| n.div_ceil(4).pow(2) * 16);
    let all = kept(root, &format!("{name}_{w}.bc7"), from, sizes().sum(), || {
        let set = intel_tex_2::bc7::alpha_basic_settings();
        let mut all = Vec::new();
        for (l, m) in make().iter().enumerate() {
            let n = w >> l;
            // The last two levels are smaller than a block: repeat their pixels to fill one.
            let m4: Vec<u8> = if n >= 4 { Vec::new() } else { (0..16).flat_map(|i| { let k = (i / 4 % n * n + i % 4 % n) * 4; m[k..k + 4].to_vec() }).collect() };
            let (n, m) = if n >= 4 { (n as u32, &m[..]) } else { (4, &m4[..]) };
            all.extend(intel_tex_2::bc7::compress_blocks(&set, &intel_tex_2::RgbaSurface { width: n, height: n, stride: n * 4, data: m }));
        }
        all
    });
    let mut at = 0;
    sizes().map(|n| { at += n; all[at - n..at].to_vec() }).collect()
}

struct Gpu {
    d: wgpu::Device,
    q: wgpu::Queue,
}
impl Gpu {
    fn tex(&self, w: u32, h: u32, layers: u32, mips: u32, f: wgpu::TextureFormat, target: bool) -> wgpu::Texture {
        use wgpu::TextureUsages as U;
        self.d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: layers },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: f,
            usage: U::TEXTURE_BINDING | if target { U::RENDER_ATTACHMENT | if f == DEPTH || f == SHADOW { U::empty() } else { U::COPY_SRC } } else { U::COPY_DST },
            view_formats: &[],
        })
    }
    fn put(&self, t: &wgpu::Texture, mip: u32, layer: u32, bpp: u32, data: &[u8]) {
        let (w, h) = ((t.width() >> mip).max(1), (t.height() >> mip).max(1));
        self.q.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.q.submit([]);
    }
    /// Texture arrays filled a few layers at a time, so the copies made on the way stay small.
    fn arrays<const N: usize>(&self, w: u32, f: [wgpu::TextureFormat; N], layers: usize, make: impl Fn(usize) -> [Vec<Vec<u8>>; N] + Sync) -> [wgpu::TextureView; N] {
        let ts = f.map(|f| self.tex(w, w, layers as u32, w.ilog2() + 1, f, false));
        let all: Vec<usize> = (0..layers).collect();
        for part in all.chunks(4) {
            let made: Vec<_> = part.par_iter().map(|&l| (l, make(l))).collect();
            // One transfer for the whole batch: a small one per level leaves hundreds of MB behind in the driver.
            let (mut all, mut jobs) = (Vec::new(), Vec::new());
            for (l, sets) in &made {
                for (t, ms) in ts.iter().zip(sets) {
                    for (m, d) in ms.iter().enumerate() {
                        let n = (w >> m).max(4).next_multiple_of(4);
                        let row = (n * 4).next_multiple_of(256);
                        jobs.push((t, m as u32, *l as u32, n, row, all.len() as u64));
                        for line in d.chunks_exact(n as usize * 4) {
                            all.extend_from_slice(line);
                            all.resize(all.len() + (row - n * 4) as usize, 0);
                        }
                    }
                }
            }
            let b = self.d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &all, usage: wgpu::BufferUsages::COPY_SRC });
            let mut e = self.d.create_command_encoder(&Default::default());
            for (t, m, l, n, row, offset) in jobs {
                e.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(row), rows_per_image: Some(n / 4) } },
                    wgpu::TexelCopyTextureInfo { texture: t, mip_level: m, origin: wgpu::Origin3d { x: 0, y: 0, z: l }, aspect: wgpu::TextureAspect::All },
                    wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
                );
            }
            self.q.submit([e.finish()]);
            let _ = self.d.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(60)) });
        }
        ts.map(|t| t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() }))
    }
}
fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&Default::default())
}

struct Sky {
    tex: wgpu::TextureView,
    sun: Vec3,
    sun_e: Vec3,
    sph: [Vec4; 9],
    yaw: f32,
}
/// The scanned sky: its sun taken out as a lamp, the rest kept as ambient.
fn sky(g: &Gpu, root: &str, path: &str, azimuth: f32) -> Sky {
    let im = image::open(path).expect("sky").to_rgb32f();
    let (w, h) = (im.width() as usize, im.height() as usize);
    let px: Vec<Vec3> = im.pixels().map(|p| Vec3::from_array(p.0)).collect();
    let dir = |x: usize, y: usize| {
        let (a, t) = (((x as f32 + 0.5) / w as f32 - 0.5) * std::f32::consts::TAU, (y as f32 + 0.5) / h as f32 * std::f32::consts::PI);
        vec3(a.cos() * t.sin(), t.cos(), a.sin() * t.sin())
    };
    let sa = |y: usize| (std::f32::consts::TAU / w as f32) * (std::f32::consts::PI / h as f32) * ((y as f32 + 0.5) / h as f32 * std::f32::consts::PI).sin();
    let top = (0..w * h / 2).max_by(|&a, &b| px[a].element_sum().total_cmp(&px[b].element_sum())).unwrap();
    let c = dir(top % w, top / w);
    let (mut e, mut n) = (Vec3::ZERO, 0.0);
    let ring: Vec3 = {
        let (mut s, mut k) = (Vec3::ZERO, 0.0);
        for i in 0..w * h / 2 {
            let d = dir(i % w, i / w).dot(c);
            if d > 0.985 && d < 0.990 { s += px[i]; k += 1.0 }
        }
        s / k
    };
    let mut rest = px.clone();
    for i in 0..w * h / 2 {
        if dir(i % w, i / w).dot(c) > 0.9975 {
            let over = (px[i] - ring).max(Vec3::ZERO);
            e += over * sa(i / w);
            n += 1.0;
            rest[i] = px[i].min(ring);
        }
    }
    let yaw0 = c.z.atan2(c.x);
    let yaw = yaw0 - azimuth;
    let mut sph = [Vec3::ZERO; 9];
    let mean: Vec3 = (0..w * h / 2).map(|i| rest[i] * sa(i / w)).sum::<Vec3>() / std::f32::consts::TAU;
    for i in 0..w * h {
        let d0 = dir(i % w, i / w);
        let l = if d0.y > 0.0 { rest[i] } else { mean * vec3(0.16, 0.15, 0.08) };
        let (s, co) = (-yaw).sin_cos();
        let d = vec3(d0.x * co - d0.z * s, d0.y, d0.x * s + d0.z * co);
        let y = [0.282095, 0.488603 * d.y, 0.488603 * d.z, 0.488603 * d.x, 1.092548 * d.x * d.y, 1.092548 * d.y * d.z, 0.315392 * (3.0 * d.z * d.z - 1.0), 1.092548 * d.x * d.z, 0.546274 * (d.x * d.x - d.y * d.y)];
        for k in 0..9 {
            sph[k] += l * y[k] * sa(i / w);
        }
    }
    let levels = 8;
    let t = g.tex(w as u32, h as u32, 1, levels, wgpu::TextureFormat::Bc6hRgbUfloat, false);
    let (mut cur, mut cw, mut ch) = (px, w, h);
    for m in 0..levels {
        let d: Vec<half::f16> = cur.iter().flat_map(|p| [p.x, p.y, p.z, 1.0].map(|v| half::f16::from_f32(v.min(60000.0)))).collect();
        // Half floats to BC6H, an eighth of the size.
        let name = format!("{}_{m}.bc6h", std::path::Path::new(path).file_stem().unwrap().to_string_lossy());
        let b = kept(root, &name, &[path.to_string()], cw * ch, || {
            // In strips, on every core.
            let strip = cw * 4 * 64.min(ch);
            d.par_chunks(strip).map(|s| intel_tex_2::bc6h::compress_blocks(&intel_tex_2::bc6h::basic_settings(), &intel_tex_2::RgbaSurface { width: cw as u32, height: (s.len() / cw / 4) as u32, stride: cw as u32 * 8, data: bytemuck::cast_slice(s) })).collect::<Vec<_>>().concat()
        });
        // Rows of blocks: four pixels wide and high, 16 bytes each.
        g.q.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: m, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &b,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cw as u32 * 4), rows_per_image: Some(ch as u32 / 4) },
            wgpu::Extent3d { width: cw as u32, height: ch as u32, depth_or_array_layers: 1 },
        );
        if m == 0 { cur = rest.clone() }
        let (nw, nh) = (cw / 2, ch / 2);
        cur = (0..nw * nh).map(|i| { let (x, y) = (i % nw * 2, i / nw * 2); (cur[y * cw + x] + cur[y * cw + x + 1] + cur[(y + 1) * cw + x] + cur[(y + 1) * cw + x + 1]) * 0.25 }).collect();
        (cw, ch) = (nw, nh);
    }
    let el = nums("--sunel", &[31.0])[0].to_radians();
    let c = vec3(c.x, el.sin(), c.z);
    let sun = vec3(c.y.acos().sin() * azimuth.cos(), c.y, c.y.acos().sin() * azimuth.sin());
    println!("sky: sun {:.1} deg up, irradiance {e:.1?}, mean sky {mean:.2?}, {n} px", c.y.asin().to_degrees());
    Sky { tex: view(&t), sun, sun_e: e, sph: sph.map(|v| v.extend(0.0)), yaw }
}

#[allow(clippy::type_complexity)]
fn load_models(dir: &str) -> (Vec<Vertex>, Vec<[u32; 2]>, Vec<u32>, Vec<Model>, Vec<LayerJ>, Vec<String>) {
    let j: PackJ = serde_json::from_slice(&std::fs::read(format!("{dir}/m.json")).expect("run prep.py")).unwrap();
    let mut v: Vec<Vertex> = bytemuck::pod_collect_to_vec(&std::fs::read(format!("{dir}/v.bin")).unwrap());
    let mut ix: Vec<u32> = bytemuck::pod_collect_to_vec(&std::fs::read(format!("{dir}/i.bin")).unwrap());
    let mut models = Vec::new();
    for mut m in j.models {
        // The scan lists a fir's branches first; put its trunk there.
        if m.name.starts_with("fir") { m.solid.swap(0, 1) }
        let (tree, plant) = (m.kind == "tree", m.kind == "plant");
        let budget: [f32; LODS] = if tree { [60000., 14000., 5000., 1500., 300.] } else { [40000., 9000., 2500., 600., 150.] };
        let total: u32 = m.solid.iter().map(|s| s[1] / 3).sum();
        let mut lods: [Vec<[u32; 2]>; LODS] = Default::default();
        for (si, s) in m.solid.iter().enumerate() {
            // Each part on its own vertices, so the simplifier sees only them.
            let src = &ix[s[0] as usize..(s[0] + s[1]) as usize];
            let base = *src.iter().min().unwrap();
            let top = *src.iter().max().unwrap();
            let vs = &v[base as usize..=top as usize];
            // Weld by place first: texture seams would otherwise stop the
            // simplifier long before the budget and tear a trunk apart.
            let mut at = std::collections::HashMap::new();
            let raw: Vec<u32> = src.iter().map(|i| i - base).collect();
            let local: Vec<u32> = raw.iter().map(|&i| *at.entry(vs[i as usize].p.map(|c| (c * 2000.0).round() as i32)).or_insert(i)).collect();
            let ad = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(vs), size_of::<Vertex>(), 0).unwrap();
            let made: Vec<Vec<u32>> = budget
                .par_iter()
                .map(|b| {
                    let share = if tree && si == 0 { 0.5 * b / (local.len() / 3) as f32 } else { b / total as f32 };
                    if tree && si > 0 && *b == budget[0] { return raw.clone() }
                    let want = (local.len() as f32 * share.min(1.0)) as usize / 3 * 3;
                    if want + 3 >= local.len() { return raw.clone() }
                    let a = meshopt::simplify(&local, &ad, want, 1.0, meshopt::SimplifyOptions::None, None);
                    if a.len() as f32 > want as f32 * 1.5 { meshopt::simplify_sloppy(&local, &ad, want.max(12), 0.2, None) } else { a }
                })
                .collect();
            for (l, a) in made.iter().enumerate() {
                // Past the closest views the needles hide a fir's branches.
                if !a.is_empty() && !(tree && !m.name.starts_with("bush") && si > 0 && l > usize::from(!m.name.starts_with("fir"))) && !(tree && !m.name.starts_with("bush") && l == 4) {
                    lods[l].push([ix.len() as u32, a.len() as u32]);
                    ix.extend(a.iter().map(|i| i + base));
                }
            }
        }
        for l in 0..LODS {
            if let Some(c) = m.cards.get(l).or(m.cards.last()) { lods[l].push(*c) }
        }
        models.push(Model { name: m.name, tree, made: false, plant, size: Vec3::from(m.size), lods, clips: None });
    }
    // The new men and buildings come with their own detail levels.
    let x: MadePackJ = serde_json::from_slice(&std::fs::read(format!("{dir}/x.json")).expect("run ingest.py")).unwrap();
    let (nv, ni) = (v.len() as u32, ix.len() as u32);
    v.extend(bytemuck::pod_collect_to_vec::<u8, Vertex>(&std::fs::read(format!("{dir}/x_v.bin")).unwrap()));
    // Four bones and their weights for every vertex; all zero for what has none.
    let mut sk = vec![[0u32; 2]; nv as usize];
    sk.extend(bytemuck::pod_collect_to_vec::<u8, [u32; 2]>(&std::fs::read(format!("{dir}/x_s.bin")).unwrap()));
    ix.extend(bytemuck::pod_collect_to_vec::<u8, u32>(&std::fs::read(format!("{dir}/x_i.bin")).unwrap()).iter().map(|i| i + nv));
    for m in x.models {
        let mut lods = [0, 1, 2, 2, 2].map(|l: usize| m.lods[l].iter().map(|r| [r[0] + ni, r[1]]).collect::<Vec<_>>());
        if ["samurai", "yari", "nobori"].iter().any(|n| m.name.starts_with(n)) {
            // Two more levels for men a few dozen pixels tall, joined across texture seams.
            let near: Vec<u32> = lods[2].iter().flat_map(|r| ix[r[0] as usize..][..r[1] as usize].iter().copied()).collect();
            let (lo, hi) = (*near.iter().min().unwrap(), *near.iter().max().unwrap());
            let vs = v[lo as usize..=hi as usize].to_vec();
            // Leave out what armour hides, or simplifying pushes the pale cloth beneath out through it.
            let tri: Vec<[Vec3; 3]> = near.chunks_exact(3).map(|t| [0, 1, 2].map(|k| Vec3::from(vs[(t[k] - lo) as usize].p))).collect();
            let rays: Vec<Vec3> = (0..24).map(|k| { let y = 0.95 - 1.5 * (k as f32 + 0.5) / 24.0; let a = k as f32 * 2.39996; vec3(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt()) }).collect();
            let hit = |o: Vec3, d: Vec3, t: &[Vec3; 3]| {
                let (e, f) = (t[1] - t[0], t[2] - t[0]);
                let h = d.cross(f);
                let k = e.dot(h);
                if k.abs() < 1e-12 { return false }
                let w = o - t[0];
                let u = w.dot(h) / k;
                let q = w.cross(e);
                let z = d.dot(q) / k;
                u >= 0.0 && z >= 0.0 && u + z <= 1.0 && f.dot(q) / k > 0.004
            };
            let seen: Vec<bool> = tri.par_iter().enumerate().map(|(i, t)| {
                let c = (t[0] + t[1] + t[2]) / 3.0;
                rays.iter().filter(|&&d| !tri.iter().enumerate().any(|(j, u)| j != i && hit(c, d, u))).count() >= 4
            }).collect();
            let local: Vec<u32> = near.chunks_exact(3).zip(&seen).filter(|(_, s)| **s).flat_map(|(t, _)| [t[0] - lo, t[1] - lo, t[2] - lo]).collect();
            let ad = meshopt::VertexDataAdapter::new(bytemuck::cast_slice(&vs), size_of::<Vertex>(), 0).unwrap();
            let mid = |t: &[u32]| t.iter().map(|&i| Vec3::from(vs[i as usize].p)).sum::<Vec3>() / 3.0;
            let src: Vec<(Vec3, &[u32])> = local.chunks_exact(3).map(|t| (mid(t), t)).collect();
            for (l, want) in [(3, 1000 * 3), (4, 400 * 3)] {
                let a = meshopt::simplify_sloppy(&local, &ad, want, 1.0, None);
                assert!(a.len() > want / 4, "{} lost its shape", m.name);
                lods[l] = vec![[ix.len() as u32, a.len() as u32]];
                for t in a.chunks_exact(3) {
                    // One colour a triangle, from the outermost original surface there: corners no longer
                    // share a texture patch, and the nearest surface is often cloth hidden under armour.
                    let c = mid(t);
                    let q = t.iter().map(|&i| Vec3::from(vs[i as usize].p)).collect::<Vec<_>>();
                    let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero();
                    let score = |x: &(Vec3, &[u32])| {
                        let d = x.0 - c;
                        let out = d.dot(n);
                        let side = (d - n * out).length();
                        let sn = x.1.iter().map(|&i| Vec3::from(vs[i as usize].n)).sum::<Vec3>().normalize_or_zero();
                        side * 3.0 - out.clamp(-0.15, 0.15) + (out.abs() - 0.15).max(0.0) * 9.0 + if sn.dot(n) < 0.2 { 0.3 } else { 0.0 }
                    };
                    let near = src.iter().map(|x| (score(x), x.1)).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap().1;
                    let sn = near.iter().map(|&i| Vec3::from(vs[i as usize].n)).sum::<Vec3>().normalize_or_zero();
                    let uv = near.iter().map(|&i| glam::Vec2::from(vs[i as usize].u)).sum::<glam::Vec2>() / 3.0;
                    for &i in t { ix.push(v.len() as u32); sk.push(sk[(i + lo) as usize]); v.push(Vertex { u: uv.into(), l: vs[near[0] as usize].l, n: (sn + Vec3::from(vs[i as usize].n) * 0.5).normalize_or_zero().into(), ..vs[i as usize] }) }
                }
            }
            println!("  {} {} of {} seen, {:?}", m.name, local.len() / 3, tri.len(), lods.iter().map(|l| l.iter().map(|r| r[1] / 3).sum::<u32>()).collect::<Vec<_>>());
        }
        let clip = |n: &str| m.clips.get(n).map(|c| [c[0], c[1] | m.bones << 16]);
        let ready = clip("brace").or(clip("guard"));
        let clips = clip("idle").or(ready).map(|a| { let m = clip("march").unwrap_or(a); [a, m, ready.unwrap_or(a), clip("march2").unwrap_or(m)] });
        models.push(Model { name: m.name, tree: false, made: true, plant: false, size: Vec3::from(m.size), lods, clips });
    }
    // The scans' own full lists of triangles and points are never drawn: keep only what some level uses.
    let mut to = vec![u32::MAX; v.len()];
    let (mut nv, mut nsk, mut nix) = (Vec::new(), Vec::new(), Vec::new());
    let mut seen = std::collections::HashMap::new();
    for r in models.iter_mut().flat_map(|m| m.lods.iter_mut().flatten()) {
        r[0] = *seen.entry(*r).or_insert_with(|| {
            let at = nix.len() as u32;
            for &i in &ix[r[0] as usize..(r[0] + r[1]) as usize] {
                let t = &mut to[i as usize];
                if *t == u32::MAX {
                    *t = nv.len() as u32;
                    nv.push(v[i as usize]);
                    nsk.push(sk[i as usize]);
                }
                nix.push(*t);
            }
            at
        });
    }
    println!("{} of {} vertices in use, {} of {} indices", nv.len(), v.len(), nix.len(), ix.len());
    (nv, nsk, nix, models, j.layers, x.layers)
}

/// Everything that stands on the land, by rule rather than by hand.
fn plant(land: &Land, ms: &[Model]) -> Vec<Placed> {
    let id = |n: &str| ms.iter().position(|m| m.name == n).unwrap_or_else(|| panic!("no model {n}")) as u16;
    let (fir, broad, bush) = ([id("fir_0"), id("fir_1")], [id("island_tree_02"), id("tree_small_02")], ["a", "b", "c", "d"].map(|k| id(&format!("bush_{k}"))));
    let rocks: Vec<u16> = (0..6).map(|k| id(&format!("rock_moss_set_01_{k}"))).collect();
    let (face, cliff, boulder) = (id("rock_face_01_0"), id("namaqualand_cliff_02_0"), [id("namaqualand_boulder_02_0"), id("boulder_01_0")]);
    let put = |m: u16, x: f32, z: f32, s: f32, r: f32, seed: f32, kind: u32, sink: f32| {
        let n = land.normal(x, z);
        Placed { m, i: Inst { p: vec3(x, land.height(x, z) - sink * s, z), s, yaw: r * std::f32::consts::TAU, seed, kind, up: vec2(n.x, n.z), anim: [0; 2], from: [0; 2] }, go: Vec2::ZERO }
    };
    let ring = |step: f32, r0: f32, r1: f32, seed: u32, f: &(dyn Fn(f32, f32, &dyn Fn(u32) -> f32) -> Option<Placed> + Sync)| -> Vec<Placed> {
        let n = (r1 / step) as i32;
        (-n..n).into_par_iter().flat_map_iter(|j| (-n..n).filter_map(move |i| {
            let h = move |k: u32| hash(i, j, seed * 31 + k);
            let (x, z) = ((i as f32 + h(0)) * step, (j as f32 + h(1)) * step);
            let r = x.abs().max(z.abs());
            if r < r0 || r >= r1 { return None }
            f(x, z, &h)
        })).collect()
    };
    let wood = |x: f32, z: f32, h: &dyn Fn(u32) -> f32, grow: f32| {
        let (a, _) = land.masks(x, z);
        let f = f32::from(a[3]) / 255.0;
        if h(2) > ss(0.12, 0.75, f) { return None }
        let edge = 1.0 - ss(0.5, 1.0, f);
        let conifer = fbm(vec2(x, z) / 85.0, 3, 301) + 0.35 * ss(20.0, 120.0, land.height(x, z)) + 0.05 - 0.35 * edge;
        let s = grow * (0.72 + 0.5 * h(3)) * (1.0 - 0.3 * edge);
        Some(if conifer + (h(4) - 0.5) * 0.35 > 0.08 { put(fir[(h(5) * 2.0) as usize], x, z, s * 1.05, h(6), h(7), 0, 0.15) } else { put(broad[usize::from(h(5) > 0.3)], x, z, s, h(6), h(7), 1, 0.15) })
    };
    let mut v = ring(4.4, 0.0, 620.0, 1, &|x, z, h| wood(x, z, h, 1.0));
    v.extend(ring(6.4, 620.0, 1250.0, 2, &|x, z, h| wood(x, z, h, 1.25)));
    v.extend(ring(9.5, 1250.0, 2300.0, 3, &|x, z, h| wood(x, z, h, 1.6)));
    // Undergrowth and hedges: wood edges, stream banks, paddy margins.
    v.extend(ring(2.1, 0.0, 500.0, 4, &|x, z, h| {
        let (a, b) = land.masks(x, z);
        let f = |k: u8| f32::from(k) / 255.0;
        let e = f(a[3]);
        let bank = (1.0 - ((x - land::stream_x(z)).abs() - 9.5).abs() / 5.0).max(0.0);
        let patch = ss(0.18, 0.42, fbm(vec2(x, z) / 19.0, 3, 311));
        let want = (e * (1.0 - e) * 4.0) * 0.40 + bank * 0.50 * patch + 0.035 * patch * ss(-0.1, 0.3, fbm(vec2(x, z) / 60.0, 2, 312));
        if h(2) > want || f(a[0]) > 0.05 || f(a[2]) > 0.1 || f(b[3]) > 0.6 || land.height(x, z) < land::stream_level(z) + 0.3 && bank > 0.0 { return None }
        Some(put(bush[(h(5) * 4.0) as usize], x, z, 0.55 + 0.75 * h(3) * h(3), h(6), h(7), 1, 0.1))
    }));
    // Lone trees, more of them along the water.
    v.extend(ring(8.5, 0.0, 480.0, 5, &|x, z, h| {
        let (a, _) = land.masks(x, z);
        let d = (x - land::stream_x(z)).abs();
        let copse = ss(0.16, 0.34, fbm(vec2(x, z) / 46.0, 2, 331));
        let want = 0.50 * ss(26.0, 12.0, d) * ss(6.5, 9.0, d) + 0.012 + 0.75 * copse;
        let field = ((x - 22.0).abs() < 62.0) && z.abs() < 125.0;
        if h(2) > want || a[3] > 60 || a[2] > 10 || (x - land::road_x(z)).abs() < 9.0 || field { return None }
        Some(put(broad[usize::from(h(5) > 0.22)], x, z, 0.80 + 0.45 * h(3), h(6), h(7), 1, 0.15))
    }));
    // Stones: in the stream, on the slopes, and outcrops where it is steep.
    v.extend(ring(2.6, 0.0, 420.0, 6, &|x, z, h| {
        let d = (x - land::stream_x(z)).abs();
        let slope = 1.0 - land.normal(x, z).y;
        let want = 0.22 * ss(8.0, 5.0, d) + 0.05 * ss(0.10, 0.28, slope) + 0.0025;
        let (a, _) = land.masks(x, z);
        if h(2) > want || a[2] > 10 || a[0] > 20 { return None }
        let s = (0.16 + 0.5 * h(3).powi(3)) * if slope > 0.12 { 1.8 } else { 1.0 };
        Some(if h(4) < 0.7 { put(rocks[(h(5) * 6.0) as usize], x, z, s, h(6), h(7), 3, 0.5) } else { put(boulder[(h(5) * 2.0) as usize], x, z, s * 1.8, h(6), h(7), 3, 0.2) })
    }));
    v.extend(ring(26.0, 0.0, 900.0, 7, &|x, z, h| {
        let slope = 1.0 - land.normal(x, z).y;
        if h(2) > 0.55 * ss(0.10, 0.30, slope) || vec2(x, z).length() < 190.0 { return None }
        Some(if h(4) < 0.6 { put(face, x, z, 0.8 + 1.2 * h(3), h(6), h(7), 3, 1.2) } else { put(cliff, x, z, 0.5 + 0.7 * h(3), h(6), h(7), 3, 1.5) })
    }));
    v
}
/// Metre-wide tufts near the camera; thicker in the long-grass drifts.
fn grass(land: &Land, ms: &[Model]) -> Vec<Placed> {
    let id = |n: String| ms.iter().position(|m| m.name == n).unwrap() as u16;
    let (gr, weed) = ([0, 1, 2, 3].map(|k| id(format!("grass_{k}"))), ["a", "b", "c", "d"].map(|k| id(format!("weed_{k}"))));
    let (step, reach) = (0.46f32, 235.0f32);
    let n = (reach / step) as i32;
        (-n..n).into_par_iter().flat_map_iter(|j| (-n..n).filter_map(move |i| {
        let h = |k: u32| hash(i, j, 900 + k);
        let (x, z) = ((i as f32 + h(0)) * step, (j as f32 + h(1)) * step - 25.0);
        let (a, b) = land.masks(x, z);
        let q = |k: u8| f32::from(k) / 255.0;
        let drift = ss(-0.10, 0.28, fbm(vec2(x, z) / 21.0, 3, 321));
        let keep = (0.88 + 0.12 * drift) * (1.0 - q(a[0])) * (1.0 - q(a[1])) * (1.0 - q(a[2]) * (1.0 - q(b[2]))) * (1.0 - 0.35 * q(b[3])) * (1.0 - 0.7 * q(a[3]));
        if h(2) > keep { return None }
        let nn = land.normal(x, z);
        if nn.y < 0.78 { return None }
        let w = h(4) < 0.05 * drift;
        Some(Placed { m: if w { weed[(h(5) * 4.0) as usize] } else { gr[(h(5) * 4.0) as usize] }, i: Inst { p: vec3(x, land.height(x, z) - 0.03, z), s: (0.36 + 0.34 * drift) * (0.75 + 0.5 * h(3)) * if w { 1.3 } else { 1.0 }, yaw: h(6) * std::f32::consts::TAU, seed: h(7), kind: 2, up: vec2(nn.x, nn.z), anim: [0; 2], from: [0; 2] }, go: Vec2::ZERO })
    })).collect()
}

/// Men stand in trodden grass: shorter where they are and just behind.
fn tread(placed: &[Placed], grass: &mut Vec<Placed>) {
    let mut m = vec![0u8; 512 * 512];
    for p in placed.iter().filter(|p| p.i.kind == 5) {
        let (cx, cz) = (p.i.p.x + 256.0, p.i.p.z + 256.0);
        let r = if p.i.up == Vec2::ZERO && p.i.s < 1.0 || p.i.s > 1.0 { 1 } else { 2 };
        for j in -r..=r {
            for i in -r..=r {
                let (x, z) = ((cx + i as f32) as usize, (cz + j as f32) as usize);
                if x < 512 && z < 512 { m[z * 512 + x] = m[z * 512 + x].saturating_add(if i == 0 && j == 0 { 110 } else { 45 }) }
            }
        }
    }
    grass.retain_mut(|g| {
        let (x, z) = ((g.i.p.x + 256.0) as usize, (g.i.p.z + 256.0) as usize);
        let k = if x < 512 && z < 512 { f32::from(m[z * 512 + x]) / 255.0 } else { 0.0 };
        g.i.s *= 1.0 - 0.66 * k;
        g.i.seed > 0.30 * k
    });
}
/// Columns of smoke that rise, lean with the wind and thin out.
fn smoke(land: &Land, time: f32) -> Vec<[Vec4; 2]> {
    let mut puffs = Vec::new();
    let mut puff = |p: Vec3, r: f32, seed: f32, a: f32, dust: f32, dark: f32| puffs.push([p.extend(r), Vec4::new(seed, a, dust, dark)]);
    // Fires: a leaning, spreading column each.
    let fires = [(-49.0f32, 20.0f32, 5.5f32, 0.35f32, 0.15f32, 34), (-120.0, -210.0, 0.5, 0.6, 0.55, 80), (70.0, -330.0, 0.5, 0.55, 0.7, 80), (-30.0, -420.0, 0.5, 0.5, 0.5, 80)];
    for (b, &(x, z, up, a, dark, n)) in fires.iter().enumerate() {
        for i in 0..n {
            let h = |k: u32| hash(i, b as i32, 800 + k);
            let t = ((i as f32 + h(0)) / n as f32 + time * if n > 40 { 0.022 } else { 0.05 }).fract();
            let big = if n > 40 { 3.2 } else { 1.0 };
            let y = up + 26.0 * big * t.powf(0.8);
            let w = (0.5 + 5.0 * t) * big;
            puff(vec3(x + 17.0 * big * t * t + (h(1) - 0.5) * w, land.height(x, z) + y, z + 5.0 * big * t * t + (h(2) - 0.5) * w), w * (0.8 + 0.6 * h(3)), h(4), a * (1.0 - t).powf(0.8) * ss(0.0, 0.03, t), 0.0, dark * (1.0 - 0.7 * t));
        }
    }
    puffs
}
/// Two armies, a hamlet, and the smoke and dust that go with them.
/// How fast men march, from the clip: 1.28 m in 1.1 s.
const PACE: f32 = 1.28 / 1.1;
fn army(land: &Land, ms: &[Model], out: &mut Vec<Placed>) -> Vec<([Vec4; 2], Vec2)> {
    let find = |p: &str| -> Vec<u16> { ms.iter().enumerate().filter(|(_, m)| m.made && m.name.starts_with(p)).map(|(i, _)| i as u16).collect() };
    let (sam, yari) = (find("samurai"), find("yari"));
    let yari = if yari.is_empty() { sam.clone() } else { yari };
    let mut puffs = Vec::new();
    let mut puff = |p: Vec3, r: f32, seed: f32, a: f32, dust: f32, dark: f32, go: Vec2| puffs.push(([p.extend(r), Vec4::new(seed, a, dust, dark)], go));
    // x, z, heading in degrees (0 faces the camera side), files, ranks, spearmen, marching
    // The near army holds two lines with its back to the camera; the far one comes on to meet it.
    let blocks: [(f32, f32, f32, i32, i32, bool, bool); 14] = [
        (-24.0, 60.0, 174.0, 28, 10, true, false), (4.0, 57.0, 178.0, 26, 10, false, true), (32.0, 56.0, 181.0, 28, 10, true, true), (60.0, 53.0, 187.0, 24, 10, false, false),
        (-10.0, 76.0, 177.0, 26, 9, false, true), (19.0, 74.0, 180.0, 26, 9, true, true), (48.0, 73.0, 184.0, 26, 9, false, true),
        (-10.0, 29.0, -5.0, 28, 10, true, true), (19.0, 27.0, 1.0, 28, 10, false, true), (48.0, 26.0, 3.0, 28, 10, true, true), (77.0, 24.0, 8.0, 24, 10, false, true),
        (4.0, 11.0, -2.0, 26, 9, false, true), (33.0, 9.0, 2.0, 26, 9, true, true), (62.0, 8.0, 5.0, 26, 9, false, true),
    ];
    let place = |m: u16, x: f32, z: f32, yaw: f32, s: f32, seed: f32| Placed { m, i: Inst { p: vec3(x, land.height(x, z) - 0.03, z), s, yaw, seed, kind: 5, up: Vec2::ZERO, anim: [0; 2], from: [0; 2] }, go: Vec2::ZERO };
    let show = !std::env::args().any(|a| a == "--no-men");
    for (b, &(x, z, head, files, ranks, spears, march)) in blocks.iter().filter(|_| show).enumerate() {
        let a = head.to_radians();
        let (f, s) = (vec2(a.sin(), a.cos()), vec2(a.cos(), -a.sin()));
        let side = if b < 7 { 1.0 } else { -1.0 };
        for (n, &m) in find("nobori").iter().cycle().take(5).enumerate() {
            let q = vec2(x, z) + s * ((n as f32 - 2.0) * files as f32 * 0.25) - f * (1.7 + 1.14 * (n % 2) as f32);
            let mut p = place(m, q.x, q.y, a + (hash(n as i32, b as i32, 77) - 0.5) * 0.7, 1.0, hash(n as i32, b as i32, 78));
            p.i.up.x = side;
            if march { p.go = f * PACE }
            out.push(p);
        }
        for r in 0..ranks {
            for k in 0..files {
                let h = |n: u32| hash(r * 97 + k, b as i32, 700 + n);
                if h(0) < 0.03 { continue }
                let bow = 0.9 * fbm(vec2(k as f32 * 0.17, b as f32 * 9.0), 2, 341);
                let q = vec2(x, z) + s * ((k as f32 - files as f32 * 0.5) * 0.94 + (h(1) - 0.5) * 0.46) - f * (r as f32 * 1.14 + (h(2) - 0.5) * 0.62 + bow);
                let set = if spears { &yari } else { &sam };
                // Mostly the two plain samurai, with an officer here and there; spearmen evenly mixed.
                let kind = if spears { ["yari_A", "yari_B", "yari_C"][(h(13) * 3.0) as usize] } else if h(13) < 0.025 { "samurai_v3" } else if h(13) < 0.42 { "samurai_v1" } else { "samurai_v2" };
                let name = |i: u16| ms[i as usize].name.as_str();
                let mine: Vec<u16> = set.iter().copied().filter(|&i| name(i).starts_with(kind)).collect();
                // The front of a standing block has its weapons ready: swords drawn (a mesh of its own), spears down.
                let ready = !march && r < 2;
                let moving: Vec<u16> = mine.iter().copied().filter(|&i| ms[i as usize].clips.is_some() && name(i).ends_with("guard") == (ready && !spears)).collect();
                let pose = if moving.is_empty() { mine.into_iter().filter(|&i| if march && h(5) < 0.9 { name(i).contains("march") } else { name(i).contains("guard") || name(i).contains("brace") }).collect() } else { moving };
                let m = pose[(h(3) * pose.len() as f32) as usize];
                out.push(Placed { m, i: Inst { p: vec3(q.x, land.height(q.x, q.y) - 0.02, q.y), s: 0.93 + 0.11 * h(4), yaw: a + (h(6) - 0.5) * 0.62, seed: h(7), kind: 5, up: vec2(side, 0.02 + 0.98 * h(12)), anim: ms[m as usize].clips.map_or([0; 2], |c| c[if march { step(h(7)) } else if ready { 2 } else { 0 }]), from: [0; 2] }, go: if march { f * PACE } else { Vec2::ZERO } });
                if march && h(8) < 0.16 {
                    let d = q - f * (0.5 + 2.5 * h(9));
                    let r = 1.0 + 1.9 * h(10);
                    puff(vec3(d.x, land.height(d.x, d.y) + r * 0.35, d.y), r, h(11), 0.20, 1.0, 0.0, f * PACE);
                }
            }
        }
    }
    let farm = find("farmhouse")[0];
    for (x, z, deg) in [(-46.0f32, 18.0f32, 82.0f32), (-58.0, -8.0, 110.0), (-60.0, 44.0, 40.0), (-56.0, -46.0, 75.0)] {
        let base = [(-6.0, -4.0), (6.0, -4.0), (-6.0, 4.0), (6.0, 4.0)].map(|(a, b): (f32, f32)| land.height(x + a, z + b)).into_iter().fold(f32::MAX, f32::min);
        out.retain(|p| p.i.kind == 5 || vec2(p.i.p.x - x, p.i.p.z - z).length() > 11.0);
        out.push(Placed { m: farm, i: Inst { p: vec3(x, base + 0.12, z), s: 1.0, yaw: deg.to_radians(), seed: hash(x as i32, z as i32, 3), kind: 5, up: Vec2::ZERO, anim: [0; 2], from: [0; 2] }, go: Vec2::ZERO });
    }
    // Yard clutter and a fence along the paddies.
    for (n, x, z, d) in [("handcart", -36.0f32, 27.0f32, 20.0f32), ("handcart", -47.0, -4.0, 140.0), ("straw_bales", -39.0, 9.0, 60.0), ("straw_bales", -50.0, 33.0, 10.0), ("straw_bales", -48.0, -36.0, 80.0), ("storehouse", -40.0, -10.0, 80.0), ("storehouse", -45.0, 30.0, 100.0)] {
        for &m in find(n).iter().take(1) { out.push(place(m, x, z, d.to_radians(), 1.0, 0.5)) }
    }
    for &m in find("fence").iter().take(1) {
        let w = ms[m as usize].size.x;
        for k in 0..9 { out.push(place(m, -31.0 - 1.2 * k as f32 * 0.3, 40.0 - w * k as f32, 1.686, 1.0, 0.3)) }
    }
    puffs
}

type Draws = Vec<([u32; 2], std::ops::Range<u32>)>;
/// A run of neighbouring tufts and the ball that holds them, to skip as one.
struct Patch {
    run: std::ops::Range<usize>,
    mid: Vec3,
    r: f32,
}
/// Put tufts that stand together next to each other, patch by patch.
fn patches(ms: &[Model], all: &mut [Placed]) -> Vec<Patch> {
    let tile = |p: &Placed| ((p.i.p.x / 10.0).floor() as i32, (p.i.p.z / 10.0).floor() as i32);
    all.par_sort_by_key(tile);
    let mut from = 0;
    all.chunk_by(|a, b| tile(a) == tile(b)).map(|c| {
        let mid = c.iter().map(|p| p.i.p).sum::<Vec3>() / c.len() as f32;
        // Twice a tuft's size covers both its height and the slack in the test for single ones.
        let r = c.iter().map(|p| p.i.p.distance(mid) + 2.0 * ms[p.m as usize].size.max_element() * p.i.s).fold(0.0, f32::max);
        from += c.len();
        Patch { run: from - c.len()..from, mid, r }
    }).collect()
}
#[allow(clippy::too_many_arguments)]
fn cull(ms: &[Model], all: &[Placed], grass: Option<(&[Placed], &[Patch])>, vp: Mat4, eye: Vec3, focal: f32, texel: f32, small: f32, coarse: f32, out: &mut Vec<Inst>, tris: &mut u64) -> Draws {
    // --men a,b: heights in pixels below which men use the two simplest models.
    let men = nums("--men", &[36.0, 18.0]);
    let rows = [vp.row(3) + vp.row(0), vp.row(3) - vp.row(0), vp.row(3) + vp.row(1), vp.row(3) - vp.row(1)].map(|r| r / r.truncate().length());
    let reach = if texel > 0.0 { 130.0 } else { 265.0 };
    let pick = |p: &Placed| {
        let m = &ms[p.m as usize];
        let r = m.size.max_element() * p.i.s * 0.75;
        let c = (p.i.p + Vec3::Y * m.size.y * p.i.s * 0.5).extend(1.0);
        if rows.iter().any(|q| q.dot(c) < -r) { return None }
        if p.i.kind == 2 && texel == 0.0 && p.i.seed * 0.999 > ss(265.0, 140.0, p.i.p.distance(eye)) { return None }
        if p.i.kind == 2 && texel > 0.0 && p.i.p.distance(eye) > 130.0 { return None }
        let px = m.size.max_element() * p.i.s * if texel > 0.0 { texel } else { focal / (p.i.p.distance(eye) - r).max(1.0) };
        if px < small { return None }
        let t: [f32; 4] = if m.made { [260., 75., men[0], men[1]] } else if m.plant { [170., 70., 32., 15.] } else if m.tree { [480., 230., 120., 75.] } else { [700., 260., 90., 34.] };
        let l = (t.iter().filter(|&&t| px * coarse < t).count()).min(LODS - 1);
        Some((usize::from(p.m) * LODS + l, p.i))
    };
    let mut runs: Vec<&[Placed]> = all.chunks(2048).collect();
    if let Some((g, patches)) = grass {
        runs.extend(patches.iter().filter(|c| c.mid.distance(eye) - c.r < reach && !rows.iter().any(|q| q.dot(c.mid.extend(1.0)) < -c.r)).map(|c| &g[c.run.clone()]));
    }
    // Each core sorts its share by model; the shares are then laid end to end, in order.
    let share = runs.len().div_ceil(rayon::current_num_threads() * 3).max(1);
    let parts: Vec<Vec<Vec<Inst>>> = runs.par_chunks(share).map(|c| {
        let mut by = vec![Vec::new(); ms.len() * LODS];
        for (k, i) in c.iter().flat_map(|c| c.iter()).filter_map(pick) { by[k].push(i) }
        by
    }).collect();
    let mut d = Vec::new();
    for k in 0..ms.len() * LODS {
        let from = out.len() as u32;
        for p in &parts { out.extend_from_slice(&p[k]) }
        let r = from..out.len() as u32;
        if r.is_empty() { continue }
        for p in &ms[k / LODS].lods[k % LODS] {
            *tris += u64::from(p[1] / 3) * r.len() as u64;
            d.push((*p, r.clone()));
        }
    }
    d
}

/// Men, buildings and props: nothing cut out of their textures.
fn solid(inst: &[Inst], i: &std::ops::Range<u32>) -> bool { inst[i.start as usize].kind == 5 }

fn main() {
    let t0 = Instant::now();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../battlefield-src");
    let cam = nums("--cam", &[10.0, 52.0, 150.0, 0.0, -17.0, 40.0]); // x, height over ground, z, yaw, pitch, fov
    let live = std::env::args().any(|a| a == "--window");
    let size = nums("--size", if live { &[1280.0, 720.0] } else { &[2560.0, 1440.0] });
    let (w, h, ssf) = (size[0] as u32, size[1] as u32, nums("--ss", if live { &[1.0] } else { &[2.0] })[0] as u32);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let ad = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: None, force_fallback_adapter: false, apply_limit_buckets: false })).expect("gpu");
    let (d, q) = pollster::block_on(ad.request_device(&wgpu::DeviceDescriptor { required_features: wgpu::Features::FLOAT32_FILTERABLE | wgpu::Features::TEXTURE_COMPRESSION_BC, required_limits: ad.limits(), ..Default::default() })).expect("device");
    let g = Gpu { d, q };
    let mut land = Land::new();
    println!("land {:.1?}", t0.elapsed());
    let sky = sky(&g, &root, &format!("{root}/hdri/{}.hdr", arg("--sky").unwrap_or("qwantani_late_afternoon_puresky".into())), nums("--sun", &[172.0])[0].to_radians());
    let (verts, skin, idx, models, layers, made) = load_models(&format!("{root}/out"));
    println!("models {:.1?}", t0.elapsed());
    let mut names: Vec<_> = std::fs::read_dir(format!("{root}/tex")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    use wgpu::TextureFormat as F;
    let pair = [F::Bc7RgbaUnormSrgb, F::Bc7RgbaUnorm];
    // Ground: colour with height, and normal with roughness and occlusion.
    let [ta, tn] = g.arrays(2048, pair, names.len(), |i| {
        let n = &names[i];
        let p = |m: &str| format!("{root}/tex/{n}/{m}.jpg");
        let f = |m: &str| rgba(p(m), 2048);
        [
            bc7(root, &format!("{n}_a"), &[p("Diffuse"), p("Displacement")], 2048, || {
                let (mut a, d) = (f("Diffuse"), f("Displacement"));
                for i in 0..2048 * 2048 { a[i * 4 + 3] = d[i * 4] }
                mips(2048, a, None)
            }),
            bc7(root, &format!("{n}_n"), &[p("nor_gl"), p("arm")], 2048, || {
                let (mut a, m) = (f("nor_gl"), f("arm"));
                for i in 0..2048 * 2048 { a[i * 4 + 2] = m[i * 4 + 1]; a[i * 4 + 3] = m[i * 4]; }
                mips(2048, a, None)
            }),
        ]
    });
    let file = |k: String, w: u32, cut: Option<f32>| { let p = format!("{root}/out/{k}.png"); bc7(root, &k, std::slice::from_ref(&p), w as usize, || mips(w as usize, rgba(p.clone(), w), cut)) };
    let [aa, an] = g.arrays(1024, pair, layers.len(), |i| [file(format!("a{i:02}"), 1024, layers[i].alpha.then_some(0.38)), file(format!("n{i:02}"), 1024, None)]);
    let [xa, xn] = g.arrays(2048, pair, made.len(), |i| [file(format!("x_{}_a", made[i]), 2048, None), file(format!("x_{}_n", made[i]), 2048, None)]);
    println!("textures {:.1?}", t0.elapsed());
    let one = |n: usize, f: F, data: &[u8]| { let t = g.tex(n as u32, n as u32, 1, 1, f, false); g.put(&t, 0, 0, 4, data); view(&t) };
    let c = bytemuck::cast_slice;
    let mut placed = plant(&land, &models);
    let puffs = army(&land, &models, &mut placed);
    // No trees or bushes in the middle of a regiment.
    // --march s: marching blocks start that many seconds back and halt where the stills show them.
    let halt = nums("--march", &[if live { 20.0 } else { 0.0 }])[0];
    let men: Vec<Vec3> = placed.iter().filter(|p| p.i.kind == 5 && p.i.up.y > 0.0).flat_map(|p| (0..if halt > 0.0 && p.go != Vec2::ZERO { 5 } else { 1 }).map(|k| p.i.p - vec3(p.go.x, 0.0, p.go.y) * (k as f32 * 0.25 * halt))).collect();
    placed.retain(|p| p.i.kind > 1 || p.i.p.x.abs() > 130.0 || p.i.p.z.abs() > 130.0 || !men.iter().any(|m| m.distance_squared(p.i.p) < 100.0));
    println!("{} men", men.len());
    // --dump folder: the valley, everything standing in it and the models, for the film version.
    if let Some(d) = arg("--dump") {
        let w = |n: &str, b: &[u8]| std::fs::write(format!("{d}/{n}"), b).unwrap();
        w("near_h.f32", bytemuck::cast_slice(&land.near_h));
        w("near_a.u8", bytemuck::cast_slice(&land.near_a));
        w("near_b.u8", bytemuck::cast_slice(&land.near_b));
        w("far_h.f32", bytemuck::cast_slice(&land.far_h));
        w("far_a.u8", bytemuck::cast_slice(&land.far_a));
        let rows: Vec<f32> = placed.iter().flat_map(|p| [p.m as f32, p.i.p.x, p.i.p.y, p.i.p.z, p.i.s, p.i.yaw, p.i.seed, p.i.kind as f32, p.i.up.x, p.i.up.y]).collect();
        w("placed.f32", bytemuck::cast_slice(&rows));
        w("v.bin", bytemuck::cast_slice(&verts));
        w("sk.bin", bytemuck::cast_slice(&skin));
        w("i.bin", bytemuck::cast_slice(&idx));
        let ms: Vec<_> = models.iter().map(|m| serde_json::json!({"name": m.name, "made": m.made, "lods": m.lods, "clips": m.clips})).collect();
        w("models.json", serde_json::to_string(&serde_json::json!({"models": ms, "made_layers": made})).unwrap().as_bytes());
        w("stream.json", serde_json::to_string(&(-500..=500).map(|z| [land::stream_x(z as f32), land::stream_level(z as f32), land::road_x(z as f32)]).collect::<Vec<_>>()).unwrap().as_bytes());
        return;
    }
    // The ground shows where men have stood and marched.
    let mpp = land::NEAR_M / land::NEAR as f32;
    for p in placed.iter().filter(|p| p.i.kind == 5 && p.i.up.y > 0.0) {
        let (cx, cz) = (p.i.p.x / mpp + land::NEAR as f32 * 0.5, p.i.p.z / mpp + land::NEAR as f32 * 0.5);
        for j in -4i32..=4 {
            for i in -4i32..=4 {
                let a = 62.0 * (1.0 - vec2(i as f32, j as f32).length() / 4.5).max(0.0);
                let k = (cz as i32 + j) as usize * land::NEAR + (cx as i32 + i) as usize;
                land.near_b[k][3] = land.near_b[k][3].saturating_add(a as u8).min(235.max(land.near_b[k][3]));
            }
        }
    }
    let maps = [one(land::NEAR, F::R32Float, bytemuck::cast_slice(&land.near_h)), one(land::FAR, F::R32Float, bytemuck::cast_slice(&land.far_h)), one(land::NEAR, F::Rgba8Unorm, c(&land.near_a)), one(land::NEAR, F::Rgba8Unorm, c(&land.near_b)), one(land::FAR, F::Rgba8Unorm, c(&land.far_a))];
    println!("placed {} things {:.1?}", placed.len(), t0.elapsed());

    // ---- pipelines
    let sampler = |r: bool, cmp: Option<wgpu::CompareFunction>| {
        let m = if r { wgpu::AddressMode::Repeat } else { wgpu::AddressMode::ClampToEdge };
        g.d.create_sampler(&wgpu::SamplerDescriptor { address_mode_u: m, address_mode_v: m, mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, anisotropy_clamp: if r { 8 } else { 1 }, compare: cmp, ..Default::default() })
    };
    let (rep, cla, cmp) = (sampler(true, None), sampler(false, None), sampler(false, Some(wgpu::CompareFunction::GreaterEqual)));
    let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let te = |b: u32, dim: wgpu::TextureViewDimension, depth: bool| wgpu::BindGroupLayoutEntry { binding: b, visibility: vf, ty: wgpu::BindingType::Texture { sample_type: if depth { wgpu::TextureSampleType::Depth } else { wgpu::TextureSampleType::Float { filterable: true } }, view_dimension: dim, multisampled: false }, count: None };
    let sm = |b: u32, t: wgpu::SamplerBindingType| wgpu::BindGroupLayoutEntry { binding: b, visibility: vf, ty: wgpu::BindingType::Sampler(t), count: None };
    let un = wgpu::BindGroupLayoutEntry { binding: 0, visibility: vf, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None };
    use wgpu::{SamplerBindingType as S, TextureViewDimension as V};
    let bl = |e: &[wgpu::BindGroupLayoutEntry]| g.d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: e });
    let mut e0 = vec![un, sm(1, S::Filtering), sm(2, S::Filtering)];
    e0.extend((3..9).map(|b| te(b, V::D2, false)));
    e0.extend((9..15).map(|b| te(b, V::D2Array, false)));
    e0.push(wgpu::BindGroupLayoutEntry { binding: 15, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None });
    let l0 = bl(&e0);
    let l1 = bl(&[te(0, V::D2Array, true), sm(1, S::Comparison)]);
    let lp = bl(&[un, sm(1, S::Filtering), te(2, V::D2, false), te(3, V::D2, false), te(4, V::D2, true)]);
    let pl = |l: &[Option<&wgpu::BindGroupLayout>]| g.d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: l, immediate_size: 0 });
    let (p_main, p_sh, p_post) = (pl(&[Some(&l0), Some(&l1)]), pl(&[Some(&l0)]), pl(&[Some(&lp)]));
    let module = |s: &str| g.d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(s.to_string().into()) });
    let (m_scene, m_post) = (module(include_str!("scene.wgsl")), module(include_str!("post.wgsl")));
    let va = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32, 4 => Uint32];
    let ia = wgpu::vertex_attr_array![5 => Float32x3, 6 => Float32, 7 => Float32, 8 => Float32, 9 => Uint32, 10 => Float32x2, 11 => Uint32x2, 14 => Uint32x2];
    let ja = wgpu::vertex_attr_array![12 => Uint8x4, 13 => Unorm8x4];
    let wa = wgpu::vertex_attr_array![0 => Float32x3];
    let mesh_b = [Some(wgpu::VertexBufferLayout { array_stride: 40, step_mode: wgpu::VertexStepMode::Vertex, attributes: &va }), Some(wgpu::VertexBufferLayout { array_stride: 52, step_mode: wgpu::VertexStepMode::Instance, attributes: &ia }), Some(wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ja })];
    let water_b = [Some(wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wa })];
    let pipe = |lay: &wgpu::PipelineLayout, m: &wgpu::ShaderModule, vs: &str, fs: Option<&str>, bufs: &[Option<wgpu::VertexBufferLayout>], strip: bool, depth: u8, fmt: Option<F>, blend: bool| {
        let targets = [fmt.map(|f| wgpu::ColorTargetState { format: f, blend: blend.then_some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })];
        g.d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(lay),
            vertex: wgpu::VertexState { module: m, entry_point: Some(vs), compilation_options: Default::default(), buffers: bufs },
            primitive: wgpu::PrimitiveState { topology: if strip { wgpu::PrimitiveTopology::TriangleStrip } else { wgpu::PrimitiveTopology::TriangleList }, cull_mode: None, unclipped_depth: false, ..Default::default() },
            depth_stencil: (depth > 0).then(|| wgpu::DepthStencilState { format: if fmt.is_some() { DEPTH } else { SHADOW }, depth_write_enabled: Some(depth == 1), depth_compare: Some(wgpu::CompareFunction::GreaterEqual), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: fs.map(|f| wgpu::FragmentState { module: m, entry_point: Some(f), compilation_options: Default::default(), targets: if fmt.is_some() { &targets } else { &[] } }),
            multiview_mask: None,
            cache: None,
        })
    };
    let pp_land = pipe(&p_main, &m_scene, "vs_land", Some("fs_land"), &[], true, 1, Some(HDR), false);
    let pp_mesh = pipe(&p_main, &m_scene, "vs_mesh", Some("fs_mesh"), &mesh_b, false, 1, Some(HDR), false);
    let pp_made = pipe(&p_main, &m_scene, "vs_mesh", Some("fs_made"), &mesh_b, false, 1, Some(HDR), false);
    let pp_water = pipe(&p_main, &m_scene, "vs_water", Some("fs_water"), &water_b, true, 2, Some(HDR), true);
    let pp_sky = pipe(&p_main, &m_scene, "vs_full", Some("fs_sky"), &[], false, 2, Some(HDR), false);
    let pa = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
    let puff_b = [Some(wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: &pa })];
    let pp_puff = pipe(&p_main, &m_scene, "vs_puff", Some("fs_puff"), &puff_b, true, 2, Some(HDR), true);
    let ps_land = pipe(&p_sh, &m_scene, "vs_land_sh", None, &[], true, 1, None, false);
    let ps_land4 = pipe(&p_sh, &m_scene, "vs_land_sh4", None, &[], true, 1, None, false);
    let ps_made = pipe(&p_sh, &m_scene, "vs_mesh_sh", None, &mesh_b, false, 1, None, false);
    let ps_mesh = pipe(&p_sh, &m_scene, "vs_mesh_sh", Some("fs_mesh_sh"), &mesh_b, false, 1, None, false);
    let post = |fs: &str, f: F| pipe(&p_post, &m_post, "vs_full", Some(fs), &[], false, 0, Some(f), false);
    let (po_ao, po_res, po_down, po_up, po_out) = (post("fs_ao", F::R8Unorm), post("fs_resolve", HDR), post("fs_down", HDR), post("fs_up", HDR), post("fs_out", OUT));

    let mut gr = grass(&land, &models);
    tread(&placed, &mut gr);
    let grp = patches(&models, &mut gr);
    println!("grass {} tufts, {:.1?}", gr.len(), t0.elapsed());
    // ---- view
    let frame_view = |cam: &[f32]| {
    let ey = land.height(cam[0], cam[2]) + cam[1];
    let eye = vec3(cam[0], ey, cam[2]);
    let (yaw, pitch) = (cam[3].to_radians(), cam[4].to_radians());
    let look = vec3(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos());
    let fov = cam[5].to_radians();
    let asp = w as f32 / h as f32;
    let proj = persp(fov, asp, 0.5);
    let vp = proj * look_to(eye, look, Vec3::Y);
    let focal = h as f32 * 0.5 / (fov * 0.5).tan();
    let hit = if look.y < -0.05 { eye + look * (cam[1] / -look.y).min(420.0) } else { eye + look * 120.0 };
    // Sizes and centres move in steps, so a map can be kept until the camera has gone a little way.
    let step = |x: f32| 1.12f32.powf((x.ln() / 1.12f32.ln()).ceil());
    let cs = [step(cam[1].max(14.0) * 4.2), step(cam[1].max(20.0) * 7.3), 2700.0];
    let flat = vec3(look.x, 0.0, look.z).normalize();
    let mut cen = [eye.lerp(hit, 0.72), hit + flat * cs[1] * 0.18, vec3(0.0, 40.0, -620.0)];
    let mut sh = [Mat4::IDENTITY; 3];
    let flat_lv = look_to(Vec3::ZERO, -sky.sun, Vec3::Y);
    for k in 0..2 { cen[k] = flat_lv.inverse().transform_point3((flat_lv.transform_point3(cen[k]) / (cs[k] / 24.0)).round() * (cs[k] / 24.0)) }
    for k in 0..3 {
        let lv = look_to(cen[k] + sky.sun * 3000.0, -sky.sun, Vec3::Y);
        let r = cs[k] * 0.5;
        // Reversed depth: nearer the sun is larger.
        sh[k] = ortho(r, 1.0, 6000.0) * lv;
    }
    (eye, vp, focal, fov, asp, cs, sh)
    };
    let e_sun = sky.sun_e * vec3(1.10, 1.0, 0.88) * nums("--sunk", &[1.0])[0];
    let amb0 = sky.sph[0].truncate() * 0.282095;
    let key = (e_sun.element_sum() * sky.sun.y / 3.0 / std::f32::consts::PI + amb0.element_sum() / 3.0) * 0.10;
    let expo = nums("--ev", &[1.0])[0] * 0.36 / key;
    let mk = |m: Mat4, (eye, vp, _, fov, asp, cs, sh): &(Vec3, Mat4, f32, f32, f32, [f32; 3], [Mat4; 3]), time: f32| Globals { vp: m, ivp: vp.inverse(), sh: *sh, eye: eye.extend(1.0), sun: sky.sun.extend(0.0), sunc: e_sun.extend(0.0), res: Vec4::new((w * ssf) as f32, (h * ssf) as f32, time, sky.yaw), sph: sky.sph, csz: Vec4::new(cs[0], cs[1], cs[2], 0.0), misc: Vec4::new(nums("--haze", &[0.00036])[0], 1.0 / (2.0 * (fov * 0.5).tan() * asp), ssf as f32, expo) };
    let buf = |data: &[u8], u: wgpu::BufferUsages| g.d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: data, usage: u });
    use wgpu::BufferUsages as B;
    let kb = buf(bytemuck::cast_slice(&skin), B::VERTEX);
    drop(skin);
    let bones = buf(&std::fs::read(format!("{root}/out/x_b.bin")).unwrap(), B::STORAGE);
    let (vb, ib) = (buf(bytemuck::cast_slice(&verts), B::VERTEX), buf(bytemuck::cast_slice(&idx), B::INDEX));
    drop((verts, idx));
    let wv: Vec<Vec3> = (-500..=500).flat_map(|i| { let z = i as f32; let x = land::stream_x(z); [vec3(x - 9.0, land::stream_level(z), z), vec3(x + 9.0, land::stream_level(z), z)] }).collect();
    let wb = buf(bytemuck::cast_slice(&wv), B::VERTEX);

    let sht = g.tex(4096, 4096, 3, 1, SHADOW, true);
    let sha = sht.create_view(&wgpu::TextureViewDescriptor { dimension: Some(V::D2Array), ..Default::default() });
    let bg1 = g.d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &l1, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&sha) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&cmp) }] });
    let ubs: Vec<_> = (0..4).map(|_| buf(&[0; size_of::<Globals>()], B::UNIFORM | B::COPY_DST)).collect();
    let bg0: Vec<_> = ubs.iter().map(|u| {
        let mut e = vec![u.as_entire_binding(), wgpu::BindingResource::Sampler(&rep), wgpu::BindingResource::Sampler(&cla), wgpu::BindingResource::TextureView(&sky.tex)];
        e.extend(maps.iter().map(wgpu::BindingResource::TextureView));
        e.extend([&ta, &tn, &aa, &an, &xa, &xn].map(wgpu::BindingResource::TextureView));
        e.push(bones.as_entire_binding());
        let e: Vec<_> = e.into_iter().enumerate().map(|(i, r)| wgpu::BindGroupEntry { binding: i as u32, resource: r }).collect();
        g.d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &l0, entries: &e })
    }).collect();
    let (sw, shh) = (w * ssf, h * ssf);
    let (col, dep, ao, res, fin) = (g.tex(sw, shh, 1, 1, HDR, true), g.tex(sw, shh, 1, 1, DEPTH, true), g.tex(sw / 2, shh / 2, 1, 1, F::R8Unorm, true), g.tex(w, h, 1, 1, HDR, true), g.tex(w, h, 1, 1, OUT, true));
    let (cv, dv, av, rv, ov) = (view(&col), view(&dep), view(&ao), view(&res), view(&fin));
    let glow: Vec<_> = (1..=6).map(|k| view(&g.tex(w >> k, h >> k, 1, 1, HDR, true))).collect();
    let up: Vec<_> = (1..=5).map(|k| view(&g.tex(w >> k, h >> k, 1, 1, HDR, true))).collect();
    let pbg = |a: &wgpu::TextureView, b: &wgpu::TextureView| g.d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &lp, entries: &[ubs[0].as_entire_binding(), wgpu::BindingResource::Sampler(&cla), wgpu::BindingResource::TextureView(a), wgpu::BindingResource::TextureView(b), wgpu::BindingResource::TextureView(&dv)].into_iter().enumerate().map(|(i, r)| wgpu::BindGroupEntry { binding: i as u32, resource: r }).collect::<Vec<_>>() });
    fn ds(v: &wgpu::TextureView, clear: bool) -> Option<wgpu::RenderPassDepthStencilAttachment<'_>> { Some(wgpu::RenderPassDepthStencilAttachment { view: v, depth_ops: Some(wgpu::Operations { load: if clear { wgpu::LoadOp::Clear(0.0) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store }), stencil_ops: None }) }
    let walk: Vec<(usize, Vec3)> = placed.iter().enumerate().filter(|(_, p)| p.go != Vec2::ZERO).map(|(k, p)| (k, p.i.p)).collect();
    let mut turn = 0;
    let mut kept: [Option<Mat4>; 3] = [None; 3];
    let fresh = std::env::args().any(|a| a == "--prof");
    // --lod view,shadow: below 1 picks simpler models sooner.
    let lodk = nums("--lod", &[if live { 0.7 } else { 1.0 }, 0.25]);
    let prof = std::env::args().any(|a| a == "--prof");
    let skip = arg("--skip").unwrap_or_default();
    let mut frame = |cam: &[f32], time: f32, say: bool| {
        let t = Instant::now();
        let last = std::cell::Cell::new(t);
        // --prof: wait after every pass and say how long it took.
        let mark = |what: &str| if prof {
            let _ = g.d.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(60)) });
            println!("  {what} {:.1?}", last.replace(Instant::now()).elapsed());
        };
        let fv = frame_view(cam);
        let (eye, vp, focal, _, _, cs, sh) = fv;
        for (u, m) in ubs.iter().zip([vp, sh[0], sh[1], sh[2]]) { g.q.write_buffer(u, 0, bytemuck::bytes_of(&mk(m, &fv, time))) }
        let mut inst = Vec::new();
        let (mut tri, mut trs) = (0u64, 0u64);
        if halt > 0.0 {
            for &(k, home) in &walk {
                let p = &mut placed[k];
                // Men stop within a second or so of each other.
                let to_go = halt - time + if p.i.up.y > 0.0 { p.i.seed * 1.4 - 0.7 } else { 0.0 };
                let left = to_go.clamp(0.0, halt);
                let q = vec2(home.x, home.z) - p.go * left;
                p.i.p = vec3(q.x, land.height(q.x, q.y) - 0.02, q.y);
                if let Some(c) = models[p.m as usize].clips {
                    let s = c[step(p.i.seed)];
                    p.i.anim = if left > 0.0 { s } else { c[0] };
                    // The last stride eases into standing over half a second.
                    p.i.from = if left > 0.0 { [0; 2] } else { [s[0] | (s[1] & 0xff) << 24, (1.0 - ss(0.0, 0.5, -to_go)).to_bits()] };
                }
            }
            // Something is always moving: the two near maps take turns.
            kept[turn % 2] = None;
            if !live { kept[(turn + 1) % 2] = None }
            turn += 1;
        }
        let main_d = cull(&models, &placed, Some((&gr, &grp)), vp, eye, focal, 0.0, 1.5, lodk[0], &mut inst, &mut tri);
        // Only the shadow maps whose place or size changed are drawn again; the far one never does.
        let cascades: Vec<usize> = (0..3).filter(|&k| fresh || kept[k] != Some(sh[k])).collect();
        for &k in &cascades { kept[k] = Some(sh[k]) }
        let sh_d: Vec<Draws> = cascades.iter().map(|&k| cull(&models, &placed, (k == 0).then_some((&gr[..], &grp[..])), sh[k], eye, focal, 4096.0 / cs[k] * 0.5, [5.0, 4.0, 5.0][k], if k == 2 { 1.0 } else { lodk[1] }, &mut inst, &mut trs)).collect();
        let nb = buf(bytemuck::cast_slice(&inst), B::VERTEX);
        // Dust goes along with the men who raise it and settles once they stand.
        let left = (halt - time).max(0.0);
        let mut puffs: Vec<[Vec4; 2]> = puffs.iter().map(|&([mut a, mut b], go)| {
            if halt > 0.0 {
                let q = vec2(a.x, a.z) - go * left;
                a.y += land.height(q.x, q.y) - land.height(a.x, a.z);
                (a.x, a.z) = (q.x, q.y);
                b.y *= 1.0 - ss(halt, halt + 6.0, time);
            }
            [a, b]
        }).collect();
        for p in &mut puffs { p[0].x += 0.7 * if halt > 0.0 { (time - halt).max(0.0) } else { time }; }
        puffs.extend(smoke(&land, time));
        puffs.sort_by(|a, b| b[0].truncate().distance_squared(eye).total_cmp(&a[0].truncate().distance_squared(eye)));
        let pb = buf(bytemuck::cast_slice(&puffs), B::VERTEX);
        if say { println!("{} instances, {:.1}M triangles, {:.1}M in shadows, cpu {:.0?}", inst.len(), tri as f64 / 1e6, trs as f64 / 1e6, t.elapsed()) }
        if prof {
            let tally = |what: &str, d: &Draws| {
                let mut by = std::collections::BTreeMap::new();
                for (r, i) in d { *by.entry(inst[i.start as usize].kind).or_insert(0u64) += u64::from(r[1] / 3) * i.len() as u64 }
                println!("  {what} thousand triangles by kind: {:?}", by.iter().map(|(k, n)| (*k, n / 1000)).collect::<Vec<_>>());
            };
            tally("main", &main_d);
            for d in &sh_d { tally("shadow", d) }
        }
        for (n, &k) in cascades.iter().enumerate() {
            let mut e = g.d.create_command_encoder(&Default::default());
            let lv = sht.create_view(&wgpu::TextureViewDescriptor { base_array_layer: k as u32, array_layer_count: Some(1), dimension: Some(V::D2), ..Default::default() });
            {
                let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[], depth_stencil_attachment: ds(&lv, true), timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
                p.set_bind_group(0, &bg0[k + 1], &[]);
                if k == 2 {
                    p.set_pipeline(&ps_land);
                    p.draw(0..2050, 0..1024);
                    p.draw(0..1282, 1024..1664);
                } else {
                    p.set_pipeline(&ps_land4);
                    p.draw(0..514, 0..256);
                }
                p.set_vertex_buffer(0, vb.slice(..));
                p.set_vertex_buffer(1, nb.slice(..));
                p.set_vertex_buffer(2, kb.slice(..));
                p.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                for (pipe, made) in [(&ps_made, true), (&ps_mesh, false)] {
                    p.set_pipeline(pipe);
                    for (r, i) in sh_d[n].iter().filter(|(_, i)| solid(&inst, i) == made) { p.draw_indexed(r[0]..r[0] + r[1], 0, i.clone()) }
                }
            }
            g.q.submit([e.finish()]);
            mark(&format!("shadow {k}"));
        }
        let mut e = g.d.create_command_encoder(&Default::default());
        {
            let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &cv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: ds(&dv, true), timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
            p.set_bind_group(0, &bg0[0], &[]);
            p.set_bind_group(1, &bg1, &[]);
            p.set_vertex_buffer(0, vb.slice(..));
            p.set_vertex_buffer(1, nb.slice(..));
                p.set_vertex_buffer(2, kb.slice(..));
            p.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            for (pipe, made) in [(&pp_made, true), (&pp_mesh, false)] {
                p.set_pipeline(pipe);
                for (r, i) in main_d.iter().filter(|(_, i)| solid(&inst, i) == made && !skip.contains(&inst[i.start as usize].kind.to_string())) { p.draw_indexed(r[0]..r[0] + r[1], 0, i.clone()) }
            }
            p.set_pipeline(&pp_land);
            if !skip.contains('L') { p.draw(0..2050, 0..1024); p.draw(0..1282, 1024..1664) }
            p.set_pipeline(&pp_sky);
            p.draw(0..3, 0..1);
            p.set_pipeline(&pp_water);
            p.set_vertex_buffer(0, wb.slice(..));
            p.draw(0..wv.len() as u32, 0..1);
            p.set_pipeline(&pp_puff);
            p.set_vertex_buffer(0, pb.slice(..));
            if !skip.contains('P') { p.draw(0..4, 0..puffs.len() as u32) }
        }
        if prof { g.q.submit([std::mem::replace(&mut e, g.d.create_command_encoder(&Default::default())).finish()]); mark("main"); }
        let mut full = |pipe: &wgpu::RenderPipeline, to: &wgpu::TextureView, a: &wgpu::TextureView, b: &wgpu::TextureView| {
            let bg = pbg(a, b);
            let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
            p.set_pipeline(pipe);
            p.set_bind_group(0, &bg, &[]);
            p.draw(0..3, 0..1);
        };
        full(&po_ao, &av, &cv, &cv);
        full(&po_res, &rv, &cv, &av);
        for k in 0..6 { full(&po_down, &glow[k], if k == 0 { &rv } else { &glow[k - 1] }, &av) }
        for k in (0..5).rev() { full(&po_up, &up[k], if k == 4 { &glow[5] } else { &up[k + 1] }, &av) }
        full(&po_out, &ov, &rv, &up[1]);
        g.q.submit([e.finish()]);
        mark("post");
        let _ = g.d.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(60)) });
        t.elapsed()
    };
    let row = (w * 4).next_multiple_of(256);
    let rb = g.d.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * h), usage: B::COPY_DST | B::MAP_READ, mapped_at_creation: false });
    let grab = || {
        let mut e = g.d.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(fin.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &rb, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } }, fin.size());
        g.q.submit([e.finish()]);
        rb.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = g.d.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(60)) });
        let px: Vec<u8> = {
            let data = rb.slice(..).get_mapped_range().expect("mapped");
            (0..h).flat_map(|y| data[(y * row) as usize..][..(w * 4) as usize].chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>()).collect()
        };
        rb.unmap();
        px
    };
    let out = arg("--out").unwrap_or("shot.png".into());
    if live {
        let mut draw = |cam: &[f32], time: f32| { frame(cam, time, false); };
        window::App::new(&instance, &ad, &g.d, &g.q, &ov, (w, h), &mut draw, cam.clone(), arg("--frames").map(|n| n.parse().unwrap()), out.clone()).run();
    } else if let Some(path) = arg("--fly") {
        // One camera per line of the path file; eased between them, piped to ffmpeg.
        let keys: Vec<Vec<f32>> = std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.trim().is_empty()).map(|l| l.split(',').map(|x| x.trim().parse().unwrap()).collect()).collect();
        let (secs, fps) = (nums("--secs", &[8.0])[0], nums("--fps", &[30.0])[0]);
        let n = (secs * fps) as usize;
        let mut ff = std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-", "-c:v", "libx264", "-crf", "17", "-pix_fmt", "yuv420p", "-movflags", "+faststart", &out]).stdin(std::process::Stdio::piped()).spawn().unwrap();
        for f in 0..n {
            let u = f as f32 / (n - 1) as f32;
            let q = ss(0.0, 1.0, u) * 0.5 + u * 0.5;
            let x = q * (keys.len() - 1) as f32;
            let i = (x as usize).min(keys.len() - 2);
            let t = x - i as f32;
            let k = |j: i32| &keys[(i as i32 + j).clamp(0, keys.len() as i32 - 1) as usize];
            let cam: Vec<f32> = (0..6).map(|c| { let (a, b, d, e) = (k(-1)[c], k(0)[c], k(1)[c], k(2)[c]); b + 0.5 * t * (d - a + t * (2.0 * a - 5.0 * b + 4.0 * d - e + t * (3.0 * (b - d) + e - a))) }).collect();
            frame(&cam, 3.0 + f as f32 / fps, f == 0);
            std::io::Write::write_all(ff.stdin.as_mut().unwrap(), &grab()).unwrap();
        }
        drop(ff.stdin.take());
        ff.wait().unwrap();
    } else {
        let at = nums("--time", &[3.0])[0];
        let a = frame(&cam, at, true);
        let b = frame(&cam, at, true);
        println!("first frame {a:.0?}, then {b:.0?}");
        image::RgbImage::from_raw(w, h, grab()).unwrap().save(&out).unwrap();
    }
    println!("{out} {:.1?}", t0.elapsed());
}
