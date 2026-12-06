//! The solver interface. Core never sees it: it talks to
//! [`crate::Simulation`], which drives a solver frame by frame and keeps
//! the cache. Rapier is the solver through stage 1; AVBD and others come
//! later behind the same trait.

use crate::error::Result;
use crate::results::{Contact, FrameState};
use crate::setup::SimSetup;
use crate::shape_cache::ShapeCache;

/// What a solver knows at the end of a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SolvedFrame {
    pub state: FrameState,
    /// Contacts touching at the end of the frame, sorted by body pair.
    pub contacts: Vec<Contact>,
}

/// A solver: steps whole frames and can save and restore its full state.
///
/// `restore` of a `snapshot` taken after frame `n`, followed by stepping,
/// must give bit for bit the same frames as stepping on from `n` without
/// the round trip. The stepper relies on it for resuming.
pub trait Solver: Send {
    /// A short name, stored in the cache file.
    fn name(&self) -> &'static str;
    /// Advances one whole frame (all its substeps) to `frame`.
    fn step_frame(&mut self, frame: i32) -> Result<SolvedFrame>;
    /// The state as it is now, labelled `frame`.
    fn current(&self, frame: i32) -> SolvedFrame;
    /// Everything needed to carry on later from exactly here.
    fn snapshot(&self) -> Result<Vec<u8>>;
    /// Goes back to a snapshot this solver (with the same setup) made.
    fn restore(&mut self, snapshot: &[u8]) -> Result<()>;
}

/// The solver for a setup at its start frame. One choice in stage 0.
pub fn new_solver(setup: &SimSetup) -> Result<Box<dyn Solver>> {
    new_solver_reusing(setup, &mut ShapeCache::default())
}

/// [`new_solver`], taking built mesh shapes from `shapes` and leaving this
/// setup's there for the next start.
pub(crate) fn new_solver_reusing(
    setup: &SimSetup,
    shapes: &mut ShapeCache,
) -> Result<Box<dyn Solver>> {
    let solver = crate::rapier_solver::RapierSolver::new(setup, shapes)?;
    Ok(Box::new(solver))
}
