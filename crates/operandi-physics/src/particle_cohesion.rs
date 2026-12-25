//! Particles that stick to each other: a particle's `cohesion` value
//! (pascals, like sand's) pulls it towards the particles within reach of
//! it in the same system, and holds the pair against sliding, so foam
//! stacks into a head and wet crumbs clump. It works with Keep Apart,
//! which keeps the stuck particles from sinking into each other
//! (`particle_world.rs`). Our own model, names and numbers, *provisional*
//! (PHYS-Q72).

use crate::particles::{ParticleFrame, ParticleSystemDesc};
use crate::setup::Vec3;
use crate::values::{COHESION, SLEEP, STUCK};

/// How far past touching the pull reaches, as a share of the two radii:
/// a pair closer than `(1 + REACH)` times their radii holds together.
pub(crate) const REACH: f32 = 0.25;

/// Pulls the free particles of every pair within reach of each other
/// towards touching. The pair's cohesion is the mean of its two
/// particles' (either one sticky is enough); times the cross-section of
/// the smaller particle it gives the pull in newtons, so a particle
/// hangs under another when `cohesion · π r²` beats its weight. A pair
/// ends the substep closing no faster than brings it to touching (Keep
/// Apart does the rest): faster closing is taken out, like a sticky
/// contact that doesn't bounce. With the same pull as the load the
/// system's Friction holds the pair against sliding (Coulomb). A
/// particle takes the mean of its pairs' pulls, like Keep Apart's
/// pushes, so a crowd can't squash itself into a lump, and the sum of
/// their holds. Asleep and stuck particles don't move but hold others.
/// The velocity change also moves the particle this substep, since the
/// move is done already. Every pair reads the particles as they came
/// in, so the result is the same on every run.
pub(crate) fn cohere(s: &ParticleSystemDesc, p: &mut ParticleFrame, h: f32) {
    let n = p.len();
    if n < 2 || s.radius <= 0.0 || !(h > 0.0 && h.is_finite()) {
        return;
    }
    let Some(cohesion) = p.values.get(COHESION) else {
        return;
    };
    let cohesion: Vec<f32> = (cohesion.iter())
        .map(|&c| if c > 0.0 && c.is_finite() { c } else { 0.0 })
        .collect();
    if cohesion.iter().all(|&c| c == 0.0) {
        return;
    }
    let radius: Vec<f32> = p.scales.iter().map(|k| s.radius * k).collect();
    // A particle's share of a pair's change: 1 / mass, 0 when held.
    let give: Vec<f32> = (0..n)
        .map(|i| {
            let held = p.values.value(SLEEP, i) > 0.5 || p.values.value(STUCK, i) > 0.0;
            let mass = s.mass * p.scales[i].powi(3);
            if held || !(mass > 0.0 && mass.is_finite()) {
                0.0
            } else {
                1.0 / mass
            }
        })
        .collect();
    let cell = 2.0 * (1.0 + REACH) * radius.iter().fold(0.0f32, |a, &b| a.max(b));
    if !(cell > 0.0 && cell.is_finite()) {
        return;
    }
    let key = |q: Vec3| q.map(|v| (v / cell).floor() as i64);
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    for (i, q) in p.positions.iter().enumerate() {
        grid.entry(key(*q)).or_default().push(i);
    }
    let mut change = vec![[0.0f32; 3]; n];
    let mut grip = vec![[0.0f32; 3]; n];
    let mut count = vec![0u32; n];
    for i in 0..n {
        let [cx, cy, cz] = key(p.positions[i]);
        for d in 0..27i64 {
            let at = [cx + d % 3 - 1, cy + (d / 3) % 3 - 1, cz + d / 9 - 1];
            for &j in grid.get(&at).map_or(&[][..], |v| v.as_slice()) {
                if j <= i || give[i] + give[j] == 0.0 {
                    continue;
                }
                let c = 0.5 * (cohesion[i] + cohesion[j]);
                if c > 0.0 {
                    let r = (radius[i], radius[j]);
                    let pair = (give[i], give[j]);
                    if let Some((pull, hold)) = hold_pair(p, (i, j), pair, (c, r, s.friction), h) {
                        change[i] = add(change[i], scale(pull, give[i]));
                        change[j] = sub(change[j], scale(pull, give[j]));
                        grip[i] = add(grip[i], scale(hold, give[i]));
                        grip[j] = sub(grip[j], scale(hold, give[j]));
                        count[i] += 1;
                        count[j] += 1;
                    }
                }
            }
        }
    }
    // Like Keep Apart, a particle takes the mean of its pairs, so a crowd
    // doesn't pull itself into one spot faster than Keep Apart parts it.
    for i in 0..n {
        if count[i] == 0 {
            continue;
        }
        let v = add(scale(change[i], 1.0 / count[i] as f32), grip[i]);
        p.velocities[i] = add(p.velocities[i], v);
        p.positions[i] = add(p.positions[i], scale(v, h));
    }
}

/// The pull and the hold of one pair `(i, j)` whose shares are `give`,
/// with cohesion `c`, radii `r` and Friction `mu`.
fn hold_pair(
    p: &ParticleFrame,
    (i, j): (usize, usize),
    (gi, gj): (f32, f32),
    (c, r, mu): (f32, (f32, f32), f32),
    h: f32,
) -> Option<(Vec3, Vec3)> {
    let gap = sub(p.positions[j], p.positions[i]);
    let d = length(gap);
    let touch = r.0 + r.1;
    // On one spot Keep Apart parts them first.
    if d >= touch * (1.0 + REACH) || d <= f32::EPSILON {
        return None;
    }
    let normal = scale(gap, 1.0 / d);
    let pull = c * std::f32::consts::PI * r.0.min(r.1).powi(2) * h;
    let pair_mass = 1.0 / (gi + gj);
    let relative = sub(p.velocities[j], p.velocities[i]);
    let apart = dot(relative, normal);
    // Closing no faster than brings it to touching (0 once it touches).
    let closing = ((touch - d) / h).min(0.0);
    let along = ((apart - closing) * pair_mass).min(pull);
    let sliding = sub(relative, scale(normal, apart));
    let slide = length(sliding);
    let across = (slide * pair_mass).min(mu * pull);
    let hold = if slide > f32::EPSILON {
        scale(sliding, across / slide)
    } else {
        [0.0; 3]
    };
    // What i takes from j (i towards j, j back): the pull along the
    // normal, and the hold across it.
    Some((scale(normal, along), hold))
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}
