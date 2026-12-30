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
            percentage: 50.,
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
    // Try several random orders when an early choice prevents reaching the target.
    let mut best = Vec::new();
    for attempt in 0..8u64 {
        let salt = attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        candidates.sort_unstable_by_key(|&f| {
            let seed = (((options.seed as u64) << 32) | f as u64) ^ salt;
            (
                (crate::vertex_map_texture::random01(seed) * (1u64 << 53) as f64) as u64,
                f,
            )
        });
        let result = choose(mesh, &candidates, target, options.allow_shared_vertex);
        if result.len() > best.len() {
            best = result;
        }
        if attempt == 0 && best.len() < target {
            if let Some(result) = bipartite(mesh, &candidates, target, options.allow_shared_vertex)
                && result.len() > best.len()
            {
                best = result;
            }
        }
        if best.len() >= target {
            break;
        }
    }
    Ok(best)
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

/// On meshes whose polygons can be split into two nonadjacent groups, taking
/// the larger group in each connected piece avoids losses from random choices.
fn bipartite(
    mesh: &Mesh,
    candidates: &[u32],
    target: usize,
    allow_shared_vertex: bool,
) -> Option<Vec<u32>> {
    use std::collections::{BTreeMap, VecDeque};
    let mut owners: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for &face in candidates {
        let ring = &mesh.faces[face as usize].vertices;
        if allow_shared_vertex {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                owners.entry(edge(a, b)).or_default().push(face);
            }
        } else {
            for &v in ring {
                owners.entry((v, v)).or_default().push(face);
            }
        }
    }
    let mut neighbours = vec![Vec::new(); mesh.faces.len()];
    for faces in owners.values() {
        match faces.as_slice() {
            [a, b] => {
                neighbours[*a as usize].push(*b);
                neighbours[*b as usize].push(*a);
            }
            [..] if faces.len() > 2 => return None,
            _ => {}
        }
    }
    let mut color = vec![None; mesh.faces.len()];
    let mut selected = vec![false; mesh.faces.len()];
    for &start in candidates {
        if color[start as usize].is_some() {
            continue;
        }
        color[start as usize] = Some(false);
        let mut queue = VecDeque::from([start]);
        let mut groups = [Vec::new(), Vec::new()];
        while let Some(face) = queue.pop_front() {
            let c = color[face as usize].unwrap();
            groups[c as usize].push(face);
            for &next in &neighbours[face as usize] {
                match color[next as usize] {
                    Some(other) if other == c => return None,
                    Some(_) => {}
                    None => {
                        color[next as usize] = Some(!c);
                        queue.push_back(next);
                    }
                }
            }
        }
        let larger = if groups[1].len() > groups[0].len() {
            1
        } else {
            0
        };
        for &face in &groups[larger] {
            selected[face as usize] = true;
        }
    }
    Some(
        candidates
            .iter()
            .copied()
            .filter(|&f| selected[f as usize])
            .take(target)
            .collect(),
    )
}
