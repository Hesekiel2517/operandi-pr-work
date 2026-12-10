//! Particle Surfaces built ahead (physics stage 11): a worker thread
//! builds the surfaces of the frames after the current one into core's
//! frame cache (physics_surface_cache.rs), so playback over them only
//! fetches finished meshes.
//!
//! - One worker at a time, a few frames per run; the window looks again
//!   after each run, so an edit, a new simulation or a new current frame
//!   steers the next run.
//! - Frames go in playback order from the current one through the end of
//!   the range, then from its start.
//! - When a run finds every frame built (or the cache as full as building
//!   ahead may make it), nothing runs again until a simulation, an edit,
//!   an undo or a redo changes what the surfaces are built from.
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread::JoinHandle;

use eframe::egui::{Context, Id};
use operandi_core::animation;
use operandi_core::physics_surface_cache::PrebuildEnd;

use crate::Operandi;

/// Frames one worker run builds before the window steers the next.
const FRAMES_PER_RUN: usize = 4;

/// What the surfaces are built from, as far as the window can tell: the
/// solvers' cache revision and the undo history.
type Inputs = (u64, u64, usize, usize);

#[derive(Default)]
struct Prebuilder {
    worker: Option<JoinHandle<PrebuildEnd>>,
    /// The inputs a run found nothing left to build for.
    settled: Option<Inputs>,
}

/// Kept in the context's memory: the app state stays as it is.
type Shared = Arc<std::sync::Mutex<Prebuilder>>;

fn prebuilder(ctx: &Context) -> Shared {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Shared>(Id::new("surface-prebuild"))
            .clone()
    })
}

impl Operandi {
    /// Each frame: starts the next run of building surfaces ahead when no
    /// run is going and something may be left to build.
    pub(crate) fn prebuild_surfaces(&mut self, ctx: &Context) {
        let shared = prebuilder(ctx);
        let Ok(mut pb) = shared.lock() else {
            return;
        };
        let h = &self.editor.history;
        let inputs: Inputs = (
            self.editor.physics_revision(),
            h.history_mark,
            h.undo.len(),
            h.redo.len(),
        );
        if let Some(worker) = &pb.worker {
            if !worker.is_finished() {
                return;
            }
            let worker = pb.worker.take().expect("checked");
            match worker.join() {
                Ok(PrebuildEnd::Built(_)) => ctx.request_repaint(),
                Ok(PrebuildEnd::Done | PrebuildEnd::Full | PrebuildEnd::Failed) => {
                    pb.settled = Some(inputs);
                }
                // A busy solver: look again shortly.
                Ok(PrebuildEnd::Busy) | Err(_) => ctx.request_repaint_after(BUSY_WAIT),
            }
        }
        if pb.settled == Some(inputs) {
            return;
        }
        let Some(prebuild) = self.editor.surface_prebuild() else {
            return;
        };
        let frames = self.prebuild_order();
        let repaint = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("surface-prebuild".into())
            .spawn(move || {
                // Nothing cancels a run: it is a few frames long.
                let end = prebuild.run(frames, FRAMES_PER_RUN, &AtomicBool::new(false));
                repaint.request_repaint();
                end
            });
        if let Ok(worker) = spawned {
            pb.worker = Some(worker);
        }
    }

    /// The frames of the playback range in playback order, starting after
    /// the current one while playing (that one is built for the view).
    fn prebuild_order(&self) -> Vec<i64> {
        let s = &self.editor.scene;
        let (a, b) = animation::current_range(s);
        let (first, last) = (s.time.rate.frame_at(a), s.time.rate.frame_at(b));
        let now = s.time.current_frame().clamp(first, last);
        let from = if self.editor.anim.playing.is_some() {
            now + 1
        } else {
            now
        };
        (from..=last).chain(first..from.min(last + 1)).collect()
    }
}

/// How long to wait before asking a busy solver again.
const BUSY_WAIT: std::time::Duration = std::time::Duration::from_millis(250);
