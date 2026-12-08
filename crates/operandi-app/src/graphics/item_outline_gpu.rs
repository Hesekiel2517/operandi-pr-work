//! Item mode's silhouette outline (UIC-316): a selected item shows only
//! its outer screen-space outline in the selection colour (UIC-01), and
//! the item under the pointer the same outline in the rollover colour.
//!
//! Two steps per view, only while something is outlined (gpu.rs `draw`):
//!
//! 1. A mask pass draws the outlined items' fills (resident runs and
//!    subdivision patches) into a two-channel mask, red for selected and
//!    green for the rollover, depth-tested against the scene's depth
//!    without writing it, so the mask is the part of each item that shows.
//!    With multisampling the mask is resolved, so its edges carry coverage.
//! 2. A full-screen pass in the read-only depth outline pass colours the
//!    pixels within `WIDTH_POINTS` outside the mask and its edge row, so
//!    interior edges keep their own colour and the outline is anti-aliased
//!    from the resolved coverage.
use egui_wgpu::wgpu;

/// The outline's width in points (scaled by pixels per point).
pub const WIDTH_POINTS: f32 = 2.0;
/// The mask: red = selected, green = rollover.
pub const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
/// The mask's fragment, part of the resident mesh shader (gpu.rs
/// `WORLD_SHADER`) and so of the patch shader too: whatever the vertex
/// stage, the covered samples take 1 in the pipeline's channel.
pub const MASK_ENTRY: &str = "fs_outline_mask";

/// The two mask pipelines (selected, rollover) for one vertex stage:
/// `buffers` as the fill it shadows, culled as the fill is, depth-tested
/// (nudged toward the eye as the wire is, so it never loses to the very
/// surface it covers) and not written.
pub fn mask_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    samples: u32,
    shader: &wgpu::ShaderModule,
    vertex: &str,
    buffers: &[wgpu::VertexBufferLayout<'_>],
) -> [wgpu::RenderPipeline; 2] {
    [wgpu::ColorWrites::RED, wgpu::ColorWrites::GREEN].map(|write_mask| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Operandi item outline mask"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(MASK_ENTRY),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: MASK_FORMAT,
                    blend: None,
                    write_mask,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: -2,
                    slope_scale: -1.,
                    clamp: 0.,
                },
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        })
    })
}

/// The full-screen outline pipeline and its bind group layout.
pub struct OutlinePipeline {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

/// Bytes of the outline uniform: selection colour, rollover colour,
/// params (x = reach in pixels outside the mask).
const UNIFORM_SIZE: u64 = 48;

impl OutlinePipeline {
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi item outline"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi item outline"),
            source: wgpu::ShaderSource::Wgsl(OUTLINE_SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi item outline"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Operandi item outline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            // Drawn in the read-only depth pass: over everything, depth
            // untouched.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        });
        Self { layout, pipeline }
    }
    /// Draw the outline of `target`'s mask (made this frame).
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, target: &OutlineTarget) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &target.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// One view's mask, made the first time the view outlines something and
/// kept with its render target (gpu.rs `Target`), so a resize remakes it.
pub struct OutlineTarget {
    /// Single-sampled: what the outline pass reads (the resolve target
    /// when the view is multisampled).
    mask: wgpu::Texture,
    multisampled: Option<wgpu::Texture>,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl OutlineTarget {
    pub fn new(
        device: &wgpu::Device,
        pipeline: &OutlinePipeline,
        size: [u32; 2],
        samples: u32,
    ) -> Self {
        let make = |sample_count, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Operandi item outline mask"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: MASK_FORMAT,
                usage,
                view_formats: &[],
            })
        };
        let mask = make(
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let multisampled =
            (samples > 1).then(|| make(samples, wgpu::TextureUsages::RENDER_ATTACHMENT));
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi item outline"),
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi item outline"),
            layout: &pipeline.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &mask.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        Self {
            mask,
            multisampled,
            uniform,
            group,
        }
    }
    /// This frame's colours (theme tokens, UIC-01) and width in pixels.
    pub fn write(
        &self,
        queue: &wgpu::Queue,
        selection: eframe::egui::Color32,
        rollover: eframe::egui::Color32,
        width: f32,
    ) {
        queue.write_buffer(&self.uniform, 0, &uniform_bytes(selection, rollover, width));
    }
    /// The mask pass's colour attachment: drawn multisampled and resolved
    /// when the view is, cleared to nothing outlined.
    pub fn views(&self) -> (wgpu::TextureView, Option<wgpu::TextureView>) {
        let mask = self.mask.create_view(&Default::default());
        match &self.multisampled {
            Some(ms) => (ms.create_view(&Default::default()), Some(mask)),
            None => (mask, None),
        }
    }
}

/// The uniform: two gamma-encoded colours (as the view's target holds
/// them) and the reach outside the mask, `width` less the edge row inside.
fn uniform_bytes(
    selection: eframe::egui::Color32,
    rollover: eframe::egui::Color32,
    width: f32,
) -> Vec<u8> {
    let unit = |c: eframe::egui::Color32| c.to_srgba_unmultiplied().map(|v| f32::from(v) / 255.);
    unit(selection)
        .into_iter()
        .chain(unit(rollover))
        .chain([(width - 1.).max(1.), 0., 0., 0.])
        .flat_map(f32::to_le_bytes)
        .collect()
}

const OUTLINE_SHADER: &str = r#"
@group(0) @binding(0) var mask: texture_2d<f32>;
struct Outline { selection: vec4<f32>, rollover: vec4<f32>, params: vec4<f32> };
@group(0) @binding(1) var<uniform> u: Outline;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}
// Per channel (x selected, y rollover): the strongest mask within `reach`
// pixels, fading over the last pixel, less the mask's own inside (the
// weakest of the pixel and its four neighbours), so only the ring outside
// the item and its edge row draw.
@fragment fn fs(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
  let size = vec2<i32>(textureDimensions(mask));
  let p = vec2<i32>(position.xy);
  let r = u.params.x;
  let reach = i32(ceil(r));
  var near = vec2<f32>(0.0);
  var inside = textureLoad(mask, p, 0).rg;
  for (var dy = -reach; dy <= reach; dy++) {
    for (var dx = -reach; dx <= reach; dx++) {
      let d = vec2<i32>(dx, dy);
      let q = clamp(p + d, vec2<i32>(0), size - 1);
      let m = textureLoad(mask, q, 0).rg;
      let w = clamp(r + 0.5 - length(vec2<f32>(d)), 0.0, 1.0);
      near = max(near, m * w);
      if (abs(dx) + abs(dy) == 1) { inside = min(inside, m); }
    }
  }
  let a = clamp(near - inside, vec2<f32>(0.0), vec2<f32>(1.0));
  // The selection wins where both meet.
  let s = a.x;
  let o = a.y * (1.0 - s);
  let alpha = s * u.selection.a + o * u.rollover.a;
  if (alpha <= 0.0) { discard; }
  let rgb = (u.selection.rgb * s * u.selection.a + u.rollover.rgb * o * u.rollover.a) / alpha;
  return vec4<f32>(rgb, alpha);
}
"#;

#[cfg(test)]
mod tests {
    use eframe::egui::Color32;

    #[test]
    fn outline_shader_validates() {
        use egui_wgpu::wgpu::naga;
        let module = naga::front::wgsl::parse_str(super::OUTLINE_SHADER).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
    }

    /// The colours reach the shader unpremultiplied and the reach leaves
    /// one pixel for the edge row inside the mask.
    #[test]
    fn uniform_holds_colours_and_reach() {
        let bytes = super::uniform_bytes(Color32::from_rgb(255, 128, 0), Color32::WHITE, 4.);
        let f: Vec<f32> = bytes
            .chunks(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(f.len() as u64 * 4, super::UNIFORM_SIZE);
        assert_eq!(f[0], 1.);
        assert!((f[1] - 128. / 255.).abs() < 1e-6);
        assert_eq!(f[3], 1.);
        assert_eq!(&f[4..8], &[1., 1., 1., 1.]);
        assert_eq!(f[8], 3.);
        assert_eq!(
            super::uniform_bytes(Color32::WHITE, Color32::WHITE, 1.)[32..36],
            1f32.to_le_bytes()
        );
    }
}
