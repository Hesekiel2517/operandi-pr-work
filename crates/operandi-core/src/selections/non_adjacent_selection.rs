//! Seeded selection of polygons with no shared topology.
use crate::{Mesh, Result};
use std::collections::BTreeSet;

/// Settings for selecting nonadjacent polygons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NonAdjacentOptions {
    pub number: u32,
    pub percentage: f64,
    pub allow_shared_vertex: bool,
    pub seed: u32,
}

impl Default for NonAdjacentOptions {
    fn default() -> Self {
        Self {
            number: 0,
            percentage: 10.,
            allow_shared_vertex: false,
            seed: 0,
        }
    }
}

fn edge(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Select in seeded random order, rejecting polygons that share forbidden topology.
pub fn select(mesh: &Mesh, options: NonAdjacentOptions) -> Result<Vec<u32>> {
    if !options.percentage.is_finite() || !(0. ..=100.).contains(&options.percentage) {
        return Err("Percentage must be between 0 and 100".into());
    }
    let mut candidates: Vec<u32> = (0..mesh.faces.len())
        .filter(|&f| !mesh.is_polyline(f))
        .map(|f| f as u32)
        .collect();
    let target = if options.number == 0 {
        (candidates.len() as f64 * options.percentage / 100.).round() as usize
    } else {
        options.number as usize
    };
    // The order must depend only on the seed and face IDs. Taking a longer
    // prefix of the same greedy selection preserves all earlier picks.
    candidates.sort_unstable_by_key(|&f| {
        let seed = ((options.seed as u64) << 32) | f as u64;
        (
            (crate::vertex_map_texture::random01(seed) * (1u64 << 53) as f64) as u64,
            f,
        )
    });
    Ok(choose(
        mesh,
        &candidates,
        target,
        options.allow_shared_vertex,
    ))
}

fn choose(mesh: &Mesh, candidates: &[u32], target: usize, allow_shared_vertex: bool) -> Vec<u32> {
    let mut vertices = BTreeSet::new();
    let mut edges = BTreeSet::new();
    let mut result = Vec::new();
    for &f in candidates {
        if result.len() >= target {
            break;
        }
        let ring = &mesh.faces[f as usize].vertices;
        if !allow_shared_vertex && ring.iter().any(|v| vertices.contains(v)) {
            continue;
        }
        let boundary = || {
            ring.iter()
                .copied()
                .zip(ring.iter().copied().cycle().skip(1))
                .take(ring.len())
                .map(|(a, b)| edge(a, b))
        };
        if allow_shared_vertex && boundary().any(|e| edges.contains(&e)) {
            continue;
        }
        if allow_shared_vertex {
            edges.extend(boundary());
        } else {
            vertices.extend(ring.iter().copied());
        }
        result.push(f);
    }
    result
}

/// Whether a scene contains this selection operation.
pub(crate) fn has_non_adjacent_selection(scene: &crate::Scene) -> bool {
    scene.selection_items.items.iter().any(|item| {
        matches!(
            item.kind,
            crate::meshop_selection::SelKind::NonAdjacent { .. }
        )
    })
}
