//! Renderers that run a command of their kit (`[[renderer]]` with
//! `command`; docs/guide/src/kits/renderers.md, "Render with a command").
//!
//! A renderer that can only be driven from outside, as a program of its own,
//! has no helper to run. For each frame Operandi makes a job folder and runs
//! `<kit>.<command> job:<folder>` instead:
//!
//! ```text
//! job.json      what to render (JobFile)
//! scene/        the render snapshot, unless the renderer says "none"
//! output/       where the pictures go; .cancel appears here on Cancel
//! report.txt    what the kit says, a line each
//! ```
//!
//! The command only starts the frame. The kit goes on by itself, writes a
//! helper's lines (`progress:`, `status:`, `note:`, `partial:`, `tiles:`)
//! to report.txt, and ends with `done:` or `failed: <why>`. The pictures
//! and their rules are a helper's, so both kinds end in [`FrameRun`].
//!
//! The kit reads the scene with `operandi.scene.snapshot job:<id>`: a copy
//! kept from when the frame started ([`FrozenScene`]), so edits made while
//! it renders never reach the picture.
use super::kit_progress::OutputTail;
use super::kit_render::{
    CANCEL_FILE, FrameRun, HELPER_PROTOCOL, HelperLine, KitRenderer, parse_line, setting_value,
};
use super::render_snapshot::{Camera, RenderSection};
use crate::render_settings::{RenderSettings, SettingValue};
use crate::{Result, Scene};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

pub const JOB_FILE: &str = "job.json";
pub const REPORT_FILE: &str = "report.txt";
pub const SCENE_FOLDER: &str = "scene";
pub const OUTPUT_FOLDER: &str = "output";

/// How often a waiting render looks at the report.
const POLL: Duration = Duration::from_millis(15);

static FROZEN: RwLock<BTreeMap<String, Arc<Scene>>> = RwLock::new(BTreeMap::new());

/// The scene as it was when a frame started, kept for the kit that renders
/// it until this is dropped. Meshes are shared with the open scene, so it
/// costs little.
#[derive(Debug)]
pub struct FrozenScene {
    id: String,
}

impl FrozenScene {
    /// Keeps `scene` as a render sees it: through `camera` rather than the
    /// render camera when given, and with only the meshes and Replicators
    /// in `only` (Render Selected), hidden ones too.
    pub fn new(scene: &Scene, camera: Option<u64>, only: Option<&BTreeSet<u64>>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut kept = match only {
            None => scene.clone(),
            Some(only) => {
                let mut kept = scene.resolved_eyes();
                for item in kept.items.iter_mut() {
                    if item.is_mesh() || item.replicator.is_some() {
                        item.visible = only.contains(&item.id);
                    }
                }
                kept
            }
        };
        if camera.is_some() {
            kept.render_camera = camera;
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        FROZEN
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.clone(), Arc::new(kept));
        Self { id }
    }

    /// One with nothing in it yet, for a live session to [`Self::replace`].
    pub fn empty() -> Self {
        Self::new(&Scene::default(), None, None)
    }

    /// Keeps `scene` in place of what was kept.
    pub fn replace(&self, scene: Scene) {
        FROZEN
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(self.id.clone(), Arc::new(scene));
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Drop for FrozenScene {
    fn drop(&mut self) {
        FROZEN
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
    }
}

/// The scene a running frame was started with.
pub fn frozen_scene(id: &str) -> Result<Arc<Scene>> {
    FROZEN
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(id)
        .cloned()
        .ok_or_else(|| format!("job: no render {id} is running"))
}

/// What the scene gives a frame, taken where the scene is.
#[derive(Debug)]
pub struct FrameScene {
    pub frozen: FrozenScene,
    /// Every setting the renderer declares, changed or not.
    pub settings: BTreeMap<String, SettingValue>,
}

impl FrameScene {
    pub fn new(
        renderer: &KitRenderer,
        scene: &Scene,
        camera: Option<u64>,
        only: Option<&BTreeSet<u64>>,
    ) -> Self {
        Self {
            frozen: FrozenScene::new(scene, camera, only),
            settings: all_settings(renderer, &scene.render),
        }
    }
}

/// Every setting `renderer` declares, changed in `render` or not.
pub(super) fn all_settings(
    renderer: &KitRenderer,
    render: &RenderSettings,
) -> BTreeMap<String, SettingValue> {
    let value = |s| setting_value(render, &renderer.id, s);
    let settings = renderer.settings.iter();
    settings.map(|s| (s.key.clone(), value(s))).collect()
}

/// job.json.
#[derive(Debug, Serialize)]
pub struct JobFile<'a> {
    pub protocol: u32,
    /// What `operandi.scene.snapshot job:` takes.
    pub id: &'a str,
    /// The renderer's name within its kit.
    pub renderer: &'a str,
    pub frame: i64,
    /// The frame's time in seconds.
    pub time: f64,
    /// Size, region, samples and outputs, as the render snapshot has them.
    pub render: &'a RenderSection,
    /// The view to render, also without a camera in the scene.
    pub camera: &'a Camera,
    pub settings: &'a BTreeMap<String, SettingValue>,
    /// Someone watches the Render window, so pictures so far are welcome.
    pub previews: bool,
    /// The render snapshot's folder, or null (`snapshot = "none"`).
    pub scene: Option<PathBuf>,
    pub output: PathBuf,
}

impl<'a> JobFile<'a> {
    /// The job of `folder` (absolute) for `renderer`'s frame.
    pub fn new(
        renderer: &'a KitRenderer,
        from: &'a FrameScene,
        snapshot: &'a super::render_snapshot::Snapshot,
        folder: &Path,
    ) -> Self {
        Self {
            protocol: HELPER_PROTOCOL,
            id: from.frozen.id(),
            renderer: &renderer.name,
            frame: snapshot.frame,
            time: snapshot.time,
            render: &snapshot.render,
            camera: &snapshot.camera,
            settings: &from.settings,
            previews: renderer.wants_previews(),
            scene: renderer.reads_snapshot.then(|| folder.join(SCENE_FOLDER)),
            output: folder.join(OUTPUT_FOLDER),
        }
    }

    /// Writes job.json and makes the output folder.
    pub fn write(&self, folder: &Path) -> Result<()> {
        let cant = |e: std::io::Error| format!("can't write the render job: {e}");
        std::fs::create_dir_all(&self.output).map_err(cant)?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(folder.join(JOB_FILE), text).map_err(cant)
    }
}

/// Ends the frame of `folder` as failed, for the kit: its command couldn't
/// start.
pub fn fail(folder: &Path, why: &str) {
    use std::io::Write;
    let why = why.lines().collect::<Vec<_>>().join(" ");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(REPORT_FILE))
    {
        let _ = writeln!(f, "failed: {why}");
    }
}

/// How the kit ended a frame.
pub(super) enum End {
    Done,
    Failed(String),
}

pub(super) fn end_line(line: &str) -> Option<End> {
    let (key, rest) = line.split_once(':')?;
    match key.trim() {
        "done" => Some(End::Done),
        "failed" => Some(End::Failed(rest.trim().to_owned())),
        _ => None,
    }
}

/// Waits for the kit to render the job in `folder`, once `start` has asked
/// the app to run its command. `cancelled` and `line` are as for
/// [`super::kit_render::run_frame`].
pub fn run_frame(
    renderer: &KitRenderer,
    folder: &Path,
    outputs: &[String],
    start: &dyn Fn(&Path),
    cancelled: &dyn Fn() -> bool,
    line: &mut dyn FnMut(&HelperLine),
) -> Result<FrameRun> {
    let who = &renderer.label;
    let output = folder.join(OUTPUT_FOLDER);
    let report = folder.join(REPORT_FILE);
    let mut tail = OutputTail::default();
    let mut notes = Vec::new();
    let started = Instant::now();
    let mut cancel_at: Option<Instant> = None;
    start(folder);
    let end = 'wait: loop {
        for text in tail.new_lines(&report) {
            if let Some(end) = end_line(&text) {
                break 'wait Some(end);
            }
            if let Some(l) = parse_line(&text) {
                if let HelperLine::Note(n) = &l {
                    notes.push(n.clone());
                }
                line(&l);
            }
        }
        match cancel_at {
            None if cancelled() => {
                let _ = std::fs::write(output.join(CANCEL_FILE), b"");
                cancel_at = Some(Instant::now());
            }
            None if started.elapsed() >= renderer.timeout => {
                // The kit may still be at it: the same sign tells it to stop.
                let _ = std::fs::write(output.join(CANCEL_FILE), b"");
                return Err(format!(
                    "{who}: the frame took longer than {} s and was stopped",
                    renderer.timeout.as_secs()
                ));
            }
            Some(at) if at.elapsed() >= renderer.cancel_grace => break None,
            _ => {}
        }
        std::thread::sleep(POLL);
    };
    let cancelled = cancel_at.is_some();
    if let Some(End::Failed(why)) = &end
        && !cancelled
    {
        return Err(if why.is_empty() {
            format!("{who}: the kit couldn't render the frame")
        } else {
            format!("{who}: {why}")
        });
    }
    super::kit_render::pictures_of(who, &output, outputs, notes, cancelled)
}
