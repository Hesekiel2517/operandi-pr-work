//! Cleanup filters for splat clouds: hide splats by opacity, size, colour,
//! isolation (floaters) or a crop volume. They only decide which splats
//! are shown; baking writes exactly the shown ones to a new file
//! (`splat_cloud::write_records`).
//!
//! Adapted from GSplatKit `source/gs_render.hpp` (`Filters`, `FilterAttr`)
//! and `source/gs_ply.hpp` (`computeIsolation`) at commit
//! eb5d12515a50067992cf1cb1480c8ed66c177210 (github.com/Hesekiel2517/GSplatKit).
//!
//! Copyright (c) 2026 Leonard Billeke. Licensed under the MIT licence; the
//! full text is in `LICENSES/MIT-GSplatKit.txt`.

use crate::splat_cloud::Splat;
use glam::Vec3;

/// The crop volume's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CropShape {
    #[default]
    Box,
    /// The largest sphere inside the box.
    Sphere,
}

/// What a filter hides. Defaults hide nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplatFilters {
    /// Hide splats with opacity below this.
    pub alpha_min: f32,
    /// Hide splats whose largest sigma is above this; 0 is off.
    pub scale_max: f32,
    /// Colour key: hide splats near `key_colour` (or keep only them when
    /// `key_invert`).
    pub key_on: bool,
    pub key_colour: Vec3,
    pub key_tolerance: f32,
    pub key_invert: bool,
    pub luma_min: f32,
    pub luma_max: f32,
    pub saturation_min: f32,
    pub saturation_max: f32,
    /// Hide splats whose mean distance to their nearest neighbours is
    /// above this; 0 is off. Needs [`isolation`].
    pub isolation_max: f32,
    pub crop_on: bool,
    pub crop_shape: CropShape,
    /// Crop box, in the item's own space.
    pub crop_min: Vec3,
    pub crop_max: Vec3,
    /// Keep what's outside the crop volume instead of inside.
    pub crop_invert: bool,
}

impl Default for SplatFilters {
    fn default() -> Self {
        Self {
            alpha_min: 0.0,
            scale_max: 0.0,
            key_on: false,
            key_colour: Vec3::new(0.0, 1.0, 0.0),
            key_tolerance: 0.25,
            key_invert: false,
            luma_min: 0.0,
            luma_max: 1.0,
            saturation_min: 0.0,
            saturation_max: 1.0,
            isolation_max: 0.0,
            crop_on: false,
            crop_shape: CropShape::Box,
            crop_min: Vec3::splat(-1.0),
            crop_max: Vec3::splat(1.0),
            crop_invert: false,
        }
    }
}

/// Rec. 709 luma of a colour.
pub fn luma(rgb: Vec3) -> f32 {
    rgb.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// HSV saturation of a colour.
pub fn saturation(rgb: Vec3) -> f32 {
    let (hi, lo) = (rgb.max_element(), rgb.min_element());
    if hi > 1e-5 { (hi - lo) / hi } else { 0.0 }
}

impl SplatFilters {
    /// True when the splat is shown. `isolation` is its entry from
    /// [`isolation`], or 0 when not computed.
    pub fn passes(&self, splat: &Splat, isolation: f32) -> bool {
        if splat.alpha < self.alpha_min {
            return false;
        }
        if self.scale_max > 0.0 && splat.max_scale > self.scale_max {
            return false;
        }
        let l = luma(splat.rgb);
        if l < self.luma_min || l > self.luma_max {
            return false;
        }
        let s = saturation(splat.rgb);
        if s < self.saturation_min || s > self.saturation_max {
            return false;
        }
        if self.isolation_max > 0.0 && isolation > self.isolation_max {
            return false;
        }
        if self.key_on {
            let hit = splat.rgb.distance_squared(self.key_colour)
                <= self.key_tolerance * self.key_tolerance;
            if hit != self.key_invert {
                return false;
            }
        }
        if self.crop_on && self.inside_crop(splat.position) == self.crop_invert {
            return false;
        }
        true
    }

    fn inside_crop(&self, p: Vec3) -> bool {
        match self.crop_shape {
            CropShape::Box => p.cmpge(self.crop_min).all() && p.cmple(self.crop_max).all(),
            CropShape::Sphere => {
                let centre = 0.5 * (self.crop_min + self.crop_max);
                let radius = (0.5 * (self.crop_max - self.crop_min)).min_element();
                p.distance_squared(centre) <= radius * radius
            }
        }
    }

    /// True when the isolation filter is on, so [`isolation`] is needed.
    pub fn needs_isolation(&self) -> bool {
        self.isolation_max > 0.0
    }

    /// Indices (into `splats`) of the shown splats, in order.
    pub fn visible(&self, splats: &[Splat], isolation: Option<&[f32]>) -> Vec<u32> {
        (0..splats.len())
            .filter(|&i| self.passes(&splats[i], isolation.map_or(0.0, |iso| iso[i])))
            .map(|i| i as u32)
            .collect()
    }
}

/// Mean distance from each splat to its `k` nearest neighbours: large for
/// floaters. A spatial hash whose cell follows the splats' own median size
/// keeps thin or sparse clouds from collapsing into a few huge buckets.
pub fn isolation(splats: &[Splat], k: usize) -> Vec<f32> {
    let n = splats.len();
    if n < 16 || k == 0 {
        return vec![0.0; n];
    }
    let sample_step = (n / 20_000).max(1);
    let mut scales: Vec<f32> = splats
        .iter()
        .step_by(sample_step)
        .map(|s| s.max_scale)
        .collect();
    let middle = scales.len() / 2;
    scales.select_nth_unstable_by(middle, f32::total_cmp);
    let mut cell = scales[middle] * 4.0;

    let (lo, hi) = splats.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), s| (lo.min(s.position), hi.max(s.position)),
    );
    let extent = (hi - lo).max_element();
    if extent <= 0.0 {
        return vec![0.0; n];
    }
    if cell.is_nan() || cell <= 0.0 || cell < extent * 1e-5 {
        cell = extent / 256.0;
    }
    cell = cell.min(extent * 0.25);
    let inv = 1.0 / cell;

    let grid = HashGrid::build(splats.iter().map(|s| ((s.position - lo) * inv).floor()), n);
    const CANDIDATE_CAP: usize = 512;
    let mut best = vec![f32::MAX; k];
    (0..n)
        .map(|i| {
            let p = splats[i].position;
            let c = ((p - lo) * inv).floor();
            best.fill(f32::MAX);
            let mut seen = 0;
            'cells: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let offset = Vec3::new(dx as f32, dy as f32, dz as f32);
                        for &j in grid.bucket(c + offset) {
                            seen += 1;
                            if seen > CANDIDATE_CAP {
                                break 'cells;
                            }
                            if j as usize == i {
                                continue;
                            }
                            insert_nearest(
                                &mut best,
                                splats[j as usize].position.distance_squared(p),
                            );
                        }
                    }
                }
            }
            let found: Vec<f32> = best
                .iter()
                .filter(|d| **d < f32::MAX)
                .map(|d| d.sqrt())
                .collect();
            if found.is_empty() {
                2.0 * cell
            } else {
                found.iter().sum::<f32>() / found.len() as f32
            }
        })
        .collect()
}

/// Keeps `best` sorted ascending with the smallest distances seen.
pub(crate) fn insert_nearest(best: &mut [f32], d2: f32) -> Option<usize> {
    let k = best.len();
    if d2 >= best[k - 1] {
        return None;
    }
    let mut slot = k - 1;
    while slot > 0 && best[slot - 1] > d2 {
        best[slot] = best[slot - 1];
        slot -= 1;
    }
    best[slot] = d2;
    Some(slot)
}

/// A power-of-two spatial hash of integer cells (given as floored floats).
pub(crate) struct HashGrid {
    start: Vec<u32>,
    items: Vec<u32>,
    mask: usize,
}

impl HashGrid {
    pub(crate) fn build(cells: impl Iterator<Item = Vec3>, n: usize) -> Self {
        let mut table = 1usize;
        while table < n * 2 && table < (1 << 24) {
            table <<= 1;
        }
        let mask = table - 1;
        let slots: Vec<usize> = cells.map(|c| hash_cell(c) & mask).collect();
        let mut start = vec![0u32; table + 1];
        for &s in &slots {
            start[s + 1] += 1;
        }
        for i in 0..table {
            start[i + 1] += start[i];
        }
        let mut cursor = start[..table].to_vec();
        let mut items = vec![0u32; slots.len()];
        for (i, &s) in slots.iter().enumerate() {
            items[cursor[s] as usize] = i as u32;
            cursor[s] += 1;
        }
        Self { start, items, mask }
    }

    /// Everything hashed to `cell`'s slot (may include other cells).
    pub(crate) fn bucket(&self, cell: Vec3) -> &[u32] {
        let h = hash_cell(cell) & self.mask;
        &self.items[self.start[h] as usize..self.start[h + 1] as usize]
    }
}

fn hash_cell(c: Vec3) -> usize {
    let (x, y, z) = (c.x as i32 as u32, c.y as i32 as u32, c.z as i32 as u32);
    (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ z.wrapping_mul(83_492_791)) as usize
}
