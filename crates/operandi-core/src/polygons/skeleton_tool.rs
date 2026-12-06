// After the idea of Yoshiaki Tazaki's skeleton kit
// (https://github.com/tazee/skeleton, 8489fb4, GPL-3.0): its Skeleton,
// Extrude (here Roof) and Duplicate (here Offset Copy) modes with their
// options, and flattening each piece onto the plane of its normal at its
// average height. Written fresh; none of the kit's code (nor its Modo SDK or CGAL calls) is used.
// The skeleton itself is `straight_skeleton.rs`.
//! Straight Skeleton (`poly.skeleton`, beyond Modo): works on each
//! connected piece of the selected polygons (every polygon with none
//! selected), flattened onto its own plane. The piece's outline and holes
//! give the skeleton; the piece's polygons are replaced (or, for Offset
//! Copy, kept) by:
//!
//! * **Skeleton**: one polygon per outline edge, the area that edge's
//!   wavefront sweeps; new points lie in the piece's plane.
//! * **Roof**: the same polygons raised by Scale × each point's distance
//!   from the outline: a hip roof. A Maximum Height above 0 cuts the roof
//!   off flat at that height (as a mansard).
//! * **Inset**: the outline moved inward by Offset, the band between made
//!   of the skeleton's pieces, so the inset never overlaps itself; the
//!   inner part goes up by Shift.
//! * **Offset Copy**: new polygons from the outline moved inward by Offset
//!   (or Steps copies at even steps up to Offset), each raised by its share
//!   of Shift; the piece stays.
//!
//! A flat cap that would hold a hole is made of the skeleton's pieces
//! instead (no polygon keeps a hole). Points on the outline stay where
//! they are; new points take Part, material and smoothing from the
//! polygon on whose outline edge they were made, UVs by distance-weighted
//! blending of that polygon's corners (approximate).
use crate::edge_commands::{CornerBlend, OutFace, finish, rebuild};
use crate::straight_skeleton::{Skeleton2, signed_area, straight_skeleton};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// What Straight Skeleton makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SkeletonMode {
    #[default]
    Skeleton,
    Roof,
    Inset,
    OffsetCopy,
}

impl SkeletonMode {
    pub const ALL: [Self; 4] = [Self::Skeleton, Self::Roof, Self::Inset, Self::OffsetCopy];
    pub fn label(self) -> &'static str {
        match self {
            Self::Skeleton => "Skeleton",
            Self::Roof => "Roof",
            Self::Inset => "Inset",
            Self::OffsetCopy => "Offset Copy",
        }
    }
    pub fn script_name(self) -> &'static str {
        match self {
            Self::Skeleton => "skeleton",
            Self::Roof => "roof",
            Self::Inset => "inset",
            Self::OffsetCopy => "offset",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim();
        Self::ALL
            .into_iter()
            .find(|m| t.eq_ignore_ascii_case(m.script_name()) || t.eq_ignore_ascii_case(m.label()))
    }
}

/// Straight Skeleton's options. Lengths are in the item's own units.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SkeletonOptions {
    pub mode: SkeletonMode,
    /// Roof: where it is cut off flat (0: the full roof).
    pub max_height: f64,
    /// Roof: height per unit of distance from the outline (1: 45° slopes).
    pub scale: f64,
    /// Inset and Offset Copy: how far inward.
    pub offset: f64,
    /// Inset and Offset Copy: how far the result goes along the normal.
    pub shift: f64,
    /// Offset Copy: how many copies, evenly up to Offset.
    pub steps: u32,
}

impl Default for SkeletonOptions {
    fn default() -> Self {
        Self {
            mode: SkeletonMode::Skeleton,
            max_height: 0.,
            scale: 1.,
            offset: 0.1,
            shift: 0.,
            steps: 1,
        }
    }
}

impl SkeletonOptions {
    pub fn validate(&self) -> Result<()> {
        for (v, what) in [
            (self.max_height, "Maximum Height"),
            (self.scale, "Scale"),
            (self.offset, "Offset"),
            (self.shift, "Shift"),
        ] {
            if !v.is_finite() {
                return Err(format!("{what} must be a number"));
            }
        }
        if self.max_height < 0. {
            return Err("Maximum Height must be 0 or more".into());
        }
        if matches!(self.mode, SkeletonMode::Inset | SkeletonMode::OffsetCopy) && self.offset <= 0.
        {
            return Err("Offset must be more than 0".into());
        }
        if !(1..=100).contains(&self.steps) {
            return Err("Steps must be 1 to 100".into());
        }
        Ok(())
    }
}

/// The result: the mesh and its new polygons.
#[derive(Clone, Debug, PartialEq)]
pub struct SkeletonOutcome {
    pub mesh: Mesh,
    pub new_faces: Vec<u32>,
}

/// One connected piece of the target polygons, flattened.
struct Piece {
    /// Outline then holes, as mesh points.
    loops: Vec<Vec<u32>>,
    /// For each loop point, the polygon whose outline edge starts there.
    owners: Vec<Vec<usize>>,
    origin: DVec3,
    u: DVec3,
    v: DVec3,
    n: DVec3,
    /// Average height of the outline over the plane through `origin`.
    level: f64,
}

/// Where an output point comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Src {
    /// A skeleton node.
    Node(usize),
    /// The cut through the skeleton edge between two nodes (lower first).
    Cut(usize, usize),
}

/// Runs Straight Skeleton on `selected` polygons (all when empty).
pub fn skeleton_geometry(
    mesh: &Mesh,
    selected: &[u32],
    options: &SkeletonOptions,
) -> Result<SkeletonOutcome> {
    options.validate()?;
    mesh.validate()?;
    let targets: Vec<usize> = if selected.is_empty() {
        (0..mesh.faces.len()).collect()
    } else {
        selected.iter().map(|&f| f as usize).collect()
    };
    let targets: Vec<usize> = targets
        .into_iter()
        .filter(|&f| {
            f < mesh.faces.len() && !mesh.is_polyline(f) && mesh.faces[f].vertices.len() >= 3
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if targets.is_empty() {
        return Err("Select polygons for Straight Skeleton".into());
    }
    let pieces = pieces(mesh, &targets)?;
    let mut vertices = mesh.vertices.clone();
    let mut out_faces: Vec<OutFace> = Vec::new();
    let removed: BTreeSet<usize> = if options.mode == SkeletonMode::OffsetCopy {
        BTreeSet::new()
    } else {
        targets.iter().copied().collect()
    };
    for (f, face) in mesh.faces.iter().enumerate() {
        if !removed.contains(&f) {
            out_faces.push(OutFace::copy(mesh, f, face.vertices.clone()));
        }
    }
    let kept = out_faces.len();
    for piece in &pieces {
        build_piece(mesh, piece, options, &mut vertices, &mut out_faces)?;
    }
    let new_faces: Vec<u32> = (kept as u32..out_faces.len() as u32).collect();
    let out = rebuild(mesh, vertices, out_faces, &[], "Straight Skeleton")?;
    let out = finish(out, "Straight Skeleton")?;
    Ok(SkeletonOutcome {
        mesh: out,
        new_faces,
    })
}

/// The target polygons' connected pieces (joined through shared edges),
/// each with its outline loops and plane.
fn pieces(mesh: &Mesh, targets: &[usize]) -> Result<Vec<Piece>> {
    let mut parent: Vec<usize> = (0..targets.len()).collect();
    fn root(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let mut edge_owner: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for (i, &f) in targets.iter().enumerate() {
        let v = &mesh.faces[f].vertices;
        for k in 0..v.len() {
            let key = edge_key(v[k], v[(k + 1) % v.len()]);
            if let Some(&j) = edge_owner.get(&key) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            } else {
                edge_owner.insert(key, i);
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &f) in targets.iter().enumerate() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(f);
    }
    groups
        .into_values()
        .map(|faces| piece(mesh, faces))
        .collect()
}

fn piece(mesh: &Mesh, faces: Vec<usize>) -> Result<Piece> {
    // Edge uses within the piece; an outline edge is used once.
    let mut uses: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for &f in &faces {
        let v = &mesh.faces[f].vertices;
        for k in 0..v.len() {
            *uses
                .entry(edge_key(v[k], v[(k + 1) % v.len()]))
                .or_default() += 1;
        }
    }
    if uses.values().any(|&n| n > 2) {
        return Err("Straight Skeleton needs each edge shared by at most two polygons".into());
    }
    let mut next: BTreeMap<u32, (u32, usize)> = BTreeMap::new();
    let mut normal = DVec3::ZERO;
    for &f in &faces {
        let v = &mesh.faces[f].vertices;
        for k in 0..v.len() {
            let (a, b) = (v[k], v[(k + 1) % v.len()]);
            let (p, q) = (mesh.vertices[a as usize], mesh.vertices[b as usize]);
            // Newell's normal.
            normal += DVec3::new(
                (p.y - q.y) * (p.z + q.z),
                (p.z - q.z) * (p.x + q.x),
                (p.x - q.x) * (p.y + q.y),
            );
            if uses[&edge_key(a, b)] == 1 && next.insert(a, (b, f)).is_some() {
                return Err(
                    "A piece's outline touches itself at a point; Straight Skeleton needs simple outlines"
                        .into(),
                );
            }
        }
    }
    let n = normal
        .try_normalize()
        .ok_or("A selected piece has no area")?;
    let helper = if n.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
    let u = helper.cross(n).normalize();
    let v = n.cross(u);
    let mut loops = Vec::new();
    let mut owners = Vec::new();
    let mut left = next.clone();
    while let Some((&start, _)) = left.iter().next() {
        let mut ring = Vec::new();
        let mut own = Vec::new();
        let mut c = start;
        loop {
            let Some((to, f)) = left.remove(&c) else {
                return Err("A piece's outline doesn't close".into());
            };
            ring.push(c);
            own.push(f);
            c = to;
            if c == start {
                break;
            }
        }
        loops.push(ring);
        owners.push(own);
    }
    if loops.is_empty() {
        return Err("A closed piece has no outline; select an open part".into());
    }
    let all: Vec<DVec3> = loops
        .iter()
        .flatten()
        .map(|&p| mesh.vertices[p as usize])
        .collect();
    let origin = all.iter().copied().sum::<DVec3>() / all.len() as f64;
    let flat = |p: u32| {
        let d = mesh.vertices[p as usize] - origin;
        DVec2::new(d.dot(u), d.dot(v))
    };
    // The outline first (the one loop running counter-clockwise), holes
    // after.
    let areas: Vec<f64> = loops
        .iter()
        .map(|r| signed_area(&r.iter().map(|&p| flat(p)).collect::<Vec<_>>()))
        .collect();
    let outer: Vec<usize> = (0..loops.len()).filter(|&i| areas[i] > 0.).collect();
    if outer.len() != 1 {
        return Err(
            "Each piece needs one outline, with any holes inside it; this piece folds over".into(),
        );
    }
    loops.swap(0, outer[0]);
    owners.swap(0, outer[0]);
    let level = all.iter().map(|&p| (p - origin).dot(n)).sum::<f64>() / all.len() as f64;
    Ok(Piece {
        loops,
        owners,
        origin,
        u,
        v,
        n,
        level,
    })
}

/// Builds one piece's new polygons into `vertices` and `out`.
fn build_piece(
    mesh: &Mesh,
    piece: &Piece,
    o: &SkeletonOptions,
    vertices: &mut Vec<DVec3>,
    out: &mut Vec<OutFace>,
) -> Result<()> {
    let flat = |p: u32| {
        let d = mesh.vertices[p as usize] - piece.origin;
        DVec2::new(d.dot(piece.u), d.dot(piece.v))
    };
    let loops2: Vec<Vec<DVec2>> = piece
        .loops
        .iter()
        .map(|r| r.iter().map(|&p| flat(p)).collect())
        .collect();
    let sk = straight_skeleton(&loops2)?;
    // Contour nodes are the outline's own points, in loop order.
    let contour: Vec<u32> = piece.loops.iter().flatten().copied().collect();
    let owners: Vec<usize> = piece.owners.iter().flatten().copied().collect();
    let (cap, rise): (Option<f64>, f64) = match o.mode {
        SkeletonMode::Skeleton => (None, 0.),
        SkeletonMode::Roof => (
            (o.max_height > 0.).then_some(o.max_height / o.scale.abs().max(1e-300)),
            o.scale,
        ),
        SkeletonMode::Inset => (Some(o.offset), o.shift / o.offset),
        SkeletonMode::OffsetCopy => (None, 0.),
    };
    let mut pool = Pool::default();
    // A point of the output: its 3D place.
    let place = |at: DVec2, time: f64| {
        piece.origin + piece.u * at.x + piece.v * at.y + piece.n * (piece.level + time * rise)
    };
    let time_of = |s: Src, level: f64| match s {
        Src::Node(i) => sk.nodes[i].time,
        Src::Cut(..) => level,
    };
    let at_of = |s: Src, level: f64| match s {
        Src::Node(i) => sk.nodes[i].at,
        Src::Cut(a, b) => cut_point(&sk, a, b, level),
    };
    match o.mode {
        SkeletonMode::Skeleton | SkeletonMode::Roof | SkeletonMode::Inset => {
            let mut cut_segments: Vec<(Src, Src, usize)> = Vec::new();
            let mut upper_pieces: Vec<(Vec<Src>, usize)> = Vec::new();
            for (e, face) in sk.faces.iter().enumerate() {
                let template = owners[e];
                let srcs: Vec<Src> = face.iter().map(|&i| Src::Node(i)).collect();
                let (lower, segs, upper) = match cap {
                    Some(level) => clip(&sk, &srcs, level),
                    None => (srcs, Vec::new(), Vec::new()),
                };
                cut_segments.extend(segs.into_iter().map(|(a, b)| (a, b, template)));
                if !upper.is_empty() {
                    upper_pieces.push((upper, template));
                }
                let level = cap.unwrap_or(0.);
                let ids: Vec<u32> = lower
                    .iter()
                    .map(|&s| match s {
                        Src::Node(i) if i < contour.len() => contour[i],
                        _ => {
                            let t = time_of(s, level);
                            pool.get(s, place(at_of(s, level), t), vertices)
                        }
                    })
                    .collect();
                push_face(mesh, template, ids, vertices, out);
            }
            if let Some(level) = cap {
                let rings = link(&cut_segments);
                let has_hole = rings.iter().any(|(r, _)| {
                    signed_area(&r.iter().map(|&s| at_of(s, level)).collect::<Vec<_>>()) < 0.
                });
                if has_hole || rings.is_empty() {
                    // The cap from the skeleton's pieces above the cut.
                    for (srcs, template) in upper_pieces {
                        let ids: Vec<u32> = srcs
                            .iter()
                            .map(|&s| {
                                let p = place(at_of(s, level), level);
                                pool.get_flat(s, p, vertices)
                            })
                            .collect();
                        push_face(mesh, template, ids, vertices, out);
                    }
                } else {
                    for (ring, template) in rings {
                        let ids: Vec<u32> = ring
                            .iter()
                            .map(|&s| pool.get(s, place(at_of(s, level), level), vertices))
                            .collect();
                        push_face(mesh, template, ids, vertices, out);
                    }
                }
            }
        }
        SkeletonMode::OffsetCopy => {
            for k in 1..=o.steps {
                let level = o.offset * k as f64 / o.steps as f64;
                let lift = o.shift * k as f64 / o.steps as f64;
                let mut segs = Vec::new();
                let mut uppers = Vec::new();
                for (e, face) in sk.faces.iter().enumerate() {
                    let srcs: Vec<Src> = face.iter().map(|&i| Src::Node(i)).collect();
                    let (_, s, up) = clip(&sk, &srcs, level);
                    segs.extend(s.into_iter().map(|(a, b)| (a, b, owners[e])));
                    if !up.is_empty() {
                        uppers.push((up, owners[e]));
                    }
                }
                let rings = link(&segs);
                if rings.is_empty() {
                    if k == 1 {
                        return Err(
                            "Offset is wider than the piece; nothing is left at that distance"
                                .into(),
                        );
                    }
                    break;
                }
                let put = |s: Src, pool: &mut Pool, vertices: &mut Vec<DVec3>| {
                    let at = at_of(s, level);
                    let p = piece.origin
                        + piece.u * at.x
                        + piece.v * at.y
                        + piece.n * (piece.level + lift);
                    pool.get_step(k, s, p, vertices)
                };
                let has_hole = rings.iter().any(|(r, _)| {
                    signed_area(&r.iter().map(|&s| at_of(s, level)).collect::<Vec<_>>()) < 0.
                });
                if has_hole {
                    for (srcs, template) in uppers {
                        let ids: Vec<u32> =
                            srcs.iter().map(|&s| put(s, &mut pool, vertices)).collect();
                        push_face(mesh, template, ids, vertices, out);
                    }
                } else {
                    for (ring, template) in rings {
                        let ids: Vec<u32> =
                            ring.iter().map(|&s| put(s, &mut pool, vertices)).collect();
                        push_face(mesh, template, ids, vertices, out);
                    }
                }
            }
        }
    }
    Ok(())
}

/// The point where the skeleton edge between nodes `a` and `b` reaches
/// `level`.
fn cut_point(sk: &Skeleton2, a: usize, b: usize, level: f64) -> DVec2 {
    let (na, nb) = (sk.nodes[a], sk.nodes[b]);
    let span = nb.time - na.time;
    let f = if span.abs() < 1e-300 {
        0.5
    } else {
        ((level - na.time) / span).clamp(0., 1.)
    };
    na.at + (nb.at - na.at) * f
}

/// Splits a face at `level`: the part at or below it, the cut segments on
/// its top (running with the face, the lower part on their left), and the
/// part at or above it.
#[allow(clippy::type_complexity)]
fn clip(sk: &Skeleton2, face: &[Src], level: f64) -> (Vec<Src>, Vec<(Src, Src)>, Vec<Src>) {
    let tol = 1e-9 * level.abs().max(1.);
    let time = |s: Src| match s {
        Src::Node(i) => sk.nodes[i].time,
        Src::Cut(..) => level,
    };
    let node = |s: Src| match s {
        Src::Node(i) => i,
        Src::Cut(a, _) => a,
    };
    let n = face.len();
    let mut lower: Vec<Src> = Vec::new();
    let mut upper: Vec<Src> = Vec::new();
    // Which output points of the lower part lie on the level.
    let mut on: Vec<bool> = Vec::new();
    for k in 0..n {
        let (a, b) = (face[k], face[(k + 1) % n]);
        let (ta, tb) = (time(a), time(b));
        let a_on = (ta - level).abs() <= tol;
        if ta <= level + tol {
            lower.push(a);
            on.push(a_on);
        }
        if ta >= level - tol {
            upper.push(a);
        }
        let crosses =
            (ta < level - tol && tb > level + tol) || (ta > level + tol && tb < level - tol);
        if crosses {
            let (x, y) = (node(a).min(node(b)), node(a).max(node(b)));
            let c = Src::Cut(x, y);
            lower.push(c);
            on.push(true);
            upper.push(c);
        }
    }
    let mut segs = Vec::new();
    if lower.len() >= 3 && upper.len() >= 3 {
        for k in 0..lower.len() {
            let j = (k + 1) % lower.len();
            if on[k] && on[j] {
                segs.push((lower[k], lower[j]));
            }
        }
    }
    let lower = if lower.len() >= 3 { lower } else { Vec::new() };
    let upper = if upper.len() >= 3 && upper.iter().any(|&s| time(s) > level + tol) {
        upper
    } else {
        Vec::new()
    };
    (lower, segs, upper)
}

/// Joins cut segments into the cap's loops, each running the cap's way
/// round (the segments reversed: the cap lies on their right), and cancels
/// segments that come in both directions (a ridge exactly on the level).
fn link(segments: &[(Src, Src, usize)]) -> Vec<(Vec<Src>, usize)> {
    let mut set: BTreeMap<(Src, Src), usize> = BTreeMap::new();
    for &(a, b, t) in segments {
        if a == b {
            continue;
        }
        if set.remove(&(a, b)).is_none() {
            set.insert((b, a), t);
        }
    }
    let mut next: BTreeMap<Src, (Src, usize)> =
        set.iter().map(|(&(a, b), &t)| (a, (b, t))).collect();
    let mut rings = Vec::new();
    while let Some((&start, &(_, template))) = next.iter().next() {
        let mut ring = vec![start];
        let mut c = start;
        while let Some((to, _)) = next.remove(&c) {
            if to == start {
                break;
            }
            ring.push(to);
            c = to;
        }
        if ring.len() >= 3 {
            rings.push((ring, template));
        }
    }
    rings
}

/// New points, one per source (per step for Offset Copy).
#[derive(Default)]
struct Pool {
    made: BTreeMap<(u32, Src, bool), u32>,
}
impl Pool {
    fn put(&mut self, key: (u32, Src, bool), p: DVec3, vertices: &mut Vec<DVec3>) -> u32 {
        *self.made.entry(key).or_insert_with(|| {
            vertices.push(p);
            (vertices.len() - 1) as u32
        })
    }
    fn get(&mut self, s: Src, p: DVec3, vertices: &mut Vec<DVec3>) -> u32 {
        self.put((0, s, false), p, vertices)
    }
    /// A skeleton node flattened onto the cap (a node above the cut).
    fn get_flat(&mut self, s: Src, p: DVec3, vertices: &mut Vec<DVec3>) -> u32 {
        let flat = matches!(s, Src::Node(_));
        self.put((0, s, flat), p, vertices)
    }
    fn get_step(&mut self, step: u32, s: Src, p: DVec3, vertices: &mut Vec<DVec3>) -> u32 {
        self.put((step, s, true), p, vertices)
    }
}

/// Adds a polygon made from `template`, dropping repeated points; fewer
/// than three left adds nothing.
fn push_face(
    mesh: &Mesh,
    template: usize,
    mut ids: Vec<u32>,
    vertices: &[DVec3],
    out: &mut Vec<OutFace>,
) {
    ids.dedup();
    while ids.len() > 1 && ids.first() == ids.last() {
        ids.pop();
    }
    let distinct: BTreeSet<u32> = ids.iter().copied().collect();
    if distinct.len() < 3 || distinct.len() != ids.len() {
        return;
    }
    let corners = &mesh.faces[template].vertices;
    let donors: Vec<Option<(usize, usize)>> = ids
        .iter()
        .map(|id| corners.iter().position(|c| c == id).map(|c| (template, c)))
        .collect();
    let blends: Vec<Option<CornerBlend>> = ids
        .iter()
        .zip(&donors)
        .map(|(&id, donor)| {
            donor.is_none().then(|| {
                // Distance-weighted blend of the template's corners.
                let p = vertices[id as usize];
                let w: Vec<f64> = corners
                    .iter()
                    .map(|&c| 1. / (mesh.vertices[c as usize].distance(p).max(1e-12)).powi(2))
                    .collect();
                let sum: f64 = w.iter().sum();
                (0..corners.len())
                    .map(|c| ((template, c), w[c] / sum))
                    .collect()
            })
        })
        .collect();
    out.push(OutFace {
        template,
        vertices: ids,
        donors,
        blends,
    });
}

impl crate::Editor {
    /// One undo step: Straight Skeleton on the active mesh's selected
    /// polygons (all with none selected); the new polygons end up selected.
    pub(crate) fn straight_skeleton(&mut self, options: SkeletonOptions) -> Result<()> {
        if self.session.live.is_some() {
            return Err("Drop the active tool before Straight Skeleton".into());
        }
        let item = self
            .scene
            .active()
            .filter(|i| i.is_mesh())
            .ok_or("Select a mesh for Straight Skeleton")?;
        let id = item.id;
        let selected = if self.scene.selection.mode == crate::Mode::Polygon {
            self.scene.selection.faces.clone()
        } else {
            Default::default()
        };
        let outcome = skeleton_geometry(&item.mesh, &selected, &options)?;
        self.publish_polygon_edit(id, outcome.mesh, "Straight Skeleton", outcome.new_faces)
    }
}
