//! The Instance Set (Particles & Replicator concept step 1, provisional):
//! what an Instancer hands every consumer, one row per copy it shows.
//! Each row has the copy's stable instance id, the item copied, its world
//! matrix and its offset from its point (`Copy`), the time it reads, its
//! shading random number, and what its point carried in the point stream
//! (time attributes, `color`, any other named attribute).
//!
//! The viewport, Cycles and the USD export still read the evaluated
//! scene's Mesh Instances that `replicator::expand` makes from the same
//! copies; the set is the one place a consumer can read every copy's
//! values without rebuilding them (copy picking, scripts, and later the
//! renderers directly).
use super::point_set::{Column, PointSet, attr};
use super::replicator::Copy;
use crate::Scene;
use crate::time_tick::Tick;
use glam::DVec3;
use std::collections::BTreeMap;

/// What a copy's point carries besides its place, for the Instancer's
/// stages after placement.
#[derive(Clone, Debug, PartialEq)]
pub struct CopyExtra {
    /// Seconds subtracted from the copy's time (`time_offset`).
    pub time_offset: f64,
    /// A factor on the copy's playback speed (`time_scale`).
    pub time_scale: f64,
    /// The point's `color`, when the stream has one.
    pub color: Option<DVec3>,
    /// The point's index in the stream it came from.
    pub point: usize,
}

impl Default for CopyExtra {
    fn default() -> Self {
        Self {
            time_offset: 0.,
            time_scale: 1.,
            color: None,
            point: 0,
        }
    }
}

impl CopyExtra {
    /// Point `v`'s extras in `set`.
    pub(crate) fn of(set: &PointSet, v: usize) -> Self {
        Self {
            time_offset: set.number(attr::TIME_OFFSET, v).unwrap_or(0.),
            time_scale: set.number(attr::TIME_SCALE, v).unwrap_or(1.),
            color: set.vector(attr::COLOR, v),
            point: v,
        }
    }

    /// Whether the point shifts or scales the copy's time.
    pub fn has_time(&self) -> bool {
        self.time_offset != 0. || self.time_scale != 1.
    }
}

/// An Instancer's copies with every value a consumer reads, one row each.
#[derive(Clone, Debug, Default)]
pub struct InstanceSet {
    pub replicator: u64,
    pub copies: Vec<Copy>,
    pub extras: Vec<CopyExtra>,
    /// The time each copy reads; empty when every copy reads the scene's.
    pub times: Vec<Tick>,
    /// Each copy's shading random number (Cycles' Object Info Random is
    /// this over `u32::MAX`).
    pub randoms: Vec<u32>,
    /// Every named attribute of the copies' points, one value per copy.
    pub attributes: BTreeMap<String, Column>,
}

impl InstanceSet {
    pub fn len(&self) -> usize {
        self.copies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.copies.is_empty()
    }

    /// The row of the copy with instance id `id`.
    pub fn row(&self, id: u64) -> Option<usize> {
        self.copies.iter().position(|c| c.id == id)
    }

    /// Row `i`'s colour: its point's `color`, else none.
    pub fn color(&self, i: usize) -> Option<DVec3> {
        self.extras.get(i)?.color
    }
}

/// Instancer `rep`'s Instance Set: for renders (`display` off, Density)
/// or the viewport (Display Density). Empty when it shows nothing.
pub fn instance_set(scene: &Scene, rep: u64, display: bool) -> InstanceSet {
    let Some(settings) = scene.item(rep).and_then(|i| i.replicator.as_deref()) else {
        return InstanceSet::default();
    };
    let (made, _, times) = super::replicator::timed_copies_ex(scene, rep, display);
    let randoms = made
        .iter()
        .map(|(c, _)| super::replicator::copy_shading_random(settings.seed, rep, c.id, None))
        .collect();
    let attributes = gathered_attributes(scene, settings.point_source, &made);
    let (copies, extras) = made.into_iter().unzip();
    InstanceSet {
        replicator: rep,
        copies,
        extras,
        times,
        randoms,
        attributes,
    }
}

/// The source stream's named attributes, read at each copy's point.
fn gathered_attributes(
    scene: &Scene,
    source: u64,
    made: &[(Copy, CopyExtra)],
) -> BTreeMap<String, Column> {
    let Some(set) = super::point_set::of_item(scene, source, super::replicator::MAX_COPIES) else {
        return BTreeMap::new();
    };
    set.attributes
        .iter()
        .map(|(name, column)| {
            let at = made.iter().map(|(_, x)| x.point);
            let picked = match column {
                Column::Number(v) => {
                    Column::Number(at.map(|i| v.get(i).copied().unwrap_or(0.)).collect())
                }
                Column::Vector(v) => Column::Vector(
                    at.map(|i| v.get(i).copied().unwrap_or(DVec3::ZERO))
                        .collect(),
                ),
            };
            (name.clone(), picked)
        })
        .collect()
}
