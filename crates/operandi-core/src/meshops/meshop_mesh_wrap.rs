//! Mesh Wrap as a Mesh Stack deformer (`deform.meshWrap.item`, Operandi's
//! own id; DEFORMERS.md, DFT-15 and DFT-20..29): the points of a closed cage
//! mesh carry the mesh inside it.
//!
//! From each point six lines run along the axes to the cage. Each meets the
//! cage in one spot, and the point takes the average of how far those six
//! spots moved, each weighted by 1 / its distance (DFT-20). Both meshes are
//! read in their own coordinates, so where the two items stand doesn't
//! matter: moving the cage's points bends the mesh, moving the cage as an
//! item doesn't (DFT-25).
//!
//! The step keeps the cage's points as they were when it was made (`rest`).
//! What each point hangs on is worked out from those and kept in memory.
use crate::mesh_stack::Runtime;
use crate::meshop_deformer_common::{FOLDER, deform_points, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::meshops::meshop_recent::{self as recent, Recent};
use crate::{Mesh, Result, Scene};
use glam::DVec3;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

pub const MESH_WRAP_ID: &str = "deform.meshWrap.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MeshWrapOp {
    /// The cage mesh item (0 = none).
    pub cage: u64,
    pub strength: f64,
    /// The cage's points at Bind, in the cage's own space; empty until bound.
    pub rest: Vec<[f64; 3]>,
}
impl Default for MeshWrapOp {
    fn default() -> Self {
        Self {
            cage: 0,
            strength: 1.,
            rest: Vec::new(),
        }
    }
}

/// Whether a scene holds this step (`scene-features/mesh_wrap.feature`).
pub(crate) fn has_mesh_wrap(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| op.kind.type_id() == MESH_WRAP_ID)
}

/// The cage's triangles. A four-sided polygon is split from its 2nd to its
/// 4th stored point (DFT-23); larger ones into the triangles we draw (ours).
fn triangles(cage: &Mesh) -> Vec<[u32; 3]> {
    let mut out = Vec::new();
    for (f, face) in cage.faces.iter().enumerate() {
        if cage.is_polyline(f) {
            continue;
        }
        let v = &face.vertices;
        match v[..] {
            [a, b, c, d] => out.extend([[a, b, d], [b, c, d]]),
            _ => match cage.surface_triangles(f) {
                Ok(tris) => out.extend(tris.into_iter().map(|t| t.map(|c| v[c]))),
                Err(_) => {
                    out.extend((1..v.len().saturating_sub(1)).map(|k| [v[0], v[k], v[k + 1]]));
                }
            },
        }
    }
    out
}

/// Why a cage can't be used, if it can't: open, or with polygons facing
/// different ways (DFT-29, ours).
fn cage_problem(cage: &Mesh) -> Option<&'static str> {
    let mut sides: HashMap<(u32, u32), u32> = HashMap::default();
    let faces = cage.faces.iter().enumerate();
    for (_, face) in faces.filter(|(f, _)| !cage.is_polyline(*f)) {
        let v = &face.vertices;
        for (i, &a) in v.iter().enumerate() {
            *sides.entry((a, v[(i + 1) % v.len()])).or_default() += 1;
        }
    }
    if sides.is_empty() {
        return Some("The Cage has no polygons");
    }
    if sides.values().any(|&n| n > 1) {
        return Some("The Cage's polygons must all face the same way");
    }
    (sides.keys().any(|&(a, b)| !sides.contains_key(&(b, a))))
        .then_some("The Cage must be a closed mesh, without holes")
}

/// Where one line meets the cage: how far, and the spot as cage points with
/// their weights.
#[derive(Clone, Copy)]
struct Hit {
    distance: f64,
    points: [u32; 3],
    weights: [f64; 3],
    /// The triangle's normal along the line: above 0 leaves the cage.
    along: f64,
}

/// The cage's triangles seen along one axis, sorted into a square of cells,
/// so a line only looks at the few near it.
struct Seen {
    axis: usize,
    low: [f64; 2],
    cell: [f64; 2],
    side: usize,
    cells: Vec<Vec<u32>>,
}

/// The two other axes.
fn across(axis: usize, p: DVec3) -> [f64; 2] {
    [p[(axis + 1) % 3], p[(axis + 2) % 3]]
}

impl Seen {
    fn new(axis: usize, points: &[DVec3], tris: &[[u32; 3]]) -> Self {
        let mut low = [f64::MAX; 2];
        let mut high = [f64::MIN; 2];
        for p in points {
            for (k, v) in across(axis, *p).into_iter().enumerate() {
                low[k] = low[k].min(v);
                high[k] = high[k].max(v);
            }
        }
        let side = ((tris.len() as f64).sqrt() as usize).clamp(1, 256);
        let cell = [0, 1].map(|k| ((high[k] - low[k]) / side as f64).max(f64::MIN_POSITIVE));
        let mut seen = Self {
            axis,
            low,
            cell,
            side,
            cells: vec![Vec::new(); side * side],
        };
        for (n, t) in tris.iter().enumerate() {
            let c = t.map(|v| across(axis, points[v as usize]));
            let span = |k: usize| {
                let (a, b) = (
                    c[0][k].min(c[1][k]).min(c[2][k]),
                    c[0][k].max(c[1][k]).max(c[2][k]),
                );
                // A hair wider, so a line on a border finds both sides.
                let hair = cell[k] * 1e-6;
                seen.index(k, a - hair)..=seen.index(k, b + hair)
            };
            let (across, up) = (span(0), span(1));
            for y in up {
                for x in across.clone() {
                    seen.cells[y * side + x].push(n as u32);
                }
            }
        }
        seen
    }

    fn index(&self, k: usize, v: f64) -> usize {
        (((v - self.low[k]) / self.cell[k]).max(0.) as usize).min(self.side - 1)
    }

    /// The first place the cage is met from `p`, up and down the axis.
    fn hits(&self, p: DVec3, points: &[DVec3], tris: &[[u32; 3]]) -> [Option<Hit>; 2] {
        let [x, y] = across(self.axis, p);
        let mut best: [Option<Hit>; 2] = [None; 2];
        for &n in &self.cells[self.index(1, y) * self.side + self.index(0, x)] {
            let t = tris[n as usize];
            let corner = t.map(|v| points[v as usize]);
            let [a, b, c] = corner.map(|q| {
                let [u, v] = across(self.axis, q);
                [u - x, v - y]
            });
            let area = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
            let parts = [area(b, c), area(c, a), area(a, b)];
            let whole: f64 = parts.iter().sum();
            let size = (corner[1] - corner[0])
                .cross(corner[2] - corner[0])
                .length();
            // Seen edge on, it is no place to hang on.
            if whole.abs() <= size * 1e-9 || size == 0. {
                continue;
            }
            let weights = parts.map(|w| w / whole);
            if weights.iter().any(|&w| w < -1e-9) {
                continue;
            }
            let at: f64 = (0..3).map(|k| corner[k][self.axis] * weights[k]).sum();
            let step = at - p[self.axis];
            for (way, best) in [1., -1.].into_iter().zip(&mut best) {
                let distance = step * way;
                if distance >= 0. && best.is_none_or(|b| distance < b.distance) {
                    *best = Some(Hit {
                        distance,
                        points: t,
                        weights,
                        along: whole * way,
                    });
                }
            }
        }
        best
    }
}

/// What each mesh point hangs on: cage points and weights, `from[i]` to
/// `from[i + 1]` in `links` for point `i`; none for a point outside.
pub struct Bound {
    from: Vec<usize>,
    links: Vec<(u32, f64)>,
}

/// DFT-20, DFT-21: a point on the cage follows its own spot; one inside
/// hangs on six; one outside on none (ours, DFT-29).
fn bound(points: &[DVec3], cage: &[DVec3], tris: &[[u32; 3]]) -> Bound {
    let seen: [Seen; 3] = std::array::from_fn(|axis| Seen::new(axis, cage, tris));
    // Above 0 when the cage's polygons face outward.
    let volume: f64 = (tris.iter())
        .map(|t| {
            let [a, b, c] = t.map(|v| cage[v as usize] - cage[0]);
            a.dot(b.cross(c))
        })
        .sum();
    let (low, high) = (cage.iter()).fold((DVec3::MAX, DVec3::MIN), |(low, high), p| {
        (low.min(*p), high.max(*p))
    });
    let touching = (high - low).length() * 1e-9;
    let of = |p: DVec3| -> Vec<(u32, f64)> {
        if p.cmplt(low - touching).any() || p.cmpgt(high + touching).any() {
            return Vec::new();
        }
        let hits: Vec<Hit> = (seen.iter())
            .flat_map(|s| s.hits(p, cage, tris))
            .flatten()
            .collect();
        let nearest = hits.iter().min_by(|a, b| a.distance.total_cmp(&b.distance));
        let Some(nearest) = nearest else {
            return Vec::new();
        };
        let mut all: HashMap<u32, f64> = HashMap::default();
        let mut hang = |hit: &Hit, share: f64| {
            for (v, w) in hit.points.into_iter().zip(hit.weights) {
                *all.entry(v).or_default() += w * share;
            }
        };
        if nearest.distance <= touching {
            hang(nearest, 1.);
        } else {
            let out = hits.iter().filter(|h| h.along * volume > 0.).count();
            if 2 * out <= hits.len() {
                return Vec::new();
            }
            let total: f64 = hits.iter().map(|h| 1. / h.distance).sum();
            hits.iter().for_each(|h| hang(h, 1. / h.distance / total));
        }
        let mut all: Vec<_> = all.into_iter().filter(|(_, w)| *w != 0.).collect();
        all.sort_unstable_by_key(|(v, _)| *v);
        all
    };
    let rows: Vec<Vec<(u32, f64)>> = points.par_iter().map(|&p| of(p)).collect();
    let mut from = Vec::with_capacity(rows.len() + 1);
    let mut links = Vec::with_capacity(rows.iter().map(Vec::len).sum());
    from.push(0);
    for row in rows {
        links.extend(row);
        from.push(links.len());
    }
    Bound { from, links }
}

static BOUND: Recent<Bound> = Recent::new();

/// `cage` with its points at `rest`.
fn at_rest(cage: &Mesh, rest: &[[f64; 3]]) -> Mesh {
    let mut out = cage.clone();
    out.vertices = rest.iter().map(|&p| DVec3::from_array(p)).collect();
    out
}

impl TypedOp for MeshWrapOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        if self.cage == 0 {
            return Ok(ctx.input.clone());
        }
        let pass = |text: String| {
            ctx.note(OpNote {
                item: self.cage,
                text,
                problem: true,
            });
            Ok(ctx.input.clone())
        };
        let source = match ctx.links.iter().find(|l| l.item == self.cage) {
            Some(l) => match &l.source {
                Ok(s) => s,
                Err(why) => return pass(format!("Cage: {why}")),
            },
            None => return pass("The cage item is gone".into()),
        };
        if self.rest.is_empty() {
            return pass("Not bound yet: press Bind to fit the mesh into the Cage".into());
        }
        let cage = &source.mesh;
        if cage.vertices.len() != self.rest.len() {
            return pass("The Cage's points changed since binding: press Rebind".into());
        }
        if let Some(why) = cage_problem(cage) {
            return pass(why.into());
        }
        let rest = at_rest(cage, &self.rest);
        let moved: Vec<DVec3> = (cage.vertices.iter().zip(&rest.vertices))
            .map(|(now, was)| *now - *was)
            .collect();
        if moved.iter().all(|d| *d == DVec3::ZERO) {
            return Ok(ctx.input.clone());
        }
        let (points, tris) = (&ctx.input.vertices, triangles(&rest));
        let bound = BOUND.get(recent::key(&[points, &rest.vertices], &tris), || {
            bound(points, &rest.vertices, &tris)
        });
        deform_points(ctx, self.strength, |i, p| {
            let links = &bound.links[bound.from[i]..bound.from[i + 1]];
            let by: DVec3 = links.iter().map(|&(v, w)| moved[v as usize] * w).sum();
            p + by
        })
    }
}

/// The Rest value for a Mesh Wrap in cage item `cage`: its points as they are
/// now, its own Mesh Stack included.
pub fn rest_of(scene: &Scene, item: u64, cage: u64) -> Result<serde_json::Value> {
    let cage = scene
        .item(cage)
        .filter(|c| c.is_mesh() && c.kit.is_none() && c.id != item)
        .ok_or("The cage must be another mesh item")?;
    let shown = Runtime::default().current(scene, cage);
    let mesh: &Mesh = match &shown {
        Some(e) => &e.mesh,
        None => cage.mesh.shared(),
    };
    if let Some(why) = cage_problem(mesh) {
        return Err(why.into());
    }
    let rest: Vec<[f64; 3]> = mesh.vertices.iter().map(|p| p.to_array()).collect();
    serde_json::to_value(rest).map_err(|e| e.to_string())
}

/// Bind and Rebind: the Rest value for Mesh Wrap step `op` of `item`.
pub fn bind(scene: &Scene, item: u64, op: u64) -> Result<serde_json::Value> {
    let step = scene
        .item(item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == op))
        .filter(|o| o.kind.type_id() == MESH_WRAP_ID)
        .ok_or("Only a Mesh Wrap step binds to a cage")?;
    match step.kind.values()["cage"].as_u64() {
        None | Some(0) => Err("Pick a Cage first".into()),
        Some(cage) => rest_of(scene, item, cage),
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<MeshWrapOp>::new(
        MESH_WRAP_ID,
        "Mesh Wrap",
        FOLDER,
        true,
        vec![
            Field::new("cage", "Cage", FieldKind::Item),
            strength(),
            Field::new("rest", "Rest Cage", FieldKind::Hidden),
        ],
    ))])
}
