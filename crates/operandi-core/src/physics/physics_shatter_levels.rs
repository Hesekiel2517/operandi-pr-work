//! Secondary Shatter (physics stage 8c): Shatter's `levels` break every
//! piece again into `sub_pieces` pieces, one level after another, so a
//! hit first knocks the big pieces apart and a harder one breaks a big
//! piece into its smaller ones.
//!
//! Each piece is broken like the whole mesh was (physics_shatter.rs,
//! Uniform pattern, its own seed taken from Shatter's seed, the level and
//! the piece). Its new pieces are bonded where they share a cut face;
//! those bonds glue a deeper cut and are `LEVEL_STRENGTH` times stronger
//! per level. Every bond of the level above is handed down to the new
//! pieces that touch on its cut, so the parents stay glued as before.
//! A piece too small or thin to break again stays whole.
//!
//! Operandi's own design; the names, the strength factor and the limits
//! are *provisional* (PHYS-Q18).
use glam::{DMat4, DVec3};

use crate::Result;
use crate::physics_shatter::{
    MAX_PIECES, ShatterOptions, ShatterPattern, Shattered, face_on, overlap, piece_mesh,
    shatter_mesh,
};

/// How much stronger a bond is for each level deeper.
pub const LEVEL_STRENGTH: f64 = 2.0;
/// The most pieces Secondary Shatter may make in all.
pub const MAX_SECONDARY_PIECES: u64 = 4 * MAX_PIECES as u64;

/// The Break Force of a bond of `level`, from Shatter's `force`.
pub fn level_force(force: f64, level: u32) -> f64 {
    force * LEVEL_STRENGTH.powi(level as i32)
}

/// `s`, the first break, broken again for each level past the first.
pub(crate) fn break_again(mut s: Shattered, o: &ShatterOptions) -> Result<Shattered> {
    if o.levels <= 1 {
        return Ok(s);
    }
    let about = s.pieces.len() as u64 * u64::from(o.sub_pieces).pow(o.levels - 1);
    if about > MAX_SECONDARY_PIECES {
        return Err(format!(
            "{} levels of {} pieces make about {about} pieces; at most {MAX_SECONDARY_PIECES}: use fewer pieces, sub-pieces or levels",
            o.levels, o.sub_pieces
        ));
    }
    for level in 1..o.levels {
        s = one_level(&s, o, level);
    }
    Ok(s)
}

/// Every piece of `s` broken once more; its bonds are level `level`.
fn one_level(s: &Shattered, o: &ShatterOptions, level: u32) -> Shattered {
    let mut out = Shattered::default();
    // Per piece of `s`, the pieces it became.
    let mut children: Vec<Vec<usize>> = Vec::with_capacity(s.pieces.len());
    for (k, piece) in s.pieces.iter().enumerate() {
        let (mesh, centre) = piece_mesh(piece);
        let sub = ShatterOptions {
            pieces: o.sub_pieces,
            seed: sub_seed(o.seed, level, k),
            pattern: ShatterPattern::Uniform,
            impact: None,
            at_hit: false,
            levels: 1,
            crumbs: 0,
            ..o.clone()
        };
        let first = out.pieces.len();
        match shatter_mesh(&mesh, DMat4::from_translation(centre), &sub) {
            Ok(broken) => {
                out.pieces.extend(broken.pieces);
                for (&(a, b, at), &cut) in broken.bonds.iter().zip(&broken.bond_planes) {
                    out.bonds.push((first + a, first + b, at));
                    out.bond_levels.push(level);
                    out.bond_planes.push(cut);
                }
            }
            // Too small or thin to break again: it stays whole.
            Err(_) => out.pieces.push(piece.clone()),
        }
        children.push((first..out.pieces.len()).collect());
    }
    for (k, &(a, b, at)) in s.bonds.iter().enumerate() {
        let level = s.bond_levels[k];
        let cut = s.bond_planes[k];
        let mut glued = false;
        for &x in &children[a] {
            let Some(fx) = face_on(&out.pieces[x], cut.0, cut.1) else {
                continue;
            };
            for &y in &children[b] {
                let Some(fy) = face_on(&out.pieces[y], cut.0, cut.1) else {
                    continue;
                };
                if overlap(&fx, &fy) {
                    out.bonds.push((x, y, (fx.0 + fx.1 + fy.0 + fy.1) * 0.25));
                    out.bond_levels.push(level);
                    out.bond_planes.push(cut);
                    glued = true;
                }
            }
        }
        if !glued {
            // The touching faces were too thin to find: glue the two
            // children nearest the old bond so the parents still hold.
            let x = nearest(&out, &children[a], at);
            let y = nearest(&out, &children[b], at);
            out.bonds.push((x, y, at));
            out.bond_levels.push(level);
            out.bond_planes.push(cut);
        }
    }
    out
}

/// Of `pieces`, the one whose middle is nearest `at`.
fn nearest(s: &Shattered, pieces: &[usize], at: DVec3) -> usize {
    let middle = |i: usize| {
        let p = &s.pieces[i].points;
        p.iter().copied().sum::<DVec3>() / p.len().max(1) as f64
    };
    *pieces
        .iter()
        .min_by(|&&i, &&j| {
            middle(i)
                .distance_squared(at)
                .total_cmp(&middle(j).distance_squared(at))
        })
        .expect("every piece has at least one child")
}

/// A seed of its own for piece `piece` on level `level`, the same on
/// every run.
fn sub_seed(seed: u32, level: u32, piece: usize) -> u32 {
    seed ^ level.wrapping_mul(0x85EB_CA6B)
        ^ (piece as u32).wrapping_add(1).wrapping_mul(0x9E37_79B9)
}
