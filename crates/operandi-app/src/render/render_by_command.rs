//! Final renders through a kit's command (`[[renderer]]` with `command`;
//! operandi_core::kits::kit_render_job): for renderers that are a program of
//! their own, which only the kit's Python can drive.
//!
//! The render thread writes the frame's job and waits for the kit's report.
//! Kits' Python runs on the app's turn, so the thread asks for the command
//! here and [`Operandi::start_kit_frames`] runs it, once a frame.
use crate::Operandi;
use crate::render_ui::RunRender;
use operandi_core::kit_render::KitRenderer;
use operandi_core::kits::kit_render_job::{self, FrameScene};
use operandi_cycles::kit_renderer::{self, Way};
use operandi_cycles::snapshot::Prepared;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

/// A frame whose command waits to run.
pub(crate) struct Asked {
    kit: String,
    command: String,
    folder: PathBuf,
}

/// The frames render threads ask kits for.
pub(crate) struct KitFrames {
    ask: mpsc::Sender<Asked>,
    asked: mpsc::Receiver<Asked>,
}

impl Default for KitFrames {
    fn default() -> Self {
        let (ask, asked) = mpsc::channel();
        Self { ask, asked }
    }
}

impl KitFrames {
    /// What renders a frame of `scene` by `command`, a command of
    /// `renderer`'s kit.
    pub(crate) fn renderer(
        &self,
        renderer: KitRenderer,
        command: String,
        scene: FrameScene,
        prepared: Prepared,
    ) -> RunRender {
        let ask = self.ask.clone();
        Arc::new(move |meshes, settings, base, control| {
            let start = |folder: &std::path::Path| {
                let asked = Asked {
                    kit: renderer.kit_id.clone(),
                    command: command.clone(),
                    folder: folder.to_owned(),
                };
                match ask.send(asked) {
                    Ok(()) => operandi_python::kit_jobs::wake(),
                    Err(_) => kit_render_job::fail(folder, "Operandi is closing"),
                }
            };
            let way = Way::Command {
                scene: &scene,
                start: &start,
            };
            kit_renderer::render_by(
                &renderer,
                &way,
                prepared.clone(),
                meshes,
                settings,
                base,
                control,
            )
        })
    }
}

impl Operandi {
    /// Queues the commands render threads asked for, as their kits' jobs.
    pub(crate) fn start_kit_frames(&mut self) {
        while let Ok(asked) = self.render.kit_frames.asked.try_recv() {
            let folder = asked.folder.to_string_lossy();
            if let Err(why) = self.run_kit_render(&asked.kit, &asked.command, &folder) {
                kit_render_job::fail(&asked.folder, &why);
            }
        }
    }
}
