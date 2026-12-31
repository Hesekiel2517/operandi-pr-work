//! A morph cage's lines in the 3D view (MCG-08, MCG-09): the morphed mesh's
//! edges and the lines from each moved point's old place to its new one,
//! drawn through the item-kind hook (item_kinds_gpu.rs) in the blended pass.
//! The card widens each line and tests every sample against the scene's
//! depth, so a list only holds the two ends of each line, in the item's own
//! space: moving the item sends nothing. The cage's fill is an
//! `onion_gpu::Renderer` of kind [`FILL`].
use crate::item_kinds_gpu::{Frame, KindRenderer, Targets};
use egui_wgpu::wgpu::{self, util::DeviceExt};
use std::collections::HashMap;
use std::sync::Arc;

/// The item kind names for `KindDraw::kind`.
pub const FILL: &str = "morph.cage.fill";
pub const LINES: &str = "morph.cage.lines";

/// A line on the card: its two ends, three `f32` each.
const LINE_BYTES: u64 = 24;
/// The camera, the item's matrix, the color, then the width and the
/// picture's size in pixels.
const UNIFORM_FLOATS: usize = 24 + 16 + 4 + 4;

/// Lines in an item's own space.
#[derive(Default)]
pub struct LineList(Vec<u8>);

impl LineList {
    pub fn push(&mut self, a: glam::DVec3, b: glam::DVec3) {
        for v in a.to_array().into_iter().chain(b.to_array()) {
            self.0.extend_from_slice(&(v as f32).to_le_bytes());
        }
    }

    pub fn len(&self) -> usize {
        self.0.len() / LINE_BYTES as usize
    }
}

/// One item's lines in one color.
pub struct Payload {
    pub lines: Arc<LineList>,
    pub color: [f32; 4],
}

const SHADER: &str = r#"
struct Camera { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, forward: vec4<f32>, params: vec4<f32>, view: vec4<f32> };
struct Frame { cam: Camera, world: mat4x4<f32>, color: vec4<f32>, size: vec4<f32> };
@group(0) @binding(0) var<uniform> frame: Frame;
//{textures}

// A place in the item as (right, up, distance) from the eye.
fn seen(p: vec3<f32>) -> vec3<f32> {
  let d = (frame.world * vec4<f32>(p, 1.0)).xyz - frame.cam.eye.xyz;
  return vec3<f32>(dot(d, frame.cam.right.xyz), dot(d, frame.cam.up.xyz), dot(d, frame.cam.forward.xyz));
}

fn clip(v: vec3<f32>) -> vec4<f32> {
  let cam = frame.cam;
  // right.w and up.w slide the picture on screen (`camera_uniform`).
  let slid = vec2<f32>(cam.right.w, cam.up.w);
  if (cam.params.z > 0.5) {
    return vec4<f32>(v.xy * cam.params.xy + slid * v.z, v.z - cam.params.w, v.z);
  }
  return vec4<f32>(v.xy * cam.params.xy + slid, (v.z + cam.eye.w) / cam.params.w, 1.0);
}

@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) a: vec3<f32>, @location(1) b: vec3<f32>) -> @builtin(position) vec4<f32> {
  var from_eye = array<vec3<f32>, 2>(seen(a), seen(b));
  // In perspective the part behind the eye is cut off.
  if (frame.cam.params.z > 0.5) {
    let near = frame.cam.params.w * 1.001;
    let p = from_eye[0];
    let q = from_eye[1];
    if (p.z < near && q.z < near) { return vec4<f32>(2.0, 2.0, 2.0, 1.0); }
    if (p.z < near) { from_eye[0] = mix(p, q, (near - p.z) / (q.z - p.z)); }
    if (q.z < near) { from_eye[1] = mix(q, p, (near - q.z) / (p.z - q.z)); }
  }
  let start = clip(from_eye[0]);
  let end = clip(from_eye[1]);
  let half_size = frame.size.yz * 0.5;
  let along = (end.xy / end.w - start.xy / start.w) * half_size;
  let long = length(along);
  let dir = select(vec2<f32>(1.0, 0.0), along / max(long, 1e-6), long > 1e-6);
  var corners = array<vec2<f32>, 6>(
    vec2<f32>(0.0, -1.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(1.0, -1.0));
  let corner = corners[i];
  var out = select(start, end, corner.x > 0.5);
  let aside = vec2<f32>(-dir.y, dir.x) * corner.y * frame.size.x * 0.5;
  out = vec4<f32>(out.xy + aside / half_size * out.w, out.z, out.w);
  return out;
}

// A line lying on a surface shows: it is pulled toward the eye by a share
// of the distance.
const PULL: f32 = 0.9995;
const ROUNDING: f32 = 1e-6;

@fragment fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
  let line = 1.0 - at.z;
  let share = select(1.0, PULL, frame.cam.params.z > 0.5);
  let pull = select(0.0005, 0.0, frame.cam.params.z > 0.5) * frame.cam.forward.w;
  var shown = 0.0;
  for (var part = 0; part < PARTS; part++) {
    let scene = 1.0 - textureLoad(scene_depth, vec2<i32>(at.xy), part);
    if (line + pull + ROUNDING >= scene * share) { shown += 1.0; }
  }
  if (shown == 0.0) { discard; }
  let alpha = frame.color.a * shown / f32(PARTS);
  return vec4<f32>(frame.color.rgb * alpha, alpha);
}
"#;

fn source(samples: u32) -> String {
    let depth = if samples > 1 {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    SHADER.replace(
        "//{textures}",
        &format!("@group(0) @binding(1) var scene_depth: {depth};\nconst PARTS: i32 = {samples};"),
    )
}

struct Pipeline {
    lines: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl Pipeline {
    fn new(device: &wgpu::Device, targets: Targets) -> Self {
        const LABEL: Option<&str> = Some("Operandi morph cage");
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: LABEL,
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: targets.samples > 1,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: LABEL,
            source: wgpu::ShaderSource::Wgsl(source(targets.samples).into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: LABEL,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let lines = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: LABEL,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: LINE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: targets.color,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: targets.samples,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        });
        Self { lines, layout }
    }
}

/// One item's lines as this frame draws them in one view.
struct Prepared {
    group: wgpu::BindGroup,
    /// Its list in `Renderer::lists`.
    list: usize,
}

/// A list on the card, held so a later one can't take its address.
struct Resident {
    lines: Arc<LineList>,
    buffer: wgpu::Buffer,
}

pub struct Renderer {
    targets: Targets,
    /// Made the first time there is a cage to draw.
    pipeline: Option<Pipeline>,
    /// The lists on the card, by address.
    lists: HashMap<usize, Resident>,
    prepared: HashMap<u32, Vec<Prepared>>,
}

impl Renderer {
    pub fn new(targets: Targets) -> Self {
        Self {
            targets,
            pipeline: None,
            lists: HashMap::new(),
            prepared: HashMap::new(),
        }
    }

    /// A different sample count uses the same uploaded lines.
    pub(crate) fn take_scene_assets(&mut self, previous: &mut Self) {
        self.lists = std::mem::take(&mut previous.lists);
        self.prepared.clear();
    }

    pub(crate) fn forget_view(&mut self, view: u32) {
        self.prepared.remove(&view);
        self.let_go();
    }

    /// Lists no view draws leave the card.
    fn let_go(&mut self) {
        let prepared = &self.prepared;
        self.lists
            .retain(|key, _| prepared.values().flatten().any(|p| p.list == *key));
    }
}

fn uniform(frame: &Frame<'_>, world: glam::DMat4, color: [f32; 4]) -> Vec<u8> {
    let [width, height] = frame.size.map(|v| v as f32);
    // The plain wire's width is in points, as the view's size is.
    let points = frame.camera[20].max(1.);
    let mut floats = Vec::with_capacity(UNIFORM_FLOATS);
    floats.extend(frame.camera);
    floats.extend(world.as_mat4().to_cols_array());
    floats.extend(color);
    floats.extend([frame.camera[22] * width / points, width, height, 0.]);
    floats.iter().flat_map(|f| f.to_le_bytes()).collect()
}

impl KindRenderer for Renderer {
    fn kind(&self) -> &'static str {
        LINES
    }

    fn prepare(&mut self, frame: &Frame<'_>, _encoder: &mut wgpu::CommandEncoder) {
        let mut prepared = Vec::new();
        for draw in frame.items {
            let Some(payload) = draw.payload.downcast_ref::<Payload>() else {
                continue;
            };
            let bytes = payload.lines.0.len() as u64;
            // More than one buffer can hold: show none rather than fail.
            if bytes == 0 || bytes > frame.device.limits().max_buffer_size {
                continue;
            }
            let pipeline = self
                .pipeline
                .get_or_insert_with(|| Pipeline::new(frame.device, self.targets));
            let list = Arc::as_ptr(&payload.lines) as usize;
            self.lists.entry(list).or_insert_with(|| Resident {
                lines: payload.lines.clone(),
                buffer: frame
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Operandi morph cage lines"),
                        contents: &payload.lines.0,
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            });
            let uniform = frame
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Operandi morph cage"),
                    contents: &uniform(frame, draw.world, payload.color),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let group = frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Operandi morph cage"),
                layout: &pipeline.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(frame.depth),
                    },
                ],
            });
            prepared.push(Prepared { group, list });
        }
        if prepared.is_empty() {
            self.prepared.remove(&frame.view);
        } else {
            self.prepared.insert(frame.view, prepared);
        }
        self.let_go();
    }

    fn draw_blended(&self, pass: &mut wgpu::RenderPass<'_>, view: u32) {
        let (Some(prepared), Some(pipeline)) = (self.prepared.get(&view), &self.pipeline) else {
            return;
        };
        pass.set_pipeline(&pipeline.lines);
        for draw in prepared {
            let Some(list) = self.lists.get(&draw.list) else {
                continue;
            };
            pass.set_bind_group(0, &draw.group, &[]);
            pass.set_vertex_buffer(0, list.buffer.slice(..));
            pass.draw(0..6, 0..list.lines.len() as u32);
        }
    }

    fn blends(&self, view: u32) -> bool {
        self.prepared.contains_key(&view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_compiles_for_every_sample_count() {
        for samples in [1, 4] {
            crate::material_gpu::valid(&source(samples)).expect("the lines' shader validates");
        }
    }

    #[test]
    fn a_list_holds_two_ends_a_line() {
        let mut lines = LineList::default();
        lines.push(glam::DVec3::ZERO, glam::DVec3::ONE);
        lines.push(glam::DVec3::ONE, glam::DVec3::X);
        assert_eq!((lines.len(), lines.0.len()), (2, 48));
    }
}
