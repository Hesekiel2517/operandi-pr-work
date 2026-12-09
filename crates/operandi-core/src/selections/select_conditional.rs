// SPDX-FileCopyrightText: 2025-2026 Yoshiaki Tazaki
// SPDX-FileCopyrightText: 2026 Operandi contributors
//
// SPDX-License-Identifier: MPL-2.0
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this file,
// You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Selection rules from Yoshiaki Tazaki's kits (MPL-2.0):
// SelectConditional (https://github.com/tazee/SelectConditional, 92b6699:
// edges by length, normal and edge vector, polygons by area, random),
// SelectEdgesByPolyAngle (92b2833: convex and concave edges) and
// SelectColinearVerts (0d8c4dc: points by bend angle). Written fresh in
// Rust from the kits' behaviour; none of their Modo SDK code is used.

//! Conditional selection (Taz' selection kits, beyond Modo). Each rule adds
//! the elements that match to the selection, or with Deselect takes them
//! out, and switches to the rule's element mode. Lengths, areas and
//! directions are measured in world space.
//!
//! * **Edges by Length**: shorter than, between, or longer than a length.
//! * **Edges by Normal**: edges whose normal (the mean of their polygons'
//!   normals) is within Tolerance of the last selected edge's. A border
//!   edge's normal is its polygon's normal, or with Open Edges: Outward the
//!   direction pointing out of the polygon across the edge.
//! * **Edges by Direction**: edges running within Tolerance of the last
//!   selected edge, either way along it.
//! * **Polygons by Area**: smaller than, between, or larger than an area.
//! * **Random**: each element of the current mode draws a number from Seed;
//!   those below Percentage match.
//! * **Edges by Polygon Angle**: edges whose two polygons' normals meet at
//!   an angle in the range, convex (a ridge), concave (a valley) or both.
//! * **Colinear Points by Angle**: points where exactly two edges meet and
//!   bend by at most Angle; polylines count too.
use crate::{Mesh, Mode, Result, Scene};
use glam::{DMat4, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// How a measured value is compared.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Compare {
    Less(f64),
    Range(f64, f64),
    Greater(f64),
}

impl Compare {
    pub fn holds(self, x: f64) -> bool {
        match self {
            Self::Less(v) => x < v,
            Self::Range(a, b) => x >= a.min(b) && x <= a.max(b),
            Self::Greater(v) => x > v,
        }
    }
    fn finite(self) -> bool {
        match self {
            Self::Less(v) | Self::Greater(v) => v.is_finite(),
            Self::Range(a, b) => a.is_finite() && b.is_finite(),
        }
    }
}

/// A border edge's normal in Edges by Normal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OpenEdges {
    /// Its polygon's normal.
    PolygonNormal,
    /// Out of its polygon, across the edge, in the polygon's plane.
    #[default]
    Outward,
}

/// One conditional selection rule.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ConditionalRule {
    EdgeLength(Compare),
    /// Tolerance in degrees.
    EdgeNormal {
        tolerance: f64,
        open_edges: OpenEdges,
    },
    /// Tolerance in degrees.
    EdgeDirection {
        tolerance: f64,
    },
    PolygonArea(Compare),
    /// `percentage` from 0 to 100.
    Random {
        seed: u32,
        percentage: f64,
    },
    /// Angle between the polygons' normals, in degrees.
    EdgePolygonAngle {
        compare: Compare,
        convex: bool,
        concave: bool,
    },
    /// Most bend, in degrees.
    ColinearAngle {
        angle: f64,
    },
}

/// A rule and whether it deselects.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConditionalSelect {
    pub rule: ConditionalRule,
    pub deselect: bool,
}

impl ConditionalSelect {
    pub fn label(&self) -> &'static str {
        match self.rule {
            ConditionalRule::EdgeLength(_) => "Select Edges by Length",
            ConditionalRule::EdgeNormal { .. } => "Select Edges by Normal",
            ConditionalRule::EdgeDirection { .. } => "Select Edges by Direction",
            ConditionalRule::PolygonArea(_) => "Select Polygons by Area",
            ConditionalRule::Random { .. } => "Random Selection",
            ConditionalRule::EdgePolygonAngle { .. } => "Select Edges by Polygon Angle",
            ConditionalRule::ColinearAngle { .. } => "Select Colinear Points by Angle",
        }
    }
}

fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// World-space positions and the polygons' world normals.
struct World {
    points: Vec<DVec3>,
}
impl World {
    fn new(mesh: &Mesh, matrix: DMat4) -> Self {
        Self {
            points: mesh
                .vertices
                .iter()
                .map(|&p| matrix.transform_point3(p))
                .collect(),
        }
    }
    /// Area vector (normal times area) of polygon `f`.
    fn area_vector(&self, mesh: &Mesh, f: usize) -> DVec3 {
        if mesh.is_polyline(f) {
            return DVec3::ZERO;
        }
        let ring = &mesh.faces[f].vertices;
        let o = self.points[ring[0] as usize];
        let mut n = DVec3::ZERO;
        for i in 1..ring.len().saturating_sub(1) {
            n += (self.points[ring[i] as usize] - o).cross(self.points[ring[i + 1] as usize] - o);
        }
        n * 0.5
    }
    fn normal(&self, mesh: &Mesh, f: usize) -> DVec3 {
        self.area_vector(mesh, f).normalize_or_zero()
    }
    fn center(&self, mesh: &Mesh, f: usize) -> DVec3 {
        let ring = &mesh.faces[f].vertices;
        ring.iter().map(|&v| self.points[v as usize]).sum::<DVec3>() / ring.len() as f64
    }
}

fn angle_deg(a: DVec3, b: DVec3) -> f64 {
    a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
}

/// An edge's normal (Edges by Normal).
fn edge_normal(
    mesh: &Mesh,
    world: &World,
    faces: &[usize],
    edge: (u32, u32),
    open: OpenEdges,
) -> DVec3 {
    if let [f] = faces
        && open == OpenEdges::Outward
    {
        let ring = &mesh.faces[*f].vertices;
        let n = ring.len();
        // The edge as the polygon runs it.
        let i = ring.iter().position(|&v| v == edge.0).unwrap_or(0);
        let (a, b) = if ring[(i + 1) % n] == edge.1 {
            (edge.0, edge.1)
        } else {
            (edge.1, edge.0)
        };
        let along = world.points[b as usize] - world.points[a as usize];
        return along.cross(world.normal(mesh, *f)).normalize_or_zero();
    }
    faces
        .iter()
        .map(|&f| world.normal(mesh, f))
        .sum::<DVec3>()
        .normalize_or_zero()
}

/// The matching elements' mode and elements.
pub(crate) enum Matched {
    Vertices(Vec<u32>),
    Edges(Vec<(u32, u32)>),
    Faces(Vec<u32>),
}

/// What `request` matches on the active mesh.
pub(crate) fn matched(scene: &Scene, request: &ConditionalSelect) -> Result<Matched> {
    let item = scene
        .active()
        .filter(|i| i.is_mesh())
        .ok_or("Select a mesh first")?;
    let mesh = &item.mesh;
    let world = World::new(mesh, scene.world_matrix(item.id)?);
    let s = &scene.selection;
    let last_edge = || -> Result<(u32, u32)> {
        s.edges
            .last()
            .copied()
            .filter(|_| s.mode == Mode::Edge)
            .ok_or_else(|| format!("{}: select an edge to compare with", request.label()))
    };
    match request.rule {
        ConditionalRule::EdgeLength(c) => edge_length_matches(mesh, &world, c),
        ConditionalRule::EdgeNormal {
            tolerance,
            open_edges,
        } => edge_normal_matches(mesh, &world, last_edge()?, tolerance, open_edges),
        ConditionalRule::EdgeDirection { tolerance } => Ok(edge_direction_matches(
            mesh,
            &world,
            last_edge()?,
            tolerance,
        )),
        ConditionalRule::PolygonArea(c) => polygon_area_matches(mesh, &world, c),
        ConditionalRule::Random { seed, percentage } => {
            random_matches(mesh, s.mode, seed, percentage)
        }
        ConditionalRule::EdgePolygonAngle {
            compare,
            convex,
            concave,
        } => edge_polygon_angle_matches(mesh, &world, compare, convex, concave),
        ConditionalRule::ColinearAngle { angle } => Ok(colinear_matches(mesh, &world, angle)),
    }
}

fn edge_length_matches(mesh: &Mesh, world: &World, compare: Compare) -> Result<Matched> {
    if !compare.finite() {
        return Err("Edges by Length needs finite lengths".into());
    }
    Ok(Matched::Edges(
        mesh.edges()
            .into_iter()
            .filter(|&(a, b)| {
                compare.holds(world.points[a as usize].distance(world.points[b as usize]))
            })
            .collect(),
    ))
}

fn edge_normal_matches(
    mesh: &Mesh,
    world: &World,
    reference: (u32, u32),
    tolerance: f64,
    open_edges: OpenEdges,
) -> Result<Matched> {
    let faces = mesh.edge_faces();
    let normal_of = |e: (u32, u32)| {
        let k = key(e.0, e.1);
        let f = faces.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        edge_normal(mesh, world, f, k, open_edges)
    };
    let r = normal_of(reference);
    if r == DVec3::ZERO {
        return Err("Edges by Normal: the selected edge has no polygon".into());
    }
    Ok(Matched::Edges(
        mesh.edges()
            .into_iter()
            .filter(|&e| {
                let n = normal_of(e);
                n != DVec3::ZERO && angle_deg(n, r) <= tolerance + 1e-9
            })
            .collect(),
    ))
}

fn edge_direction_matches(
    mesh: &Mesh,
    world: &World,
    reference: (u32, u32),
    tolerance: f64,
) -> Matched {
    let dir = |(a, b): (u32, u32)| {
        (world.points[b as usize] - world.points[a as usize]).normalize_or_zero()
    };
    let r = dir(reference);
    Matched::Edges(
        mesh.edges()
            .into_iter()
            .filter(|&e| {
                let d = dir(e);
                // Either way along the edge: |cos| of the angle.
                d != DVec3::ZERO
                    && d.dot(r).abs().clamp(0.0, 1.0).acos().to_degrees() <= tolerance + 1e-9
            })
            .collect(),
    )
}

fn polygon_area_matches(mesh: &Mesh, world: &World, compare: Compare) -> Result<Matched> {
    if !compare.finite() {
        return Err("Polygons by Area needs finite areas".into());
    }
    Ok(Matched::Faces(
        (0..mesh.faces.len())
            .filter(|&f| !mesh.is_polyline(f))
            .filter(|&f| compare.holds(world.area_vector(mesh, f).length()))
            .map(|f| f as u32)
            .collect(),
    ))
}

fn random_matches(mesh: &Mesh, mode: Mode, seed: u32, percentage: f64) -> Result<Matched> {
    let share = (percentage / 100.0).clamp(0.0, 1.0);
    let pick = |i: u64| {
        crate::vertex_map_texture::random01(((seed as u64) << 32) ^ i.wrapping_mul(0x9E37)) < share
    };
    Ok(match mode {
        Mode::Vertex => Matched::Vertices(
            (0..mesh.vertices.len() as u32)
                .filter(|&v| pick(v as u64))
                .collect(),
        ),
        Mode::Edge => Matched::Edges(
            mesh.edges()
                .into_iter()
                .filter(|&(a, b)| pick(((a as u64) << 32) | b as u64))
                .collect(),
        ),
        Mode::Polygon => Matched::Faces(
            (0..mesh.faces.len() as u32)
                .filter(|&f| pick(f as u64))
                .collect(),
        ),
        Mode::Item | Mode::Center | Mode::Pivot => {
            return Err("Random Selection works on points, edges or polygons".into());
        }
    })
}

fn edge_polygon_angle_matches(
    mesh: &Mesh,
    world: &World,
    compare: Compare,
    convex: bool,
    concave: bool,
) -> Result<Matched> {
    if !compare.finite() {
        return Err("Edges by Polygon Angle needs finite angles".into());
    }
    if !convex && !concave {
        return Err("Edges by Polygon Angle: turn on Convex, Concave or both".into());
    }
    let faces = mesh.edge_faces();
    Ok(Matched::Edges(
        faces
            .iter()
            .filter_map(|(&e, f)| {
                let [f0, f1] = f.as_slice() else {
                    return None;
                };
                let (n0, n1) = (world.normal(mesh, *f0), world.normal(mesh, *f1));
                if n0 == DVec3::ZERO || n1 == DVec3::ZERO {
                    return None;
                }
                let angle = angle_deg(n0, n1);
                // A ridge when the other polygon falls away below
                // this one's plane.
                let drop = n0.dot(world.center(mesh, *f1) - world.center(mesh, *f0));
                let is_convex = drop < 0.0;
                let shape_ok = angle < 1e-9 || (is_convex && convex) || (!is_convex && concave);
                (shape_ok && compare.holds(angle)).then_some(e)
            })
            .collect(),
    ))
}

fn colinear_matches(mesh: &Mesh, world: &World, angle: f64) -> Matched {
    let mut next: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (a, b) in mesh.edges() {
        next.entry(a).or_default().insert(b);
        next.entry(b).or_default().insert(a);
    }
    Matched::Vertices(
        next.iter()
            .filter_map(|(&v, around)| {
                let [a, b] = around.iter().copied().collect::<Vec<_>>()[..] else {
                    return None;
                };
                let p = world.points[v as usize];
                let u = (p - world.points[a as usize]).normalize_or_zero();
                let w = (world.points[b as usize] - p).normalize_or_zero();
                (u != DVec3::ZERO && w != DVec3::ZERO && angle_deg(u, w) <= angle + 1e-9)
                    .then_some(v)
            })
            .collect(),
    )
}

/// The selection after `request`: matches added (or taken out) in the
/// rule's mode.
pub(crate) fn picked(
    scene: &Scene,
    request: &ConditionalSelect,
) -> Result<crate::select_tools::Picked> {
    let s = &scene.selection;
    let mut out = crate::select_tools::Picked::default();
    match matched(scene, request)? {
        Matched::Vertices(found) => {
            let mut all = s.vertices.clone();
            merge(&mut all, found, request.deselect, |&v| v);
            out.vertices = Some(all.to_vec());
            out.mode = Some(Mode::Vertex);
        }
        Matched::Edges(found) => {
            let mut all = s.edges.clone();
            merge(&mut all, found, request.deselect, |&(a, b)| key(a, b));
            out.edges = Some(all.to_vec());
            out.mode = Some(Mode::Edge);
        }
        Matched::Faces(found) => {
            let mut all = s.faces.clone();
            merge(&mut all, found, request.deselect, |&f| f);
            out.faces = Some(all.to_vec());
            out.mode = Some(Mode::Polygon);
        }
    }
    Ok(out)
}

/// Add `found` to `all` (keeping order, no repeats) or take it out.
fn merge<T: Copy, K: Ord>(all: &mut Vec<T>, found: Vec<T>, deselect: bool, k: impl Fn(&T) -> K) {
    let found_keys: BTreeSet<K> = found.iter().map(&k).collect();
    if deselect {
        all.retain(|x| !found_keys.contains(&k(x)));
    } else {
        let have: BTreeSet<K> = all.iter().map(&k).collect();
        all.extend(found.into_iter().filter(|x| !have.contains(&k(x))));
    }
}
