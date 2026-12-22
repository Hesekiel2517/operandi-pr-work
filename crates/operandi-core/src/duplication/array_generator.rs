//! Array Generator sampling (generator.rs, Particles & Replicator concept
//! step 2, provisional): points laid out as a grid, a circle or a line in
//! the generator's own space, for an Instancer's Point Source, as Modo's
//! Particle Generator does (Array, Radial, Linear).
//!
//! The generator item's own transform places, turns and sizes the layout,
//! so moving the generator moves every copy. Point `i` keeps id `i`
//! (Sequential Ids) or a scrambled id from `i` and the Seed (Random Ids);
//! a scrambled id is still unique, so a copy keeps its random values while
//! the counts don't change.
//!
//! - **Grid:** Count X × Y × Z points over Size X, Y, Z metres, from a
//!   corner at the origin or centred on it.
//! - **Circle:** Count points on a circle of Radius in the XZ plane from
//!   Start Angle to End Angle (a full turn doesn't repeat its start). With
//!   Align, each point's Z axis points along the circle.
//! - **Line:** Count points along Size (a vector); each point turns by Step
//!   Rotation and scales by Step Scale more than the one before it.
use super::point_set::PointSet;
use crate::{Result, Scene};
use glam::{DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};

/// The most points per axis or per circle and line.
pub const MAX_COUNT: u32 = 100_000;

/// How an Array Generator lays out its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrayShape {
    #[default]
    Grid,
    Circle,
    Line,
}

impl ArrayShape {
    pub const ALL: [ArrayShape; 3] = [ArrayShape::Grid, ArrayShape::Circle, ArrayShape::Line];
    pub fn label(self) -> &'static str {
        match self {
            ArrayShape::Grid => "Grid",
            ArrayShape::Circle => "Circle",
            ArrayShape::Line => "Line",
        }
    }
}

/// An Array Generator's layout (`Generator::array`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ArrayLayout {
    pub shape: ArrayShape,
    /// Grid: points per axis. Circle and Line use X.
    pub count: [u32; 3],
    /// Grid: metres from the first to the last point per axis. Line: the
    /// vector from the first point to the last.
    pub size: DVec3,
    /// Grid: centred on the generator's origin instead of starting there.
    pub centered: bool,
    /// Circle: metres.
    pub radius: f64,
    /// Circle: degrees about Y, 0 on +X.
    pub start_angle: f64,
    pub end_angle: f64,
    /// Line: degrees per axis each point turns more than the one before.
    pub step_rotation: DVec3,
    /// Line: percent of the one before's size (100: all alike).
    pub step_scale: f64,
    /// Ids scrambled from the index and the Seed instead of 0, 1, 2…
    pub random_ids: bool,
}

impl Default for ArrayLayout {
    fn default() -> Self {
        Self {
            shape: ArrayShape::Grid,
            count: [5, 1, 5],
            size: DVec3::new(4., 0., 4.),
            centered: true,
            radius: 2.,
            start_angle: 0.,
            end_angle: 360.,
            step_rotation: DVec3::ZERO,
            step_scale: 100.,
            random_ids: false,
        }
    }
}

impl ArrayLayout {
    pub fn validate(&self) -> Result<()> {
        if self.count.iter().any(|&n| n == 0 || n > MAX_COUNT) {
            return Err(format!("Counts are whole numbers from 1 to {MAX_COUNT}"));
        }
        let numbers = [
            self.radius,
            self.start_angle,
            self.end_angle,
            self.step_scale,
        ];
        if !(self.size.is_finite() && self.step_rotation.is_finite())
            || !numbers.iter().all(|v| v.is_finite())
        {
            return Err("Array Generator settings must be finite".into());
        }
        if self.step_scale <= 0. {
            return Err("Step Scale is more than 0 %".into());
        }
        Ok(())
    }

    /// How many points the layout makes, before Max Points.
    pub fn count(&self) -> u64 {
        match self.shape {
            ArrayShape::Grid => self.count.iter().map(|&n| u64::from(n)).product(),
            ArrayShape::Circle | ArrayShape::Line => u64::from(self.count[0]),
        }
    }
}

/// How many points Array Generator `g` makes, Max Points included.
pub(crate) fn array_count(g: &super::generator::Generator) -> u64 {
    let count = g.array.as_ref().map_or(0, ArrayLayout::count);
    match g.max_points {
        0 => count,
        max => count.min(max),
    }
}

/// Up to `limit` points (and Max Points) of Array Generator item `id` with
/// settings `g`, in the generator's own space.
pub(crate) fn array_points(
    scene: &Scene,
    id: u64,
    g: &super::generator::Generator,
    limit: usize,
) -> Option<PointSet> {
    let layout = g.array.as_ref()?;
    let n = usize::try_from(array_count(g))
        .unwrap_or(usize::MAX)
        .min(limit);
    let mut set = PointSet {
        world: scene.world_matrix(id).ok()?,
        ..Default::default()
    };
    for i in 0..n {
        let (position, turn, scale) = match layout.shape {
            ArrayShape::Grid => (grid_point(layout, i), DQuat::IDENTITY, DVec3::ONE),
            ArrayShape::Circle => circle_point(layout, i, g.align),
            ArrayShape::Line => line_point(layout, i),
        };
        set.push(point_id(layout, g.seed, i), position, turn, scale);
    }
    Some(set)
}

/// Point `i`'s id: its index, or the index scrambled by the Seed (a
/// one-to-one mix, so ids stay unique).
fn point_id(layout: &ArrayLayout, seed: u32, i: usize) -> u64 {
    if !layout.random_ids {
        return i as u64;
    }
    let mut z = (i as u64) ^ (u64::from(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Where along `size` point `k` of `n` sits (0 for a single point).
fn along(k: u32, n: u32, size: f64) -> f64 {
    if n <= 1 {
        0.
    } else {
        size * f64::from(k) / f64::from(n - 1)
    }
}

fn grid_point(layout: &ArrayLayout, i: usize) -> DVec3 {
    let [nx, ny, nz] = layout.count;
    let i = i as u64;
    // X fastest, then Z, then Y: each layer is a whole row-by-row floor.
    let x = (i % u64::from(nx)) as u32;
    let z = ((i / u64::from(nx)) % u64::from(nz)) as u32;
    let y = (i / (u64::from(nx) * u64::from(nz))) as u32;
    let p = DVec3::new(
        along(x, nx, layout.size.x),
        along(y, ny, layout.size.y),
        along(z, nz, layout.size.z),
    );
    if layout.centered {
        p - layout.size / 2.
    } else {
        p
    }
}

fn circle_point(layout: &ArrayLayout, i: usize, align: bool) -> (DVec3, DQuat, DVec3) {
    let n = layout.count[0].max(1);
    let span = layout.end_angle - layout.start_angle;
    // A full turn spreads n points without repeating the start; a part
    // turn puts the last one on End Angle.
    let full = (span.abs() - 360.).abs() < 1e-9;
    let steps = if full || n == 1 {
        f64::from(n)
    } else {
        f64::from(n - 1)
    };
    let angle = (layout.start_angle + span * i as f64 / steps).to_radians();
    let position = DVec3::new(angle.cos(), 0., -angle.sin()) * layout.radius;
    let turn = if align {
        DQuat::from_rotation_y(angle)
    } else {
        DQuat::IDENTITY
    };
    (position, turn, DVec3::ONE)
}

fn line_point(layout: &ArrayLayout, i: usize) -> (DVec3, DQuat, DVec3) {
    let n = layout.count[0];
    let k = i as u32;
    let position = if n <= 1 {
        DVec3::ZERO
    } else {
        layout.size * f64::from(k) / f64::from(n - 1)
    };
    let angles = layout.step_rotation * i as f64;
    let turn = DQuat::from_euler(
        EulerRot::ZYX,
        angles.z.to_radians(),
        angles.y.to_radians(),
        angles.x.to_radians(),
    );
    let scale = DVec3::splat((layout.step_scale / 100.).powi(k.min(i32::MAX as u32) as i32));
    (position, turn, scale)
}
