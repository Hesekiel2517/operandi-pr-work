//! Running a stack only as far as the view shows it (GitHub #3080). While
//! a row below the top is picked and the finished result is hidden, each
//! change first runs the steps up to that row, on their own thread, so the
//! view follows at once. The steps above run after that, and not at all
//! while the pointer is held down, unless another item reads the result.
//! Nothing here changes a result, only when it is worked out: renders,
//! exports and Freeze ask for the current one as before.
use super::{AtomicBool, Chain, Job, MeshOp, OpInputs, Ordering, Runtime, State, Want, run_chain};
use crate::{Item, Mesh, Scene, Shared};
use std::sync::Arc;

/// The part of one item's stack the view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownStep {
    pub item: u64,
    /// The highest step shown; `None` for the Base Mesh.
    pub step: Option<u64>,
    /// Another item reads the finished result, so the steps above run
    /// during a drag as well.
    pub read_elsewhere: bool,
}

/// What [`Runtime`] keeps for the shown step.
#[derive(Default)]
pub(super) struct ShownRun {
    shown: Option<ShownStep>,
    /// The stack up to the shown step, until a full result covers it.
    part: Option<Chain>,
    job: Option<Job>,
}
impl ShownRun {
    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }
    /// Forgets the results; what is shown stays.
    pub(super) fn forget(&mut self) {
        self.part = None;
        self.stop();
    }
    fn stop(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
    fn of(&self, item: u64) -> Option<ShownStep> {
        self.shown.filter(|s| s.item == item)
    }
}

impl State {
    /// The results a full run of `item` starts from: its last full run, or
    /// the shown part when that holds for more of the steps.
    pub(super) fn reusable(
        &self,
        item: &Item,
        ops: &[MeshOp],
        inputs: &[OpInputs],
    ) -> Option<Chain> {
        let full = self.chains.get(&item.id);
        let part = self.shown_run.part.as_ref();
        let part = part.filter(|_| self.shown_run.of(item.id).is_some());
        let kept = |c: &Chain| c.valid_prefix(item.mesh.shared(), ops, inputs);
        // A Stash step's results above it can only come from a full run.
        let stashed = || {
            ops.iter()
                .any(|op| crate::meshop_stash::stored(op).is_some())
        };
        match (full, part) {
            (Some(full), Some(part)) if kept(part) <= kept(full) || stashed() => Some(full),
            (full, part) => part.or(full),
        }
        .cloned()
    }
}

impl Runtime {
    /// Says which part of a stack the view shows, `None` when it shows
    /// finished results only. The app calls it once a frame.
    pub fn set_shown_step(&self, shown: Option<ShownStep>) {
        let run = &mut self.lock().shown_run;
        let place = |s: Option<ShownStep>| s.map(|s| (s.item, s.step));
        if place(run.shown) != place(shown) {
            run.forget();
        }
        run.shown = shown;
    }

    /// Whether the steps of `item` above the shown one wait: for the shown
    /// part to be current, and for the end of a drag.
    pub(super) fn upper_steps_wait(
        &self,
        scene: &Scene,
        item: &Item,
        visiting: &mut Vec<u64>,
    ) -> bool {
        let (shown, dragging) = {
            let s = self.lock();
            let Some(shown) = s.shown_run.of(item.id).filter(|_| s.background) else {
                return false;
            };
            (shown, s.interaction.dragging)
        };
        let gone = |op| {
            item.mesh_stack
                .as_ref()
                .is_none_or(|s| s.index_of(op).is_none())
        };
        if shown.step.is_some_and(gone) {
            return false;
        }
        let ready = shown
            .step
            .is_none_or(|op| self.run_up_to(scene, item, op, visiting));
        if !ready && !shown.read_elsewhere {
            // The full run going on is for an older recipe nobody sees.
            let mut s = self.lock();
            if let Some(old) = s.jobs.remove(&item.id) {
                old.cancel.store(true, Ordering::Relaxed);
            }
        }
        !ready || (dragging && !shown.read_elsewhere)
    }

    /// The mesh after `op`, when the view shows `item` just that far: with
    /// the steps' named groups or without, and whether it is current.
    /// `Some(None)` before the first result; `None` when `op` isn't the
    /// shown step.
    pub(super) fn shown_step_mesh(
        &self,
        scene: &Scene,
        item: &Item,
        op: u64,
        groups: bool,
    ) -> Option<Option<(Shared<Mesh>, bool)>> {
        {
            let s = self.lock();
            let shown = s.shown_run.of(item.id).filter(|_| s.background)?;
            item.mesh_stack.as_ref()?.index_of(op)?;
            (shown.step == Some(op)).then_some(())?;
        }
        let current = self.run_up_to(scene, item, op, &mut Vec::new());
        let part = {
            let s = self.lock();
            let part = s.shown_run.part.as_ref();
            part.map(|c| match c.entries.last() {
                Some(e) if groups => e.output.mesh().clone(),
                _ => c.shown.clone(),
            })
        };
        let mesh = part.or_else(|| match groups {
            true => self.make_output(item.id, |e| e.op.id == op),
            false => self.shown_after(item.id, op),
        });
        Some(mesh.map(|mesh| (mesh, current)))
    }

    /// Whether the steps of `item` up to `op` have a current result; starts
    /// working it out when they don't.
    fn run_up_to(&self, scene: &Scene, item: &Item, op: u64, visiting: &mut Vec<u64>) -> bool {
        let Some(stack) = item.mesh_stack.as_ref() else {
            return false;
        };
        let Some(at) = stack.index_of(op) else {
            return false;
        };
        let ops = &stack.ops[..=at];
        let Some(inputs) = self.inputs_for(scene, item, ops, Want::Display, visiting) else {
            // A linked item is still evaluating.
            return false;
        };
        let base = item.mesh.shared();
        let holds = |c: &Chain| c.valid_prefix(base, ops, &inputs) == ops.len();
        let mut s = self.lock();
        if s.chains.get(&item.id).is_some_and(holds) {
            s.shown_run.forget();
            return true;
        }
        if s.shown_run.part.as_ref().is_some_and(holds) {
            return true;
        }
        let job = s.shown_run.job.as_ref();
        if job.is_some_and(|j| j.runs(base, ops, &inputs)) {
            return false;
        }
        // As for full runs in a drag (#980): the one going on lands first.
        if s.interaction.dragging && (s.interaction.defer || job.is_some()) {
            return false;
        }
        s.shown_run.stop();
        let reuse = s.reusable(item, ops, &inputs);
        let limits = s.limits;
        let cancel = Arc::new(AtomicBool::new(false));
        let job = Job {
            base: base.clone(),
            ops: ops.to_vec(),
            inputs,
            cancel: cancel.clone(),
        };
        let (runtime, id) = (self.clone(), item.id);
        let (base, ops, inputs) = (job.base.clone(), job.ops.clone(), job.inputs.clone());
        s.shown_run.job = Some(job);
        let spawned = std::thread::Builder::new()
            .name("mesh_stack_shown".into())
            .spawn(move || {
                let reuse = reuse.as_ref();
                let chain = run_chain(&base, &ops, &inputs, reuse, &cancel, limits, &runtime.runs);
                runtime.finish_part(id, &cancel, chain);
            });
        if spawned.is_err() {
            s.shown_run.job = None;
        }
        false
    }

    /// The shown part's run ended: kept unless a newer one replaced it.
    fn finish_part(&self, item: u64, cancel: &Arc<AtomicBool>, chain: Option<Chain>) {
        let waker = {
            let mut s = self.lock();
            let job = s.shown_run.job.as_ref();
            if !job.is_some_and(|j| Arc::ptr_eq(&j.cancel, cancel)) {
                return;
            }
            s.shown_run.job = None;
            if let Some(mut chain) = chain {
                s.log_runs(item, &mut chain);
                // The full run takes these entries over: the view then
                // goes on showing the very same mesh.
                if let Some(top) = chain.entries.last() {
                    let _ = top.shown.set(chain.shown.clone());
                }
                s.shown_run.part = Some(chain);
            }
            s.waker.clone()
        };
        if let Some(wake) = waker {
            wake();
        }
    }
}
