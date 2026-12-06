//! The in-memory result cache: every simulated frame and the solver
//! checkpoints to resume from.
//!
//! Ported from aisPhysics (`cache.py`, SimCache) under the MIT licence;
//! its copyright and permission notice is in
//! LICENSES/MIT-aisPhysics.txt (see also NOTICE and docs/DEPENDENCIES.md).

use std::collections::BTreeMap;

use crate::solver::SolvedFrame;

/// One frame in the cache.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CachedFrame {
    pub solved: SolvedFrame,
    /// Simulated with an older setup.
    pub stale: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SimCache {
    pub frames: BTreeMap<i32, CachedFrame>,
    /// Solver snapshots, each taken at the end of its frame.
    pub checkpoints: BTreeMap<i32, Vec<u8>>,
}

impl SimCache {
    pub fn store_frame(&mut self, solved: SolvedFrame) {
        let frame = solved.state.frame;
        let stale = false;
        self.frames.insert(frame, CachedFrame { solved, stale });
    }

    pub fn store_checkpoint(&mut self, frame: i32, snapshot: Vec<u8>) {
        self.checkpoints.insert(frame, snapshot);
    }

    /// The latest checkpoint at or before `frame`.
    pub fn nearest_checkpoint(&self, frame: i32) -> Option<(i32, &[u8])> {
        self.checkpoints
            .range(..=frame)
            .next_back()
            .map(|(&f, s)| (f, s.as_slice()))
    }

    pub fn is_valid(&self, frame: i32) -> bool {
        self.frames.get(&frame).is_some_and(|f| !f.stale)
    }

    /// Frames from `frame` on stay visible but are marked stale; their
    /// checkpoints go, as they no longer lead anywhere valid.
    pub fn mark_stale_from(&mut self, frame: i32) {
        for cached in self.frames.range_mut(frame..).map(|(_, f)| f) {
            cached.stale = true;
        }
        self.checkpoints.retain(|&f, _| f < frame);
    }

    /// Drops everything outside `first..=last` (the range changed).
    pub fn keep_range(&mut self, first: i32, last: i32) {
        self.frames.retain(|&f, _| (first..=last).contains(&f));
        self.checkpoints.retain(|&f, _| (first..=last).contains(&f));
    }
}
