//! A single coarse Hi-Z level from the finished viewport. Sample only
//! under memory pressure. One asynchronous 4 KiB read serves every item.
use super::budget_visibility::{TILES, View};
use egui_wgpu::wgpu;
use std::sync::{Arc, OnceLock};

const SOURCE: &str = r#"
@group(0) @binding(0) var depth: DEPTH_TYPE;
@group(0) @binding(1) var<storage, read_write> tiles: array<f32>;
var<workgroup> farthest: array<f32, 64>;
@compute @workgroup_size(8, 8)
fn reduce(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) lane: vec3<u32>,
          @builtin(local_invocation_index) index: u32) {
    let size = textureDimensions(depth);
    let lo = group.xy * size / TILE_COUNT;
    let hi = ((group.xy + 1u) * size + TILE_COUNT - 1u) / TILE_COUNT;
    var value = 0.0;
    for (var y = lo.y + lane.y; y < hi.y; y += 8u) {
        for (var x = lo.x + lane.x; x < hi.x; x += 8u) {
            LOAD_DEPTH
        }
    }
    farthest[index] = value;
    workgroupBarrier();
    for (var step = 32u; step > 0u; step /= 2u) {
        if index < step { farthest[index] = max(farthest[index], farthest[index + step]); }
        workgroupBarrier();
    }
    if index == 0u { tiles[group.y * TILE_COUNT + group.x] = farthest[0]; }
}
"#;

fn shader(multisampled: bool) -> String {
    let (kind, load) = if multisampled {
        (
            "texture_depth_multisampled_2d",
            "for (var s = 0u; s < textureNumSamples(depth); s++) { value = max(value, textureLoad(depth, vec2<i32>(vec2<u32>(x,y)), i32(s))); }",
        )
    } else {
        (
            "texture_depth_2d",
            "value = max(value, textureLoad(depth, vec2<i32>(vec2<u32>(x,y)), 0));",
        )
    };
    SOURCE
        .replace("DEPTH_TYPE", kind)
        .replace("TILE_COUNT", &format!("{TILES}u"))
        .replace("LOAD_DEPTH", load)
}

pub(super) fn pipeline(device: &wgpu::Device, samples: u32) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Viewport memory visibility"),
        source: wgpu::ShaderSource::Wgsl(shader(samples > 1).into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Viewport memory visibility"),
        layout: None,
        module: &module,
        entry_point: Some("reduce"),
        compilation_options: Default::default(),
        cache: None,
    })
}

#[derive(Default)]
pub(super) struct Sampler {
    pub frame: u64,
    pub meshes_hidden: bool,
    pub pipelines: [Option<wgpu::ComputePipeline>; 2],
}

struct Read {
    camera: [f32; 24],
    revision: u64,
    result: Arc<OnceLock<Option<Vec<f32>>>>,
}

#[derive(Default)]
pub(super) struct Depth {
    pub camera: Option<[f32; 24]>,
    pub revision: u64,
    pub frame: u64,
    pub meshes_hidden: bool,
    pending: Option<Read>,
    latest: Option<Read>,
}

impl Depth {
    pub fn view(&self, size: [u32; 2]) -> Option<View<'_>> {
        let camera = self.camera.as_ref()?;
        let depth = self
            .latest
            .as_ref()
            .filter(|r| r.camera == *camera)
            .and_then(|r| r.result.get()?.as_deref());
        Some(View {
            camera,
            size,
            depth,
        })
    }

    pub fn sample(
        &mut self,
        state: &egui_wgpu::RenderState,
        pipeline: &wgpu::ComputePipeline,
        texture: &wgpu::Texture,
    ) {
        let Some(camera) = self.camera else { return };
        if self
            .pending
            .as_ref()
            .is_some_and(|r| r.result.get().is_some())
        {
            self.latest = self.pending.take();
        }
        if self.pending.is_some()
            || self
                .latest
                .as_ref()
                .is_some_and(|r| r.revision == self.revision)
        {
            return;
        }
        let device = &state.device;
        let bytes = (TILES * TILES * size_of::<f32>()) as u64;
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Viewport visibility tiles"),
                size: bytes,
                usage,
                mapped_at_creation: false,
            })
        };
        let tiles = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let staging = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Viewport visibility depth"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: tiles.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(TILES as u32, TILES as u32, 1);
        }
        encoder.copy_buffer_to_buffer(&tiles, 0, &staging, 0, bytes);
        state.queue.submit([encoder.finish()]);
        let result = Arc::new(OnceLock::new());
        self.pending = Some(Read {
            camera,
            revision: self.revision,
            result: result.clone(),
        });
        let mapped = staging.clone();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |status| {
                let values = status.ok().map(|()| {
                    let values = mapped
                        .slice(..)
                        .get_mapped_range()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .copied()
                        .map(f32::from_le_bytes)
                        .collect();
                    mapped.unmap();
                    values
                });
                let _ = result.set(values);
            });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn depth_reduction_validates_for_single_and_multisampled_targets() {
        for multi in [false, true] {
            crate::material_gpu::valid(&super::shader(multi)).unwrap();
        }
    }
    #[test]
    fn a_finished_depth_target_can_be_read_without_blocking_the_draw() {
        use super::*;
        let Some(state) = crate::performance_tests::headless_gpu() else {
            return;
        };
        for samples in [1, 4] {
            if !state
                .adapter
                .get_texture_format_features(wgpu::TextureFormat::Depth32Float)
                .flags
                .sample_count_supported(samples)
            {
                continue;
            }
            let texture = state.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Visibility test depth"),
                size: wgpu::Extent3d {
                    width: 79,
                    height: 53,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let mut encoder = state.device.create_command_encoder(&Default::default());
            let view = texture.create_view(&Default::default());
            drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.25),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            }));
            state.queue.submit([encoder.finish()]);
            let pipeline = pipeline(&state.device, samples);
            let mut depth = Depth {
                camera: Some([0.; 24]),
                revision: 1,
                ..Default::default()
            };
            depth.sample(&state, &pipeline, &texture);
            assert!(depth.view([79, 53]).unwrap().depth.is_none());
            state
                .device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            depth.sample(&state, &pipeline, &texture);
            assert!(
                depth
                    .view([79, 53])
                    .unwrap()
                    .depth
                    .unwrap()
                    .iter()
                    .all(|&d| d == 0.25)
            );
        }
    }
}
