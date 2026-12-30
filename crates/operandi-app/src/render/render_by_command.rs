//! Final renders through a kit's command (`[[renderer]]` with `command`;
//! operandi_core::kits::kit_render_job): for renderers that are a program of
//! their own, which only the kit's Python can drive.
//!
//! The render thread writes the frame's job and waits for the kit's report.
//! Kits' Python runs on the app's turn, so the thread asks for the command
//! here and [`Operandi::start_kit_frames`] runs it, once a frame. A live
//! session (operandi_core::kits::kit_live_command) asks the same way.
use crate::Operandi;
use crate::render_ui::RunRender;
use operandi_core::kit_render::KitRenderer;
use operandi_core::kits::kit_render_job::{self, FrameScene};
use operandi_cycles::kit_renderer::{self, Way};
use operandi_cycles::snapshot::Prepared;
use operandi_python::kit_jobs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

/// A frame or a live session whose command waits to run.
pub(crate) struct Asked {
    /// The command's argument is a live session, not a frame's job.
    live: bool,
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
    /// What asks for `renderer`'s live command on a session's folder.
    pub(crate) fn live(&self, renderer: &KitRenderer) -> impl Fn(&Path) + use<> {
        let (ask, kit) = (self.ask.clone(), renderer.kit_id.clone());
        let command = renderer.live_command.clone().unwrap_or_default();
        move |folder| send(&ask, true, &kit, &command, folder)
    }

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
            let start = |folder: &Path| send(&ask, false, &renderer.kit_id, &command, folder);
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

/// Asks the app to run `<kit>.<command>` on `folder`.
fn send(ask: &mpsc::Sender<Asked>, live: bool, kit: &str, command: &str, folder: &Path) {
    let asked = Asked {
        live,
        kit: kit.to_owned(),
        command: command.to_owned(),
        folder: folder.to_owned(),
    };
    match ask.send(asked) {
        Ok(()) => kit_jobs::wake(),
        Err(_) => kit_render_job::fail(folder, "Operandi is closing"),
    }
}

impl Operandi {
    /// Queues the commands render threads asked for, as their kits' jobs.
    pub(crate) fn start_kit_frames(&mut self) {
        while let Ok(asked) = self.render.kit_frames.asked.try_recv() {
            let folder = asked.folder.to_string_lossy();
            let job = if asked.live {
                kit_jobs::live_job
            } else {
                kit_jobs::render_job
            };
            if let Err(why) = self.run_kit_render(&asked.kit, &asked.command, &folder, job) {
                kit_render_job::fail(&asked.folder, &why);
            }
        }
    }
}
