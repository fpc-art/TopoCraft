//! GPU viewport: depth-tested meshes (clay, flat overlay, textured, PBR) and screen-space
//! wire/points, drawn through an egui-wgpu paint callback. Works on desktop and in the browser
//! (WebGPU or WebGL2).
use eframe::egui_wgpu::{self, wgpu};
use std::sync::{Arc, Mutex};
use wgpu::util::DeviceExt as _;

/// Floats per mesh vertex: pos 3, normal 3, uv 2, colour 4.
pub const MESH_STRIDE: usize = 12;
/// Floats per line/point vertex: a 3, b 3, corner 2, colour 4, (width, kind) 2.
pub const LINE_STRIDE: usize = 14;
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;

/// Shading modes understood by the shader (`Uniforms::mode`).
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Clay = 0,
    Flat = 1,
    Texture = 2,
    Pbr = 3,
}

#[derive(Default)]
pub struct MeshBuf {
    pub verts: Vec<f32>,
    pub idx: Vec<u32>,
    /// Everything changed: upload all of it.
    pub dirty: bool,
    /// Only these floats changed (start, end): a partial upload while sculpting.
    pub range: Option<(usize, usize)>,
}
impl MeshBuf {
    pub fn mark(&mut self, a: usize, b: usize) {
        self.range = Some(self.range.map_or((a, b), |r| (r.0.min(a), r.1.max(b))));
    }
}

/// Three RGBA8 images (colour, ORM = occlusion/roughness/metal, tangent normal) shared with the GPU.
#[derive(Default)]
pub struct TexBuf {
    pub size: u32,
    pub col: Vec<u8>,
    pub orm: Vec<u8>,
    pub nrm: Vec<u8>,
    /// Texel rectangle (x0, y0, x1, y1) waiting to be uploaded.
    pub dirty: Option<[u32; 4]>,
    /// Size changed: recreate the GPU textures.
    pub realloc: bool,
}
impl TexBuf {
    pub fn resize(&mut self, size: u32) {
        let n = (size * size * 4) as usize;
        self.size = size;
        self.col = vec![255; n];
        self.orm = [255u8, 128, 0, 255].repeat((size * size) as usize);
        self.nrm = [128u8, 128, 255, 255].repeat((size * size) as usize);
        self.realloc = true;
        self.dirty = Some([0, 0, size, size]);
    }
    pub fn mark(&mut self, r: [u32; 4]) {
        self.dirty = Some(match self.dirty {
            Some(d) => [d[0].min(r[0]), d[1].min(r[1]), d[2].max(r[2]), d[3].max(r[3])],
            None => r,
        });
    }
}

pub type Shared<T> = Arc<Mutex<T>>;

/// Everything the app shares with the GPU across frames.
#[derive(Clone, Default)]
pub struct Scene {
    pub target: Shared<MeshBuf>,
    pub edit: Shared<MeshBuf>,
    pub lines: Shared<MeshBuf>,
    pub tex: Shared<TexBuf>,
}

/// Per-draw shader inputs (std140-compatible: one mat4 + six vec4).
#[derive(Clone, Copy)]
pub struct Uniforms {
    pub view_proj: [f32; 16],
    pub eye: [f32; 3],
    /// World distance every vertex is pulled toward the eye (lets overlays sit on the surface).
    pub bias: f32,
    pub light: [f32; 3],
    pub light_power: f32,
    pub tint: [f32; 4],
    pub mode: Mode,
    pub lit: bool,
    pub flip_green: bool,
    pub normal_strength: f32,
    pub ambient: f32,
    pub exposure: f32,
    pub ao_strength: f32,
    pub viewport: [f32; 2],
}
impl Uniforms {
    fn pack(&self) -> [f32; 44] {
        let mut o = [0f32; 44];
        o[..16].copy_from_slice(&self.view_proj);
        o[16..19].copy_from_slice(&self.eye);
        o[19] = self.bias;
        o[20..23].copy_from_slice(&self.light);
        o[23] = self.light_power;
        o[24..28].copy_from_slice(&self.tint);
        o[28] = self.mode as u32 as f32;
        o[29] = self.lit as u32 as f32;
        o[30] = self.flip_green as u32 as f32;
        o[31] = self.normal_strength;
        o[33] = self.ambient;
        o[34] = self.exposure;
        o[35] = self.ao_strength;
        o[36] = self.viewport[0];
        o[37] = self.viewport[1];
        o
    }
}

/// What to draw this frame.
#[derive(Clone, Copy)]
pub struct Draw {
    pub target: Option<Uniforms>,
    pub edit: Option<(Uniforms, bool)>, // (uniforms, translucent)
    pub lines: Option<(Uniforms, bool)>, // (uniforms, x-ray: ignore depth)
}

struct Slot {
    ubuf: wgpu::Buffer,
    ubg: wgpu::BindGroup,
    vbuf: Option<(wgpu::Buffer, u64)>,
    ibuf: Option<(wgpu::Buffer, u64)>,
    verts: u32,
    idx: u32,
}

struct Gpu {
    mesh_opaque: wgpu::RenderPipeline,
    mesh_blend: wgpu::RenderPipeline,
    line_depth: wgpu::RenderPipeline,
    line_xray: wgpu::RenderPipeline,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    white: wgpu::BindGroup,
    tex: Option<(wgpu::BindGroup, [wgpu::Texture; 3], u32)>,
    slots: [Slot; 4], // target, edit, lines, lines(x-ray copy of uniforms)
}

const SHADER: &str = r#"
struct U {
  vp: mat4x4<f32>,
  eye: vec4<f32>,
  light: vec4<f32>,
  tint: vec4<f32>,
  p1: vec4<f32>,
  p2: vec4<f32>,
  view: vec4<f32>,
  pad: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var t_col: texture_2d<f32>;
@group(1) @binding(1) var t_orm: texture_2d<f32>;
@group(1) @binding(2) var t_nrm: texture_2d<f32>;
@group(1) @binding(3) var smp: sampler;

struct VOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) wpos: vec3<f32>,
  @location(1) nrm: vec3<f32>,
  @location(2) uv: vec2<f32>,
  @location(3) col: vec4<f32>,
};

fn pull(p: vec3<f32>) -> vec3<f32> {
  let d = u.eye.xyz - p;
  let l = length(d);
  if (l < 1e-6) { return p; }
  return p + d / l * u.eye.w;
}

@vertex
fn vs_mesh(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) col: vec4<f32>) -> VOut {
  var o: VOut;
  o.clip = u.vp * vec4<f32>(pull(pos), 1.0);
  o.wpos = pos;
  o.nrm = nrm;
  o.uv = uv;
  o.col = col;
  return o;
}

fn lin(c: vec3<f32>) -> vec3<f32> { return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2)); }
fn gam(c: vec3<f32>) -> vec3<f32> { return pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)); }
fn aces(x: vec3<f32>) -> vec3<f32> {
  let a = x * (2.51 * x + 0.03);
  let b = x * (2.43 * x + 0.59) + 0.14;
  return clamp(a / b, vec3<f32>(0.0), vec3<f32>(1.0));
}
fn env(d: vec3<f32>) -> vec3<f32> {
  let t = clamp(d.y * 0.5 + 0.5, 0.0, 1.0);
  let horizon = vec3<f32>(0.55, 0.52, 0.5);
  return select(mix(vec3<f32>(0.12, 0.11, 0.1), horizon, t * 2.0), mix(horizon, vec3<f32>(0.62, 0.72, 0.9), t * 2.0 - 1.0), t > 0.5);
}

@fragment
fn fs_mesh(i: VOut, @builtin(front_facing) ff: bool) -> @location(0) vec4<f32> {
  let dp1 = dpdx(i.wpos);
  let dp2 = dpdy(i.wpos);
  let duv1 = dpdx(i.uv);
  let duv2 = dpdy(i.uv);
  let tuv = vec2<f32>(i.uv.x, 1.0 - i.uv.y);
  let tc = textureSample(t_col, smp, tuv);
  let to = textureSample(t_orm, smp, tuv);
  let tn = textureSample(t_nrm, smp, tuv);

  var n = i.nrm;
  if (dot(n, n) < 1e-10) { n = cross(dp1, dp2); }
  n = normalize(n);
  if (!ff) { n = -n; }
  let v = normalize(u.eye.xyz - i.wpos);
  let l = normalize(u.light.xyz);
  let mode = i32(u.p1.x + 0.5);
  var rgb = vec3<f32>(0.0);
  var a = 1.0;

  if (mode == 0) {
    // clay / matcap-like studio light
    var alb = lin(i.col.rgb) * lin(u.tint.rgb);
    alb = alb * mix(0.25, 1.0, i.col.a);
    if (!ff) { alb = alb * vec3<f32>(0.55, 0.35, 0.35); }
    let ndl = max(dot(n, l), 0.0);
    let h = normalize(l + v);
    let spec = pow(max(dot(n, h), 0.0), 48.0) * 0.18;
    let fill = max(dot(n, normalize(vec3<f32>(-l.x, 0.2, -l.z))), 0.0) * 0.18;
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.22;
    rgb = alb * (env(n) * 0.55 + vec3<f32>(ndl * 0.95 + fill)) + vec3<f32>(spec + rim);
    return vec4<f32>(gam(rgb), 1.0);
  } else if (mode == 1) {
    let s = 0.6 + 0.4 * abs(dot(n, v));
    rgb = lin(i.col.rgb) * s;
    a = i.col.a * u.tint.a;
    let g = gam(rgb);
    return vec4<f32>(g * a, a);
  } else if (mode == 2) {
    var s = 1.0;
    if (u.p1.y > 0.5) { s = 0.35 + 0.65 * max(dot(n, l), 0.0) + 0.15 * max(dot(n, v), 0.0); }
    rgb = lin(tc.rgb) * s;
    a = u.tint.a;
    return vec4<f32>(gam(rgb) * a, a);
  }

  // PBR (metal/rough GGX, tangent frame from screen derivatives)
  let dp2perp = cross(dp2, n);
  let dp1perp = cross(n, dp1);
  let T = dp2perp * duv1.x + dp1perp * duv2.x;
  let B = dp2perp * duv1.y + dp1perp * duv2.y;
  let m = max(dot(T, T), dot(B, B));
  var nn = n;
  if (m > 1e-24) {
    let inv = inverseSqrt(m);
    var nt = tn.xyz * 2.0 - 1.0;
    if (u.p1.z > 0.5) { nt.y = -nt.y; }
    nt = vec3<f32>(nt.xy * u.p1.w, max(nt.z, 0.05));
    nn = normalize(T * inv * nt.x + B * inv * nt.y + n * nt.z);
  }
  let albedo = lin(tc.rgb) * lin(u.tint.rgb);
  let ao = mix(1.0, to.r, u.p2.w);
  let rough = clamp(to.g, 0.04, 1.0);
  let metal = clamp(to.b, 0.0, 1.0);
  let f0 = mix(vec3<f32>(0.04), albedo, metal);
  let h = normalize(l + v);
  let ndl = max(dot(nn, l), 0.0);
  let ndv = max(dot(nn, v), 1e-3);
  let ndh = max(dot(nn, h), 0.0);
  let a2 = rough * rough * rough * rough;
  let dd = ndh * ndh * (a2 - 1.0) + 1.0;
  let D = a2 / (3.14159 * dd * dd);
  let k = (rough + 1.0) * (rough + 1.0) / 8.0;
  let G = (ndl / (ndl * (1.0 - k) + k)) * (ndv / (ndv * (1.0 - k) + k));
  let F = f0 + (1.0 - f0) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
  let spec = D * G * F / max(4.0 * ndl * ndv, 1e-3);
  let kd = (1.0 - F) * (1.0 - metal);
  let direct = (kd * albedo / 3.14159 + spec) * ndl * u.light.w;
  let fr = f0 + (max(vec3<f32>(1.0 - rough), f0) - f0) * pow(1.0 - ndv, 5.0);
  let r = reflect(-v, nn);
  let env_spec = mix(env(r), env(nn), rough * rough);
  let ambient = (albedo * (1.0 - metal) * env(nn) + env_spec * fr) * u.p2.y * ao;
  rgb = aces((direct + ambient) * u.p2.z);
  return vec4<f32>(pow(rgb, vec3<f32>(1.0 / 2.2)), 1.0);
}

struct LOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) col: vec4<f32>,
  @location(1) local: vec2<f32>,
  @location(2) kind: f32,
};

@vertex
fn vs_line(@location(0) a: vec3<f32>, @location(1) b: vec3<f32>, @location(2) corner: vec2<f32>, @location(3) col: vec4<f32>, @location(4) wk: vec2<f32>) -> LOut {
  let ca = u.vp * vec4<f32>(pull(a), 1.0);
  let cb = u.vp * vec4<f32>(pull(b), 1.0);
  var o: LOut;
  o.col = col;
  o.kind = wk.y;
  o.local = corner;
  let hv = u.view.xy * 0.5;
  if (ca.w < 1e-4 || cb.w < 1e-4) {
    o.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    return o;
  }
  if (wk.y > 0.5) {
    let off = corner * wk.x * 0.5 / hv;
    o.clip = ca + vec4<f32>(off * ca.w, 0.0, 0.0);
  } else {
    let sa = ca.xy / ca.w * hv;
    let sb = cb.xy / cb.w * hv;
    var d = sb - sa;
    if (dot(d, d) < 1e-8) { d = vec2<f32>(1.0, 0.0); }
    d = normalize(d);
    let nrm = vec2<f32>(-d.y, d.x);
    var c = ca;
    if (corner.x > 0.5) { c = cb; }
    let off = nrm * corner.y * wk.x * 0.5 / hv;
    o.clip = c + vec4<f32>(off * c.w, 0.0, 0.0);
  }
  return o;
}

@fragment
fn fs_line(i: LOut) -> @location(0) vec4<f32> {
  var a = i.col.a;
  if (i.kind > 0.5) {
    let r = length(i.local);
    if (r > 1.0) { discard; }
    a = a * clamp((1.0 - r) * 4.0, 0.0, 1.0);
  }
  return vec4<f32>(i.col.rgb * a, a);
}
"#;

const UNIFORM_BYTES: u64 = 48 * 4; // 44 used floats padded to a whole vec4 (+ spare)

/// Create the GPU resources once; call from `App::new` with the creation context's render state.
pub fn init(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("topocraft"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let u_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("tc_uniform"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { multisampled: false, sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2 },
        count: None,
    };
    let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("tc_tex"),
        entries: &[
            tex_entry(0),
            tex_entry(1),
            tex_entry(2),
            wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("tc_layout"), bind_group_layouts: &[Some(&u_layout), Some(&tex_layout)], immediate_size: 0 });
    let premul = wgpu::BlendState {
        color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
    };
    let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];
    let line_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Float32x2];
    let pipe = |label: &str, line: bool, blend: bool, write: bool, compare: wgpu::CompareFunction| {
        let attrs: &[wgpu::VertexAttribute] = if line { &line_attrs } else { &mesh_attrs };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(if line { "vs_line" } else { "vs_mesh" }),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: ((if line { LINE_STRIDE } else { MESH_STRIDE }) * 4) as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: attrs,
                })],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(if line { "fs_line" } else { "fs_mesh" }),
                targets: &[Some(wgpu::ColorTargetState { format: rs.target_format, blend: blend.then_some(premul), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    use wgpu::CompareFunction::*;
    let mesh_opaque = pipe("tc_mesh", false, false, true, Less);
    let mesh_blend = pipe("tc_mesh_blend", false, true, false, LessEqual);
    let line_depth = pipe("tc_line", true, true, false, LessEqual);
    let line_xray = pipe("tc_line_xray", true, true, false, Always);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("tc_sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let white_tex = make_textures(device, 1);
    for t in &white_tex {
        write_tex(&rs.queue, t, 1, &[255, 255, 255, 255], [0, 0, 1, 1]);
    }
    let white = tex_bind_group(device, &tex_layout, &sampler, &white_tex);
    let slot = || {
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("tc_u"), size: UNIFORM_BYTES, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let ubg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("tc_ubg"), layout: &u_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
        Slot { ubuf, ubg, vbuf: None, ibuf: None, verts: 0, idx: 0 }
    };
    let gpu = Gpu { mesh_opaque, mesh_blend, line_depth, line_xray, tex_layout, sampler, white, tex: None, slots: [slot(), slot(), slot(), slot()] };
    rs.renderer.write().callback_resources.insert(gpu);
}

fn make_textures(device: &wgpu::Device, size: u32) -> [wgpu::Texture; 3] {
    std::array::from_fn(|_| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tc_tex"),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    })
}

fn tex_bind_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, sampler: &wgpu::Sampler, t: &[wgpu::Texture; 3]) -> wgpu::BindGroup {
    let v: Vec<wgpu::TextureView> = t.iter().map(|t| t.create_view(&Default::default())).collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tc_tex_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&v[0]) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&v[1]) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&v[2]) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

/// Upload rectangle `r` of a full `size`-wide RGBA8 image.
fn write_tex(queue: &wgpu::Queue, t: &wgpu::Texture, size: u32, data: &[u8], r: [u32; 4]) {
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    if w == 0 || h == 0 {
        return;
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d { x: r[0], y: r[1], z: 0 }, aspect: wgpu::TextureAspect::All },
        &data[((r[1] * size + r[0]) * 4) as usize..],
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, slot: &mut Slot, m: &mut MeshBuf, line: bool) {
    if let Some((a, b)) = m.range.take() {
        match &slot.vbuf {
            Some((vb, cap)) if !m.dirty && (m.verts.len() * 4) as u64 <= *cap && b <= m.verts.len() => {
                queue.write_buffer(vb, (a * 4) as u64, bytemuck::cast_slice(&m.verts[a..b]));
                return;
            }
            _ => m.dirty = true,
        }
    }
    if !m.dirty {
        return;
    }
    m.dirty = false;
    let put = |buf: &mut Option<(wgpu::Buffer, u64)>, bytes: &[u8], usage: wgpu::BufferUsages| {
        if bytes.is_empty() {
            return;
        }
        match buf {
            Some((b, cap)) if *cap >= bytes.len() as u64 => queue.write_buffer(b, 0, bytes),
            _ => {
                let b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("tc_buf"), contents: bytes, usage: usage | wgpu::BufferUsages::COPY_DST });
                *buf = Some((b, bytes.len() as u64));
            }
        }
    };
    put(&mut slot.vbuf, bytemuck::cast_slice(&m.verts), wgpu::BufferUsages::VERTEX);
    put(&mut slot.ibuf, bytemuck::cast_slice(&m.idx), wgpu::BufferUsages::INDEX);
    slot.verts = (m.verts.len() / if line { LINE_STRIDE } else { MESH_STRIDE }) as u32;
    slot.idx = m.idx.len() as u32;
}

pub struct Callback {
    pub scene: Scene,
    pub draw: Draw,
}

impl egui_wgpu::CallbackTrait for Callback {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, _sd: &egui_wgpu::ScreenDescriptor, _enc: &mut wgpu::CommandEncoder, res: &mut egui_wgpu::CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(gpu) = res.get_mut::<Gpu>() else { return Vec::new() };
        upload(device, queue, &mut gpu.slots[0], &mut self.scene.target.lock().unwrap(), false);
        upload(device, queue, &mut gpu.slots[1], &mut self.scene.edit.lock().unwrap(), false);
        upload(device, queue, &mut gpu.slots[2], &mut self.scene.lines.lock().unwrap(), true);
        let uni = [self.draw.target, self.draw.edit.map(|e| e.0), self.draw.lines.map(|l| l.0)];
        for (k, u) in uni.iter().enumerate() {
            if let Some(u) = u {
                queue.write_buffer(&gpu.slots[k].ubuf, 0, bytemuck::cast_slice(&u.pack()));
            }
        }
        let mut t = self.scene.tex.lock().unwrap();
        if t.size > 0 {
            if t.realloc || gpu.tex.as_ref().map_or(true, |g| g.2 != t.size) {
                let tex = make_textures(device, t.size);
                let bg = tex_bind_group(device, &gpu.tex_layout, &gpu.sampler, &tex);
                gpu.tex = Some((bg, tex, t.size));
                t.realloc = false;
                t.dirty = Some([0, 0, t.size, t.size]);
            }
            if let (Some(r), Some((_, tex, size))) = (t.dirty.take(), &gpu.tex) {
                let r = [r[0].min(*size), r[1].min(*size), r[2].min(*size), r[3].min(*size)];
                write_tex(queue, &tex[0], *size, &t.col, r);
                write_tex(queue, &tex[1], *size, &t.orm, r);
                write_tex(queue, &tex[2], *size, &t.nrm, r);
            }
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, rp: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(gpu) = res.get::<Gpu>() else { return };
        let textured = gpu.tex.as_ref().map(|t| &t.0).unwrap_or(&gpu.white);
        let draw_mesh = |rp: &mut wgpu::RenderPass<'static>, slot: &Slot, pipe: &wgpu::RenderPipeline, tex: &wgpu::BindGroup| {
            let (Some((vb, _)), Some((ib, _))) = (&slot.vbuf, &slot.ibuf) else { return };
            if slot.idx == 0 {
                return;
            }
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, &slot.ubg, &[]);
            rp.set_bind_group(1, tex, &[]);
            rp.set_vertex_buffer(0, vb.slice(..));
            rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..slot.idx, 0, 0..1);
        };
        if self.draw.target.is_some() {
            draw_mesh(rp, &gpu.slots[0], &gpu.mesh_opaque, &gpu.white);
        }
        if let Some((u, blend)) = self.draw.edit {
            let tex = if matches!(u.mode, Mode::Texture | Mode::Pbr) { textured } else { &gpu.white };
            draw_mesh(rp, &gpu.slots[1], if blend { &gpu.mesh_blend } else { &gpu.mesh_opaque }, tex);
        }
        if let Some((_, xray)) = self.draw.lines {
            let s = &gpu.slots[2];
            if let Some((vb, _)) = &s.vbuf {
                if s.verts > 0 {
                    rp.set_pipeline(if xray { &gpu.line_xray } else { &gpu.line_depth });
                    rp.set_bind_group(0, &s.ubg, &[]);
                    rp.set_bind_group(1, &gpu.white, &[]);
                    rp.set_vertex_buffer(0, vb.slice(..));
                    rp.draw(0..s.verts, 0..1);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- CPU-side builders

/// Append one screen-space line (6 vertices) from `a` to `b`, `width` in points.
pub fn push_line(out: &mut Vec<f32>, a: [f32; 3], b: [f32; 3], col: [f32; 4], width: f32) {
    for (cx, cy) in [(0.0, -1.0), (1.0, -1.0), (1.0, 1.0), (0.0, -1.0), (1.0, 1.0), (0.0, 1.0)] {
        out.extend_from_slice(&a);
        out.extend_from_slice(&b);
        out.extend_from_slice(&[cx, cy]);
        out.extend_from_slice(&col);
        out.extend_from_slice(&[width, 0.0]);
    }
}

/// Append one round screen-space point, `size` in points.
pub fn push_point(out: &mut Vec<f32>, p: [f32; 3], col: [f32; 4], size: f32) {
    for (cx, cy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        out.extend_from_slice(&p);
        out.extend_from_slice(&p);
        out.extend_from_slice(&[cx, cy]);
        out.extend_from_slice(&col);
        out.extend_from_slice(&[size, 1.0]);
    }
}

/// Column-major view-projection matching `app::View` (right-handed, depth 0..1).
pub fn view_proj(eye: [f32; 3], right: [f32; 3], up: [f32; 3], fwd: [f32; 3], fovy: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let back = [-fwd[0], -fwd[1], -fwd[2]];
    // view matrix rows
    let v = [
        [right[0], right[1], right[2], -dot(right, eye)],
        [up[0], up[1], up[2], -dot(up, eye)],
        [back[0], back[1], back[2], -dot(back, eye)],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let f = 1.0 / (fovy * 0.5).tan();
    let p = [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, far / (near - far), near * far / (near - far)],
        [0.0, 0.0, -1.0, 0.0],
    ];
    let mut out = [0f32; 16];
    for r in 0..4 {
        for c in 0..4 {
            let s: f32 = (0..4).map(|k| p[r][k] * v[k][c]).sum();
            out[c * 4 + r] = s;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_proj_centres_the_target_and_maps_depth_into_0_1() {
        let m = view_proj([0.0, 0.0, 5.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0], 0.8, 1.5, 0.1, 100.0);
        let mul = |p: [f32; 4]| -> [f32; 4] { std::array::from_fn(|r| (0..4).map(|c| m[c * 4 + r] * p[c]).sum()) };
        let c = mul([0.0, 0.0, 0.0, 1.0]);
        assert!(c[0].abs() < 1e-5 && c[1].abs() < 1e-5);
        assert!((c[3] - 5.0).abs() < 1e-4);
        let z = c[2] / c[3];
        assert!(z > 0.0 && z < 1.0);
        // a point to the right projects to positive x
        assert!(mul([1.0, 0.0, 0.0, 1.0])[0] > 0.0);
    }
}
