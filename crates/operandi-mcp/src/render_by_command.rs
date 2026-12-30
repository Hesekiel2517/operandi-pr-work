//! `render` through a renderer that runs a command of its kit
//! (`[[renderer]]` with `command`, operandi_core::kits::kit_render_job),
//! without a window: `--kits` started the kit's Python in this process
//! (kits.rs), and it takes its turns here while the frame renders.
use crate::script_host::BridgeHost;
use operandi_core::kit_render::KitRenderer;
use operandi_core::kits::kit_render_job::FrameScene;
use operandi_core::{Editor, Result};
use operandi_cycles::kit_renderer::{self, Way};
use operandi_cycles::snapshot::Prepared;
use operandi_cycles::{Image, RenderControl, RenderMesh, Settings};
use operandi_kit_host::{KitCalls, source};
use operandi_python::kit_jobs::{self, KitJob};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Between looks at a rendering kit's work.
const STEP: Duration = Duration::from_millis(5);

/// What a frame is rendered from.
pub(crate) struct Frame<'a> {
    pub(crate) scene: FrameScene,
    pub(crate) prepared: Prepared,
    pub(crate) meshes: &'a [RenderMesh],
    pub(crate) settings: &'a Settings,
}

/// Renders `frame` with `command` of `renderer`'s kit and waits for it.
pub(crate) fn render(
    editor: &mut Editor,
    kits: &KitCalls,
    renderer: &KitRenderer,
    command: &str,
    frame: Frame<'_>,
    control: &RenderControl,
) -> Result<Image> {
    let Frame {
        scene,
        prepared,
        meshes,
        settings,
    } = frame;
    let (ask, asked) = mpsc::channel::<PathBuf>();
    std::thread::scope(|threads| {
        let drawing = threads.spawn(move || {
            let start = |folder: &Path| drop(ask.send(folder.to_owned()));
            let way = Way::Command {
                scene: &scene,
                start: &start,
            };
            kit_renderer::render_by(renderer, &way, prepared, meshes, settings, None, control)
        });
        let kit = &renderer.kit_id;
        while !drawing.is_finished() {
            for folder in asked.try_iter() {
                let folder = folder.to_string_lossy();
                let label = format!("Render with {}", renderer.label);
                // Why it failed is in the frame's report.
                let _ = run(
                    editor,
                    kits,
                    &kit_jobs::render_job(kit, command, &label, &folder),
                );
            }
            take_turn(editor, kits, kit);
            std::thread::sleep(STEP);
        }
        drawing
            .join()
            .unwrap_or_else(|_| Err(format!("{}: the render stopped", renderer.label)))
    })
}

/// Runs what `kit`'s own threads asked for so far. Work that asks for more
/// work gets its next turn later.
fn take_turn(editor: &mut Editor, kits: &KitCalls, kit: &str) {
    for _ in 0..kit_jobs::waiting_count() {
        let Some(job) = kit_jobs::next_of(kit) else {
            break;
        };
        if let Err(why) = run(editor, kits, &job) {
            eprintln!("Kit {} ({}): {why}", job.kit, job.label);
        }
    }
    for printed in kit_jobs::take_printed() {
        eprint!("{}", printed.text);
    }
}

/// Runs a kit's `job` in this process. What it prints goes to stderr:
/// stdout is the protocol's.
pub(crate) fn run(editor: &mut Editor, kits: &KitCalls, job: &KitJob) -> Result<()> {
    let mut host = BridgeHost {
        editor,
        project_paths_answer: None,
        kits,
    };
    let outcome = operandi_python::run_blocking(&mut host, source(job));
    eprint!("{}", outcome.output);
    outcome.error.map_or(Ok(()), Err)
}
