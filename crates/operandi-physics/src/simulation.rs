//! `Simulation`: the one thing core talks to. It owns the setup, a solver
//! and the cache, steps frames on request, keeps checkpoints, marks frames
//! stale when the setup changes and resumes from the nearest checkpoint.
//!
//! The stepping loop is ported from aisPhysics (`live.py`, FrameStepper and
//! LiveSession's stop) under the MIT licence; its copyright and permission
//! notice is in LICENSES/MIT-aisPhysics.txt. Unlike the original it
//! never calls back into the scene: kinematic poses come in the setup.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::cache::{CacheMemory, SimCache};
use crate::cloth::ClothFrame;
use crate::cloth_world::ClothWorld;
use crate::debug_draw::Segment;
use crate::error::{PhysicsError, Result};
use crate::events::{SimEvent, events_between};
use crate::flip::FlipFrame;
use crate::flip_world::FlipWorld;
use crate::mpm::MpmFrame;
use crate::mpm_world::MpmWorld;
use crate::particle_world::{Impact, ParticleWorld, crack};
use crate::particles::ParticleFrame;
use crate::results::{CacheStatus, Contact, FrameState, FrameStatus, Outcome, Progress};
use crate::setup::SimSetup;
use crate::shape_cache::ShapeCache;
use crate::smoke_world::{SmokeGrid, SmokeWorld};
use crate::solver::{SolvedFrame, Solver, new_solver_reusing};
use crate::whitewater::WhitewaterFrame;
use crate::whitewater_world::WhitewaterRuns;

/// A cached frame as core sees it.
#[derive(Clone, Copy, Debug)]
pub struct FrameView<'a> {
    pub state: &'a FrameState,
    pub contacts: &'a [Contact],
    /// Valid or stale (a missing frame has no view).
    pub status: FrameStatus,
}

fn view(solved: &SolvedFrame, stale: bool) -> FrameView<'_> {
    FrameView {
        state: &solved.state,
        contacts: &solved.contacts,
        status: if stale {
            FrameStatus::Stale
        } else {
            FrameStatus::Valid
        },
    }
}

pub struct Simulation {
    /// Normalised (`BodyId` order).
    pub(crate) setup: SimSetup,
    pub(crate) hash: u64,
    pub(crate) cache: SimCache,
    solver: Box<dyn Solver>,
    /// Built hulls and decompositions, kept for the next solver start.
    shapes: ShapeCache,
    /// Each collider's debug outline in its own space, in collider order;
    /// filled on the first debug drawing after a setup change.
    pub(crate) outlines: OnceLock<Vec<Vec<Segment>>>,
    /// The frame the solver's state belongs to; `None` when it must be
    /// restored from a checkpoint before it can step.
    solver_at: Option<i32>,
    /// The user's step hook, handed to every solver this simulation
    /// starts.
    hook: Option<std::sync::Arc<dyn crate::hooks::StepHook>>,
    /// The particle systems (stage 4), stepped after the solver; `None`
    /// without any.
    particles: Option<ParticleWorld>,
    /// The particles where the solver is now (`solver_at`).
    particle_state: Vec<ParticleFrame>,
    /// The cloth (stage 6), stepped after the particles; `None` without
    /// any.
    cloths: Option<ClothWorld>,
    /// The cloth where the solver is now (`solver_at`).
    cloth_state: Vec<ClothFrame>,
    /// Sand, snow, soil and liquid (stage 8), stepped after the cloth;
    /// `None` without any.
    mpms: Option<MpmWorld>,
    /// The material points where the solver is now (`solver_at`).
    mpm_state: Vec<MpmFrame>,
    /// Smoke and fire (stage 9), stepped after the cloth; `None` without
    /// any.
    smokes: Option<SmokeWorld>,
    /// The smoke where the solver is now (`solver_at`); it goes into every
    /// checkpoint.
    smoke_state: Vec<SmokeGrid>,
    /// FLIP liquid (stage 10), stepped after the smoke; `None` without
    /// any.
    flips: Option<FlipWorld>,
    /// The liquid where the solver is now (`solver_at`); a cached frame
    /// holds all of it.
    flip_state: Vec<FlipFrame>,
    /// Whitewater, stepped after the liquid it is made from; `None`
    /// without any.
    whitewaters: Option<WhitewaterRuns>,
    /// The whitewater where the solver is now (`solver_at`); a cached
    /// frame holds all of it.
    whitewater_state: Vec<WhitewaterFrame>,
}

#[cfg(test)]
thread_local! {
    /// How many frames this thread's simulations stepped: how a test
    /// sees that a change to the whitewater alone steps none.
    pub(crate) static STEPPED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

impl Simulation {
    /// A simulation at its first frame: that frame (the start poses) is
    /// cached and checkpointed, nothing is stepped yet.
    pub fn new(setup: SimSetup) -> Result<Simulation> {
        setup.validate()?;
        let setup = setup.normalized();
        let mut shapes = ShapeCache::default();
        let solver = new_solver_reusing(&setup, &mut shapes)?;
        let particles = ParticleWorld::new(&setup, &mut shapes)?;
        let cloths = ClothWorld::new(&setup, &mut shapes)?;
        let mpms = MpmWorld::new(&setup, &mut shapes)?;
        let smokes = SmokeWorld::new(&setup, &mut shapes)?;
        let flips = FlipWorld::new(&setup, &mut shapes)?;
        let whitewaters = WhitewaterRuns::new(&setup, &mut shapes);
        let mut sim = Simulation {
            whitewaters,
            whitewater_state: Vec::new(),
            flips,
            flip_state: Vec::new(),
            smokes,
            smoke_state: Vec::new(),
            particles,
            cloths,
            cloth_state: Vec::new(),
            mpms,
            mpm_state: Vec::new(),
            particle_state: Vec::new(),
            shapes,
            outlines: OnceLock::new(),
            hash: setup.setup_hash(),
            setup,
            cache: SimCache::default(),
            solver,
            solver_at: None,
            hook: None,
        };
        sim.cache_start_frame()?;
        Ok(sim)
    }

    /// How many built mesh shapes are kept for the next solver start.
    #[cfg(test)]
    pub(crate) fn kept_shapes(&self) -> usize {
        self.shapes.len()
    }

    pub fn setup(&self) -> &SimSetup {
        &self.setup
    }

    pub fn setup_hash(&self) -> u64 {
        self.hash
    }

    pub fn solver_name(&self) -> &'static str {
        self.solver.name()
    }

    /// Which path makes this simulation's frames.
    pub fn compute_path(&self) -> crate::solver::ComputePath {
        #[cfg(feature = "gpu")]
        if let Some(path) = self.particles.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        #[cfg(feature = "gpu")]
        if let Some(path) = self.smokes.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        #[cfg(feature = "gpu")]
        if let Some(path) = self.mpms.as_ref().and_then(|w| w.compute_path()) {
            return path;
        }
        self.solver.compute_path()
    }

    fn start(&self) -> i32 {
        self.setup.settings.frame_start
    }

    fn end(&self) -> i32 {
        self.setup.settings.frame_end
    }

    /// Caches and checkpoints the solver's untouched state as the start frame.
    fn cache_start_frame(&mut self) -> Result<()> {
        let start = self.start();
        let mut solved = self.solver.current(start);
        self.particle_state = self.particles.as_ref().map_or_else(Vec::new, |w| w.start());
        solved.state.particles = self.particle_state.clone();
        self.cloth_state = self.cloths.as_ref().map_or_else(Vec::new, |w| w.start());
        solved.state.cloths = self.cloth_state.clone();
        self.mpm_state = self.mpms.as_ref().map_or_else(Vec::new, |w| w.start());
        solved.state.mpms = self.mpm_state.clone();
        self.smoke_state = self.smokes.as_ref().map_or_else(Vec::new, |w| w.start());
        solved.state.smokes = self
            .smokes
            .as_ref()
            .map_or_else(Vec::new, |w| w.frames(&self.smoke_state));
        self.flip_state = self
            .flips
            .as_ref()
            .map_or_else(Vec::new, |w| w.start(&solved.state));
        solved.state.flips = self.flip_state.clone();
        self.whitewater_state = self.fresh_whitewater();
        solved.state.whitewaters = self.whitewater_state.clone();
        self.cache.store_frame(solved);
        self.cache.store_checkpoint(start, self.snapshot()?);
        self.solver_at = Some(start);
        Ok(())
    }

    /// A cached frame, valid or stale. Never steps. A frame whose points,
    /// cloth or voxels left memory (cache.rs) reads them back; whoever
    /// reads many frames this way calls `trim_cache` after.
    pub fn frame(&self, frame: i32) -> Option<FrameView<'_>> {
        let cached = self.cache.frames.get(&frame)?;
        Some(view(cached.solved(), cached.stale))
    }

    /// A cached frame's bodies, broken constraints and contacts, which
    /// are always in memory: for whoever looks through many frames (the
    /// events, a body's track). The view's particles, liquid, cloth,
    /// material points and smoke are empty when they aren't in memory.
    pub fn frame_bodies(&self, frame: i32) -> Option<FrameView<'_>> {
        let cached = self.cache.frames.get(&frame)?;
        Some(view(cached.small(), cached.stale))
    }

    /// A number for what the cache holds of `frame`, `None` when it holds
    /// nothing: the same number is the same frame, bodies, contacts and
    /// all, and a frame simulated again has a new one. Whoever keeps
    /// something worked out from the frames (the events) sees by it which
    /// frames to look at again. Reads nothing.
    pub fn frame_stamp(&self, frame: i32) -> Option<u64> {
        self.cache.frames.get(&frame).map(|cached| cached.stamp())
    }

    /// Whether `frame` is simulated with the current setup, simulated
    /// with an older one, or not at all. Reads nothing.
    pub fn frame_status(&self, frame: i32) -> FrameStatus {
        match self.cache.frames.get(&frame) {
            None => FrameStatus::Missing,
            Some(c) if c.stale => FrameStatus::Stale,
            Some(_) => FrameStatus::Valid,
        }
    }

    /// How much memory the cached frames' points, cloth and voxels may
    /// take; past it the least recently read frames keep them in a
    /// spill file. `DEFAULT_CACHE_BUDGET` unless set.
    pub fn set_cache_budget(&mut self, bytes: u64) {
        self.cache.set_budget(bytes);
    }

    /// Brings the cache back under its budget after frames were read.
    pub fn trim_cache(&mut self) {
        self.cache.trim();
    }

    /// How much room the cache takes in memory and in its spill file.
    pub fn cache_memory(&self) -> CacheMemory {
        self.cache.memory()
    }

    /// Why the cache can't keep to its budget (the spill file can't be
    /// written: a full disk, say), or `None`. The frames then stay in
    /// memory.
    pub fn cache_problem(&self) -> Option<&str> {
        self.cache.spill_error()
    }

    /// Valid, stale or missing for every frame of the range.
    pub fn cache_status(&self) -> CacheStatus {
        let frames = (self.start()..=self.end())
            .map(|f| match self.cache.frames.get(&f) {
                None => FrameStatus::Missing,
                Some(c) if c.stale => FrameStatus::Stale,
                Some(_) => FrameStatus::Valid,
            })
            .collect();
        CacheStatus {
            frame_start: self.start(),
            frames,
        }
    }

    /// Simulates until every frame up to `target` (clamped to the range) is
    /// valid. Checks `cancel` before each frame: a cancelled run keeps every
    /// frame it finished and leaves a checkpoint there, so the next run
    /// carries on without re-stepping. `on_progress` hears about every frame.
    pub fn advance_to(
        &mut self,
        target: i32,
        cancel: &AtomicBool,
        mut on_progress: impl FnMut(Progress),
    ) -> Result<Progress> {
        let wanted = self.setup.hook_key;
        if wanted.is_some() && self.hook.as_ref().map(|h| h.key()) != wanted {
            return Err(PhysicsError::Solver(
                "the setup's step hook isn't attached (or it changed): attach it first".into(),
            ));
        }
        let target = target.clamp(self.start(), self.end());
        if let Some(cancelled) = self.remake_whitewater(target, cancel, &mut on_progress)? {
            return Ok(cancelled);
        }
        let Some(first_missing) = (self.start()..=target).find(|&f| !self.cache.is_valid(f)) else {
            return Ok(progress(0, 0, Outcome::Finished));
        };
        if self.cache.read_error() {
            return Err(spill_lost());
        }
        let from = self.resume_solver_at(first_missing - 1)?;
        let total = u32::try_from(target - from).unwrap_or(0);
        for (done, frame) in (from + 1..=target).enumerate() {
            let done = done as u32;
            if cancel.load(Ordering::Relaxed) {
                self.checkpoint_here()?;
                let p = progress(done, total - done, Outcome::Cancelled);
                on_progress(p);
                return Ok(p);
            }
            #[cfg(test)]
            STEPPED.with(|n| n.set(n.get() + 1));
            let mut solved = self.solver.step_frame(frame)?;
            self.step_particles(&mut solved, frame);
            self.step_cloths(&mut solved, frame);
            self.step_mpms(&mut solved, frame);
            self.step_smokes(&mut solved, frame);
            self.step_flips(&mut solved, frame);
            self.step_whitewaters(&mut solved, frame);
            self.solver_at = Some(frame);
            if !self.cache.is_valid(frame) {
                self.cache.store_frame(solved);
            } else {
                // A catch-up over valid frames reads each one before it.
                self.cache.trim();
            }
            let interval = self.setup.settings.checkpoint_interval;
            if (frame - self.start()) % interval as i32 == 0
                && self.cache.checkpoint_due(frame, interval)
            {
                self.cache.store_checkpoint(frame, self.snapshot()?);
            }
            on_progress(progress(done + 1, total - done - 1, Outcome::Running));
        }
        let p = progress(total, 0, Outcome::Finished);
        on_progress(p);
        Ok(p)
    }

    /// Brings the solver to a frame at or before `frame` from which stepping
    /// can go on: where it already is, or the nearest checkpoint. Returns
    /// that frame. Frames between it and `frame` are valid and get stepped
    /// again (to the same result) without being rewritten.
    fn resume_solver_at(&mut self, frame: i32) -> Result<i32> {
        let (checkpoint, _) = self.cache.nearest_checkpoint(frame).ok_or_else(|| {
            PhysicsError::Solver(format!("no checkpoint at or before frame {frame}"))
        })?;
        if let Some(at) = self.solver_at
            && (checkpoint..=frame).contains(&at)
            && (at + 1..=frame).all(|f| self.cache.is_valid(f))
        {
            return Ok(at);
        }
        let at = self.restore_nearest(frame)?;
        self.solver_at = Some(at);
        // A cached frame holds the particles' whole state.
        self.particle_state = match self.cache.frames.get(&at) {
            Some(c) if !c.solved().state.particles.is_empty() => c.solved().state.particles.clone(),
            _ => self.particles.as_ref().map_or_else(Vec::new, |w| w.start()),
        };
        let fresh_cloth = self.cloths.as_ref().map_or_else(Vec::new, |w| w.start());
        self.cloth_state = match self.cache.frames.get(&at) {
            Some(c) if !c.solved().state.cloths.is_empty() => c.solved().state.cloths.clone(),
            _ => fresh_cloth.clone(),
        };
        // A damaged cache can hold cloth whose points don't match the
        // setup's (its pins index them): refuse it rather than panic
        // (review of #862).
        let fits = self.cloth_state.len() == fresh_cloth.len()
            && (self.cloth_state.iter().zip(&fresh_cloth)).all(|(c, f)| {
                c.cloth == f.cloth
                    && c.positions.len() == f.positions.len()
                    && c.velocities.len() == f.velocities.len()
            });
        if !fits {
            return Err(PhysicsError::Solver(format!(
                "the cloth of frame {at} doesn't match its setup; simulate from the start"
            )));
        }
        self.mpm_state = match self.cache.frames.get(&at) {
            Some(c) if !c.solved().state.mpms.is_empty() => c.solved().state.mpms.clone(),
            _ => self.mpms.as_ref().map_or_else(Vec::new, |w| w.start()),
        };
        self.flip_state = match self.cache.frames.get(&at) {
            Some(c) => c.solved().state.flips.clone(),
            None => Vec::new(),
        };
        if self.flips.as_ref().map_or(0, |w| w.runs.len()) != self.flip_state.len() {
            return Err(PhysicsError::Solver(format!(
                "the liquid of frame {at} isn't cached; simulate from the start"
            )));
        }
        self.whitewater_state = self.whitewater_of(at);
        Ok(at)
    }

    /// The whitewater of a setup's start frame: none yet.
    fn fresh_whitewater(&self) -> Vec<WhitewaterFrame> {
        self.whitewaters
            .as_ref()
            .map_or_else(Vec::new, |w| w.start())
    }

    /// The whitewater cached frame `frame` holds, when it is this
    /// setup's; else none yet (a file of a build before whitewater, or
    /// a whitewater added since).
    fn whitewater_of(&self, frame: i32) -> Vec<WhitewaterFrame> {
        match (&self.whitewaters, self.cache.frames.get(&frame)) {
            (Some(runs), Some(c)) if runs.fits(&c.solved().state.whitewaters) => {
                c.solved().state.whitewaters.clone()
            }
            _ => self.fresh_whitewater(),
        }
    }

    /// Makes the whitewater again in the frames up to `target` that are
    /// stale only in it (`update_setup` after a change to the whitewater
    /// alone), from the liquid and bodies they hold: nothing is stepped.
    /// It stops before the first frame that is missing or stale as a
    /// whole; stepping goes on from there. `Some` when it was cancelled.
    fn remake_whitewater(
        &mut self,
        target: i32,
        cancel: &AtomicBool,
        on_progress: &mut impl FnMut(Progress),
    ) -> Result<Option<Progress>> {
        let stale = |cache: &SimCache, f: i32| cache.only_whitewater(f);
        let Some(first) = (self.start()..=target).find(|&f| !self.cache.is_valid(f)) else {
            return Ok(None);
        };
        let last = (first..=target)
            .take_while(|&f| stale(&self.cache, f))
            .last();
        let Some(last) = last else {
            return Ok(None);
        };
        let total = u32::try_from(last - first + 1).unwrap_or(0);
        let mut state = self.whitewater_of(first - 1);
        for (done, frame) in (first..=last).enumerate() {
            let done = done as u32;
            if cancel.load(Ordering::Relaxed) {
                let p = progress(done, total - done, Outcome::Cancelled);
                on_progress(p);
                return Ok(Some(p));
            }
            let cached = self.cache.frames.get_mut(&frame).expect("counted above");
            if let Some(runs) = &self.whitewaters {
                let held = &cached.solved().state;
                runs.step(&mut state, &held.flips, held, frame);
            }
            if self.cache.read_error() {
                return Err(spill_lost());
            }
            let cached = self.cache.frames.get_mut(&frame).expect("counted above");
            cached.put_whitewaters(state.clone());
            if self.solver_at == Some(frame) {
                self.whitewater_state = state.clone();
            }
            self.cache.trim();
            on_progress(progress(done + 1, total - done - 1, Outcome::Running));
        }
        Ok(None)
    }

    /// Steps the particles into `frame` against the bodies of the frame
    /// before (cached) and of `solved`, and puts them in `solved`.
    fn step_particles(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(world) = &self.particles else {
            return;
        };
        let before = self.cache.frames.get(&(frame - 1)).map(|c| FrameView {
            state: &c.solved().state,
            contacts: &c.solved().contacts,
            status: FrameStatus::Valid,
        });
        let now = FrameView {
            state: &solved.state,
            contacts: &solved.contacts,
            status: FrameStatus::Valid,
        };
        let impacts: Vec<Impact> = events_between(before, now, 0.0)
            .into_iter()
            .filter_map(|e| match e {
                SimEvent::Impact { point, impulse, .. } => Some(Impact {
                    point,
                    impulse,
                    velocity: [0.0; 3],
                    broke: false,
                }),
                SimEvent::Broke { constraint } => crack(&self.setup, constraint, &solved.state),
            })
            .collect();
        let before_state = before.map_or(&solved.state, |b| b.state);
        world.step(
            &mut self.particle_state,
            before_state,
            &solved.state,
            &impacts,
            frame,
        );
        solved.state.particles = self.particle_state.clone();
    }

    /// Steps the cloth into `frame` against the bodies of the frame before
    /// (cached) and of `solved`, and puts it in `solved`.
    fn step_cloths(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(world) = &self.cloths else {
            return;
        };
        let before = self
            .cache
            .frames
            .get(&(frame - 1))
            .map_or(&solved.state, |c| &c.solved().state);
        world.step(&mut self.cloth_state, before, &solved.state, frame);
        solved.state.cloths = self.cloth_state.clone();
    }

    /// Steps the material bodies into `frame` against the bodies of the
    /// frame before (cached) and of `solved`, and puts them in `solved`.
    fn step_mpms(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(world) = &self.mpms else {
            return;
        };
        let before = self
            .cache
            .frames
            .get(&(frame - 1))
            .map_or(&solved.state, |c| &c.solved().state);
        world.step(&mut self.mpm_state, before, &solved.state, frame);
        solved.state.mpms = self.mpm_state.clone();
    }

    /// Steps the smoke into `frame` against the bodies of the frame before
    /// (cached) and of `solved`, and puts it in `solved`.
    fn step_smokes(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(world) = &self.smokes else {
            return;
        };
        let before = self
            .cache
            .frames
            .get(&(frame - 1))
            .map_or(&solved.state, |c| &c.solved().state);
        world.step(&mut self.smoke_state, before, &solved.state, frame);
        solved.state.smokes = world.frames(&self.smoke_state);
    }

    /// Steps the liquid into `frame` against the bodies of the frame before
    /// (cached) and of `solved`, and puts it in `solved`.
    fn step_flips(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(world) = &self.flips else {
            return;
        };
        let before = self
            .cache
            .frames
            .get(&(frame - 1))
            .map_or(&solved.state, |c| &c.solved().state);
        world.step(&mut self.flip_state, before, &solved.state, frame);
        solved.state.flips = self.flip_state.clone();
    }

    /// Steps the whitewater into `frame` over the liquid and around the
    /// bodies of `solved`, and puts it in `solved`.
    fn step_whitewaters(&mut self, solved: &mut SolvedFrame, frame: i32) {
        let Some(runs) = &self.whitewaters else {
            return;
        };
        runs.step(
            &mut self.whitewater_state,
            &solved.state.flips,
            &solved.state,
            frame,
        );
        solved.state.whitewaters = self.whitewater_state.clone();
    }

    /// Restores the solver from the latest checkpoint at or before `frame`
    /// that it can read, and returns that checkpoint's frame. A checkpoint
    /// it can't read (one a file written by an older build kept, whose
    /// snapshot holds less) is dropped and the one before it tried; the
    /// start frame's checkpoint is always fresh from the setup, so stepping
    /// can always go on from there. The cached frames stay: stepping again
    /// gives the same result. One the spill file no longer gives back is
    /// an error: the frames there are lost with it.
    fn restore_nearest(&mut self, frame: i32) -> Result<i32> {
        loop {
            let (at, checkpoint) = self.cache.nearest_checkpoint(frame).ok_or_else(|| {
                PhysicsError::Solver(format!("no checkpoint at or before frame {frame}"))
            })?;
            let snapshot = checkpoint.read().map_err(|_| spill_lost())?;
            let read = match &self.smokes {
                Some(_) => crate::smoke_world::split_state(&snapshot),
                None => Ok((&snapshot[..], Vec::new())),
            }
            .and_then(|(snapshot, smoke)| {
                self.solver.restore(snapshot)?;
                Ok(smoke)
            });
            match read {
                Ok(smoke) => {
                    self.smoke_state = smoke;
                    return Ok(at);
                }
                Err(e) if at == self.start() => return Err(e),
                Err(_) => {
                    self.cache.checkpoints.remove(&at);
                }
            }
        }
    }

    /// The solver's snapshot, with the smoke's whole state after it.
    fn snapshot(&self) -> Result<Vec<u8>> {
        let mut bytes = self.solver.snapshot()?;
        if self.smokes.is_some() {
            crate::smoke_world::append_state(&mut bytes, &self.smoke_state)?;
        }
        Ok(bytes)
    }

    /// A checkpoint where the solver is now, unless one is there already.
    fn checkpoint_here(&mut self) -> Result<()> {
        if let Some(at) = self.solver_at
            && !self.cache.checkpoints.contains_key(&at)
        {
            self.cache.store_checkpoint(at, self.snapshot()?);
        }
        Ok(())
    }

    /// Attaches the user's step hook. The setup's `hook_key` must name it
    /// (set it with [`Simulation::update_setup`]), so its frames are
    /// cached for this hook only; stepping refuses while they differ.
    pub fn set_hook(&mut self, hook: Option<std::sync::Arc<dyn crate::hooks::StepHook>>) {
        self.solver.set_hook(hook.clone());
        self.hook = hook;
    }

    /// Takes a changed setup. Frames from `from_frame` on turn stale when
    /// only kinematic tracks (or the last frame) changed; any other change
    /// turns the whole range stale. Stale frames stay visible until they are
    /// simulated again. When only the whitewater changed, the frames keep
    /// everything else and only their whitewater is made again.
    pub fn update_setup(&mut self, new: SimSetup, from_frame: i32) -> Result<()> {
        new.validate()?;
        let new = new.normalized();
        let new_hash = new.setup_hash();
        if new_hash == self.hash {
            return Ok(());
        }
        if new.hash_without_whitewater() == self.setup.hash_without_whitewater() {
            self.whitewaters = WhitewaterRuns::new(&new, &mut self.shapes);
            self.setup = new;
            self.hash = new_hash;
            // The solver and its checkpoints are as they were. The start
            // frame holds no whitewater whatever the setup.
            let start = self.start();
            let fresh = self.fresh_whitewater();
            if let Some(cached) = self.cache.frames.get_mut(&start) {
                cached.put_whitewaters(fresh.clone());
            }
            if self.solver_at == Some(start) {
                self.whitewater_state = fresh;
            }
            self.cache.mark_whitewater_stale_from(start + 1);
            return Ok(());
        }
        let only_tracks_or_end = new.static_hash() == self.setup.static_hash();
        self.solver = new_solver_reusing(&new, &mut self.shapes)?;
        self.particles = ParticleWorld::new(&new, &mut self.shapes)?;
        self.cloths = ClothWorld::new(&new, &mut self.shapes)?;
        self.mpms = MpmWorld::new(&new, &mut self.shapes)?;
        self.smokes = SmokeWorld::new(&new, &mut self.shapes)?;
        self.flips = FlipWorld::new(&new, &mut self.shapes)?;
        self.whitewaters = WhitewaterRuns::new(&new, &mut self.shapes);
        self.solver.set_hook(self.hook.clone());
        self.setup = new;
        self.hash = new_hash;
        self.outlines = OnceLock::new();
        self.cache.keep_range(self.start(), self.end());
        if only_tracks_or_end {
            // The start frame never depends on a track.
            self.cache.mark_stale_from(from_frame.max(self.start() + 1));
            // The start checkpoint survives; the next run resumes from the
            // nearest one before the change with the new tracks.
            self.solver_at = None;
        } else {
            self.cache.mark_stale_from(self.start());
            self.cache_start_frame()?;
        }
        Ok(())
    }
}

pub(crate) fn spill_lost() -> PhysicsError {
    PhysicsError::Solver(
        "frames of the cache couldn't be read back from its spill file; \
         clear the cache and simulate again"
            .into(),
    )
}

fn progress(done: u32, left: u32, outcome: Outcome) -> Progress {
    Progress {
        done,
        left,
        outcome,
    }
}
