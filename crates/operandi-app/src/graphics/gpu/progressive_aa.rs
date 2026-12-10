//! Still-frame anti-aliasing and aperture sampling for the resident viewport. Blend premultiplied
//! RGBA in a float history texture so repeated samples don't round to RGBA8.
use super::{ViewportGpu, WorldDraw, wgpu};
use glam::{Vec2, Vec3};
use operandi_core::{Scene, camera_light::Projection};

/// 32 aperture positions give a still camera a bounded settling time.
pub(crate) const DOF_FRAMES: u8 = 32;

pub(crate) struct ProgressiveSampling {
    pub frames: u8,
    pub subpixel: bool,
    pub aperture: Option<Aperture>,
    pub ctx: eframe::egui::Context,
}

impl ProgressiveSampling {
    pub(super) fn apply(&self, camera: &mut [f32; 24], size: [u32; 2], sample: u8) {
        if self.subpixel {
            jitter(camera, size, sample);
        }
        if sample > 1
            && let Some(aperture) = self.aperture
        {
            aperture.offset(camera, u32::from(sample - 1));
        }
    }
}

impl WorldDraw {
    pub(super) fn sample_camera(&self, size: [u32; 2], sample: u8) -> [f32; 24] {
        let mut camera = self.camera;
        if let Some(sampling) = &self.progressive {
            sampling.apply(&mut camera, size, sample);
        }
        camera
    }

    fn diffuse_slot(&self, geometry: &crate::gpu_scene::ItemGeometry) -> u32 {
        geometry
            .diffuse_tag
            .as_deref()
            .and_then(|tag| self.materials.as_ref()?.diffuse_slots.get(tag))
            .copied()
            .unwrap_or(0)
    }
}

/// A thin lens in scene units. The sampled eye shifts across the aperture
/// and the projection shifts back so the focus plane keeps its framing.
#[derive(Clone, Copy)]
pub(crate) struct Aperture {
    focus: f32,
    radius: f32,
    blades: u32,
    rotation: f32,
}

impl Aperture {
    pub(crate) fn from_scene(scene: &Scene, id: u64) -> Option<Self> {
        let camera = scene.item(id)?.camera.as_ref()?;
        if camera.projection != Projection::Perspective || !camera.dof.enable {
            return None;
        }
        let focus = scene.camera_focus_distance(id)? as f32;
        let radius = camera.dof.aperture_radius(camera.focal_length) as f32;
        (focus > 0.
            && radius > 0.
            && focus.is_finite()
            && radius.is_finite()
            && (radius / focus).is_finite())
        .then_some(Self {
            focus,
            radius,
            blades: camera.dof.iris_blades,
            rotation: camera.dof.iris_rotation.rem_euclid(std::f64::consts::TAU) as f32,
        })
    }

    pub(crate) fn key(self) -> [f32; 4] {
        [self.focus, self.radius, self.blades as f32, self.rotation]
    }

    fn point(self, index: u32) -> Vec2 {
        // Separate bases from the subpixel sequence so the aperture and
        // pixel positions do not repeat the same shift.
        let radial = radical_inverse(index, 5).sqrt();
        let azimuth = radical_inverse(index, 7);
        let direction = if self.blades < 3 {
            Vec2::from_angle(azimuth * std::f32::consts::TAU)
        } else {
            // Pick a wedge and a point along its outer edge. Combined
            // with sqrt(radius), each aperture triangle is sampled evenly.
            let blades = self.blades as f32;
            let wedge = azimuth * blades;
            let angle = std::f32::consts::TAU / blades;
            let start = self.rotation + wedge.floor() * angle;
            Vec2::from_angle(start).lerp(Vec2::from_angle(start + angle), wedge.fract())
        };
        direction * (radial * self.radius)
    }

    fn offset(self, camera: &mut [f32; 24], index: u32) {
        let point = self.point(index);
        let right = Vec3::from_slice(&camera[4..7]);
        let up = Vec3::from_slice(&camera[8..11]);
        let eye = Vec3::from_slice(&camera[..3]) + point.x * right + point.y * up;
        camera[..3].copy_from_slice(&eye.to_array());
        camera[7] += point.x / self.focus * camera[16];
        camera[11] += point.y / self.focus * camera[17];
    }
}

const HISTORY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const HISTORY_BYTES_PER_PIXEL: u64 = 8;

pub(super) struct History {
    pub bytes: u64,
    pub samples: u8,
    view: wgpu::TextureView,
}

impl History {
    fn bytes(size: [u32; 2]) -> u64 {
        u64::from(size[0]) * u64::from(size[1]) * HISTORY_BYTES_PER_PIXEL
    }

    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let history = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Operandi progressive AA history"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HISTORY_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self {
            bytes: Self::bytes(size),
            samples: 0,
            view: history.create_view(&Default::default()),
        }
    }
}

pub(super) struct Pipelines {
    layout: wgpu::BindGroupLayout,
    accumulate: wgpu::RenderPipeline,
    resolve: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Operandi progressive AA input"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Operandi progressive AA"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Operandi progressive AA"),
            source: wgpu::ShaderSource::Wgsl(include_str!("progressive_aa.wgsl").into()),
        });
        let pipeline = |format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Operandi progressive AA"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("read_pixel"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let weighted = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        };
        let accumulate = pipeline(
            HISTORY_FORMAT,
            Some(wgpu::BlendState {
                color: weighted,
                alpha: weighted,
            }),
        );
        let resolve = pipeline(wgpu::TextureFormat::Rgba8Unorm, None);
        Self {
            layout,
            accumulate,
            resolve,
        }
    }

    pub(super) fn apply(
        &self,
        state: &egui_wgpu::RenderState,
        encoder: &mut wgpu::CommandEncoder,
        history: &History,
        color: &wgpu::TextureView,
        sample: u8,
    ) {
        self.blit(
            &state.device,
            encoder,
            &self.accumulate,
            color,
            &history.view,
            (sample > 1).then_some(1. / f64::from(sample)),
            true,
        );
        if sample > 1 {
            self.blit(
                &state.device,
                encoder,
                &self.resolve,
                &history.view,
                color,
                None,
                false,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn blit(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        source: &wgpu::TextureView,
        dest: &wgpu::TextureView,
        weight: Option<f64>,
        blend: bool,
    ) {
        let input = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Operandi progressive AA input"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(source),
            }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Operandi progressive AA"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dest,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if weight.is_some() {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        if blend {
            let w = weight.unwrap_or(1.);
            pass.set_blend_constant(wgpu::Color {
                r: w,
                g: w,
                b: w,
                a: w,
            });
        }
        pass.set_bind_group(0, &input, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl ViewportGpu {
    pub(crate) fn progressive_aa_bytes(&self) -> u64 {
        self.targets
            .values()
            .filter_map(|target| target.progressive_aa.as_ref())
            .map(|history| history.bytes)
            .sum()
    }

    pub(crate) fn release_progressive_aa(&mut self) -> bool {
        let mut released = false;
        for target in self.targets.values_mut() {
            if target.progressive_aa.take().is_some() {
                target.drawn = None;
                released = true;
            }
        }
        self.progressive_aa = None;
        released
    }

    /// A zero sample draws at pixel centre and uses the ordinary picture cache.
    /// Only a second consecutive picture with the same key can seed history.
    pub(super) fn prepare_progressive_aa(
        &mut self,
        view: u32,
        size: [u32; 2],
        key: Option<u64>,
        settings: Option<&ProgressiveSampling>,
    ) -> u8 {
        let Some(ProgressiveSampling {
            frames: limit, ctx, ..
        }) = settings
        else {
            if let Some(target) = self.targets.get_mut(&view)
                && target.progressive_aa.take().is_some()
            {
                target.drawn = None;
            }
            return 0;
        };
        self.ensure_target(view, size, false);
        let target = self.targets.get_mut(&view).unwrap();
        let stable = key.is_some() && target.drawn == key;
        let fits = History::bytes(size) <= self.optional_surface_headroom;
        if !stable {
            if let Some(history) = &mut target.progressive_aa {
                history.samples = 0;
            }
            if key.is_some() && (fits || target.progressive_aa.is_some()) {
                ctx.request_repaint();
            }
            return 0;
        }
        if target.progressive_aa.is_none() && fits {
            let history = History::new(&self.state.device, size);
            self.optional_surface_headroom -= history.bytes;
            target.progressive_aa = Some(history);
            self.progressive_aa
                .get_or_insert_with(|| Pipelines::new(&self.state.device));
        }
        let Some(history) = &target.progressive_aa else {
            return 0;
        };
        if history.samples >= *limit {
            return 0;
        }
        let sample = history.samples + 1;
        if sample < *limit {
            ctx.request_repaint();
        }
        sample
    }

    #[cfg(test)]
    pub(crate) fn progressive_samples(&self, view: u32) -> u8 {
        self.targets
            .get(&view)
            .and_then(|target| target.progressive_aa.as_ref())
            .map_or(0, |history| history.samples)
    }
}

/// A centred first sample, then a low-discrepancy subpixel sequence in clip
/// units. Store it in the two otherwise unused camera uniform lanes.
fn jitter(camera: &mut [f32; 24], size: [u32; 2], sample: u8) {
    if sample <= 1 {
        return;
    }
    let index = u32::from(sample - 1);
    camera[7] = (radical_inverse(index, 2) - 0.5) * 2. / size[0] as f32;
    camera[11] = (radical_inverse(index, 3) - 0.5) * 2. / size[1] as f32;
}

fn radical_inverse(mut index: u32, base: u32) -> f32 {
    let mut fraction = 1.;
    let mut result = 0.;
    while index > 0 {
        fraction /= base as f32;
        result += (index % base) as f32 * fraction;
        index /= base;
    }
    result
}
