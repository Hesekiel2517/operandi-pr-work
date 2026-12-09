//! Keep the resolved color of each view. Depth, MSAA, outlines and the
//! scene geometry can then retire while egui samples just the still.
use super::*;

impl ViewportGpu {
    pub(crate) fn freeze_views(&mut self) {
        let device = &self.state.device;
        let mut encoder = device.create_command_encoder(&Default::default());
        for (&view, target) in &self.targets {
            let size = target.color.size();
            let still = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Operandi paused viewport"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: target.color.format(),
                usage: wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            encoder.copy_texture_to_texture(
                target.color.as_image_copy(),
                still.as_image_copy(),
                size,
            );
            // Reuse the id so an egui frame already composed can still sample it.
            self.state
                .renderer
                .write()
                .update_egui_texture_from_wgpu_texture(
                    device,
                    &still.create_view(&Default::default()),
                    wgpu::FilterMode::Linear,
                    target.id,
                );
            self.stills.insert(view, (target.id, still));
        }
        self.state.queue.submit([encoder.finish()]);
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        self.targets.clear();
        self.parked.clear();
        self.resident.clear();
        self.instance_lists.clear();
        self.box_buffers.clear();
        self.dot_buffers.clear();
        self.seam_buffers.clear();
        self.fill_arena.clear();
        self.slim_fill_arena.clear();
        self.edge_arena.clear();
        self.shared.clear();
        if let Some(patches) = &mut self.patch_pipelines {
            patches.release_mesh_lists();
        }
        // Process wgpu's deferred resource drops before waking Cycles.
        let _ = self.state.device.poll(wgpu::PollType::Poll);
    }

    pub(crate) fn still(&self, view: u32) -> Option<TextureId> {
        self.stills.get(&view).map(|(id, _)| *id)
    }

    pub(crate) fn release_stills(&mut self) {
        let mut renderer = self.state.renderer.write();
        for (_, (id, _)) in std::mem::take(&mut self.stills) {
            renderer.free_texture(&id);
        }
    }
}
