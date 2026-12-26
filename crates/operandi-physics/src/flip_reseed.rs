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
//!   topped up to it;
//! * an empty voxel with liquid on both sides along two or more axes (a
//!   pinhole in a sheet or a bubble one voxel wide) gets half a share;
//! * a voxel holding more than twice its share hands on the extra ones.
//!
//! Both move liquid, they don't make or lose any. Each particle that tops
//! up a voxel takes one from the most crowded voxels (more than a full
//! share), and when none is crowded nothing is added. Without that a
//! puddle spreading one voxel thin kept gaining particles, and so volume,
//! for as long as it ran. The extra ones no voxel needs go to the nearest
//! liquid voxel with room for them, or else into the air beside the liquid
//! ([`Outlets`]). Dropping them cost a shallow splash a tenth of its
//! volume in a few seconds. Only where there is no room at all within
//! [`OUTLET_REACH`] voxels (an emitter running in a full tank) are they
//! dropped.
//!
//! New particles sit at random spots in their voxel (outside every body)
//! and take the grid's velocity there. Every random number is a hash of
//! the setup's seed, the domain, the frame, the step and the voxel, and
//! the particles dropped are the ones whose hash is highest, so nothing
//! is carried between steps and resumed runs match straight ones bit for
//! bit. This is the usual particle-count reseeding of FLIP solvers (see
//! Bridson's "Fluid Simulation for Computer Graphics", 2nd ed., on
//! keeping particles well distributed).

use std::collections::{HashMap, HashSet};

use crate::flip::{FlipDesc, FlipFrame, FlipTransfer};
use crate::flip_apic::affine_at;
use crate::flip_grid::{Faces, cell_of, grid_point, velocity_at};
use crate::flip_seed::{PlacedCollider, unit};
use crate::smoke_advect::Dims;

/// A voxel below this share of `particles_per_cell` is topped up.
const LOW_SHARE: f32 = 0.25;
/// A voxel above this share loses the extra particles.
const HIGH_SHARE: f32 = 2.0;
/// How many voxels away a crowded voxel's extra particles may go. Six
/// kept every particle of the splashes in `flip_shallow_tests.rs`; three
/// still lost a few percent of some.
const OUTLET_REACH: usize = 6;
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
    let spare = spare(desc, d, &keys, &count, particles);
    // The voxels in hash order, so a short supply doesn't favour a corner.
    let mut thin: Vec<(f32, usize)> = (change.iter().enumerate())
        .filter(|(_, n)| **n > 0)
        .map(|(c, _)| (unit(&[keys[0], keys[1], keys[3], keys[4], c as u64]), c))
        .collect();
    thin.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut spots: Vec<[f32; 3]> = thin
        .iter()
        .flat_map(|&(_, c)| (0..change[c] as u64).map(move |s| (c, s)))
        .filter_map(|(c, s)| spot(d, &keys, c, s, bodies))
        .take(spare.len())
        .collect();
    let mut keep = vec![true; particles.len()];
    for &i in &spare[..spots.len()] {
        keep[i] = false;
    }
    // Past twice a share a particle goes even when no voxel needs it.
    let over: usize = change.iter().map(|&n| (-n).max(0) as usize).sum();
    if over > spots.len() {
        let mut outlets = Outlets::new(desc, d, &count, solid);
        for &i in spare.iter().take(over).skip(spots.len()) {
            let from = cell_of(d, particles.positions[i]);
            let Some((c, held)) = outlets.next(from) else {
                keep[i] = false;
                continue;
            };
            // Without a free spot there (a body covers most of the voxel)
            // it stays where it is.
            if let Some(p) = spot(d, &keys, c, u64::from(held), bodies) {
                keep[i] = false;
                spots.push(p);
            }
        }
    }
    if keep.iter().any(|k| !k) {
        particles.retain(&keep);
    }
    let apic = desc.transfer == FlipTransfer::Apic;
    if apic {
        particles.affine.resize(particles.len(), [0.0; 9]);
    }
    let room = (desc.max_particles as usize).saturating_sub(particles.len());
    for p in spots.into_iter().take(room) {
        let g = grid_point(d, p);
        particles.push(p, velocity_at(d, vel, g), desc.rest.as_ref());
        if apic && let Some(last) = particles.affine.last_mut() {
            *last = affine_at(d, vel, g);
        }
    }
}

/// Where crowded voxels' extra particles go.
struct Outlets<'a> {
    d: &'a Dims,
    solid: &'a [bool],
    /// Particles a voxel takes in before it is full.
    share: u32,
    /// Particles per voxel, with the ones handed on so far.
    count: Vec<u32>,
    /// Each crowded voxel's outlets still to try, the best one last.
    open: HashMap<usize, Vec<usize>>,
}

impl<'a> Outlets<'a> {
    fn new(desc: &FlipDesc, d: &'a Dims, count: &[u32], solid: &'a [bool]) -> Self {
        Outlets {
            d,
            solid,
            share: desc.particles_per_cell,
            count: count.to_vec(),
            open: HashMap::new(),
        }
    }

    /// The voxel the next extra particle of voxel `from` goes to and how
    /// many it held before, or `None` when everything in reach is full.
    fn next(&mut self, from: usize) -> Option<(usize, u32)> {
        if !self.open.contains_key(&from) {
            let near = self.near(from);
            self.open.insert(from, near);
        }
        let open = self.open.get_mut(&from)?;
        while let Some(&c) = open.last() {
            let held = self.count[c];
            if held < self.share {
                self.count[c] += 1;
                return Some((c, held));
            }
            open.pop();
        }
        None
    }

    /// The voxels with room within [`OUTLET_REACH`] steps of `from` through
    /// the liquid, the best one last: liquid ones before the air beside
    /// them, then the nearest, then the emptiest.
    fn near(&self, from: usize) -> Vec<usize> {
        let mut seen = HashSet::from([from]);
        let mut ring = vec![from];
        let mut found: Vec<(bool, usize, u32, usize)> = Vec::new();
        for step in 1..=OUTLET_REACH {
            let mut next = Vec::new();
            for m in ring.iter().flat_map(|&c| face_neighbours(self.d, c)) {
                if self.solid[m] || !seen.insert(m) {
                    continue;
                }
                let held = self.count[m];
                if held < self.share {
                    found.push((held == 0, step, held, m));
                }
                if held > 0 {
                    next.push(m);
                }
            }
            ring = next;
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        found.into_iter().map(|(.., m)| m).collect()
    }
}

/// The up to six face neighbours of voxel `c`.
fn face_neighbours(d: &Dims, c: usize) -> impl Iterator<Item = usize> + use<> {
    let n = d.n;
    let ijk = [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])];
    let stride = [1, n[0], n[0] * n[1]];
    (0..3).flat_map(move |a| {
        let below = (ijk[a] > 0).then(|| c - stride[a]);
        let above = (ijk[a] + 1 < n[a]).then(|| c + stride[a]);
        [below, above].into_iter().flatten()
    })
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
        (!bodies.iter().any(|b| b.blocks(p))).then_some(p)
    })
}

/// The particles past their voxel's full share, the most crowded voxels'
/// first: a voxel's highest hash is its last one over, and so on down.
fn spare(
    desc: &FlipDesc,
    d: &Dims,
    keys: &[u64; 5],
    count: &[u32],
    particles: &FlipFrame,
) -> Vec<usize> {
    let share = desc.particles_per_cell;
    let mut crowded: Vec<(usize, f32, usize)> = particles
        .positions
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let c = cell_of(d, *p);
            (count[c] > share).then(|| {
                let [a, b, c1, e, f] = *keys;
                (c, unit(&[a, b, c1, e, f, particles.ids[i]]), i)
            })
        })
        .collect();
    crowded.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    // How full its voxel is when each one's turn to go comes.
    let mut out: Vec<(u32, f32, usize)> = Vec::new();
    for voxel in crowded.chunk_by(|a, b| a.0 == b.0) {
        let n = voxel.len() as u32;
        let over = (n - share) as usize;
        out.extend((voxel.iter().take(over).zip(0..)).map(|(&(_, rank, i), k)| (n - k, rank, i)));
    }
    out.sort_by(|a, b| {
        (b.0.cmp(&a.0))
            .then(b.1.total_cmp(&a.1))
            .then(a.2.cmp(&b.2))
    });
    out.into_iter().map(|(_, _, i)| i).collect()
}
