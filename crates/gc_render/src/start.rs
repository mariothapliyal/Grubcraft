//! Making the renderer: the graphics chip, its device and every pipeline.

use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gc_platform::logln;

use crate::chunks::{ChunkList, chunk_grid_indices};
use crate::map_data::trample_blank_view;
use crate::shadows::SHADOW_SIZE;
use crate::targets::{
    depth_map, make_block_pipeline, make_overlay, make_pipeline, make_sky_pipeline,
    make_world_targets, sun_maps,
};
use crate::{
    Air, BoxInstance, CHUNK_INSTANCE_BYTES, CHUNK_QUADS, Cinema, GUT_BANKS, Globals, Hdr,
    InitError, Look, MAX_BOX_INSTANCES, MAX_OVERLAY_CHARS, MAX_UI_QUADS, NearShadow, Quality,
    RenderStats, Renderer, RendererOptions, TERRAIN_LEVELS, Target, contact, covered, ground_cut,
    kept_ground, motion, particles, post, rock, scaled, scenery, screen, settle, shadows, soldiers,
    surface, temporal, timing, ui_text, weather,
};

/// How many driver messages are kept between two looks at them, and how
/// many different ones are remembered so a repeating error is logged once.
pub(super) const MAX_GPU_MESSAGES: usize = 16;
pub(super) const MAX_GPU_DISTINCT: usize = 64;

/// Problems the GPU driver reports from its own threads: a lost device, or
/// (in release builds, where we log instead of panicking) an error that no
/// code was waiting for. The game polls it once a frame.
#[derive(Default)]
pub(super) struct GpuHealth {
    pub(super) lost: AtomicBool,
    pub(super) messages: Mutex<GpuMessages>,
}

#[derive(Default)]
pub(super) struct GpuMessages {
    /// Not yet taken by the game.
    pub(super) pending: Vec<String>,
    /// Everything reported so far; a repeat is dropped, since an error that
    /// recurs every frame would otherwise flood the log.
    pub(super) seen: Vec<String>,
}

impl GpuHealth {
    pub(super) fn report(&self, message: String) {
        let Ok(mut m) = self.messages.lock() else {
            return;
        };
        if m.seen.contains(&message) || m.seen.len() >= MAX_GPU_DISTINCT {
            return;
        }
        m.seen.push(message.clone());
        if m.pending.len() < MAX_GPU_MESSAGES {
            m.pending
                .push(format!("{message} (repeats are not logged again)"));
        }
    }
}

/// Graphics APIs to try, in order, each with the Direct3D 12 shader compiler
/// it uses (ignored by the others). On Windows: Vulkan first, then Direct3D
/// 12 with DXC, then Direct3D 12 with FXC in case DXC would not load. From a
/// clean Windows machine's main menu (December 2026, software drivers) the
/// first frame took 11 s through Vulkan, 65 s through Direct3D 12 with DXC
/// and 113 s with FXC, the window black all the while; Vulkan is also the
/// path the Linux CI tests every shader on. `WGPU_BACKEND` (for example
/// `dx12`) picks one instead, if this build has it.
fn backend_order() -> Vec<(wgpu::Backends, wgpu::Dx12Compiler)> {
    use wgpu::{Backends, Dx12Compiler::Fxc};
    let chosen = Backends::from_env().map(|b| b & Backends::PRIMARY);
    if let Some(chosen) = chosen.filter(|b| !b.is_empty()) {
        vec![(chosen, dx12_compiler())]
    } else if cfg!(windows) {
        let compiler = dx12_compiler();
        let fxc_too = (!matches!(compiler, Fxc)).then_some((Backends::DX12, Fxc));
        [(Backends::VULKAN, Fxc), (Backends::DX12, compiler)]
            .into_iter()
            .chain(fxc_too)
            .collect()
    } else {
        vec![(Backends::PRIMARY, Fxc)]
    }
}

/// The first hardware GPU, through the APIs of [`backend_order`], that can
/// draw to the window and do what the renderer needs. A software renderer
/// (WARP, lavapipe) is taken only when no API offers a hardware one: a PC
/// whose GPU has no Vulkan driver still gets it through Direct3D 12. With
/// none at all, the first API's error.
async fn open_adapter(
    target: impl Into<wgpu::SurfaceTarget<'static>> + Clone,
) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), InitError> {
    let mut software = None;
    let mut failure = None;
    for (backends, compiler) in backend_order() {
        let label = match (backends, &compiler) {
            (wgpu::Backends::VULKAN, _) => "Vulkan".to_string(),
            (wgpu::Backends::DX12, wgpu::Dx12Compiler::Fxc) => "Direct3D 12 (FXC)".into(),
            (wgpu::Backends::DX12, _) => "Direct3D 12 (DXC)".into(),
            _ => format!("{backends:?}"),
        };
        match try_backend(backends, compiler, target.clone()).await {
            Ok((surface, adapter)) => {
                if adapter.get_info().device_type != wgpu::DeviceType::Cpu {
                    logln!("grubcraft: using {label}");
                    return Ok((surface, adapter));
                }
                logln!("grubcraft: only a software GPU through {label}");
                if software.is_none() {
                    logln!("grubcraft: using {label} unless a hardware GPU turns up");
                    software = Some((surface, adapter));
                }
            }
            Err(e) => {
                logln!("grubcraft: no GPU through {label}: {e}");
                failure.get_or_insert(e);
            }
        }
    }
    software.ok_or_else(|| failure.unwrap_or(InitError::Unsupported("find any graphics API")))
}

/// The Direct3D 12 shader compiler: `WGPU_DX12_COMPILER` if set, else the
/// `dxcompiler.dll` the Windows zip carries beside the exe, else FXC (slow:
/// see [`backend_order`]). Only the DLL beside the exe is used, never one
/// elsewhere on the PATH, whose version nobody tested.
fn dx12_compiler() -> wgpu::Dx12Compiler {
    if let Some(chosen) = wgpu::Dx12Compiler::from_env() {
        return chosen;
    }
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("dxcompiler.dll")))
        .filter(|dll| dll.is_file());
    match beside_exe {
        Some(dll) => {
            logln!("grubcraft: DXC for Direct3D 12: {}", dll.display());
            wgpu::Dx12Compiler::DynamicDxc {
                dxc_path: dll.to_string_lossy().into_owned(),
            }
        }
        None => wgpu::Dx12Compiler::Fxc,
    }
}

/// The preferred GPU through `backends` that passes [`check_adapter`].
async fn try_backend(
    backends: wgpu::Backends,
    compiler: wgpu::Dx12Compiler,
    target: impl Into<wgpu::SurfaceTarget<'static>>,
) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), InitError> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    desc.backends = backends;
    desc.backend_options.dx12.shader_compiler = compiler;
    let instance = wgpu::Instance::new(desc);
    let surface = instance
        .create_surface(target)
        .map_err(InitError::Surface)?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            // Integrated GPUs are the target and save laptop battery.
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .map_err(InitError::Adapter)?;
    check_adapter(&adapter)?;
    Ok((surface, adapter))
}

/// The preferred GPU that passes [`check_adapter`], with no window to show
/// its frames in.
async fn open_headless() -> Result<wgpu::Adapter, InitError> {
    let mut failure = None;
    for (backends, compiler) in backend_order() {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        desc.backends = backends;
        desc.backend_options.dx12.shader_compiler = compiler;
        let adapter = wgpu::Instance::new(desc)
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(InitError::Adapter);
        match adapter.and_then(|a| check_adapter(&a).map(|()| a)) {
            Ok(adapter) => return Ok(adapter),
            Err(e) => failure = Some(e),
        }
    }
    Err(failure.unwrap_or(InitError::Unsupported("find any graphics API")))
}

/// Soldiers are posed by a compute pass into buffers that the vertex
/// shaders read. Vulkan, Metal and Direct3D 12 all can.
fn check_adapter(adapter: &wgpu::Adapter) -> Result<(), InitError> {
    let downlevel = adapter.get_downlevel_capabilities().flags;
    for (flag, what) in [
        (wgpu::DownlevelFlags::COMPUTE_SHADERS, "run compute shaders"),
        (
            wgpu::DownlevelFlags::VERTEX_STORAGE,
            "read storage buffers in vertex shaders",
        ),
    ] {
        if !downlevel.contains(flag) {
            return Err(InitError::Unsupported(what));
        }
    }
    if adapter.limits().max_storage_buffers_per_shader_stage < soldiers::POSE_STORAGE_BUFFERS {
        return Err(InitError::Unsupported(
            "bind the seven storage buffers soldier posing needs",
        ));
    }
    Ok(())
}

impl Renderer {
    /// Create the renderer for a window (or any surface target).
    pub async fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>> + Clone,
        window_width: u32,
        window_height: u32,
        options: RendererOptions,
    ) -> Result<Renderer, InitError> {
        let (surface, adapter) = open_adapter(target).await?;
        // `GC_SHOT` draws into an image, so a covered window still draws.
        let surface = screen::shot_wanted().is_none().then_some(surface);
        Renderer::build(surface, adapter, window_width, window_height, options).await
    }

    /// A renderer that draws into an image in memory instead of a window,
    /// which [`Renderer::read_image`] reads back: for picture tests. An error
    /// where there is no GPU.
    pub async fn headless(
        width: u32,
        height: u32,
        options: RendererOptions,
    ) -> Result<Renderer, InitError> {
        let adapter = open_headless().await?;
        Renderer::build(None, adapter, width, height, options).await
    }

    async fn build(
        surface: Option<wgpu::Surface<'static>>,
        adapter: wgpu::Adapter,
        window_width: u32,
        window_height: u32,
        options: RendererOptions,
    ) -> Result<Renderer, InitError> {
        // Vulkan shows a surface smaller than its window as it is, in the
        // corner: there only the world is drawn smaller.
        let stretched = adapter.get_info().backend != wgpu::Backend::Vulkan;
        let share = options.render_scale.clamp(0.25, 1.0);
        let (render_scale, world_share) = if stretched {
            (share, 1.0)
        } else {
            (1.0, share)
        };
        let options = RendererOptions {
            frame_latency: options.frame_latency.clamp(1, 3),
            render_scale,
            ..options
        };
        let (width, height) = scaled(window_width, window_height, options.render_scale);
        let downlevel = adapter.get_downlevel_capabilities().flags;
        // The HDR image at 4 bytes a pixel where the GPU can draw into that
        // format (Apple, most desktop GPUs), else 8.
        let small_hdr = adapter
            .features()
            .contains(wgpu::Features::RG11B10UFLOAT_RENDERABLE);
        // Soldier textures are BC7, which every Mac and Windows GPU we
        // target reads; without it textured models fall back to their
        // vertex colours.
        let wanted =
            wgpu::Features::RG11B10UFLOAT_RENDERABLE | wgpu::Features::TEXTURE_COMPRESSION_BC;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("grubcraft"),
                required_features: (adapter.features() & wanted)
                    | timing::GpuTimer::features(adapter.features()),
                required_limits: wgpu::Limits {
                    // Soldier and building materials take three layers
                    // each: ask for all the GPU has (2,048 on every desktop
                    // GPU we target).
                    max_texture_array_layers: adapter.limits().max_texture_array_layers,
                    // All the models' skeletons and moves are read at once.
                    max_storage_buffer_binding_size: adapter
                        .limits()
                        .max_storage_buffer_binding_size,
                    max_buffer_size: adapter.limits().max_buffer_size,
                    // Seven for posing and skinning soldiers (see
                    // `POSE_STORAGE_BUFFERS`); every desktop GPU has them.
                    max_storage_buffers_per_shader_stage: adapter
                        .limits()
                        .max_storage_buffers_per_shader_stage,
                    // The soldiers' pipeline (the ground bindings plus its
                    // materials) has grown past the 16 sampled textures the
                    // baseline allows; every desktop GPU we target allows
                    // 128 or more.
                    max_sampled_textures_per_shader_stage: adapter
                        .limits()
                        .max_sampled_textures_per_shader_stage,
                    ..wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits())
                },
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .map_err(InitError::Device)?;
        let health = Arc::new(GpuHealth::default());
        let lost = health.clone();
        device.set_device_lost_callback(move |reason, message| {
            // Destroyed is our own teardown at exit, not a failure.
            if matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                return;
            }
            // Never deduplicated or dropped: it is why the game is quitting.
            if let Ok(mut m) = lost.messages.lock() {
                m.pending
                    .push(format!("GPU device lost ({reason:?}): {message}"));
            }
            lost.lost.store(true, Ordering::Release);
        });
        // wgpu's default handler panics. Debug builds keep that, so a
        // validation error is a loud bug. A release build logs it and carries
        // on, since one bad draw is better than a crash in a friend's game.
        if !cfg!(debug_assertions) {
            let errors = health.clone();
            device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
                errors.report(format!("GPU error: {e}"));
            }));
        }

        let (surface, config) = match surface {
            Some(surface) => {
                let caps = surface.get_capabilities(&adapter);
                let format = caps
                    .formats
                    .iter()
                    .copied()
                    .find(wgpu::TextureFormat::is_srgb)
                    .unwrap_or(caps.formats[0]);
                let config = wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format,
                    width,
                    height,
                    present_mode: wgpu::PresentMode::AutoVsync,
                    // Frames in flight. Each one can hold a full-window drawable
                    // (about 15 MB at Retina resolution).
                    desired_maximum_frame_latency: options.frame_latency,
                    // Opaque where offered: the system may then show the frames
                    // without blending them over the desktop (on a Mac, straight to
                    // the display in fullscreen).
                    alpha_mode: if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
                        wgpu::CompositeAlphaMode::Opaque
                    } else {
                        caps.alpha_modes[0]
                    },
                    view_formats: vec![],
                    ..surface.get_default_config(&adapter, width, height).unwrap()
                };
                surface.configure(&device, &config);
                (screen::Screen::Window(surface), config)
            }
            None => {
                let config = screen::image_config(width, height);
                let image = screen::image(&device, &config);
                (screen::Screen::Image(image), config)
            }
        };
        let format = config.format;

        let uniform = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size_of::<Globals>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals = uniform("globals");
        let shadow_globals = uniform("sun globals");
        let near_globals = uniform("near sun globals");
        let near_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near shadow"),
            size: size_of::<NearShadow>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // The skinning pass stands soldiers on the terrain too.
        let world_stages = wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE;
        // The shadow map, its sampler and the fog map: read by the particle
        // vertex shader (lighting at a particle's centre) as well as fragments.
        let lit_stages = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("world"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<Globals>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 13,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 14,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 15,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 16,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 17,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 18,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 19,
                    // (Soldiers, scenery and particles stand on the water too.)
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 20,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 21,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The ecology bake and the contact field: read by `shade`,
                // which models light with in the vertex stage too.
                wgpu::BindGroupLayoutEntry {
                    binding: 22,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 23,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The ground marks (trample.rs): read in the fragment stage.
                wgpu::BindGroupLayoutEntry {
                    binding: 24,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // Ultra's near shadow map and what its shadows read besides
                // `Globals` (shadow_ultra.wgsl). Only the Ultra shader text
                // declares them (the others leave them be); the vertex stage
                // may reach them through `sunlight_taps`, like the far map.
                wgpu::BindGroupLayoutEntry {
                    binding: 25,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 26,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<NearShadow>() as u64),
                    },
                    count: None,
                },
                weather::layout_entry(27),
                weather::layout_entry(28),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let shader = crate::shader::module(&device, "world.wgsl", rock::world_source());

        // (Frames gathered over time smooth the edges instead of the
        // multisampling below, where they are. The gathering reads the marks
        // that clouds and lights leave in the alpha, which the small format
        // does not have.)
        let gathers = options.msaa >= 4 && temporal::wanted();
        let hdr_format = if small_hdr && !gathers {
            wgpu::TextureFormat::Rg11b10Ufloat
        } else {
            wgpu::TextureFormat::Rgba16Float
        };
        // Anti-aliasing needs the HDR image drawn multisampled and resolved.
        let temporal =
            gathers.then(|| temporal::Temporal::new(&device, (config.width, config.height)));
        let samples = {
            let f = adapter.get_texture_format_features(hdr_format);
            let ok = options.msaa >= 4
                && temporal.is_none()
                && f.flags.sample_count_supported(4)
                && f.flags
                    .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
                && f.allowed_usages
                    .contains(wgpu::TextureUsages::RENDER_ATTACHMENT);
            if ok { 4 } else { 1 }
        };
        let hdr_target = Hdr {
            format: hdr_format,
            samples,
        };
        let terrain_with = |layout: &wgpu::PipelineLayout, color| {
            make_pipeline(
                &device,
                layout,
                &shader,
                "terrain",
                "vs_terrain",
                color,
                wgpu::VertexBufferLayout {
                    array_stride: CHUNK_INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Uint32x2, 1 => Uint32],
                },
            )
        };
        let terrain = |color| terrain_with(&layout, color);
        let terrain_pipeline = terrain(Target::Color(hdr_target, "fs_terrain"));
        let terrain_shadow_pipeline = terrain(Target::Shadow);
        let kept_ground = (options.keep_ground
            && temporal.is_none()
            && downlevel.contains(wgpu::DownlevelFlags::FRAGMENT_WRITABLE_STORAGE))
        .then(|| {
            let layouts = kept_ground::KeptGround::layouts(&device);
            let with = |second: &wgpu::BindGroupLayout, fs| {
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("world and kept ground"),
                    bind_group_layouts: &[Some(&bind_group_layout), Some(second)],
                    immediate_size: 0,
                });
                terrain_with(&layout, Target::Color(hdr_target, fs))
            };
            let keep = with(&layouts.0, "fs_terrain_keep");
            let kept = with(&layouts.1, "fs_terrain_kept");
            kept_ground::KeptGround::new(
                &device,
                layouts,
                keep,
                kept,
                (config.width, config.height),
            )
        });
        let block = |color, entry| make_block_pipeline(&device, &layout, &shader, color, entry);
        let block_pipeline = block(Target::Color(hdr_target, "fs_block"), "vs_block");
        let block_shadow_pipeline = block(Target::Shadow, "vs_block_shadow");
        let sky_pipeline = make_sky_pipeline(&device, &layout, &shader, hdr_target);

        let mask = covered::Mask::new(&device, hdr_target);
        let mut soldiers =
            soldiers::make(&device, &bind_group_layout, &layout, &shader, hdr_target);
        if !options.keep_still {
            soldiers.still_bytes = 0;
        }
        let scenery = scenery::make(&device, &layout, hdr_target);
        let particles = particles::make(&device, &queue, &bind_group_layout, hdr_target);
        let shadow_side = if options.shadows { SHADOW_SIZE } else { 1 };
        let [shadow_texture, shadow_still] = sun_maps(&device, shadow_side);
        let shadow_map = shadow_texture.create_view(&Default::default());
        let shadow_still_view = shadow_still.create_view(&Default::default());
        let no_shadow_map = depth_map(
            &device,
            "no shadow map",
            1,
            wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sun shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let soft_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("fog of war and ground tint"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // The land past the map's edge mirrors it (beyond.rs).
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            ..Default::default()
        });
        let rock = rock::load(&device, &queue);
        let ground = surface::load(&device, &queue, "ground", surface::GROUND);
        let scenery_detail = surface::load(&device, &queue, "scenery detail", surface::SCENERY);
        let rock_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rock"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let post = post::make(&device, hdr_format, format, options.glow);
        let post_targets = post.targets(&device, config.width, config.height);

        let chunk_indices = {
            let indices: Vec<u16> = (0..TERRAIN_LEVELS)
                .flat_map(|level| chunk_grid_indices(CHUNK_QUADS >> level))
                .collect();
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("chunk grid indices"),
                size: (indices.len() * 2) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&indices));
            buffer
        };

        let box_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("box instances"),
            size: (MAX_BOX_INSTANCES * size_of::<BoxInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Placeholder until terrain arrives; replaced by `set_terrain`.
        let chunk_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("chunk instances"),
            size: CHUNK_INSTANCE_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let overlay = make_overlay(&device, &queue, format, MAX_OVERLAY_CHARS);
        let ui = ui_text::UiPass::new(&device, format, MAX_UI_QUADS);
        let adapter_info = adapter.get_info();
        let timer = timing::GpuTimer::new(&device, &queue);
        let world_targets = make_world_targets(
            &device,
            (config.width, config.height),
            hdr_target,
            adapter_info.transient_saves_memory == Some(true),
            false,
        );
        let contact = contact::Contact::new(&device);
        let trample_blank = trample_blank_view(&device, &queue);
        let weather = weather::WeatherGpu::new(&device);
        let static_gpu_bytes = rock.bytes
            + weather.gpu_bytes()
            + contact.bytes()
            + ground.bytes
            + scenery_detail.bytes
            + 3 * size_of::<Globals>() as u64
            + size_of::<NearShadow>() as u64
            + 2 * shadows::map_bytes(shadow_side)
            + chunk_indices.size()
            + box_instances.size()
            + soldiers.instances.size()
            + scenery.instance_bytes()
            + particles.fixed_bytes()
            + chunk_instances.size();

        let mut renderer = Renderer {
            surface,
            device,
            queue,
            config,
            options,
            shadow_range: shadows::SHADOW_RANGE,
            world_targets,
            hdr_target,
            globals,
            shadow_globals,
            bind_group_layout,
            terrain_pipeline,
            kept_ground,
            block_pipeline,
            terrain_shadow_pipeline,
            block_shadow_pipeline,
            sky_pipeline,
            weather,
            shadow_map,
            shadow_texture,
            near_shadow: None,
            near_globals,
            near_uniform,
            near_chunks: ChunkList::default(),
            near_drawn: false,
            near_mark: std::env::var_os("GC_SHADOW_NEAR_MARK").is_some_and(|v| v != "0"),
            shadow_still,
            shadow_still_view,
            still: settle::Settle::default(),
            sun_chunks_before: ChunkList::default(),
            chunk_changes: 0,
            land_changes: 0,
            river_marks: kept_ground::RiverMarks::default(),
            river_scratch: Vec::new(),
            maps: 0,
            shadow_sampler,
            soft_sampler,
            rock,
            rock_sampler,
            ground,
            scenery_detail,
            ground_pack: None,
            ultra: None,
            ultra_failed: false,
            water: None,
            cuts: ground_cut::Cuts::default(),
            water_ground: None,
            water_said: Default::default(),
            detail_pack: None,
            soldier_ultra_failed: false,
            world_layout: layout,
            no_shadow_map,
            post,
            post_targets,
            temporal,
            look: Look::default(),
            lights: Vec::new(),
            distortions: Vec::new(),
            // The game's first tier, so that nothing is made for another.
            quality: Quality {
                tier: options.first_tier,
                ..Quality::default()
            },
            air: Air::default(),
            filmic_tuned: true,
            contact,
            trample: None,
            trample_carry: Vec::new(),
            trample_blank,
            trample_gate: 0.0,
            full_blood: false,
            wind: [0.0; 2],
            gut_fog: [[0.0; 4]; GUT_BANKS],
            contact_reach: 0.0,
            chunk_indices,
            chunk_instances,
            chunk_instance_capacity: 1,
            box_instances,
            terrain: None,
            static_gpu_bytes,
            terrain_gpu_bytes: 0,
            stats: RenderStats::default(),
            adapter_info,
            health,
            visible_chunks: ChunkList::default(),
            sun_chunks: ChunkList::default(),
            chunk_levels: Vec::new(),
            overlay,
            soldiers,
            scenery,
            particles,
            fx_time: 0.0,
            fx_speed: 1.0,
            cinema: Cinema::default(),
            last_frame_time: None,
            waited: std::time::Duration::ZERO,
            ui,
            hidden: false,
            image_frame: None,
            timer,
            timing: false,
            covered: Vec::new(),
            scroll: None,
            photo_wanted: false,
            photo: None,
            mask,
            ui_scale: 1.0,
            world_scale: 1.0,
            world_share,
        };
        if let Some(t) = &renderer.temporal {
            let motion = motion::Motion::new(&renderer.device);
            renderer.soldiers.motion = Some((motion, t.views().clone()));
        }
        if world_share < 1.0 || renderer.temporal.is_some() {
            renderer.remake_world_targets();
        }
        Ok(renderer)
    }
}
