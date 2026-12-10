//! Per-viewport screen-space ambient occlusion after opaque meshes.
use super::*;
use crate::view::advanced_view::Occlusion;

pub(super) struct Pipelines {
    gather: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
}

pub(super) struct Scratch {
    pub color: wgpu::TextureView,
    raw: wgpu::TextureView,
    uniform: wgpu::Buffer,
    pub bytes: u64,
}

const PARAMS_BYTES: u64 = 32;

impl Scratch {
    pub fn bytes(size: [u32; 2], samples: u32) -> u64 {
        // One MSAA RGBA8 opaque picture and one single-sample R8 AO field.
        u64::from(size[0]) * u64::from(size[1]) * (4 * u64::from(samples) + 1) + PARAMS_BYTES
    }

    pub fn new(device: &wgpu::Device, size: [u32; 2], samples: u32) -> Self {
        let texture = |format, sample_count| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("Operandi SSAO scratch"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Operandi SSAO parameters"),
            size: PARAMS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            color: texture(wgpu::TextureFormat::Rgba8Unorm, samples),
            raw: texture(wgpu::TextureFormat::R8Unorm, 1),
            uniform,
            bytes: Self::bytes(size, samples),
        }
    }
}

impl Pipelines {
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let (depth_type, color_type, arg, index) = if samples > 1 {
            (
                "texture_depth_multisampled_2d",
                "texture_multisampled_2d<f32>",
                ", @builtin(sample_index) sample: u32",
                "i32(sample)",
            )
        } else {
            ("texture_depth_2d", "texture_2d<f32>", "", "0")
        };
        let wgsl = include_str!("ssao.wgsl")
            .replace("{depth_type}", depth_type)
            .replace("{color_type}", color_type)
            .replace("{sample_arg}", arg)
            .replace("{sample_index}", index)
            .replace("{samples}", &samples.to_string());
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi SSAO"),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let make = |entry, format, count| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Operandi SSAO"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(format)],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count,
                    ..Default::default()
                },
                multiview: None,
                cache: None,
            })
        };
        Self {
            gather: make("gather", wgpu::TextureFormat::R8Unorm.into(), 1),
            composite: make("composite", wgpu::TextureFormat::Rgba8Unorm.into(), samples),
        }
    }

    pub fn apply(
        &self,
        state: &egui_wgpu::RenderState,
        encoder: &mut wgpu::CommandEncoder,
        scratch: &Scratch,
        views: &TargetViews,
        camera: &[f32; 24],
        settings: Occlusion,
    ) {
        let [_, _, _, offset] = camera[..4].try_into().unwrap();
        let [sx, sy, perspective, depth_scale] = camera[16..20].try_into().unwrap();
        let uniform = [
            sx,
            sy,
            perspective,
            depth_scale,
            offset,
            settings.radius() as f32,
            f32::from(settings.intensity_percent) / Occlusion::MAX_INTENSITY as f32,
            f32::from(settings.blur_px).min(Occlusion::MAX_BLUR_PX as f32),
        ];
        state.queue.write_buffer(
            &scratch.uniform,
            0,
            uniform.map(f32::to_le_bytes).as_flattened(),
        );
        let uniform = wgpu::BindGroupEntry {
            binding: 0,
            resource: scratch.uniform.as_entire_binding(),
        };
        let texture = |binding, view| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        };
        let depth = texture(1, &views.dv);
        self.draw(
            &state.device,
            encoder,
            &self.gather,
            &scratch.raw,
            &[uniform.clone(), depth.clone()],
        );
        self.draw(
            &state.device,
            encoder,
            &self.composite,
            views.mv.as_ref().unwrap_or(&views.cv),
            &[
                uniform,
                depth,
                texture(2, &scratch.color),
                texture(3, &scratch.raw),
            ],
        );
    }

    fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        output: &wgpu::TextureView,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi SSAO inputs"),
            layout: &pipeline.get_bind_group_layout(0),
            entries,
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Operandi SSAO"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl ViewportGpu {
    pub(crate) fn ssao_bytes(&self) -> u64 {
        self.targets
            .values()
            .filter_map(|target| target.ssao.as_ref())
            .map(|scratch| scratch.bytes)
            .sum()
    }

    /// Reserve headroom for existing geometry and pending mesh uploads
    /// first. Return whether scratch was dropped, so the watch can read
    /// the card again before it boxes any mesh.
    pub(crate) fn budget_optional_surfaces(&mut self, headroom: u64, pressure: bool) -> bool {
        self.optional_surface_headroom = headroom;
        if !pressure {
            return false;
        }
        let dropped = self.drop_screen_reflections() || self.ssao_bytes() != 0;
        for target in self.targets.values_mut() {
            if target.ssao.take().is_some() {
                target.drawn = None;
            }
        }
        self.ssao = None;
        dropped
    }

    pub(super) fn release_unused_ssao(&mut self) {
        if self.ssao.is_some() && self.ssao_bytes() == 0 {
            self.ssao = None;
        }
    }

    pub(super) fn prepare_ssao(
        &mut self,
        view: u32,
        size: [u32; 2],
        world: Option<&WorldDraw>,
    ) -> Option<Occlusion> {
        let settings = world.and_then(|world| {
            let eligible = world.looks.map(|look| {
                look.style.shadows() && !look.see_through() && look.advanced.occlusion.enabled()
            });
            if !eligible.iter().any(|&on| on) {
                return None;
            }
            let group = world
                .items
                .iter()
                .find_map(|(_, _, _, _, group, _)| shown(*group).filter(|&k| eligible[k]));
            group
                .or_else(|| (!world.instances.is_empty() && eligible[1]).then_some(1))
                .map(|k| world.looks[k].advanced.occlusion)
        });
        if let Some(target) = self.targets.get_mut(&view) {
            if target.size == size && target.ssao.is_some() && settings.is_some() {
                return settings;
            }
            if target.ssao.take().is_some() {
                target.drawn = None;
            }
        }
        let Some(settings) = settings else {
            self.release_unused_ssao();
            return None;
        };
        let bytes = Scratch::bytes(size, self.samples);
        if bytes > self.optional_surface_headroom {
            self.release_unused_ssao();
            return None;
        }
        self.ensure_target(view, size, false);
        let target = self.targets.get_mut(&view).unwrap();
        target.drawn = None;
        target.ssao = Some(Scratch::new(&self.state.device, size, self.samples));
        self.optional_surface_headroom = self.optional_surface_headroom.saturating_sub(bytes);
        self.ssao
            .get_or_insert_with(|| Pipelines::new(&self.state.device, self.samples));
        Some(settings)
    }
}
