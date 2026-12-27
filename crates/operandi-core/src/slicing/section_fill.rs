//! The filled cut face of a section cut: the lines where a surface crosses
//! one side of the box (`box_cut::section`) turned into triangles.
//!
//! The lines can cross, overlap and lie inside one another (a wall running
//! into a floor, a hollow wall). They all go into one constrained
//! triangulation, which cuts them at their crossings, and each region
//! between lines is filled when the surface winds round it. So overlapping
//! solids fill as one shape, and a shell facing inward inside another
//! leaves its hollow open.
//!
//! Lines that don't close (a mesh with a hole in it) have no inside. They
//! are left out, with the lines joined to them, and counted, so a render can
//! say which mesh wasn't filled.
use crate::Result;
use glam::DVec2;
use spade::handles::FixedVertexHandle;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::HashMap;

/// A filled cut face in a box side's 2D coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fill {
    /// Counter-clockwise triangles.
    pub triangles: Vec<[DVec2; 3]>,
    /// How many separate outlines didn't close and stayed unfilled.
    pub open: usize,
}

/// The box's side in its own coordinates, counter-clockwise.
const SIDE: [DVec2; 4] = [
    DVec2::new(-1., -1.),
    DVec2::new(1., -1.),
    DVec2::new(1., 1.),
    DVec2::new(-1., 1.),
];

/// Numbers closer to zero than this count as zero: the triangulation
/// refuses the very smallest numbers a double can hold.
const TINY: f64 = 1e-100;

/// Fills the part of the box's side that is inside `lines`.
pub fn fill(lines: &[[DVec2; 2]]) -> Result<Fill> {
    let lines: Vec<[DVec2; 2]> = lines.iter().map(|l| l.map(snap_tiny)).collect();
    let mut points = Points::default();
    let ends: Vec<[usize; 2]> = lines.iter().map(|l| l.map(|p| points.at(p))).collect();
    let (closed, open) = closed_lines(&ends, points.places.len());
    let mut out = Fill {
        open,
        ..Default::default()
    };
    if !closed.iter().any(|&c| c) {
        return Ok(out);
    }
    let kept: Vec<[DVec2; 2]> = (lines.iter().zip(&closed))
        .filter_map(|(l, &c)| c.then_some(*l))
        .collect();
    let windings = Windings::new(&kept);
    let net = triangulation(&kept)?;
    for region in regions(&net) {
        let widest = region
            .iter()
            .max_by(|a, b| doubled_area(a).total_cmp(&doubled_area(b)));
        let Some(widest) = widest else { continue };
        let middle = (widest[0] + widest[1] + widest[2]) / 3.;
        let on_side = middle.abs().max_element() < 1.;
        if on_side && windings.round(middle) != 0 {
            out.triangles.extend(region);
        }
    }
    Ok(out)
}

fn snap_tiny(p: DVec2) -> DVec2 {
    // Adding zero also turns -0 into 0, so equal points have equal bits.
    let snap = |v: f64| if v.abs() < TINY { 0. } else { v + 0. };
    DVec2::new(snap(p.x), snap(p.y))
}

fn doubled_area(t: &[DVec2; 3]) -> f64 {
    (t[1] - t[0]).perp_dot(t[2] - t[0]).abs()
}

/// The different places among the lines' ends.
#[derive(Default)]
struct Points {
    places: Vec<DVec2>,
    index: HashMap<[u64; 2], usize>,
}

impl Points {
    fn at(&mut self, p: DVec2) -> usize {
        *self
            .index
            .entry(p.to_array().map(f64::to_bits))
            .or_insert_with(|| {
                self.places.push(p);
                self.places.len() - 1
            })
    }
}

/// Which lines belong to outlines that close, and how many outlines don't.
/// Lines sharing an end are one outline; it closes when as many lines
/// arrive at each point as leave it.
fn closed_lines(ends: &[[usize; 2]], points: usize) -> (Vec<bool>, usize) {
    let mut parent: Vec<usize> = (0..points).collect();
    let mut balance = vec![0i64; points];
    for &[a, b] in ends {
        balance[a] += 1;
        balance[b] -= 1;
        let (a, b) = (root(&mut parent, a), root(&mut parent, b));
        parent[a] = b;
    }
    let mut broken = vec![false; points];
    for (p, &b) in balance.iter().enumerate() {
        if b != 0 {
            broken[root(&mut parent, p)] = true;
        }
    }
    let closed = ends
        .iter()
        .map(|&[a, _]| !broken[root(&mut parent, a)])
        .collect();
    (closed, broken.iter().filter(|&&b| b).count())
}

fn root(parent: &mut [usize], mut p: usize) -> usize {
    while parent[p] != p {
        parent[p] = parent[parent[p]];
        p = parent[p];
    }
    p
}

type Net = ConstrainedDelaunayTriangulation<Point2<f64>>;

/// A triangulation holding every line that reaches the box's side, and the
/// side's own outline, as edges.
fn triangulation(lines: &[[DVec2; 2]]) -> Result<Net> {
    let reaches =
        |[a, b]: &&[DVec2; 2]| a.min(*b).max_element() < 1. && a.max(*b).min_element() > -1.;
    let mut points = Points::default();
    let mut edges: Vec<[usize; 2]> = Vec::new();
    let outline = (0..4).map(|k| [SIDE[k], SIDE[(k + 1) % 4]]);
    for l in outline.chain(lines.iter().filter(reaches).copied()) {
        edges.push(l.map(|p| points.at(p)));
    }
    let places = points.places.iter().map(|p| Point2::new(p.x, p.y));
    // The points are all different, so they keep their order.
    let mut net = Net::bulk_load_cdt(places.collect(), Vec::new())
        .map_err(|e| format!("the cut face couldn't be filled: {e}"))?;
    for [a, b] in edges {
        let (a, b) = (
            FixedVertexHandle::from_index(a),
            FixedVertexHandle::from_index(b),
        );
        net.add_constraint_and_split(a, b, |p| p);
    }
    Ok(net)
}

/// The triangles of each region the lines enclose.
fn regions(net: &Net) -> Vec<Vec<[DVec2; 3]>> {
    let mut seen = vec![false; net.num_all_faces()];
    let mut out = Vec::new();
    for start in net.inner_faces() {
        if std::mem::replace(&mut seen[start.fix().index()], true) {
            continue;
        }
        let mut region = Vec::new();
        let mut todo = vec![start];
        while let Some(face) = todo.pop() {
            region.push(face.positions().map(|p| DVec2::new(p.x, p.y)));
            for edge in face.adjacent_edges() {
                if edge.is_constraint_edge() {
                    continue;
                }
                if let Some(next) = edge.rev().face().as_inner()
                    && !std::mem::replace(&mut seen[next.fix().index()], true)
                {
                    todo.push(next);
                }
            }
        }
        out.push(region);
    }
    out
}

/// Lines sorted into bands by height, to count how often they wind round a
/// point without going through all of them.
struct Windings<'a> {
    lines: &'a [[DVec2; 2]],
    low: f64,
    height: f64,
    bands: Vec<Vec<usize>>,
}

impl<'a> Windings<'a> {
    fn new(lines: &'a [[DVec2; 2]]) -> Self {
        let ys = || lines.iter().flatten().map(|p| p.y);
        let low = ys().fold(f64::INFINITY, f64::min);
        let high = ys().fold(f64::NEG_INFINITY, f64::max);
        let count = lines.len().max(1);
        let mut out = Self {
            lines,
            low,
            height: (high - low).max(f64::MIN_POSITIVE) / count as f64,
            bands: vec![Vec::new(); count],
        };
        for (n, [a, b]) in lines.iter().enumerate() {
            for band in out.band(a.y.min(b.y))..=out.band(a.y.max(b.y)) {
                out.bands[band].push(n);
            }
        }
        out
    }

    fn band(&self, y: f64) -> usize {
        // A cast from a float stops at the ends of the range.
        (((y - self.low) / self.height) as usize).min(self.bands.len() - 1)
    }

    /// How many times the lines wind round `p`, counted along the ray from
    /// it to the right.
    fn round(&self, p: DVec2) -> i64 {
        self.bands[self.band(p.y)]
            .iter()
            .map(|&n| {
                let [a, b] = self.lines[n];
                if (a.y > p.y) == (b.y > p.y) {
                    return 0;
                }
                let left_of_line = (b - a).perp_dot(p - a);
                match b.y > a.y {
                    true if left_of_line > 0. => 1,
                    false if left_of_line < 0. => -1,
                    _ => 0,
                }
            })
            .sum()
    }
}
