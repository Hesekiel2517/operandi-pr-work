//! The result cache: every simulated frame and the solver checkpoints to
//! resume from.
//!
//! Frames stay in memory up to a budget. Past it the least recently read
//! ones keep only their bodies and contacts there; their points, cloth
//! and voxels go to a spill file (spill.rs) and are read back the next
//! time someone asks for them. A million particles are about 70 MB a
//! frame, so without this a few hundred frames filled the memory.
//!
//! Ported from aisPhysics (`cache.py`, SimCache) under the MIT licence;
//! its copyright and permission notice is in
//! LICENSES/MIT-aisPhysics.txt (see also NOTICE and docs/DEPENDENCIES.md).
//! The budget and the spill file are Operandi's own.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crate::cloth::ClothFrame;
use crate::flip::FlipFrame;
use crate::mpm::MpmFrame;
use crate::particles::ParticleFrame;
use crate::results::FrameState;
use crate::smoke::SmokeFrame;
use crate::solver::SolvedFrame;
use crate::spill::{Extent, SpillFile};

/// How much memory a simulation's frames take before the least recently
/// read ones go to the spill file, unless core sets another
/// (`Simulation::set_cache_budget`).
pub const DEFAULT_CACHE_BUDGET: u64 = 2 << 30;
/// A frame smaller than this never leaves memory: bodies and contacts
/// stay there anyway, and a file read costs more than it saves.
const SMALL_FRAME: usize = 64 << 10;
/// The frames read last always stay in memory: stepping reads the frame
/// before, and the window shows one.
const KEPT_FRAMES: usize = 2;

/// Counts reads of frames, so the least recently read one is known.
static CLOCK: AtomicU64 = AtomicU64::new(1);

fn now() -> u64 {
    CLOCK.fetch_add(1, Ordering::Relaxed)
}

/// One frame in the cache.
pub(crate) struct CachedFrame {
    /// Simulated with an older setup.
    pub stale: bool,
    /// The whole frame, while it is in memory.
    full: OnceLock<Box<SolvedFrame>>,
    /// Once written to the spill file: where its big lists are, and the
    /// rest of it.
    spilled: Option<Spilled>,
    /// About how much memory its big lists take.
    bytes: usize,
    /// When it was last read, on `CLOCK`.
    used: AtomicU64,
}

#[derive(Clone)]
struct Spilled {
    /// The frame without its big lists.
    small: Arc<SolvedFrame>,
    lists: Arc<Extent>,
}

/// A frame's big lists as they are written to the spill file.
type Lists = (
    Vec<FlipFrame>,
    Vec<ParticleFrame>,
    Vec<ClothFrame>,
    Vec<MpmFrame>,
    Vec<SmokeFrame>,
);

fn take_lists(state: &mut FrameState) -> Lists {
    (
        std::mem::take(&mut state.flips),
        std::mem::take(&mut state.particles),
        std::mem::take(&mut state.cloths),
        std::mem::take(&mut state.mpms),
        std::mem::take(&mut state.smokes),
    )
}

fn put_lists(state: &mut FrameState, lists: Lists) {
    (
        state.flips,
        state.particles,
        state.cloths,
        state.mpms,
        state.smokes,
    ) = lists;
}

/// About how many bytes a frame's big lists take in memory.
fn list_bytes(state: &FrameState) -> usize {
    fn of<T>(list: &[T]) -> usize {
        std::mem::size_of_val(list)
    }
    let flips = state.flips.iter().map(|f| {
        of(&f.ids)
            + of(&f.positions)
            + of(&f.velocities)
            + of(&f.affine)
            + of(&f.rest)
            + of(&f.rest_distortion)
            + of(&f.interior)
    });
    let particles = state.particles.iter().map(|p| {
        of(&p.ids)
            + of(&p.positions)
            + of(&p.velocities)
            + of(&p.orientations)
            + of(&p.spins)
            + of(&p.scales)
            + of(&p.ages)
            + of(&p.lifetimes)
            + of(&p.prototypes)
            + of(&p.hits)
            + of(&p.deaths)
    });
    let cloths = state
        .cloths
        .iter()
        .map(|c| of(&c.positions) + of(&c.velocities));
    let mpms = state.mpms.iter().map(|m| {
        of(&m.ids)
            + of(&m.positions)
            + of(&m.velocities)
            + of(&m.affine)
            + of(&m.deformation)
            + of(&m.plastic)
            + of(&m.rest)
            + of(&m.rest_distortion)
    });
    let smokes = state.smokes.iter().map(|s| {
        of(&s.density) + of(&s.temperature) + of(&s.fuel) + of(&s.flame) + of(&s.velocity)
    });
    flips.sum::<usize>()
        + particles.sum::<usize>()
        + cloths.sum::<usize>()
        + mpms.sum::<usize>()
        + smokes.sum::<usize>()
}

impl CachedFrame {
    pub fn new(solved: SolvedFrame, stale: bool) -> Self {
        CachedFrame {
            stale,
            bytes: list_bytes(&solved.state),
            full: OnceLock::from(Box::new(solved)),
            spilled: None,
            used: AtomicU64::new(now()),
        }
    }

    /// The whole frame. Its big lists are read back from the spill file
    /// when they aren't in memory; should that fail, they are empty and
    /// the file is marked (`SimCache::read_error`).
    pub fn solved(&self) -> &SolvedFrame {
        self.used.store(now(), Ordering::Relaxed);
        self.full.get_or_init(|| {
            let spilled = (self.spilled.as_ref()).expect("a frame is in memory or spilled");
            let mut solved = Box::new((*spilled.small).clone());
            let lists = (spilled.lists.read().ok())
                .and_then(|bytes| postcard::from_bytes::<Lists>(&bytes).ok());
            if let Some(lists) = lists {
                put_lists(&mut solved.state, lists);
            }
            solved
        })
    }

    /// The whole frame, to change: what the spill file holds of it no
    /// longer counts.
    pub fn solved_mut(&mut self) -> &mut SolvedFrame {
        self.solved();
        self.spilled = None;
        self.full.get_mut().expect("just read")
    }

    /// Counts the big lists again, after `solved_mut` changed them.
    fn recount(&mut self) {
        if let Some(solved) = self.full.get() {
            self.bytes = list_bytes(&solved.state);
        }
    }

    /// The frame's bodies, broken constraints and contacts, which are
    /// always in memory. Its points, cloth and voxels are empty when
    /// they aren't: read `solved` for them.
    pub fn small(&self) -> &SolvedFrame {
        match (self.full.get(), &self.spilled) {
            (Some(solved), _) => solved,
            (None, Some(spilled)) => &spilled.small,
            (None, None) => unreachable!("a frame is in memory or spilled"),
        }
    }

    /// How many bytes of big lists it holds in memory now.
    fn in_memory(&self) -> usize {
        if self.full.get().is_some() {
            self.bytes
        } else {
            0
        }
    }

    /// Takes the big lists out of memory, writing them to `spill` first
    /// unless they are there already. On a failed write the frame stays
    /// as it is.
    fn evict(&mut self, spill: &Arc<SpillFile>) -> std::io::Result<()> {
        let Some(mut solved) = self.full.take() else {
            return Ok(());
        };
        if self.spilled.is_some() {
            return Ok(());
        }
        let lists = take_lists(&mut solved.state);
        let written = postcard::to_stdvec(&lists)
            .map_err(std::io::Error::other)
            .and_then(|bytes| spill.write(&bytes));
        match written {
            Ok(extent) => {
                self.spilled = Some(Spilled {
                    small: Arc::new(*solved),
                    lists: Arc::new(extent),
                });
                Ok(())
            }
            Err(e) => {
                put_lists(&mut solved.state, lists);
                self.full = OnceLock::from(solved);
                Err(e)
            }
        }
    }
}

impl Clone for CachedFrame {
    fn clone(&self) -> Self {
        CachedFrame {
            stale: self.stale,
            full: self.full.clone(),
            spilled: self.spilled.clone(),
            bytes: self.bytes,
            used: AtomicU64::new(self.used.load(Ordering::Relaxed)),
        }
    }
}

impl PartialEq for CachedFrame {
    fn eq(&self, other: &Self) -> bool {
        self.stale == other.stale && self.solved() == other.solved()
    }
}

impl std::fmt::Debug for CachedFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedFrame")
            .field("frame", &self.small().state.frame)
            .field("stale", &self.stale)
            .field("in_memory", &self.full.get().is_some())
            .finish()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SimCache {
    pub frames: BTreeMap<i32, CachedFrame>,
    /// Solver snapshots, each taken at the end of its frame.
    pub checkpoints: BTreeMap<i32, Vec<u8>>,
    /// How many bytes of big lists the frames may hold in memory.
    budget: u64,
    /// Made the first time a frame has to leave memory.
    spill: Option<Arc<SpillFile>>,
    /// Why frames can't leave memory (a full disk, say); they stay.
    spill_error: Option<String>,
}

impl Default for SimCache {
    fn default() -> Self {
        SimCache {
            frames: BTreeMap::new(),
            checkpoints: BTreeMap::new(),
            budget: DEFAULT_CACHE_BUDGET,
            spill: None,
            spill_error: None,
        }
    }
}

/// How much room a simulation's cache takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheMemory {
    /// Bytes of points, cloth and voxels in memory, about.
    pub in_memory: u64,
    /// Bytes in the spill file.
    pub on_disk: u64,
    /// Bytes of solver checkpoints in memory.
    pub checkpoints: u64,
    /// What the frames may take in memory.
    pub budget: u64,
}

impl SimCache {
    pub fn store_frame(&mut self, solved: SolvedFrame) {
        let frame = solved.state.frame;
        self.frames.insert(frame, CachedFrame::new(solved, false));
        self.trim();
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

    /// After frames were put in or changed by hand (a file just read):
    /// counts them again and brings them under the budget.
    pub fn recount(&mut self) {
        self.frames.values_mut().for_each(CachedFrame::recount);
        self.trim();
    }

    pub fn set_budget(&mut self, bytes: u64) {
        self.budget = bytes;
        self.trim();
    }

    pub fn memory(&self) -> CacheMemory {
        CacheMemory {
            in_memory: self.frames.values().map(|f| f.in_memory() as u64).sum(),
            on_disk: self.spill.as_ref().map_or(0, |s| s.used()),
            checkpoints: self.checkpoints.values().map(|c| c.len() as u64).sum(),
            budget: self.budget,
        }
    }

    /// Why frames can't leave memory although the budget is full.
    pub fn spill_error(&self) -> Option<&str> {
        self.spill_error.as_deref()
    }

    /// Whether a frame couldn't be read back from the spill file: its
    /// points are lost, and nothing may be stepped on from it.
    pub fn read_error(&self) -> bool {
        self.spill.as_ref().is_some_and(|s| s.failed())
    }

    /// Brings the frames in memory back under the budget: the least
    /// recently read ones go to the spill file. Reading frames only
    /// brings them in, so whoever reads many calls this after.
    pub fn trim(&mut self) {
        let mut in_memory: u64 = self.frames.values().map(|f| f.in_memory() as u64).sum();
        if in_memory <= self.budget {
            return;
        }
        let mut held: Vec<(u64, i32)> = self
            .frames
            .iter()
            .filter(|(_, f)| f.in_memory() >= SMALL_FRAME)
            .map(|(&frame, f)| (f.used.load(Ordering::Relaxed), frame))
            .collect();
        held.sort_unstable();
        held.truncate(held.len().saturating_sub(KEPT_FRAMES));
        if held.is_empty() {
            return;
        }
        let spill = match &self.spill {
            Some(spill) => spill.clone(),
            None => match SpillFile::create() {
                Ok(spill) => self.spill.insert(spill).clone(),
                Err(e) => {
                    self.spill_error = Some(e.to_string());
                    return;
                }
            },
        };
        for (_, frame) in held {
            if in_memory <= self.budget {
                break;
            }
            let cached = self.frames.get_mut(&frame).expect("listed above");
            let bytes = cached.in_memory() as u64;
            if let Err(e) = cached.evict(&spill) {
                self.spill_error = Some(e.to_string());
                return;
            }
            in_memory -= bytes;
        }
        self.spill_error = None;
    }
}
