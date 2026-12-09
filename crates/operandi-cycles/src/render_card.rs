//! A final render gives the viewport a chance to release geometry before
//! Cycles allocates on its chosen device. A CPU retry announces itself too.
use super::{Image, RenderControl, RenderMesh, Settings};
use std::sync::mpsc::{self, Sender};

pub struct DeviceRequest {
    pub gpu: Option<String>,
    pub device_id: String,
    pub metal_registry_id: u64,
    pub estimated_peak: u64,
    // Dropping the request lets the worker enter Cycles, even on UI shutdown.
    _release: Sender<()>,
}

impl RenderControl {
    pub fn set_card_watch(&self, sender: Option<Sender<DeviceRequest>>) {
        let _ = self.card_watch.set(sender);
    }

    pub fn report_render_device(
        &self,
        gpu: Option<&str>,
        device_id: &str,
        metal_registry_id: u64,
        estimated_peak: u64,
    ) {
        if let Some(ui) = self.card_watch.wait() {
            let (release, wait) = mpsc::channel();
            if ui
                .send(DeviceRequest {
                    gpu: gpu.map(str::to_owned),
                    device_id: device_id.into(),
                    metal_registry_id,
                    estimated_peak,
                    _release: release,
                })
                .is_ok()
            {
                let _ = wait.recv();
            }
        }
    }
}

/// Like render_live, with device announcements for the final-render window.
/// Its UI installs the receiver as soon as the job has been published.
pub fn render_final(
    meshes: &[RenderMesh],
    settings: &Settings,
    base: Option<Vec<f32>>,
    control: &RenderControl,
) -> operandi_core::Result<Image> {
    control.card_watch.wait();
    super::render_live(meshes, settings, base, control)
}
