// SPDX-FileCopyrightText: 2024-2026 Yoshiaki Tazaki
// SPDX-FileCopyrightText: 2026 Operandi contributors
//
// SPDX-License-Identifier: MPL-2.0
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this file,
// You can obtain one at https://mozilla.org/MPL/2.0/.
//
// After Yoshiaki Tazaki's laplacian kit (https://github.com/tazee/laplacian,
// 81d80ba): implicit smoothing by the cotangent (Laplace-Beltrami)
// operator with a lumped mass matrix, the mass recomputed every step, the
// falloff weight blending each point between old and new, and a closed
// piece scaled back to its old size. Written fresh in Rust with faer; none
// of the kit's Modo SDK or libigl code is used. The method is implicit
// fairing (M. Desbrun, M. Meyer, P. Schröder, A. Barr, "Implicit Fairing of
// Irregular Meshes using Diffusion and Curvature Flow", SIGGRAPH 1999).

//! Smooth's Curvature Flow method (beyond Modo): each step solves
//! `(M + t·L) x = M·x_old` for the points that move, where `L` is the
//! cotangent Laplacian of the polygons round them (fanned into triangles)
//! and `M` their lumped mass (a third of each triangle's area per corner).
//! Points that don't move (unselected, locked, or outside the falloff) hold
//! the surface in place as fixed values. Because the solve is implicit a
//! large Strength is one stable step, and because the weights follow the
//! surface's angles, noise goes before the shape does.
//!
//! * The step is `t = Strength · h²`, `h` the mean edge length, so the
//!   result doesn't depend on the model's size; Iterations repeat it.
//! * Negative cotangents (obtuse triangles) are clamped to 0, so the
//!   matrix stays positive definite and the solve always succeeds.
//! * A connected piece in which every point moves has nothing holding it;
//!   it would shrink, so after each step it is scaled back about its box
//!   middle to its old radius (Taz's kit does the same).
//! * Points on no polygon (wires) aren't part of the surface and stay put.
use crate::deform::SmoothOptions;
use crate::{Mesh, Result};
use faer::linalg::solvers::Solve;
use faer::sparse::{SparseColMat, Triplet};
use faer::{Mat, Side};
use glam::DVec3;

/// Curvature-flow smoothing of the `free` points (already filtered for
/// locks), each blended by its falloff weight.
pub fn curvature_flow(
    mesh: &Mesh,
    free: &[usize],
    options: &SmoothOptions,
    weight: &dyn Fn(usize) -> f64,
) -> Result<Mesh> {
    let n = mesh.vertices.len();
    let mut out = mesh.clone();
    if options.strength <= 0. || options.iterations == 0 || free.is_empty() {
        return Ok(out);
    }
    // Unknowns: free points with some weight.
    let mut index = vec![usize::MAX; n];
    let mut unknowns: Vec<usize> = Vec::new();
    for &v in free {
        if v < n && index[v] == usize::MAX && weight(v) > 0. {
            index[v] = unknowns.len();
            unknowns.push(v);
        }
    }
    // Triangles (fans) of every polygon that holds an unknown.
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        let ring = &face.vertices;
        if ring.len() < 3 || mesh.is_polyline(f) {
            continue;
        }
        if !ring.iter().any(|&v| index[v as usize] != usize::MAX) {
            continue;
        }
        for k in 1..ring.len() - 1 {
            triangles.push([ring[0] as usize, ring[k] as usize, ring[k + 1] as usize]);
        }
    }
    // Unknowns on no triangle (wires) stay put: drop them.
    let mut on_surface = vec![false; unknowns.len()];
    for t in &triangles {
        for &v in t {
            if index[v] != usize::MAX {
                on_surface[index[v]] = true;
            }
        }
    }
    let unknowns: Vec<usize> = unknowns
        .into_iter()
        .filter(|&v| on_surface[index[v]])
        .collect();
    index.fill(usize::MAX);
    for (i, &v) in unknowns.iter().enumerate() {
        index[v] = i;
    }
    let m = unknowns.len();
    if m == 0 || triangles.is_empty() {
        return Ok(out);
    }
    // Mean edge length sets the step's scale.
    let (mut edge_sum, mut edge_count) = (0.0, 0usize);
    for t in &triangles {
        for k in 0..3 {
            edge_sum += (mesh.vertices[t[k]] - mesh.vertices[t[(k + 1) % 3]]).length();
            edge_count += 1;
        }
    }
    let h = edge_sum / edge_count.max(1) as f64;
    if !(h.is_finite() && h > 0.) {
        return Ok(out);
    }
    let step = options.strength * h * h;
    // Pieces made only of unknowns (nothing fixed holds them) get their size
    // back after each step.
    let floating = floating_pieces(&triangles, &index, m);
    let start = out.vertices.clone();
    let cot = |a: DVec3, b: DVec3| {
        let s = a.cross(b).length();
        if s < 1e-300 {
            0.0
        } else {
            (a.dot(b) / s).max(0.)
        }
    };
    for _ in 0..options.iterations {
        let p = |v: usize| out.vertices[v];
        let mut entries: Vec<Triplet<usize, usize, f64>> = Vec::with_capacity(triangles.len() * 9);
        let mut mass = vec![0.0; m];
        // Right-hand side: M·x_old − t·L_fixed·x_fixed.
        let mut rhs = vec![DVec3::ZERO; m];
        for t in &triangles {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let area = 0.5 * (b - a).cross(c - a).length();
            for &v in t {
                if index[v] != usize::MAX {
                    mass[index[v]] += area / 3.0;
                }
            }
            for k in 0..3 {
                let (i, j, o) = (t[(k + 1) % 3], t[(k + 2) % 3], t[k]);
                let w = 0.5 * cot(p(i) - p(o), p(j) - p(o)) * step;
                if w == 0. {
                    continue;
                }
                for (r, s) in [(i, j), (j, i)] {
                    let Some(row) = Some(index[r]).filter(|&x| x != usize::MAX) else {
                        continue;
                    };
                    entries.push(Triplet::new(row, row, w));
                    match Some(index[s]).filter(|&x| x != usize::MAX) {
                        Some(col) => entries.push(Triplet::new(row, col, -w)),
                        None => rhs[row] += p(s) * w,
                    }
                }
            }
        }
        for (i, &v) in unknowns.iter().enumerate() {
            // A whisper of mass keeps a sliver's row from going singular.
            let mi = mass[i].max(1e-12 * h * h);
            entries.push(Triplet::new(i, i, mi));
            rhs[i] += p(v) * mi;
        }
        let matrix = SparseColMat::<usize, f64>::try_new_from_triplets(m, m, &entries)
            .map_err(|_| "Curvature Flow: couldn't build its matrix".to_string())?;
        let llt = matrix
            .sp_cholesky(Side::Lower)
            .map_err(|_| "Curvature Flow: the surface is too degenerate to solve")?;
        let mut b = Mat::<f64>::zeros(m, 3);
        for (i, r) in rhs.iter().enumerate() {
            b[(i, 0)] = r.x;
            b[(i, 1)] = r.y;
            b[(i, 2)] = r.z;
        }
        llt.solve_in_place(b.as_mut());
        let before: Vec<DVec3> = unknowns.iter().map(|&v| out.vertices[v]).collect();
        for (i, &v) in unknowns.iter().enumerate() {
            let x = DVec3::new(b[(i, 0)], b[(i, 1)], b[(i, 2)]);
            if !x.is_finite() {
                return Err("Curvature Flow: the solve didn't converge".into());
            }
            out.vertices[v] = x;
        }
        for piece in &floating {
            refit(&mut out.vertices, piece, &before, &index);
        }
    }
    // The falloff weight blends each point between where it was and where
    // the flow took it.
    for &v in &unknowns {
        let w = weight(v).clamp(0., 1.);
        out.vertices[v] = start[v] + (out.vertices[v] - start[v]) * w;
    }
    Ok(out)
}

/// Connected pieces of the triangles in which every point is an unknown
/// (point indices of the mesh).
fn floating_pieces(triangles: &[[usize; 3]], index: &[usize], m: usize) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..m).collect();
    fn root(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let mut anchored = vec![false; m];
    let mut point_of = vec![usize::MAX; m];
    for t in triangles {
        let known: Vec<usize> = t
            .iter()
            .filter(|&&v| index[v] != usize::MAX)
            .map(|&v| index[v])
            .collect();
        for &v in t {
            if index[v] != usize::MAX {
                point_of[index[v]] = v;
            }
        }
        if known.len() < 3 {
            for &k in &known {
                anchored[k] = true;
            }
        }
        for w in known.windows(2) {
            let (a, b) = (root(&mut parent, w[0]), root(&mut parent, w[1]));
            parent[a] = b;
        }
    }
    // A piece is floating when none of its points touches a fixed one.
    let mut held = vec![false; m];
    for (i, &a) in anchored.iter().enumerate() {
        if a {
            let r = root(&mut parent, i);
            held[r] = true;
        }
    }
    let mut pieces: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (i, &v) in point_of.iter().enumerate() {
        let r = root(&mut parent, i);
        if !held[r] && v != usize::MAX {
            pieces.entry(r).or_default().push(v);
        }
    }
    pieces.into_values().collect()
}

/// Scale `piece` about its box middle so its radius (the farthest point
/// from the middle) is what it was in `before` (indexed by unknown).
fn refit(points: &mut [DVec3], piece: &[usize], before: &[DVec3], index: &[usize]) {
    let radius = |pts: &mut dyn Iterator<Item = DVec3>| {
        let list: Vec<DVec3> = pts.collect();
        let centre = crate::box_centre(list.iter().copied());
        let r = list
            .iter()
            .map(|p| (*p - centre).length())
            .fold(0.0, f64::max);
        (centre, r)
    };
    let (_, r0) = radius(&mut piece.iter().map(|&v| before[index[v]]));
    let (centre, r1) = radius(&mut piece.iter().map(|&v| points[v]));
    if !(r1 > 1e-300 && r0.is_finite()) {
        return;
    }
    let s = r0 / r1;
    for &v in piece {
        points[v] = centre + (points[v] - centre) * s;
    }
}
