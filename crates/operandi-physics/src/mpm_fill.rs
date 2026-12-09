//! Filling a closed mesh with material points (stage 8): a lattice of
//! places `spacing` apart over the mesh's bounding box, each kept when it
//! is inside the mesh and then nudged by a seeded random amount.
//!
//! Inside is decided per row of the lattice along X: the row's line meets
//! the mesh's triangles at some X values, and a place is inside when an
//! odd number of them lie before it (ray parity). Rows sit a tiny,
//! irrational share of `spacing` off the lattice so they don't run exactly
//! along the edges of a mesh lined up with it. Triangles are sorted into
//! the rows their YZ bounds cover first, so a row only looks at the
//! triangles near it.

use crate::error::{PhysicsError, Result};
use crate::setup::Vec3;

/// Lattice places along each axis over the bounding box of `points`, and
/// their total; `None` when it doesn't fit in a `usize` or the points are
/// empty or not numbers.
fn lattice(points: &[Vec3], spacing: f32) -> Option<([f64; 3], [usize; 3], usize)> {
    let first = points.first()?;
    let mut lo = first.map(f64::from);
    let mut hi = lo;
    for p in points {
        for a in 0..3 {
            lo[a] = lo[a].min(f64::from(p[a]));
            hi[a] = hi[a].max(f64::from(p[a]));
        }
    }
    let s = f64::from(spacing);
    let mut counts = [0usize; 3];
    for a in 0..3 {
        let c = ((hi[a] - lo[a]) / s).ceil().max(1.0);
        if !c.is_finite() || c > 1.0e9 {
            return None;
        }
        counts[a] = c as usize;
    }
    let total = counts
        .iter()
        .try_fold(1usize, |acc, &c| acc.checked_mul(c))?;
    Some((lo, counts, total))
}

/// How many lattice places filling these points' bounding box tries.
pub(crate) fn lattice_size(points: &[Vec3], spacing: f32) -> Option<usize> {
    lattice(points, spacing).map(|(_, _, total)| total)
}

/// The points filling the closed mesh, in lattice order (X fastest, then
/// Y, then Z), jittered by `jitter` × `spacing` at most, seeded by `seed`.
pub(crate) fn fill_mesh(
    points: &[Vec3],
    triangles: &[[u32; 3]],
    spacing: f32,
    jitter: f32,
    seed: u64,
) -> Result<Vec<Vec3>> {
    let (lo, [nx, ny, nz], _) = lattice(points, spacing)
        .ok_or_else(|| PhysicsError::InvalidSetup("the source mesh is empty".into()))?;
    let s = f64::from(spacing);
    // Off the lattice by an irrational share, so no row runs along an edge.
    let (dy, dz) = (
        s * 1.0e-4 * std::f64::consts::SQRT_2,
        s * 1.0e-4 * 1.732_050_8,
    );
    let row_y = |j: usize| lo[1] + (j as f64 + 0.5) * s + dy;
    let row_z = |k: usize| lo[2] + (k as f64 + 0.5) * s + dz;
    let p64 = |i: u32| points[i as usize].map(f64::from);
    // The triangles each row may meet, by their YZ bounds.
    let mut rows: Vec<Vec<u32>> = vec![Vec::new(); ny * nz];
    // The rows a span covers, a little generously (first, past the last).
    let span = |v0: f64, v1: f64, lo: f64, n: usize| {
        let first = ((v0 - lo) / s - 0.5 - 1.0e-3).floor().max(0.0) as usize;
        let past = ((v1 - lo) / s - 0.5 + 1.0e-3).floor().max(-1.0) as isize + 1;
        (first.min(n), (past as usize).min(n))
    };
    for (t, tri) in triangles.iter().enumerate() {
        let [a, b, c] = tri.map(p64);
        let (y0, y1) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
        let (z0, z1) = (a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2]));
        let (j0, j1) = span(y0, y1, lo[1], ny);
        let (k0, k1) = span(z0, z1, lo[2], nz);
        for k in k0..k1 {
            for j in j0..j1 {
                rows[k * ny + j].push(t as u32);
            }
        }
    }
    let mut out = Vec::new();
    let mut crossings: Vec<f64> = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            let (y, z) = (row_y(j), row_z(k));
            crossings.clear();
            for &t in &rows[k * ny + j] {
                let [a, b, c] = triangles[t as usize].map(p64);
                if let Some(x) = row_crossing(a, b, c, y, z) {
                    crossings.push(x);
                }
            }
            crossings.sort_by(f64::total_cmp);
            let mut next = 0;
            for i in 0..nx {
                let x = lo[0] + (i as f64 + 0.5) * s;
                while next < crossings.len() && crossings[next] < x {
                    next += 1;
                }
                if next % 2 == 1 {
                    let place = (k * ny + j) * nx + i;
                    out.push(jittered(
                        [x, y - dy, z - dz],
                        spacing,
                        jitter,
                        seed,
                        place as u64,
                    ));
                }
            }
        }
    }
    Ok(out)
}

/// Where the line along X at (`y`, `z`) meets triangle `abc`, if it does.
fn row_crossing(a: [f64; 3], b: [f64; 3], c: [f64; 3], y: f64, z: f64) -> Option<f64> {
    // Barycentric weights in the YZ projection.
    let det = (b[1] - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (b[2] - a[2]);
    if det.abs() < 1.0e-30 {
        return None; // edge-on to the row
    }
    let wb = ((y - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (z - a[2])) / det;
    let wc = ((b[1] - a[1]) * (z - a[2]) - (y - a[1]) * (b[2] - a[2])) / det;
    let wa = 1.0 - wb - wc;
    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
        return None;
    }
    Some(wa * a[0] + wb * b[0] + wc * c[0])
}

fn jittered(p: [f64; 3], spacing: f32, jitter: f32, seed: u64, place: u64) -> Vec3 {
    let base = mix(seed ^ mix(place.wrapping_add(0x9e37_79b9_7f4a_7c15)));
    std::array::from_fn(|a| {
        let bits = mix(base ^ (a as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9));
        let r = (bits >> 40) as f32 / (1u64 << 24) as f32;
        p[a] as f32 + (r - 0.5) * jitter * spacing
    })
}

/// SplitMix64's finaliser.
pub(crate) fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
