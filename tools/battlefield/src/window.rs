//! `--window`: fly round the battlefield. W A S D move, Q and E go down and up, drag to look,
//! scroll to change speed, Shift goes faster, Esc closes.
//! `--frames n` flies a set path instead, prints the frame rate, saves what the window showed and closes.
use std::{collections::HashSet, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const BLIT: &str = "
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
struct O{ @builtin(position) c: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32)->O{ let p=vec2f(f32((i<<1u)&2u),f32(i&2u)); return O(vec4f(p*2.0-1.0,0.0,1.0),vec2f(p.x,1.0-p.y)); }
// Scaled up to the screen and sharpened, never past what is already beside the pixel.
@fragment fn fs(i: O)->@location(0) vec4f{
  let p=1.0/vec2f(textureDimensions(t)); let c=textureSampleLevel(t,s,i.uv,0.0).rgb;
  let a=textureSampleLevel(t,s,i.uv+vec2f(p.x,0.0),0.0).rgb; let b=textureSampleLevel(t,s,i.uv-vec2f(p.x,0.0),0.0).rgb;
  let d=textureSampleLevel(t,s,i.uv+vec2f(0.0,p.y),0.0).rgb; let e=textureSampleLevel(t,s,i.uv-vec2f(0.0,p.y),0.0).rgb;
  let lo=min(c,min(min(a,b),min(d,e))); let hi=max(c,max(max(a,b),max(d,e)));
  return vec4f(clamp(c+(c-(a+b+d+e)*0.25)*0.55,lo,hi),1.0);
}";

struct Shown {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

pub struct App<'a> {
    pub instance: &'a wgpu::Instance,
    pub adapter: &'a wgpu::Adapter,
    pub d: &'a wgpu::Device,
    pub q: &'a wgpu::Queue,
    pub image: &'a wgpu::TextureView,
    pub size: (u32, u32),
    /// Draws the camera at a time into `image`.
    pub frame: &'a mut dyn FnMut(&[f32], f32),
    /// x, height over the ground, z, yaw, pitch, field of view.
    pub cam: Vec<f32>,
    pub frames: Option<u32>,
    pub out: String,
    shown: Option<Shown>,
    keys: HashSet<KeyCode>,
    drag: bool,
    speed: f32,
    start: Instant,
    last: Instant,
    count: u32,
    tally: (Instant, u32),
    slowest: f32,
    shown_frames: u32,
}

impl<'a> App<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(instance: &'a wgpu::Instance, adapter: &'a wgpu::Adapter, d: &'a wgpu::Device, q: &'a wgpu::Queue, image: &'a wgpu::TextureView, size: (u32, u32), frame: &'a mut dyn FnMut(&[f32], f32), cam: Vec<f32>, frames: Option<u32>, out: String) -> Self {
        let now = Instant::now();
        App { instance, adapter, d, q, image, size, frame, cam, frames, out, shown: None, keys: HashSet::new(), drag: false, speed: 14.0, start: now, last: now, count: 0, tally: (now, 0), slowest: 0.0, shown_frames: 0 }
    }
    pub fn run(mut self) { EventLoop::new().expect("event loop").run_app(&mut self).expect("window") }

    fn steer(&mut self, dt: f32) {
        if self.frames.is_some() {
            self.cam[2] -= 6.0 * dt;
            self.cam[3] += 5.0 * dt;
            return;
        }
        let on = |k| f32::from(u8::from(self.keys.contains(&k)));
        let v = self.speed * dt * if self.keys.contains(&KeyCode::ShiftLeft) { 4.0 } else { 1.0 };
        let (ahead, side, up) = (on(KeyCode::KeyW) - on(KeyCode::KeyS), on(KeyCode::KeyD) - on(KeyCode::KeyA), on(KeyCode::KeyE) - on(KeyCode::KeyQ));
        let (s, c) = self.cam[3].to_radians().sin_cos();
        self.cam[0] = (self.cam[0] + (ahead * s + side * c) * v).clamp(-480.0, 480.0);
        self.cam[2] = (self.cam[2] + (side * s - ahead * c) * v).clamp(-480.0, 480.0);
        self.cam[1] = (self.cam[1] + up * v).clamp(1.6, 200.0);
    }

    fn draw(&mut self, el: &ActiveEventLoop) {
        let dt = self.last.elapsed().as_secs_f32().min(0.2);
        self.last = Instant::now();
        self.steer(dt);
        (self.frame)(&self.cam, 3.0 + self.start.elapsed().as_secs_f32());
        let Some(w) = &self.shown else { return };
        // The self-test draws the window's picture to a texture as well, so it works behind other windows.
        let shot = self.frames.map(|_| self.d.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w.config.width, height: w.config.height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: w.config.format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] }));
        let to = match w.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => Some(t),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => { w.surface.configure(self.d, &w.config); None }
            _ => None,
        };
        if to.is_none() && shot.is_none() {
            // Covered or minimised: nothing to show, so rest a little.
            std::thread::sleep(std::time::Duration::from_millis(50));
            return;
        }
        if to.is_some() { self.shown_frames += 1 }
        let mut e = self.d.create_command_encoder(&Default::default());
        for t in to.iter().map(|t| &t.texture).chain(&shot) {
            let v = t.create_view(&Default::default());
            let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &v, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
            p.set_pipeline(&w.pipe);
            p.set_bind_group(0, &w.bind, &[]);
            p.draw(0..3, 0..1);
        }
        self.count += 1;
        self.tally.1 += 1;
        if self.count > 5 { self.slowest = self.slowest.max(dt) }
        let end = self.frames.is_some_and(|n| self.count >= n);
        let (cw, ch) = (w.config.width, w.config.height);
        let row = (cw * 4).next_multiple_of(256);
        let copy = shot.as_ref().filter(|_| end).map(|t| {
            let b = self.d.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * ch), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
            e.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(ch) } }, t.size());
            b
        });
        self.q.submit([e.finish()]);
        if let Some(t) = to {
            w.window.pre_present_notify();
            self.q.present(t);
        }
        let secs = self.tally.0.elapsed().as_secs_f32();
        if secs > 0.5 && !end {
            w.window.set_title(&format!("Battlefield demo   {:.0} frames a second", self.tally.1 as f32 / secs));
            if self.frames.is_none() { self.tally = (Instant::now(), 0) }
        }
        if let Some(b) = copy {
            println!("window {cw}x{ch}: {:.1} frames a second, slowest frame {:.0} ms, {} of {} frames reached the screen", self.tally.1 as f32 / secs, self.slowest * 1000.0, self.shown_frames, self.count);
            b.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let _ = self.d.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            let data = b.slice(..).get_mapped_range().expect("mapped");
            let px = (0..ch).flat_map(|y| data[(y * row) as usize..][..(cw * 4) as usize].chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect::<Vec<_>>()).collect();
            image::RgbImage::from_raw(cw, ch, px).unwrap().save(&self.out).unwrap();
            el.exit();
        }
    }
}

impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.shown.is_some() { return }
        let window = Arc::new(el.create_window(Window::default_attributes().with_title("Battlefield demo").with_inner_size(LogicalSize::new(self.size.0, self.size.1))).expect("window"));
        let surface = self.instance.create_surface(window.clone()).expect("surface");
        let s = window.inner_size();
        let mut config = surface.get_default_config(self.adapter, s.width.max(1), s.height.max(1)).expect("surface format");
        config.format = wgpu::TextureFormat::Bgra8UnormSrgb;
        config.present_mode = wgpu::PresentMode::AutoNoVsync;
        surface.configure(self.d, &config);
        let m = self.d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(BLIT.into()) });
        let pipe = self.d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("window"),
            layout: None,
            vertex: wgpu::VertexState { module: &m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &m, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(config.format.into())] }),
            multiview_mask: None,
            cache: None,
        });
        let lin = self.d.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let bind = self.d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(self.image) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&lin) }] });
        self.shown = Some(Shown { window, surface, config, pipe, bind });
        let now = Instant::now();
        (self.start, self.last, self.tally) = (now, now, (now, 0));
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.draw(el),
            WindowEvent::Focused(false) => { self.keys.clear(); self.drag = false }
            WindowEvent::Resized(s) => if let Some(w) = &mut self.shown {
                (w.config.width, w.config.height) = (s.width.max(1), s.height.max(1));
                w.surface.configure(self.d, &w.config);
            },
            WindowEvent::KeyboardInput { event, .. } => if let PhysicalKey::Code(k) = event.physical_key {
                if k == KeyCode::Escape { el.exit() }
                if event.state == ElementState::Pressed { self.keys.insert(k); } else { self.keys.remove(&k); }
            },
            WindowEvent::MouseInput { state, button: MouseButton::Left | MouseButton::Right, .. } => self.drag = state == ElementState::Pressed,
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0 };
                self.speed = (self.speed * 1.1f32.powf(y)).clamp(2.0, 80.0);
            }
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, ev: DeviceEvent) {
        if let (DeviceEvent::MouseMotion { delta }, true) = (ev, self.drag) {
            self.cam[3] += delta.0 as f32 * 0.15;
            self.cam[4] = (self.cam[4] - delta.1 as f32 * 0.15).clamp(-85.0, 30.0);
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.frames.is_some() {
            el.set_control_flow(winit::event_loop::ControlFlow::Poll);
            self.draw(el);
        } else if let Some(w) = &self.shown { w.window.request_redraw() }
    }
}
