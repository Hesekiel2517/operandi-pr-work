//! Gaussian Splats in the viewport (splat_item.rs, splat_cloud.rs in the
//! core), drawn through the item-kind hook (item_kinds_gpu.rs) in the
//! blended pass after every surface.
//!
//! The method is Leonard Billeke's GSplatKit for Modo (MIT, his own code),
//! moved from GLSL 1.20 to WGSL: one quad per splat spanned by its two
//! largest covariance axes, a Gaussian falloff in the fragment shader,
//! drawn back to front with premultiplied alpha. Splats smaller than a
//! couple of pixels are widened and faded by the same area (no grainy
//! dots), view-dependent colour comes from SH band 1, and grading
//! (exposure, gamma, saturation, tint) runs in the shader.
//!
//! The back-to-front order (splat_sort.rs) is made on a worker thread and
//! swapped in a frame or two later, as in the kit: a few frames of slightly
//! stale order don't show, a hitch does. A reversed view re-sorts at once,
//! or the cloud draws inside out.
//!
//! Unlike the Modo kit, splats behind a mesh are hidden: the shader tests
//! the scene's depth.
use crate::item_kinds_gpu::{Frame, KindDraw, KindRenderer, Targets};
use crate::splat_cache::SplatData;
use egui_wgpu::wgpu::{self, util::DeviceExt};
use glam::{DMat4, Mat4, Vec3, Vec4};
use operandi_core::splat_filter::SplatFilters;
use operandi_core::splat_item::SplatItem;
use operandi_core::splat_sort::{self, SortCull};
use std::collections::HashMap;
use std::sync::{Arc, mpsc};

/// The item kind name for [`KindDraw::kind`].
pub const KIND: &str = "splats.gaussian";

/// Bytes per splat on the graphics card (seven `vec4<f32>`).
const SPLAT_BYTES: u64 = 7 * 16;

/// What a Gaussian Splats item draws: its settings, its read cloud, and
/// the floater filter's neighbour distances once worked out.
pub struct Payload {
    pub splats: SplatItem,
    pub data: Arc<SplatData>,
    pub isolation: Option<Arc<Vec<f32>>>,
}

/// One cloud on the graphics card, kept while it is drawn.
struct Resident {
    buffer: wgpu::Buffer,
    used: u64,
}

/// The shown splats of one item, for its settings.
struct Visible {
    data: usize,
    filters: SplatFilters,
    with_isolation: bool,
    list: Arc<Vec<u32>>,
}

/// A finished sort, and what it was made for.
struct SortResult {
    order: Vec<u32>,
    list: usize,
    forward: Vec3,
    eye: Vec3,
}

/// One item's order in one view.
struct Sorting {
    buffer: wgpu::Buffer,
    capacity: u64,
    count: u32,
    /// The shown list, view direction and eye (item space) the order was
    /// made for.
    made_for: Option<(usize, Vec3, Vec3)>,
    pending: Option<mpsc::Receiver<SortResult>>,
}

struct Prepared {
    draws: Vec<(wgpu::BindGroup, u32)>,
}

pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    resident: HashMap<usize, (Arc<SplatData>, Resident)>,
    visible: HashMap<u64, Visible>,
    sorting: HashMap<(u32, u64), Sorting>,
    prepared: HashMap<u32, Prepared>,
    frame: u64,
}

const SHADER: &str = r#"
struct Camera { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, params: vec4<f32>, view: vec4<f32> };
struct Params {
  // Item space to world.
  world: mat4x4<f32>,
  // The camera's eye in item space (view-dependent colour).
  eye_item: vec4<f32>,
  // (softness, opacity, exposure, gamma)
  look: vec4<f32>,
  // (saturation, SH on, smooth pixels, min pixels)
  grade: vec4<f32>,
  tint: vec4<f32>,
  // (target width, height in pixels, -, -)
  target_size: vec4<f32>,
};
struct Splat {
  // centre, alpha
  a: vec4<f32>,
  u: vec4<f32>,
  v: vec4<f32>,
  rgb: vec4<f32>,
  // SH band 1, one coefficient each: rgb
  sh0: vec4<f32>,
  sh1: vec4<f32>,
  sh2: vec4<f32>,
};
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<uniform> prm: Params;
@group(0) @binding(2) var<storage, read> splats: array<Splat>;
@group(0) @binding(3) var<storage, read> order: array<u32>;
//{depth_binding}

const SH_C1: f32 = 0.4886025119029199;

fn project(p: vec3<f32>) -> vec4<f32> {
  let d = p - cam.eye.xyz;
  let z = dot(d, cam.forward.xyz);
  // right.w and up.w slide the picture on screen (`camera_uniform`).
  let w = select(1.0, z, cam.params.z > 0.5);
  let x = dot(d, cam.right.xyz) * cam.params.x + cam.right.w * w;
  let y = dot(d, cam.up.xyz) * cam.params.y + cam.up.w * w;
  if (cam.params.z > 0.5) { return vec4<f32>(x, y, z - cam.params.w, z); }
  return vec4<f32>(x, y, (z + cam.eye.w) / cam.params.w, 1.0);
}

struct Out {
  @builtin(position) position: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) color: vec4<f32>,
};

@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> Out {
  var corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
  let s = splats[order[ii]];
  let c = corners[vi];
  let centre = (prm.world * vec4<f32>(s.a.xyz, 1.0)).xyz;
  let u = (prm.world * vec4<f32>(s.u.xyz, 0.0)).xyz;
  let v = (prm.world * vec4<f32>(s.v.xyz, 0.0)).xyz;
  // Splats below a couple of pixels flicker and look grainy: widen them
  // to a minimum footprint and fade them by the same area, so the light
  // they add stays put.
  let w = max(project(centre).w, 1e-4);
  let px = length(u) * cam.params.y * prm.target_size.y * 0.5 / w;
  var f = 1.0;
  if (prm.grade.z > 0.0 && px > 1e-6 && px < prm.grade.z) { f = prm.grade.z / px; }
  var fade = 1.0 / (f * f);
  // Tiny-splat culling fades in the band around its threshold, so
  // splats don't pop.
  if (prm.grade.w > 0.0) { fade = fade * smoothstep(prm.grade.w * 0.75, prm.grade.w * 1.25, px); }
  var col = s.rgb.xyz;
  if (prm.grade.y > 0.5) {
    let d = normalize(s.a.xyz - prm.eye_item.xyz);
    col = col + SH_C1 * (-d.y * s.sh0.xyz + d.z * s.sh1.xyz - d.x * s.sh2.xyz);
  }
  var out: Out;
  out.position = project(centre + (c.x * u + c.y * v) * f);
  out.uv = c;
  out.color = vec4<f32>(max(col, vec3<f32>(0.0)), s.a.w * fade);
  return out;
}

@fragment fn fs(in: Out) -> @location(0) vec4<f32> {
  let r2 = dot(in.uv, in.uv);
  if (r2 > 1.0) { discard; }
  // Behind the scene's surfaces: hidden.
  let d = scene_depth(vec2<i32>(in.position.xy));
  if (d < 1.0 && in.position.z > d) { discard; }
  let a = min(exp(-prm.look.x * r2) * in.color.a * prm.look.y, 1.0);
  if (a < 0.004) { discard; }
  var c = in.color.rgb * prm.look.z * prm.tint.rgb;
  let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
  c = mix(vec3<f32>(l), c, prm.grade.x);
  c = pow(max(c, vec3<f32>(0.0)), vec3<f32>(prm.look.w));
  // Splat colours are display colours already (trained on photos).
  return vec4<f32>(c * a, a);
}
"#;

const DEPTH_SINGLE: &str = r#"
@group(0) @binding(4) var depth_texture: texture_depth_2d;
fn scene_depth(p: vec2<i32>) -> f32 { return textureLoad(depth_texture, p, 0); }
"#;
const DEPTH_MULTI: &str = r#"
@group(0) @binding(4) var depth_texture: texture_depth_multisampled_2d;
fn scene_depth(p: vec2<i32>) -> f32 { return textureLoad(depth_texture, p, 0); }
"#;

/// The view camera (`gpu_scene::camera_uniform`) as item-space-to-view
/// and projection matrices for the depth sort, plus the eye and view
/// direction in item space.
pub(crate) struct ViewOfItem {
    pub model_view: Mat4,
    pub projection: Mat4,
    pub eye: Vec3,
    pub forward: Vec3,
}

pub(crate) fn view_of_item(camera: &[f32; 24], world: DMat4) -> ViewOfItem {
    let v =
        |i: usize| glam::DVec3::new(camera[i].into(), camera[i + 1].into(), camera[i + 2].into());
    let (eye, right, up, forward) = (v(0), v(4), v(8), v(12));
    // Camera looking down -Z: rows right, up, -forward.
    let view = DMat4::from_cols(
        glam::DVec4::new(right.x, up.x, -forward.x, 0.0),
        glam::DVec4::new(right.y, up.y, -forward.y, 0.0),
        glam::DVec4::new(right.z, up.z, -forward.z, 0.0),
        glam::DVec4::new(-right.dot(eye), -up.dot(eye), forward.dot(eye), 1.0),
    );
    let (sx, sy, perspective) = (camera[16], camera[17], camera[18] > 0.5);
    // How far the picture is slid on screen.
    let (slid_x, slid_y) = (camera[7], camera[11]);
    let projection = if perspective {
        Mat4::from_cols(
            Vec4::new(sx, 0.0, 0.0, 0.0),
            Vec4::new(0.0, sy, 0.0, 0.0),
            Vec4::new(-slid_x, -slid_y, -1.0, -1.0),
            Vec4::new(0.0, 0.0, 0.0, 0.0),
        )
    } else {
        Mat4::from_cols(
            Vec4::new(sx, 0.0, 0.0, 0.0),
            Vec4::new(0.0, sy, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 1.0, 0.0),
            Vec4::new(slid_x, slid_y, 0.0, 1.0),
        )
    };
    let item_from_world = if world.determinant().abs() > 1e-300 {
        world.inverse()
    } else {
        DMat4::IDENTITY
    };
    ViewOfItem {
        model_view: (view * world).as_mat4(),
        projection,
        eye: item_from_world.transform_point3(eye).as_vec3(),
        forward: item_from_world
            .transform_vector3(forward)
            .normalize_or_zero()
            .as_vec3(),
    }
}

/// The cloud's splats as the shader reads them.
fn splat_bytes(data: &SplatData, count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(count * SPLAT_BYTES as usize);
    for s in data.cloud.splats.iter().take(count) {
        let rows: [[f32; 4]; 7] = [
            [s.position.x, s.position.y, s.position.z, s.alpha],
            [s.axis_u.x, s.axis_u.y, s.axis_u.z, 0.0],
            [s.axis_v.x, s.axis_v.y, s.axis_v.z, 0.0],
            [s.rgb.x, s.rgb.y, s.rgb.z, 1.0],
            [s.sh1[0], s.sh1[1], s.sh1[2], 0.0],
            [s.sh1[3], s.sh1[4], s.sh1[5], 0.0],
            [s.sh1[6], s.sh1[7], s.sh1[8], 0.0],
        ];
        for f in rows.as_flattened() {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

fn params_bytes(frame: &Frame<'_>, draw: &KindDraw, s: &SplatItem, eye: Vec3) -> Vec<u8> {
    let rows: Vec<f32> = [
        draw.world.as_mat4().to_cols_array().to_vec(),
        vec![eye.x, eye.y, eye.z, 1.0],
        vec![
            s.softness as f32,
            s.opacity as f32,
            s.exposure as f32,
            s.gamma as f32,
        ],
        vec![
            s.saturation as f32,
            if s.use_sh { 1.0 } else { 0.0 },
            s.smooth_pixels as f32,
            s.min_pixels as f32,
        ],
        vec![s.tint[0] as f32, s.tint[1] as f32, s.tint[2] as f32, 1.0],
        vec![frame.size[0] as f32, frame.size[1] as f32, 0.0, 0.0],
    ]
    .concat();
    rows.iter().flat_map(|f| f.to_le_bytes()).collect()
}

impl Renderer {
    /// A different sample count uses the same uploaded scene assets.
    pub(crate) fn take_scene_assets(&mut self, previous: &mut Self) {
        self.resident = std::mem::take(&mut previous.resident);
        self.visible = std::mem::take(&mut previous.visible);
        self.sorting = std::mem::take(&mut previous.sorting);
        self.prepared = std::mem::take(&mut previous.prepared);
        self.frame = std::mem::take(&mut previous.frame);
    }

    pub(crate) fn forget_view(&mut self, view: u32) {
        self.prepared.remove(&view);
        self.sorting.retain(|(id, _), _| *id != view);
    }

    pub fn new(device: &wgpu::Device, targets: Targets) -> Self {
        let multi = targets.samples > 1;
        let source = SHADER.replace(
            "//{depth_binding}",
            if multi { DEPTH_MULTI } else { DEPTH_SINGLE },
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi Gaussian splats shader"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi Gaussian splats"),
            entries: &[
                buffer(0, wgpu::BufferBindingType::Uniform),
                buffer(1, wgpu::BufferBindingType::Uniform),
                buffer(2, storage),
                buffer(3, storage),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: multi,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi Gaussian splats"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Operandi Gaussian splats"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: targets.color,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            // Splats have no facing.
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: targets.samples,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            layout,
            resident: HashMap::new(),
            visible: HashMap::new(),
            sorting: HashMap::new(),
            prepared: HashMap::new(),
            frame: 0,
        }
    }

    /// Item `item`'s shown splats for its settings, worked out again only
    /// when the cloud or the cleanup changed.
    fn visible(&mut self, item: u64, p: &Payload) -> Arc<Vec<u32>> {
        let data = Arc::as_ptr(&p.data) as usize;
        let filters = p.splats.filters();
        let isolation = p.isolation.as_deref().filter(|_| filters.needs_isolation());
        let with_isolation = isolation.is_some();
        if let Some(v) = self.visible.get(&item)
            && v.data == data
            && v.filters == filters
            && v.with_isolation == with_isolation
        {
            return v.list.clone();
        }
        let list = Arc::new(filters.visible(&p.data.cloud.splats, isolation.map(|v| &v[..])));
        self.visible.insert(
            item,
            Visible {
                data,
                filters,
                with_isolation,
                list: list.clone(),
            },
        );
        list
    }
}

/// True when the order made for `made` is stale for a view along
/// `forward` from `eye` (item space).
fn stale(made: (Vec3, Vec3), forward: Vec3, eye: Vec3, centre: Vec3) -> bool {
    let (f0, e0) = made;
    let reach = (e0 - centre).length().max(1e-6);
    splat_sort::needs_resort(f0, forward) || e0.distance(eye) > reach * 0.01
}

impl KindRenderer for Renderer {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn prepare(&mut self, frame: &Frame<'_>, _encoder: &mut wgpu::CommandEncoder) {
        self.frame += 1;
        let camera = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Operandi splat camera"),
                contents: &frame
                    .camera
                    .iter()
                    .flat_map(|f| f.to_le_bytes())
                    .collect::<Vec<u8>>(),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let limit = u64::from(frame.device.limits().max_storage_buffer_binding_size);
        let mut draws = Vec::new();
        for draw in frame.items {
            let Some(p) = draw.payload.downcast_ref::<Payload>() else {
                continue;
            };
            // A cloud bigger than one buffer may hold draws its first part
            // (lower Max Points to see it all).
            let count = (p.data.cloud.splats.len() as u64).min(limit / SPLAT_BYTES) as usize;
            if count == 0 {
                continue;
            }
            let mut list = self.visible(draw.item, p);
            if list.iter().any(|&i| i as usize >= count) {
                list = Arc::new(
                    list.iter()
                        .copied()
                        .filter(|&i| (i as usize) < count)
                        .collect(),
                );
            }
            let key = Arc::as_ptr(&p.data) as usize;
            let now = self.frame;
            let resident = &mut self
                .resident
                .entry(key)
                .or_insert_with(|| {
                    let buffer =
                        frame
                            .device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("Operandi splats"),
                                contents: &splat_bytes(&p.data, count),
                                usage: wgpu::BufferUsages::STORAGE,
                            });
                    (p.data.clone(), Resident { buffer, used: now })
                })
                .1;
            resident.used = now;
            let list_key = Arc::as_ptr(&list) as usize;
            let view = view_of_item(frame.camera, draw.world);
            let centre = p
                .splats
                .bounds
                .map_or(Vec3::ZERO, |[lo, hi]| ((lo + hi) * 0.5).as_vec3());
            let cull = SortCull {
                frustum: p.splats.frustum_cull,
                min_pixels: p.splats.min_pixels as f32,
                viewport_height: frame.size[1] as f32,
            };
            let sorting = self
                .sorting
                .entry((frame.view, draw.item))
                .or_insert_with(|| Sorting {
                    buffer: frame.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Operandi splat order"),
                        size: 4,
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }),
                    capacity: 4,
                    count: 0,
                    made_for: None,
                    pending: None,
                });
            // A finished background sort.
            let mut fresh: Option<SortResult> = None;
            if let Some(rx) = &sorting.pending {
                match rx.try_recv() {
                    Ok(r) => {
                        fresh = Some(r);
                        sorting.pending = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => sorting.pending = None,
                }
            }
            // A sort made for splats no longer shown is dropped.
            fresh = fresh.filter(|r| r.list == list_key);
            if let Some(r) = &fresh {
                sorting.made_for = Some((r.list, r.forward, r.eye));
            }
            let needs = match sorting.made_for {
                None => true,
                Some((l, f, e)) => l != list_key || stale((f, e), view.forward, view.eye, centre),
            };
            // Nothing to show yet, the shown splats changed, or the view
            // turned round: sort now. Otherwise in the background.
            let now_sort = needs
                && (sorting.made_for.is_none()
                    || sorting
                        .made_for
                        .is_some_and(|(l, f, _)| l != list_key || f.dot(view.forward) < 0.0));
            if now_sort {
                let order = splat_sort::back_to_front(
                    &p.data.positions,
                    &p.data.radii,
                    &list,
                    view.model_view,
                    view.projection,
                    cull,
                );
                sorting.pending = None;
                sorting.made_for = Some((list_key, view.forward, view.eye));
                fresh = Some(SortResult {
                    order,
                    list: list_key,
                    forward: view.forward,
                    eye: view.eye,
                });
            } else if needs && sorting.pending.is_none() {
                let (tx, rx) = mpsc::channel();
                let (data, list) = (p.data.clone(), list.clone());
                let (mv, pr, forward, eye) =
                    (view.model_view, view.projection, view.forward, view.eye);
                if std::thread::Builder::new()
                    .name("Operandi splat sort".into())
                    .spawn(move || {
                        let order = splat_sort::back_to_front(
                            &data.positions,
                            &data.radii,
                            &list,
                            mv,
                            pr,
                            cull,
                        );
                        let _ = tx.send(SortResult {
                            order,
                            list: Arc::as_ptr(&list) as usize,
                            forward,
                            eye,
                        });
                    })
                    .is_ok()
                {
                    sorting.pending = Some(rx);
                }
            }
            if let Some(r) = fresh {
                let bytes: Vec<u8> = r.order.iter().flat_map(|i| i.to_le_bytes()).collect();
                let size = (bytes.len() as u64).max(4);
                if size > sorting.capacity {
                    sorting.buffer = frame.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Operandi splat order"),
                        size: size.next_power_of_two().min(limit.max(size)),
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    sorting.capacity = sorting.buffer.size();
                }
                if !bytes.is_empty() {
                    frame.queue.write_buffer(&sorting.buffer, 0, &bytes);
                }
                sorting.count = r.order.len() as u32;
            }
            if sorting.count == 0 {
                continue;
            }
            let params = frame
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Operandi splat settings"),
                    contents: &params_bytes(frame, draw, &p.splats, view.eye),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let group = frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Operandi Gaussian splats"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: camera.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: resident.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: sorting.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(frame.depth),
                    },
                ],
            });
            draws.push((group, sorting.count));
        }
        self.prepared.insert(frame.view, Prepared { draws });
        // Clouds and orders not drawn for a while leave the card.
        let now = self.frame;
        // A deformed cloud nobody holds any more (a newer deformation
        // replaced it, splat_cache.rs) leaves at once: a drag of a
        // deformer's value makes one per result.
        self.resident.retain(|_, (data, r)| {
            r.used == now || (Arc::strong_count(data) > 1 && now.saturating_sub(r.used) < 120)
        });
        let shown: std::collections::HashSet<u64> = frame.items.iter().map(|d| d.item).collect();
        self.sorting
            .retain(|(v, item), _| *v != frame.view || shown.contains(item));
    }

    fn blends(&self, view: u32) -> bool {
        self.prepared
            .get(&view)
            .is_some_and(|p| !p.draws.is_empty())
    }

    fn draw_blended(&self, pass: &mut wgpu::RenderPass<'_>, view: u32) {
        let Some(p) = self.prepared.get(&view) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        for (group, count) in &p.draws {
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..6, 0..*count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_compiles_for_single_and_multisampled_depth() {
        for depth in [DEPTH_SINGLE, DEPTH_MULTI] {
            let source = SHADER.replace("//{depth_binding}", depth);
            crate::material_gpu::valid(&source).expect("the splat shader validates");
        }
    }

    #[test]
    fn the_sort_view_matches_the_viewport_camera() {
        // A camera at +5 Z looking down -Z (forward -Z), perspective.
        let mut camera = [0f32; 24];
        camera[0..3].copy_from_slice(&[0.0, 0.0, 5.0]);
        camera[4..7].copy_from_slice(&[1.0, 0.0, 0.0]);
        camera[8..11].copy_from_slice(&[0.0, 1.0, 0.0]);
        camera[12..15].copy_from_slice(&[0.0, 0.0, -1.0]);
        camera[16..20].copy_from_slice(&[1.5, 2.0, 1.0, 0.1]);
        // The item is moved 1 m along +X.
        let world = DMat4::from_translation(glam::DVec3::X);
        let v = view_of_item(&camera, world);
        assert!(v.eye.distance(Vec3::new(-1.0, 0.0, 5.0)) < 1e-6);
        assert!(v.forward.distance(-Vec3::Z) < 1e-6);
        // The item's origin is at world (1, 0, 0): view (1, 0, -5).
        let p = v.model_view * Vec4::new(0.0, 0.0, 0.0, 1.0);
        assert!(p.truncate().distance(Vec3::new(1.0, 0.0, -5.0)) < 1e-5);
        let clip = v.projection * p;
        assert!((clip.w - 5.0).abs() < 1e-5 && (clip.x - 1.5).abs() < 1e-5);
    }
}
