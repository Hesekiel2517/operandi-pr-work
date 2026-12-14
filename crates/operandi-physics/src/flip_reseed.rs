//! Keeping a FLIP liquid evenly filled with particles.
//!
//! FLIP's particles drift apart and bunch up: the grid's velocity is only
//! divergence-free on average over a voxel, so inside the liquid some
//! voxels slowly empty while others crowd. An emptied voxel counts as air,
//! which opens holes and loses volume, and thin sheets tear first. After
//! each step:
//!
//! * a liquid voxel deep inside the liquid (every neighbour liquid, solid
//!   or a closed wall) holding fewer than half its share of particles is
//!   topped up to its share;
//! * an empty voxel with liquid on both sides along two or more axes (a
//!   pinhole in a sheet or a bubble one voxel wide) gets half a share;
//! * a voxel holding more than twice its share loses the extra ones.
//!
//! New particles sit at random spots in their voxel (outside every body)
//! and take the grid's velocity there. Every random number is a hash of
//! the setup's seed, the domain, the frame, the step and the voxel, and
//! the particles dropped are the ones whose hash is highest, so nothing
//! is carried between steps and resumed runs match straight ones bit for
//! bit. This is the usual particle-count reseeding of FLIP solvers (see
//! Bridson's "Fluid Simulation for Computer Graphics", 2nd ed., on
//! keeping particles well distributed).

use crate::flip::{FlipDesc, FlipFrame, FlipTransfer};
use crate::flip_apic::affine_at;
use crate::flip_grid::{Faces, cell_of, grid_point, velocity_at};
use crate::flip_seed::{PlacedCollider, unit};
use crate::smoke_advect::Dims;

/// A voxel below this share of `particles_per_cell` is topped up.
const LOW_SHARE: f32 = 0.25;
/// A voxel above this share loses the extra particles.
const HIGH_SHARE: f32 = 2.0;
/// The share a pinhole voxel gets.
const PINHOLE_SHARE: f32 = 0.5;
/// Axes along which a pinhole has liquid on both sides.
const PINHOLE_AXES: usize = 2;
/// Whether pinholes are filled (off: filling them every step kept adding
/// liquid to spreading sheets; see the tests).
const PINHOLES: bool = false;
/// Tries per new particle to find a spot outside the bodies.
const PLACE_TRIES: u64 = 4;
/// Keeps these hashes apart from the seeding's.
const RESEED_KEY: u64 = 0x7265_7365_6564;

/// What the reseeding's random numbers hang on: the setup's seed, the
/// frame and the step within it.
pub(crate) struct ReseedTime {
    pub seed: u64,
    pub frame: i32,
    pub step: u32,
}

/// Particles per voxel, in voxel order.
fn counts(d: &Dims, positions: &[[f32; 3]]) -> Vec<u32> {
    let mut count = vec![0u32; d.cells()];
    for p in positions {
        count[cell_of(d, *p)] += 1;
    }
    count
}

/// What a neighbour of a voxel is, for the interior test.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Liquid,
    /// Solid, or a closed wall.
    Blocked,
    /// Air, or an open wall.
    Open,
}

fn side(
    d: &Dims,
    closed: [bool; 6],
    liquid: &[bool],
    solid: &[bool],
    ijk: [usize; 3],
    a: usize,
    up: bool,
) -> Side {
    let at = ijk[a];
    let beyond = if up { at + 1 >= d.n[a] } else { at == 0 };
    if beyond {
        return if closed[2 * a + usize::from(up)] {
            Side::Blocked
        } else {
            Side::Open
        };
    }
    let mut m = ijk;
    m[a] = if up { at + 1 } else { at - 1 };
    let c = d.cell(m[0], m[1], m[2]);
    if liquid[c] {
        Side::Liquid
    } else if solid[c] {
        Side::Blocked
    } else {
        Side::Open
    }
}

/// How many particles each voxel should gain (positive) or lose
/// (negative).
fn changes(desc: &FlipDesc, d: &Dims, count: &[u32], solid: &[bool]) -> Vec<i32> {
    let ppc = desc.particles_per_cell as f32;
    let low = (LOW_SHARE * ppc).ceil() as u32;
    let high = (HIGH_SHARE * ppc).ceil() as u32;
    let pinhole = ((PINHOLE_SHARE * ppc).ceil() as u32).max(1);
    let liquid: Vec<bool> = count
        .iter()
        .zip(solid)
        .map(|(&n, &s)| n > 0 && !s)
        .collect();
    let closed = desc.closed_walls;
    let mut out = vec![0i32; d.cells()];
    for k in 0..d.n[2] {
        for j in 0..d.n[1] {
            for i in 0..d.n[0] {
                let c = d.cell(i, j, k);
                if solid[c] {
                    continue;
                }
                let ijk = [i, j, k];
                let sides =
                    |a: usize| [false, true].map(|up| side(d, closed, &liquid, solid, ijk, a, up));
                let n = count[c];
                if n > high {
                    out[c] = high as i32 - n as i32;
                } else if n > 0 {
                    let interior = (0..3).all(|a| sides(a).iter().all(|&s| s != Side::Open));
                    if interior && n < low {
                        out[c] = low as i32 - n as i32;
                    }
                } else if PINHOLES {
                    let wet = (0..3)
                        .filter(|&a| sides(a).iter().all(|&s| s == Side::Liquid))
                        .count();
                    if wet >= PINHOLE_AXES {
                        out[c] = pinhole as i32;
                    }
                }
            }
        }
    }
    out
}

/// Tops up thin voxels and thins out crowded ones (see the module notes);
/// new particles take the grid velocity `vel`.
pub(crate) fn reseed(
    desc: &FlipDesc,
    d: &Dims,
    time: &ReseedTime,
    particles: &mut FlipFrame,
    vel: &Faces,
    solid: &[bool],
    bodies: &[PlacedCollider],
) {
    let count = counts(d, &particles.positions);
    let change = changes(desc, d, &count, solid);
    let keys = [
        RESEED_KEY,
        time.seed,
        desc.id.0,
        time.frame as u64,
        u64::from(time.step),
    ];
    drop_extra(d, &keys, &change, particles);
    let cap = desc.max_particles as usize;
    let apic = desc.transfer == FlipTransfer::Apic;
    if apic {
        particles.affine.resize(particles.len(), [0.0; 9]);
    }
    for (c, &n) in change.iter().enumerate() {
        for s in 0..n.max(0) as u64 {
            if particles.len() >= cap {
                return;
            }
            let Some(p) = spot(d, &keys, c, s, bodies) else {
                continue;
            };
            let g = grid_point(d, p);
            if apic {
                let (v, a) = (velocity_at(d, vel, g), affine_at(d, vel, g));
                particles.push(p, v, desc.rest.as_ref());
                if let Some(last) = particles.affine.last_mut() {
                    *last = a;
                }
            } else {
                particles.push(p, velocity_at(d, vel, g), desc.rest.as_ref());
            }
        }
    }
}

/// A random spot in voxel `c` outside every body, if one turns up.
fn spot(
    d: &Dims,
    keys: &[u64; 5],
    c: usize,
    s: u64,
    bodies: &[PlacedCollider],
) -> Option<[f32; 3]> {
    let ijk = [c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1])];
    (0..PLACE_TRIES).find_map(|attempt| {
        let r = |a: u64| {
            unit(&[
                keys[0], keys[1], keys[2], keys[3], keys[4], c as u64, s, attempt, a,
            ])
        };
        let p = [0, 1, 2].map(|a| d.origin[a] + (ijk[a] as f32 + r(a as u64)) * d.dx);
        (!bodies.iter().any(|b| b.contains(p))).then_some(p)
    })
}

/// Drops the particles of crowded voxels whose hash is highest.
fn drop_extra(d: &Dims, keys: &[u64; 5], change: &[i32], particles: &mut FlipFrame) {
    if change.iter().all(|&n| n >= 0) {
        return;
    }
    let mut crowded: Vec<(usize, f32, usize)> = particles
        .positions
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let c = cell_of(d, *p);
            (change[c] < 0).then(|| {
                let rank = unit(&[
                    keys[0],
                    keys[1],
                    keys[2],
                    keys[3],
                    keys[4],
                    particles.ids[i],
                ]);
                (c, rank, i)
            })
        })
        .collect();
    crowded.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    let mut keep = vec![true; particles.len()];
    let mut at = 0;
    while at < crowded.len() {
        let c = crowded[at].0;
        let extra = (-change[c]) as usize;
        let mut n = 0;
        while at < crowded.len() && crowded[at].0 == c {
            if n < extra {
                keep[crowded[at].2] = false;
            }
            n += 1;
            at += 1;
        }
    }
    particles.retain(&keep);
}
