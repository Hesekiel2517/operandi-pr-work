//! Smooth's Preserve Volume (SPV-01..10, measured 2026-12-23): smoothed
//! points go back onto the surface the mesh had at the start. Nothing is
//! scaled.
use crate::{Mesh, Result, background_constraint::Background};
use glam::DVec3;

/// The first iterations that are each followed by a correction. After these
/// only the last one is (SPV-04).
const CORRECTED_ITERATIONS: u32 = 10;

/// The surface a run started from, and the line each point slides along.
pub(crate) struct StartSurface {
    surface: Background,
    /// The free points, each with its unit normal on the start mesh.
    lines: Vec<(usize, DVec3)>,
}

impl StartSurface {
    /// Every polygon of `mesh` counts, selected or not (SPV-01, SPV-06).
    pub(crate) fn new(mesh: &Mesh, free: &[usize]) -> Result<Self> {
        let mut sums = vec![DVec3::ZERO; mesh.vertices.len()];
        let mut triangles = Vec::with_capacity(mesh.faces.len() * 2);
        for f in 0..mesh.faces.len() {
            if mesh.is_polyline(f) {
                continue;
            }
            let v = &mesh.faces[f].vertices;
            let normal = first_corner_normal(mesh, v);
            for &p in v {
                sums[p as usize] += normal;
            }
            match v[..] {
                [a, b, c] => triangles.push([a, b, c]),
                [a, b, c, d] => triangles.extend([[a, b, d], [b, c, d]]),
                // *Provisional*, not measured: our own split.
                _ => triangles.extend(mesh.triangles(f)?.iter().map(|t| t.map(|k| v[k]))),
            }
        }
        let lines = free
            .iter()
            .filter_map(|&v| Some((v, sums[v].try_normalize()?)))
            .collect();
        Ok(Self {
            surface: Background::of_triangles(mesh.vertices.clone(), triangles),
            lines,
        })
    }

    /// Whether a correction follows `iteration` (from 0) of `iterations`.
    pub(crate) fn corrects_after(iteration: u32, iterations: u32) -> bool {
        iteration < CORRECTED_ITERATIONS || iteration + 1 == iterations
    }

    /// Slides every free point along its line to the nearest spot on the
    /// start surface (SPV-03). A point whose line misses it stays (SPV-05).
    pub(crate) fn correct(&self, points: &mut [DVec3]) {
        for &(v, line) in &self.lines {
            if let Some(spot) = self.surface.nearest_on_line(points[v], line) {
                points[v] = spot;
            }
        }
    }
}

/// A polygon's unit normal at its first corner, from the edges to its second
/// and last corners (SPV-02).
fn first_corner_normal(mesh: &Mesh, corners: &[u32]) -> DVec3 {
    let (Some(&a), Some(&b), Some(&last)) = (corners.first(), corners.get(1), corners.last())
    else {
        return DVec3::ZERO;
    };
    let at = |v: u32| mesh.vertices[v as usize];
    (at(b) - at(a)).cross(at(last) - at(a)).normalize_or_zero()
}

#[cfg(test)]
#[path = "smooth_preserve_tests.rs"]
mod tests;
