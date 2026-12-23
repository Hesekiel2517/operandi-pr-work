//! Bodies that stand still give the liquid the same solid voxels and the
//! same distances to their surfaces every step. Under pouring syrup a
//! plate and a stack of pancakes took over a third of each step to work
//! them out again: the voxels inside each body, and every grid point near
//! one projected onto its surface (`flip_level.rs` `node_distances`).
//!
//! While no body moves, this keeps both for a region of the domain a
//! little bigger than the step's box (`FlipRun::cut_to`) and cuts each
//! later box out of them, until a box reaches past the region (the liquid
//! spread) and a bigger one is worked out. Which grid points count as
//! near a body still comes from the box's own solid voxels, as before, so
//! a box gets the numbers it would have worked out itself, to rounding (a
//! point's place is reckoned from the region's corner, not the box's).
//! Once a body moves (or has any velocity), every step works them out
//! anew, as before.

use std::sync::{Arc, Mutex};

use crate::MAX_FLIP_VOXELS;
use crate::flip_level::{NodeDistance, node_distances, node_distances_by};
use crate::flip_seed::PlacedCollider;
use crate::results::FrameState;
use crate::smoke_advect::Dims;
use crate::smoke_window::Window;
use crate::smoke_world::{SmokeCollider, Solids, mark_solids};

/// Voxels the region reaches past a box each way, at least: the liquid's
/// box grows a voxel or two a step, so a region lasts many steps.
const REGION_MARGIN: usize = 8;

/// The solid voxels and grid point distances of one domain, while its
/// bodies stand where they stood.
pub(crate) struct Still {
    /// Which bodies, and where: every placed collider's body and pose.
    key: Key,
    /// The domain, and the region of it kept.
    domain: Dims,
    region: Window,
    /// The region's grid.
    d: Dims,
    solids: Solids,
    nodes: Vec<NodeDistance>,
}

/// Each placed collider's body id and pose (translation, then rotation),
/// as bit patterns.
type Key = Vec<(u64, [u32; 7])>;

/// The last [`Still`], shared by the steps of a world.
#[derive(Default)]
pub(crate) struct SolidCache(Mutex<Option<Arc<Still>>>);

/// The bodies' key, or `None` while any of them moves.
fn key_of(placed: &[PlacedCollider]) -> Option<Key> {
    placed
        .iter()
        .map(|p| {
            let moving = p.linear.length_squared() > 0.0 || p.angular.length_squared() > 0.0;
            if moving {
                return None;
            }
            let (t, q) = (p.pose.translation, p.pose.rotation);
            let bits = [t.x, t.y, t.z, q.x, q.y, q.z, q.w].map(f32::to_bits);
            Some((p.collider.body.0, bits))
        })
        .collect()
}

/// Where a step stands: its bodies between two frames, `t` of the way.
pub(crate) struct At<'a> {
    pub colliders: &'a [SmokeCollider],
    pub before: &'a FrameState,
    pub now: &'a FrameState,
    pub t: f32,
}

/// Whether box `inner` lies inside box `outer` (both in the domain).
fn inside(inner: &Window, outer: &Window) -> bool {
    (0..3)
        .all(|a| inner.lo[a] >= outer.lo[a] && inner.lo[a] + inner.n[a] <= outer.lo[a] + outer.n[a])
}

impl SolidCache {
    /// The still solids and distances around box `window` of `domain` for
    /// bodies `placed` at `at`: kept from an earlier step when nothing
    /// moved since and the box lies in the kept region, worked out for a
    /// region around the box otherwise; `None` while any body moves, or
    /// when the region would be bigger than a liquid's grid may be.
    pub fn still(
        &self,
        domain: &Dims,
        window: &Window,
        placed: &[PlacedCollider],
        at: &At,
    ) -> Option<Arc<Still>> {
        let key = key_of(placed)?;
        let mut kept = self.0.lock().ok()?;
        if let Some(still) = kept.as_ref()
            && still.holds(&key, domain, window)
        {
            return Some(Arc::clone(still));
        }
        let grow = REGION_MARGIN.max(window.n.into_iter().max().unwrap_or(0) / 4);
        let hi = [0, 1, 2].map(|a| window.lo[a] + window.n[a]);
        let region = Window::around(domain, window.lo, hi, grow);
        if region.cells() as u64 > MAX_FLIP_VOXELS {
            return None;
        }
        let d = region.dims(domain);
        let mut solids = Solids {
            solid: vec![false; d.cells()],
            velocity: vec![[0.0; 3]; d.cells()],
        };
        mark_solids(at.colliders, &d, at.before, at.now, at.t, &mut solids);
        let nodes = node_distances(&d, &solids.solid, placed);
        let still = Arc::new(Still {
            key,
            domain: *domain,
            region,
            d,
            solids,
            nodes,
        });
        *kept = Some(Arc::clone(&still));
        Some(still)
    }

    /// The kept [`Still`] for box `window` of `domain` and `placed`, if
    /// there is one: what a step's [`SolidCache::still`] left, for the rest
    /// of that step.
    pub fn kept(
        &self,
        domain: &Dims,
        window: &Window,
        placed: &[PlacedCollider],
    ) -> Option<Arc<Still>> {
        let key = key_of(placed)?;
        let kept = self.0.lock().ok()?;
        kept.as_ref()
            .filter(|still| still.holds(&key, domain, window))
            .map(Arc::clone)
    }
}

impl Still {
    fn holds(&self, key: &Key, domain: &Dims, window: &Window) -> bool {
        self.key == *key && self.domain == *domain && inside(window, &self.region)
    }

    /// Where box `window` starts in the region.
    fn offset(&self, window: &Window) -> [usize; 3] {
        [0, 1, 2].map(|a| window.lo[a] - self.region.lo[a])
    }

    /// The solid voxels of box `window` of the domain.
    pub fn solids(&self, window: &Window) -> Solids {
        let (lo, n) = (self.offset(window), window.n);
        let cells = n[0] * n[1] * n[2];
        let mut solid = Vec::with_capacity(cells);
        let mut velocity = Vec::with_capacity(cells);
        for k in 0..n[2] {
            for j in 0..n[1] {
                let from = self.d.cell(lo[0], lo[1] + j, lo[2] + k);
                solid.extend_from_slice(&self.solids.solid[from..from + n[0]]);
                velocity.extend_from_slice(&self.solids.velocity[from..from + n[0]]);
            }
        }
        Solids { solid, velocity }
    }

    /// The grid point distances of box `window` (whose grid is `b`), with
    /// `solid` its solid voxels.
    pub fn nodes(&self, b: &Dims, window: &Window, solid: &[bool]) -> Vec<NodeDistance> {
        let lo = self.offset(window);
        let nn = self.d.n.map(|v| v + 1);
        node_distances_by(b, solid, true, |ijk| {
            let [i, j, k] = [0, 1, 2].map(|a| ijk[a] + lo[a]);
            self.nodes[i + nn[0] * (j + nn[1] * k)]
        })
    }
}
