// After Yoshiaki Tazaki's triangulate kit ("CDT Triangulation",
// https://github.com/tazee/triangulate, 255417c, GPL-3.0): its `poly.cdt`
// command with the Type, Quad Rule, Maximum Edge Size (By Ratio / By
// Length), Scale, Size and Minimum Angle options and their defaults; quads
// split by the Quad Rule in Constrained mode only; the edge size By Ratio
// taken from the square root of each polygon's area. The kit calls CGAL;
// none of its code (nor its Modo SDK or CGAL calls) is used here. The
// Delaunay triangulation and its refinement are spade's (MIT OR
// Apache-2.0, already in the tree); the convex partition is
// `convex_partition.rs`.
//! Triangulate (`poly.cdt`, beyond Modo): split the selected polygons
//! (every polygon with none selected) by one of three methods.
//!
//! * **Constrained Delaunay**: triangles over the polygon's own corners,
//!   as close to Delaunay (no thin slivers where avoidable) as the outline
//!   allows. Convex quads follow the Quad Rule instead.
//! * **Conforming Delaunay**: new points inside the polygon and on its
//!   edges until no triangle has an angle under Minimum Angle or an edge
//!   much longer than the Maximum Edge Size (Ruppert/Chew refinement).
//!   A point put on an edge is put into the polygon on the other side as
//!   well, so no T-junction is left.
//! * **Convex Partitioning**: as few convex polygons as possible over the
//!   polygon's own corners; convex polygons stay as they are.
//!
//! Each polygon is worked in its best-fit plane (as Triple). A polygon
//! whose outline crosses or touches itself is left as it was and named on
//! the status line. No diagonal ever repeats an edge the mesh already has
//! (that would make a three-polygon edge): Constrained falls back to ear
//! clipping, Convex Partitioning avoids it, Conforming leaves the polygon.
//! New polygons keep their source's material, part, smoothing and sets.
//! New points sit on the source polygon (on its edge, or on its
//! triangulated surface inside) and take UVs, point weights, morphs,
//! colours and point maps blended from the corners around them.
use crate::edges::edge_commands::{CornerBlend, OutFace, finish, rebuild_with_face_uv};
use crate::polygons::convex_partition::{convex_partition, is_convex};
use crate::polygons::polygon_triple::{
    TRIPLE_AREA_TOLERANCE, TRIPLE_LENGTH_TOLERANCE, chart_projected, require_simple,
    triangulate_polygon,
};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};
use spade::{
    AngleLimit, ConstrainedDelaunayTriangulation, Point2, RefinementParameters, Triangulation,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The kit's default Minimum Angle (CGAL's default bound, B = 0.125).
pub const DEFAULT_MIN_ANGLE_DEGREES: f64 = 20.7;
/// The kit's limits on Minimum Angle; above 30° refinement may not end.
pub const MIN_ANGLE_RANGE: (f64, f64) = (1., 30.);
/// The most new points one run may add; a smaller edge size is refused
/// up front instead of freezing the app.
pub const MAX_NEW_POINTS: usize = 200_000;
/// Area of an equilateral triangle with unit edge: the area bound that
/// stands in for the kit's edge-length bound.
const EQUILATERAL_AREA: f64 = 0.433_012_701_892_219_3;
/// How close (relative to the polygon's size) a refinement point must lie
/// to an edge to count as put on it.
const ON_EDGE_TOLERANCE: f64 = 1e-7;
/// Ignore coincident refinement splits within this fraction of one edge.
const CUT_FRACTION_TOLERANCE: f64 = 1e-9;
/// Below this barycentric contribution a point lies on the opposite edge.
const MIN_BLEND_WEIGHT: f64 = 1e-12;
/// Spade's default allowance per corner, plus room for small polygons.
const REFINEMENT_PER_CORNER: usize = 10;
const REFINEMENT_HEADROOM: usize = 100;
/// Allow four times the equilateral area estimate for irregular triangles.
const REFINEMENT_AREA_FACTOR: f64 = 4.;

/// Which triangulation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TriangulateType {
    #[default]
    Constrained,
    Conforming,
    ConvexPartition,
}

impl TriangulateType {
    pub const ALL: [Self; 3] = [Self::Constrained, Self::Conforming, Self::ConvexPartition];
    pub fn label(self) -> &'static str {
        match self {
            Self::Constrained => "Constrained Delaunay",
            Self::Conforming => "Conforming Delaunay",
            Self::ConvexPartition => "Convex Partitioning",
        }
    }
    /// The kit's argument values.
    pub fn script_name(self) -> &'static str {
        match self {
            Self::Constrained => "constraint",
            Self::Conforming => "conforming",
            Self::ConvexPartition => "convexPartitioning",
        }
    }
}

/// How a convex quad is split (Constrained only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum QuadRule {
    #[default]
    Split13,
    Split24,
    Shortest,
    Longest,
}

impl QuadRule {
    pub const ALL: [Self; 4] = [Self::Split13, Self::Split24, Self::Shortest, Self::Longest];
    pub fn label(self) -> &'static str {
        match self {
            Self::Split13 => "Split 1 to 3",
            Self::Split24 => "Split 2 to 4",
            Self::Shortest => "Shortest Diagonal",
            Self::Longest => "Longest Diagonal",
        }
    }
    pub fn script_name(self) -> &'static str {
        match self {
            Self::Split13 => "split1to3",
            Self::Split24 => "split2to4",
            Self::Shortest => "shortest",
            Self::Longest => "longest",
        }
    }
}

/// How the Conforming edge size is given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EdgeSizeMode {
    /// Scale × the square root of each polygon's area.
    #[default]
    Ratio,
    /// Size, in the item's own units.
    Length,
}

impl EdgeSizeMode {
    pub const ALL: [Self; 2] = [Self::Ratio, Self::Length];
    pub fn label(self) -> &'static str {
        match self {
            Self::Ratio => "By Ratio",
            Self::Length => "By Length",
        }
    }
    pub fn script_name(self) -> &'static str {
        match self {
            Self::Ratio => "ratio",
            Self::Length => "length",
        }
    }
}

/// Triangulate's options (the kit's arguments).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TriangulateOptions {
    pub kind: TriangulateType,
    pub quad: QuadRule,
    pub edge: EdgeSizeMode,
    /// By Ratio: the edge size as a share (0..1) of √(polygon area); 0
    /// sets no size limit.
    pub scale: f64,
    /// By Length: the edge size; 0 sets no size limit.
    pub size: f64,
    /// Conforming: the smallest angle a new triangle may have, in degrees.
    pub min_angle: f64,
}

impl Default for TriangulateOptions {
    fn default() -> Self {
        Self {
            kind: TriangulateType::Constrained,
            quad: QuadRule::Split13,
            edge: EdgeSizeMode::Ratio,
            scale: 0.5,
            size: 0.5,
            min_angle: DEFAULT_MIN_ANGLE_DEGREES,
        }
    }
}

impl TriangulateOptions {
    pub fn validate(&self) -> Result<()> {
        if !self.scale.is_finite() || !(0. ..=1.).contains(&self.scale) {
            return Err("Scale must be 0% to 100%".into());
        }
        if !self.size.is_finite() || self.size < 0. {
            return Err("Size must be 0 or more".into());
        }
        let (lo, hi) = MIN_ANGLE_RANGE;
        if !self.min_angle.is_finite() || !(lo..=hi).contains(&self.min_angle) {
            return Err(format!("Minimum Angle must be {lo}° to {hi}°"));
        }
        Ok(())
    }

    /// The edge size for a polygon of `area` (0: no limit).
    fn edge_size(&self, area: f64) -> f64 {
        match self.edge {
            EdgeSizeMode::Ratio => self.scale * area.max(0.).sqrt(),
            EdgeSizeMode::Length => self.size,
        }
    }
}

/// The result of one run.
#[derive(Clone, Debug, PartialEq)]
pub struct TriangulateOutcome {
    pub mesh: Mesh,
    /// The polygons that replaced the split ones.
    pub new_faces: Vec<u32>,
    /// How many polygons were split.
    pub changed: usize,
    /// Polygons left as they were, with why.
    pub skipped: Vec<(u32, String)>,
    /// Polygons where refinement stopped before every angle was met.
    pub incomplete: usize,
}

/// One corner of an output polygon: a corner of the source polygon, or a
/// new point (index into the run's new points).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Corner {
    Old(usize),
    New(usize),
}

/// A new point inside a polygon: where, and its blend of the polygon's
/// corners.
struct NewPoint {
    at: DVec3,
    face: usize,
    blend: Vec<(usize, f64)>,
}

/// One polygon's flat outline.
struct Flat {
    q: Vec<DVec2>,
    eps: f64,
    min_area2: f64,
    area: f64,
    extent: f64,
}

fn flat(mesh: &Mesh, f: usize) -> Result<Flat> {
    let points: Vec<DVec3> = mesh.faces[f]
        .vertices
        .iter()
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let chart = chart_projected(&points, false)?;
    let eps = TRIPLE_LENGTH_TOLERANCE * chart.extent;
    require_simple(&chart.points, eps)?;
    Ok(Flat {
        min_area2: 2. * TRIPLE_AREA_TOLERANCE * chart.extent * chart.extent,
        area: chart.area2 / 2.,
        extent: chart.extent,
        q: chart.points,
        eps,
    })
}

/// How spade should refine (Conforming).
#[derive(Clone, Copy)]
struct Refine {
    angle: f64,
    max_area: Option<f64>,
    min_area: f64,
    keep_boundary: bool,
    max_new: usize,
}

/// A triangulation of a flat polygon: its points (the corners first, then
/// refinement points) and counter-clockwise triangles over them.
struct Tri {
    points: Vec<DVec2>,
    triangles: Vec<[usize; 3]>,
    complete: bool,
}

/// spade's constrained Delaunay triangulation of the simple
/// counter-clockwise loop `q`, refined when asked; only the triangles
/// inside the loop.
fn delaunay(q: &[DVec2], refine: Option<Refine>) -> Result<Tri> {
    let n = q.len();
    let mut cdt = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    let mut index_of: HashMap<usize, usize> = HashMap::new();
    let mut handles = Vec::with_capacity(n);
    for (i, p) in q.iter().enumerate() {
        let h = cdt
            .insert(Point2::new(p.x, p.y))
            .map_err(|_| "a corner is not a finite number")?;
        if index_of.insert(h.index(), i).is_some() {
            return Err("two corners lie at one place".into());
        }
        handles.push(h);
    }
    for i in 0..n {
        let (a, b) = (handles[i], handles[(i + 1) % n]);
        if !cdt.can_add_constraint(a, b) {
            return Err("the outline touches itself".into());
        }
        cdt.add_constraint(a, b);
    }
    if cdt.num_constraints() != n {
        return Err("a corner lies on another edge".into());
    }
    let mut complete = true;
    let mut outline_kept = true;
    if let Some(r) = refine {
        let mut params = RefinementParameters::<f64>::new()
            .exclude_outer_faces(true)
            .with_angle_limit(AngleLimit::from_deg(r.angle))
            .with_min_required_area(r.min_area)
            .with_max_additional_vertices(r.max_new);
        if let Some(max) = r.max_area {
            params = params.with_max_allowed_area(max);
        }
        if r.keep_boundary {
            params = params.keep_constraint_edges();
        }
        complete = cdt.refine(params).refinement_complete;
        outline_kept = r.keep_boundary;
        if r.keep_boundary {
            if cdt.num_constraints() != n {
                return Err("refinement split an edge it should have kept".into());
            }
            drop_points_on_outline(&mut cdt, q, &index_of);
        }
    }
    // Inside and outside by the constraint edges, as spade sees them (a
    // centre test can't tell the side of a flat triangle on the outline).
    let outer: std::collections::HashSet<_> = cdt
        .refine(
            RefinementParameters::<f64>::new()
                .exclude_outer_faces(true)
                .keep_constraint_edges()
                .with_angle_limit(AngleLimit::from_deg(0.))
                .with_max_additional_vertices(0),
        )
        .excluded_faces
        .into_iter()
        .collect();
    let mut points = q.to_vec();
    let mut point_of = |h: usize, at: DVec2, points: &mut Vec<DVec2>| -> usize {
        *index_of.entry(h).or_insert_with(|| {
            points.push(at);
            points.len() - 1
        })
    };
    let mut triangles = Vec::new();
    for face in cdt.inner_faces() {
        if outer.contains(&face.fix()) {
            continue;
        }
        let mut t = [0usize; 3];
        for (k, v) in face.vertices().iter().enumerate() {
            let p = v.position();
            t[k] = point_of(v.fix().index(), DVec2::new(p.x, p.y), &mut points);
        }
        triangles.push(t);
    }
    if triangles.is_empty() {
        return Err("no triangles inside the outline".into());
    }
    if outline_kept {
        fix_straight_runs(&points, q, &mut triangles)?;
    }
    Ok(Tri {
        points,
        triangles,
        complete,
    })
}

/// A refinement point closer than this (relative to the polygon's size)
/// to the outline would only make a flat triangle against it.
const NEAR_OUTLINE: f64 = 1e-6;

/// Removes refinement points lying on the kept outline (spade may put one
/// there when it may not split the edge).
fn drop_points_on_outline(
    cdt: &mut ConstrainedDelaunayTriangulation<Point2<f64>>,
    q: &[DVec2],
    corners: &HashMap<usize, usize>,
) {
    let lo = q.iter().copied().fold(DVec2::INFINITY, DVec2::min);
    let hi = q.iter().copied().fold(DVec2::NEG_INFINITY, DVec2::max);
    let tol = NEAR_OUTLINE * (hi - lo).length();
    let n = q.len();
    loop {
        let near = cdt.fixed_vertices().find(|h| {
            if corners.contains_key(&h.index()) {
                return false;
            }
            let p = cdt.vertex(*h).position();
            let p = DVec2::new(p.x, p.y);
            (0..n).any(|k| {
                let (a, b) = (q[k], q[(k + 1) % n]);
                let d = b - a;
                let t = ((p - a).dot(d) / d.length_squared()).clamp(0., 1.);
                (a + d * t).distance(p) <= tol
            })
        });
        match near {
            // Refinement points come after the corners, so removing one
            // (spade moves the last point into its slot) keeps the
            // corners' handles.
            Some(h) => {
                cdt.remove(h);
            }
            None => return,
        }
    }
}

/// Twice a triangle's area, below which (relative to the squared size of
/// the polygon) it counts as flat. Corners put on a straight edge are
/// collinear only up to rounding, and spade may join three of them.
const SLIVER_AREA: f64 = 1e-10;

/// Corners on a straight run of the outline (put on one edge, or already
/// in line) are collinear only up to rounding, so spade may join three of
/// them into a flat triangle. Those are dropped and the triangle across
/// the run's chord is fanned to every corner of the run instead.
fn fix_straight_runs(points: &[DVec2], q: &[DVec2], triangles: &mut Vec<[usize; 3]>) -> Result<()> {
    let n = q.len();
    let lo = q.iter().copied().fold(DVec2::INFINITY, DVec2::min);
    let hi = q.iter().copied().fold(DVec2::NEG_INFINITY, DVec2::max);
    let size2 = (hi - lo).length_squared();
    let tol = SLIVER_AREA * size2;
    let straight: Vec<bool> = (0..n)
        .map(|i| {
            let (a, b, c) = (q[(i + n - 1) % n], q[i], q[(i + 1) % n]);
            let along = (b - a).dot(c - b) > 0.;
            along && (c - a).perp_dot(b - a).abs() <= tol.sqrt() * (c - a).length()
        })
        .collect();
    let area2 =
        |t: &[usize; 3]| (points[t[1]] - points[t[0]]).perp_dot(points[t[2]] - points[t[0]]);
    if straight.iter().all(|&s| s) {
        return Err("the outline is a straight line".into());
    }
    // Each run as its corners in outline order, ends included.
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for s in 0..n {
        if straight[s] || !straight[(s + 1) % n] {
            continue;
        }
        let mut run = vec![s];
        let mut k = (s + 1) % n;
        while straight[k] {
            run.push(k);
            k = (k + 1) % n;
        }
        run.push(k);
        runs.push(run);
    }
    for run in &runs {
        let pos: HashMap<usize, usize> = run.iter().enumerate().map(|(i, &c)| (c, i)).collect();
        triangles.retain(|t| !t.iter().all(|c| pos.contains_key(c)));
        for _ in 0..run.len() {
            let missing = (0..run.len() - 1).any(|k| !has_edge(triangles, run[k], run[k + 1]));
            if !missing {
                break;
            }
            // A triangle on a chord of the run: fan it over the run.
            let chord = triangles.iter().enumerate().find_map(|(ti, t)| {
                (0..3).find_map(|m| {
                    let (a, b) = (t[m], t[(m + 1) % 3]);
                    match (pos.get(&a), pos.get(&b)) {
                        (Some(&i), Some(&j)) if j > i + 1 => Some((ti, i, j, t[(m + 2) % 3])),
                        _ => None,
                    }
                })
            });
            let Some((ti, i, j, apex)) = chord else {
                return Err("a straight run of the outline left a gap".into());
            };
            triangles.swap_remove(ti);
            for k in i..j {
                triangles.push([run[k], run[k + 1], apex]);
            }
        }
    }
    if triangles.iter().any(|t| area2(t) <= tol) {
        return Err("a flat triangle on the outline".into());
    }
    Ok(())
}

fn has_edge(triangles: &[[usize; 3]], a: usize, b: usize) -> bool {
    triangles
        .iter()
        .any(|t| (0..3).any(|m| t[m] == a && t[(m + 1) % 3] == b))
}

/// Barycentric weights of `p` in the coarse triangulation `coarse` of the
/// corners `q`: the triangle that holds it best.
fn locate(q: &[DVec2], coarse: &[[usize; 3]], p: DVec2) -> Vec<(usize, f64)> {
    let mut best: Option<(f64, [usize; 3], [f64; 3])> = None;
    for t in coarse {
        let (a, b, c) = (q[t[0]], q[t[1]], q[t[2]]);
        let d = (b - a).perp_dot(c - a);
        if d.abs() <= 0. {
            continue;
        }
        let wb = (p - a).perp_dot(c - a) / d;
        let wc = (b - a).perp_dot(p - a) / d;
        let w = [1. - wb - wc, wb, wc];
        let worst = w.iter().copied().fold(f64::INFINITY, f64::min);
        if best.as_ref().is_none_or(|b| worst > b.0) {
            best = Some((worst, *t, w));
        }
    }
    let Some((_, t, w)) = best else {
        return vec![(0, 1.)];
    };
    let w = w.map(|x| x.max(0.));
    let sum: f64 = w.iter().sum::<f64>();
    (0..3)
        .filter(|&k| w[k] > 0.)
        .map(|k| (t[k], w[k] / sum))
        .collect()
}

/// The quad rule's two triangles of a quad.
fn quad_split(rule: QuadRule, p: &[DVec3]) -> [[usize; 3]; 2] {
    let thirteen = match rule {
        QuadRule::Split13 => true,
        QuadRule::Split24 => false,
        QuadRule::Shortest => p[0].distance(p[2]) < p[1].distance(p[3]),
        QuadRule::Longest => p[0].distance(p[2]) > p[1].distance(p[3]),
    };
    if thirteen {
        [[0, 1, 2], [0, 2, 3]]
    } else {
        [[0, 1, 3], [1, 2, 3]]
    }
}

/// The run's shared state: edges in use (no diagonal may repeat one) and
/// the new points made so far.
struct Run<'a> {
    mesh: &'a Mesh,
    options: &'a TriangulateOptions,
    edges: BTreeSet<(u32, u32)>,
    interior_budget: usize,
    new_points: Vec<NewPoint>,
    incomplete: usize,
}

impl Run<'_> {
    /// Does any piece use a diagonal (between two old corners) that the
    /// mesh already has?
    fn clashes(&self, ids: &[u32], pieces: &[Vec<Corner>]) -> bool {
        let n = ids.len();
        pieces.iter().any(|p| {
            (0..p.len()).any(|k| match (p[k], p[(k + 1) % p.len()]) {
                (Corner::Old(a), Corner::Old(b)) => {
                    let boundary = b == (a + 1) % n || a == (b + 1) % n;
                    !boundary && self.edges.contains(&edge_key(ids[a], ids[b]))
                }
                _ => false,
            })
        })
    }

    fn claim(&mut self, ids: &[u32], pieces: &[Vec<Corner>]) {
        for p in pieces {
            for k in 0..p.len() {
                if let (Corner::Old(a), Corner::Old(b)) = (p[k], p[(k + 1) % p.len()]) {
                    self.edges.insert(edge_key(ids[a], ids[b]));
                }
            }
        }
    }

    /// The pieces polygon `f` splits into; `None` leaves it as it is.
    fn plan(&mut self, f: usize) -> Result<Option<Vec<Vec<Corner>>>> {
        let ids = self.mesh.faces[f].vertices.clone();
        let fl = flat(self.mesh, f)?;
        let pieces = match self.options.kind {
            TriangulateType::Constrained => self.constrained(&ids, &fl)?,
            TriangulateType::Conforming => self.conforming(f, &fl)?,
            TriangulateType::ConvexPartition => self.convex(&ids, &fl)?,
        };
        let Some(pieces) = pieces else {
            return Ok(None);
        };
        if self.clashes(&ids, &pieces) {
            return Err("a diagonal would repeat an edge the mesh already has".into());
        }
        self.claim(&ids, &pieces);
        Ok(Some(pieces))
    }

    fn old(triangles: &[[usize; 3]]) -> Vec<Vec<Corner>> {
        triangles
            .iter()
            .map(|t| t.iter().map(|&c| Corner::Old(c)).collect())
            .collect()
    }

    fn constrained(&self, ids: &[u32], fl: &Flat) -> Result<Option<Vec<Vec<Corner>>>> {
        let n = ids.len();
        if n == 3 {
            return Ok(None);
        }
        let p: Vec<DVec3> = ids
            .iter()
            .map(|&v| self.mesh.vertices[v as usize])
            .collect();
        if n == 4 && is_convex(&fl.q, &[0, 1, 2, 3], -fl.min_area2) {
            let first = quad_split(self.options.quad, &p);
            let pieces = Self::old(&first);
            if !self.clashes(ids, &pieces) {
                return Ok(Some(pieces));
            }
        }
        let tri = delaunay(&fl.q, None)?;
        let pieces = Self::old(&tri.triangles);
        if !self.clashes(ids, &pieces) {
            return Ok(Some(pieces));
        }
        // Ear clipping can step round an edge the mesh already has.
        let edges = &self.edges;
        let key = |a: usize, b: usize| edge_key(ids[a], ids[b]);
        let ears = triangulate_polygon(&p, |a, b| edges.contains(&key(a, b)))?;
        Ok(Some(Self::old(&ears)))
    }

    fn convex(&self, ids: &[u32], fl: &Flat) -> Result<Option<Vec<Vec<Corner>>>> {
        let n = ids.len();
        let all: Vec<usize> = (0..n).collect();
        if is_convex(&fl.q, &all, fl.min_area2) {
            return Ok(None);
        }
        let edges = &self.edges;
        let forbidden = |a: usize, b: usize| edges.contains(&edge_key(ids[a], ids[b]));
        let p: Vec<DVec3> = ids
            .iter()
            .map(|&v| self.mesh.vertices[v as usize])
            .collect();
        let triangles = triangulate_polygon(&p, forbidden)?;
        let pieces = convex_partition(&fl.q, &triangles, fl.eps, fl.min_area2, &forbidden);
        Ok(Some(
            pieces
                .into_iter()
                .map(|p| p.into_iter().map(Corner::Old).collect())
                .collect(),
        ))
    }

    /// Conforming, on a polygon whose edges were already split where
    /// refinement wants them ([`edge_cuts`]): refine inside only.
    fn conforming(&mut self, f: usize, fl: &Flat) -> Result<Option<Vec<Vec<Corner>>>> {
        let mut refine = refine_for(self.options, fl, true);
        let remaining = self.interior_budget - self.new_points.len();
        refine.max_new = refine.max_new.min(remaining);
        let tri = delaunay(&fl.q, Some(refine))?;
        if !tri.complete {
            self.incomplete += 1;
        }
        let n = fl.q.len();
        if tri.points.len() == n && n == 3 {
            return Ok(None);
        }
        let first = self.new_points.len();
        let pieces: Vec<Vec<Corner>> = tri
            .triangles
            .iter()
            .map(|t| {
                t.iter()
                    .map(|&c| {
                        if c < n {
                            Corner::Old(c)
                        } else {
                            Corner::New(first + c - n)
                        }
                    })
                    .collect()
            })
            .collect();
        let ids = &self.mesh.faces[f].vertices;
        // Checked before any point is made, so a refused polygon leaves no
        // stray points.
        if self.clashes(ids, &pieces) {
            return Err("a diagonal would repeat an edge the mesh already has".into());
        }
        let coarse = delaunay(&fl.q, None)?.triangles;
        let corner3 = |c: usize| self.mesh.vertices[ids[c] as usize];
        for &p in &tri.points[n..] {
            let blend = locate(&fl.q, &coarse, p);
            let at = blend.iter().map(|&(c, w)| corner3(c) * w).sum::<DVec3>();
            self.new_points.push(NewPoint { at, face: f, blend });
        }
        Ok(Some(pieces))
    }
}

/// spade's refinement settings for one polygon.
fn refine_for(o: &TriangulateOptions, fl: &Flat, keep_boundary: bool) -> Refine {
    let size = o.edge_size(fl.area);
    let max_area = (size > 0.).then_some(EQUILATERAL_AREA * size * size);
    // Spade's own default budget is 10 × the points; a size limit needs
    // about area / max_area more.
    let wanted = max_area.map_or(0., |m| REFINEMENT_AREA_FACTOR * fl.area / m) as usize;
    Refine {
        angle: o.min_angle,
        max_area,
        min_area: SLIVER_AREA * fl.extent * fl.extent,
        keep_boundary,
        max_new: (REFINEMENT_PER_CORNER * fl.q.len() + REFINEMENT_HEADROOM)
            .saturating_add(wanted)
            .min(MAX_NEW_POINTS),
    }
}

type EdgeCuts = BTreeMap<(u32, u32), Vec<f64>>;

fn check_point_budget(estimate: f64, limit: usize) -> Result<()> {
    if estimate > limit as f64 {
        return Err(format!(
            "Maximum Edge Size is too small for these polygons (at most {limit} new points); nothing changed"
        ));
    }
    Ok(())
}

/// Conforming, first pass: where each edge of the target polygons gets
/// new points, as fractions from its lower-numbered point. Each edge is cut
/// evenly to the smaller edge size of the polygons on it, and wherever an
/// unconstrained refinement of either polygon splits it.
fn edge_cuts(
    mesh: &Mesh,
    targets: &[usize],
    o: &TriangulateOptions,
    limit: usize,
    skipped: &mut Vec<(u32, String)>,
) -> Result<EdgeCuts> {
    let mut size: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    let mut total = 0.;
    for &f in targets {
        let fl = flat(mesh, f)?;
        let s = o.edge_size(fl.area);
        if s > 0. {
            total += fl.area / (EQUILATERAL_AREA * s * s);
            check_point_budget(total, limit)?;
        }
        let ids = &mesh.faces[f].vertices;
        for k in 0..ids.len() {
            let key = edge_key(ids[k], ids[(k + 1) % ids.len()]);
            let e = size.entry(key).or_insert(f64::INFINITY);
            if s > 0. {
                *e = e.min(s);
            }
        }
    }
    let mut cuts: BTreeMap<(u32, u32), Vec<f64>> = BTreeMap::new();
    for (&(a, b), &s) in &size {
        let len = mesh.vertices[a as usize].distance(mesh.vertices[b as usize]);
        let intervals = (len / s).ceil();
        if intervals > 1. {
            total += intervals - 1.;
            check_point_budget(total, limit)?;
            let n = intervals as usize;
            cuts.insert((a, b), (1..n).map(|k| k as f64 / intervals).collect());
        }
    }
    // Refine each face against the same even cuts. Charge only distinct
    // boundary points, including splits contributed by the opposite face.
    let mut merged = cuts.clone();
    let mut count = cuts.values().map(Vec::len).sum::<usize>();
    for &f in targets {
        let additions = match refinement_splits(mesh, f, o, &cuts) {
            Ok(additions) => additions,
            Err(why) => {
                skipped.push((f as u32, why));
                continue;
            }
        };
        let mut by_edge = EdgeCuts::new();
        for (key, t) in additions {
            if (CUT_FRACTION_TOLERANCE..1. - CUT_FRACTION_TOLERANCE).contains(&t) {
                by_edge.entry(key).or_default().push(t);
            }
        }
        for (key, additions) in by_edge {
            let ts = merged.entry(key).or_default();
            count -= ts.len();
            ts.extend(additions);
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|x, y| (*x - *y).abs() <= CUT_FRACTION_TOLERANCE);
            count += ts.len();
            check_point_budget(count as f64, limit)?;
        }
    }
    Ok(merged)
}

/// The points an unconstrained refinement of polygon `f` (with its even
/// cuts in place) puts on its outline, as `(edge, fraction)`.
fn refinement_splits(
    mesh: &Mesh,
    f: usize,
    o: &TriangulateOptions,
    cuts: &BTreeMap<(u32, u32), Vec<f64>>,
) -> Result<Vec<((u32, u32), f64)>> {
    let fl = flat(mesh, f)?;
    let ids = &mesh.faces[f].vertices;
    let n = ids.len();
    // The outline with the even cuts as extra corners.
    let mut q = Vec::new();
    for k in 0..n {
        let (a, b) = (ids[k], ids[(k + 1) % n]);
        q.push(fl.q[k]);
        if let Some(ts) = cuts.get(&edge_key(a, b)) {
            let (from, to) = (fl.q[k], fl.q[(k + 1) % n]);
            let along: Vec<f64> = if a < b {
                ts.clone()
            } else {
                ts.iter().rev().map(|t| 1. - t).collect()
            };
            q.extend(along.into_iter().map(|t| from.lerp(to, t)));
        }
    }
    let tri = delaunay(&q, Some(refine_for(o, &fl, false)))?;
    let tolerance = ON_EDGE_TOLERANCE * fl.extent;
    let mut out = Vec::new();
    for &p in &tri.points[q.len()..] {
        for k in 0..n {
            let (a, b) = (fl.q[k], fl.q[(k + 1) % n]);
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared()).clamp(0., 1.);
            if (a + d * t).distance(p) <= tolerance {
                let (x, y) = (ids[k], ids[(k + 1) % n]);
                out.push((edge_key(x, y), if x < y { t } else { 1. - t }));
                break;
            }
        }
    }
    Ok(out)
}

/// Splits the edges at `cuts`; the new points take point data blended
/// from the edge's ends.
fn apply_cuts(mesh: &Mesh, cuts: &BTreeMap<(u32, u32), Vec<f64>>) -> Result<Mesh> {
    let rails: Vec<(u32, u32, f64, Option<DVec3>)> = cuts
        .iter()
        .flat_map(|(&(a, b), ts)| ts.iter().map(move |&t| (a, b, t, None)))
        .collect();
    if rails.is_empty() {
        return Ok(mesh.clone());
    }
    let (mut out, points) = crate::edges::edge_insert::cut_rails(mesh, &rails, &[])?;
    for (&(a, b, t, _), &p) in rails.iter().zip(&points) {
        blend_point_data(&mut out, p, &[(a, 1. - t), (b, t)]);
    }
    for set in out.attributes.edge_sets.values_mut() {
        let mut offset = 0;
        for (&(a, b), ts) in cuts {
            let chain = &points[offset..offset + ts.len()];
            if set.remove(&(a, b)) {
                let mut prev = a;
                for &next in chain.iter().chain([&b]) {
                    set.insert(edge_key(prev, next));
                    prev = next;
                }
            }
            offset += ts.len();
        }
    }
    Ok(out)
}

/// Point data for new point `p` from `sources` (point, weight): weights
/// and morphs (where a point without a record means 0) are summed; other
/// maps get a value only when every source has one. A vertex set takes the
/// point when every source is in it.
pub(crate) fn blend_point_data(mesh: &mut Mesh, p: u32, sources: &[(u32, f64)]) {
    let sources: Vec<(u32, f64)> = sources
        .iter()
        .copied()
        .filter(|s| s.1 > MIN_BLEND_WEIGHT)
        .collect();
    let a = &mut *mesh.attributes;
    for m in a.point_weights.values_mut() {
        if sources.iter().any(|(s, _)| m.contains_key(s)) {
            let v = sources
                .iter()
                .map(|(s, w)| m.get(s).copied().unwrap_or(0.) * w)
                .sum();
            m.insert(p, v);
        }
    }
    for m in a.relative_morphs.values_mut() {
        if sources.iter().any(|(s, _)| m.contains_key(s)) {
            let v = sources
                .iter()
                .map(|(s, w)| m.get(s).copied().unwrap_or(DVec3::ZERO) * *w)
                .sum();
            m.insert(p, v);
        }
    }
    for m in a.point_colors.values_mut() {
        if sources.iter().all(|(s, _)| m.contains_key(s)) {
            let v = sources.iter().map(|(s, w)| m[s] * *w).sum();
            m.insert(p, v);
        }
    }
    for m in a.point_uvs.values_mut() {
        if sources.iter().all(|(s, _)| m.contains_key(s)) {
            let v = sources.iter().map(|(s, w)| m[s] * *w).sum();
            m.insert(p, v);
        }
    }
    for m in a.typed_maps.values_mut() {
        if sources.iter().all(|(s, _)| m.points.contains_key(s)) {
            let dim = m.dimension as usize;
            let mut v = vec![0.; dim];
            for (s, w) in &sources {
                for (k, x) in m.points[s].iter().enumerate().take(dim) {
                    v[k] += x * w;
                }
            }
            m.points.insert(p, v);
        }
    }
    for set in a.vertex_sets.values_mut() {
        if !sources.is_empty() && sources.iter().all(|(s, _)| set.contains(s)) {
            set.insert(p);
        }
    }
}

/// Target polygons: the selected ones (all when none), surface polygons
/// with three corners or more.
fn targets(mesh: &Mesh, selected: &[u32]) -> Vec<usize> {
    let all: Vec<usize> = if selected.is_empty() {
        (0..mesh.faces.len()).collect()
    } else {
        selected.iter().map(|&f| f as usize).collect()
    };
    all.into_iter()
        .filter(|&f| {
            f < mesh.faces.len()
                && !mesh.is_polyline(f)
                && mesh.faces[f].vertices.len() >= 3
                && !mesh.attributes.degenerate_faces.contains(&(f as u32))
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Runs Triangulate on `selected` polygons of `mesh` (all when empty).
pub fn triangulate_geometry(
    mesh: &Mesh,
    selected: &[u32],
    options: &TriangulateOptions,
) -> Result<TriangulateOutcome> {
    options.validate()?;
    mesh.validate()?;
    let mut targets = targets(mesh, selected);
    if targets.is_empty() {
        return Err("Select polygons to triangulate".into());
    }
    // Polygons that can't be worked flat are left out before any edge is cut.
    let mut skipped: Vec<(u32, String)> = Vec::new();
    targets.retain(|&f| match flat(mesh, f) {
        Ok(_) => true,
        Err(why) => {
            skipped.push((f as u32, why));
            false
        }
    });
    let limit = MAX_NEW_POINTS.min(crate::MAX_MESH_ELEMENTS.saturating_sub(mesh.vertices.len()));
    loop {
        let before = skipped.len();
        let cut = if options.kind == TriangulateType::Conforming && !targets.is_empty() {
            let cuts = edge_cuts(mesh, &targets, options, limit, &mut skipped)?;
            if before == skipped.len() {
                apply_cuts(mesh, &cuts)?
            } else {
                mesh.clone()
            }
        } else {
            mesh.clone()
        };
        if before == skipped.len() {
            let interior_budget = limit - (cut.vertices.len() - mesh.vertices.len());
            let (plans, new_points, incomplete) =
                plan_faces(&cut, &targets, options, interior_budget, &mut skipped);
            if options.kind != TriangulateType::Conforming || before == skipped.len() {
                let (out, new_faces) = if plans.is_empty() {
                    (mesh.clone(), Vec::new())
                } else {
                    assemble(&cut, &plans, &new_points)?
                };
                skipped.sort();
                return Ok(TriangulateOutcome {
                    mesh: out,
                    new_faces,
                    changed: plans.len(),
                    skipped,
                    incomplete,
                });
            }
        }
        // A refused face may share an edge with a successful one. Replan
        // from the original so only the surviving faces contribute cuts.
        let failed: BTreeSet<_> = skipped[before..].iter().map(|(f, _)| *f as usize).collect();
        targets.retain(|f| !failed.contains(f));
    }
}

type FacePlans = BTreeMap<usize, Vec<Vec<Corner>>>;

fn plan_faces(
    cut: &Mesh,
    targets: &[usize],
    options: &TriangulateOptions,
    interior_budget: usize,
    skipped: &mut Vec<(u32, String)>,
) -> (FacePlans, Vec<NewPoint>, usize) {
    let mut run = Run {
        mesh: cut,
        interior_budget,
        options,
        edges: cut
            .edges()
            .into_iter()
            .map(|(a, b)| edge_key(a, b))
            .collect(),
        new_points: Vec::new(),
        incomplete: 0,
    };
    let mut plans: BTreeMap<usize, Vec<Vec<Corner>>> = BTreeMap::new();
    for &f in targets {
        match run.plan(f) {
            Ok(Some(pieces)) => {
                plans.insert(f, pieces);
            }
            Ok(None) => {}
            Err(why) => skipped.push((f as u32, why)),
        }
    }
    (plans, run.new_points, run.incomplete)
}

/// The output mesh: each split polygon's first piece takes its place, the
/// other pieces go at the end, so untouched polygons keep their numbers.
fn assemble(
    cut: &Mesh,
    plans: &BTreeMap<usize, Vec<Vec<Corner>>>,
    new_points: &[NewPoint],
) -> Result<(Mesh, Vec<u32>)> {
    let first_new = cut.vertices.len();
    let mut vertices = cut.vertices.clone();
    vertices.extend(new_points.iter().map(|p| p.at));
    let piece = |f: usize, corners: &[Corner]| -> OutFace {
        let ids = &cut.faces[f].vertices;
        let blend_of = |p: &NewPoint| -> CornerBlend {
            p.blend.iter().map(|&(c, w)| ((p.face, c), w)).collect()
        };
        OutFace {
            template: f,
            vertices: corners
                .iter()
                .map(|c| match *c {
                    Corner::Old(k) => ids[k],
                    Corner::New(i) => (first_new + i) as u32,
                })
                .collect(),
            donors: corners
                .iter()
                .map(|c| match *c {
                    Corner::Old(k) => Some((f, k)),
                    Corner::New(_) => None,
                })
                .collect(),
            blends: corners
                .iter()
                .map(|c| match *c {
                    Corner::Old(_) => None,
                    Corner::New(i) => Some(blend_of(&new_points[i])),
                })
                .collect(),
        }
    };
    let mut faces: Vec<OutFace> = Vec::with_capacity(cut.faces.len());
    let mut tail: Vec<OutFace> = Vec::new();
    let mut new_faces = Vec::new();
    let base = cut.faces.len() as u32;
    for (f, face) in cut.faces.iter().enumerate() {
        match plans.get(&f) {
            None => faces.push(OutFace::copy(cut, f, face.vertices.clone())),
            Some(pieces) => {
                new_faces.push(f as u32);
                faces.push(piece(f, &pieces[0]));
                for p in &pieces[1..] {
                    new_faces.push(base + tail.len() as u32);
                    tail.push(piece(f, p));
                }
            }
        }
    }
    faces.extend(tail);
    if faces.len() > crate::MAX_MESH_ELEMENTS || vertices.len() > crate::MAX_MESH_ELEMENTS {
        return Err("Triangulate would exceed the mesh budget; nothing changed".into());
    }
    // Blends are local to a single source face, including across UV seams.
    let legacy_uv = |face: &OutFace| {
        let row = cut.faces[face.template].uv.as_ref()?;
        face.donors
            .iter()
            .enumerate()
            .map(|(i, donor)| match donor {
                Some((_, c)) => Some(row[*c]),
                None => Some(
                    face.blends[i]
                        .as_ref()?
                        .iter()
                        .map(|&((_, c), w)| row[c] * w)
                        .sum(),
                ),
            })
            .collect()
    };
    let mut out = rebuild_with_face_uv(cut, vertices, faces, &[], "Triangulate", legacy_uv)?;
    // Each new interior point belongs to exactly one source polygon. All
    // its triangle corners share the same UV assignment on that polygon.
    for rows in out.attributes.uv_records.values_mut() {
        let mut shared = vec![None; new_points.len()];
        for (face, records) in out.faces.iter().zip(rows) {
            for (&v, record) in face.vertices.iter().zip(records) {
                if let Some(i) = (v as usize).checked_sub(first_new)
                    && let Some(id) = record
                {
                    *id = *shared[i].get_or_insert(*id);
                }
            }
        }
    }
    for (i, p) in new_points.iter().enumerate() {
        let ids = &cut.faces[p.face].vertices;
        let sources: Vec<(u32, f64)> = p.blend.iter().map(|&(c, w)| (ids[c], w)).collect();
        blend_point_data(&mut out, (first_new + i) as u32, &sources);
    }
    Ok((finish(out, "Triangulate")?, new_faces))
}

impl crate::Editor {
    /// Eligibility shared by the command and its menu state (UIC-223).
    pub fn cdt_target(&self) -> Result<(&crate::Item, &[u32])> {
        if self.session.has_active_task() {
            return Err("Drop or Cancel the active tool first".into());
        }
        let id = self.edge_insert_target("CDT Triangulation")?;
        let item = self
            .scene
            .item(id)
            .filter(|i| i.is_mesh())
            .ok_or("Select a mesh to triangulate")?;
        let selected = if self.scene.selection.mode == crate::Mode::Polygon {
            self.scene.selection.faces.as_slice()
        } else {
            &[]
        };
        Ok((item, selected))
    }

    /// One undo step: Triangulate the active mesh's selected polygons (all
    /// with none selected); the new polygons end up selected. Polygons left
    /// as they were are named in `command_note`.
    pub(crate) fn cdt_triangulate(&mut self, options: TriangulateOptions) -> Result<()> {
        let (item, selected) = self.cdt_target()?;
        let id = item.id;
        let outcome = triangulate_geometry(&item.mesh, selected, &options)?;
        self.command_note = note(&outcome);
        if outcome.changed == 0 {
            return match outcome.skipped.first() {
                Some((f, why)) => Err(format!(
                    "Triangulate left every polygon as it was (polygon {f}: {why})"
                )),
                None => Ok(()),
            };
        }
        self.publish_polygon_edit(id, outcome.mesh, "Triangulate", outcome.new_faces)
    }
}

/// What the status line should add: polygons left out, and refinement
/// that ran out of points.
pub fn note(outcome: &TriangulateOutcome) -> Option<String> {
    let mut parts = Vec::new();
    if let Some((f, why)) = outcome.skipped.first() {
        let more = outcome.skipped.len() - 1;
        parts.push(if more == 0 {
            format!("polygon {f} left as it was ({why})")
        } else {
            format!("polygon {f} and {more} more left as they were ({why})")
        });
    }
    if outcome.incomplete > 0 {
        parts.push(format!(
            "Minimum Angle not reached everywhere in {} polygon(s)",
            outcome.incomplete
        ));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdt_refinement_budget_is_shared_between_faces() {
        let m = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        let o = TriangulateOptions {
            kind: TriangulateType::Conforming,
            scale: 0.2,
            ..Default::default()
        };
        let targets = [0, 1];
        let cuts = edge_cuts(&m, &targets, &o, MAX_NEW_POINTS, &mut Vec::new()).unwrap();
        let cut = apply_cuts(&m, &cuts).unwrap();
        assert!(edge_cuts(&m, &targets, &o, 1, &mut Vec::new()).is_err());
        let mut skipped = Vec::new();
        let (plans, points, incomplete) = plan_faces(&cut, &targets, &o, 1, &mut skipped);
        assert_eq!(plans.len(), 2, "{skipped:?}");
        assert_eq!(points.len(), 1);
        assert!(incomplete > 0);
    }
}
