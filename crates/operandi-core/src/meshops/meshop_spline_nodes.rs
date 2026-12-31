//! Spline Nodes as a Mesh Stack deformer (`deform.splineNodes.item`,
//! Operandi's own id; SPLINE-BEZIER.md, SPB-01..18): a curve through a row
//! of node items bends the mesh, and dragging a node bends it further.
//!
//! Each node has a setup place and a current one, so there are two curves
//! (SPB-10). Every point hangs on the nearest spot of the setup curve and
//! goes where that spot is on the current one, turning with the curve. The
//! nodes are plain locators whose setup place is kept as a joint's is
//! (skin.rs), so Setup mode moves it (SPB-02).
//!
//! The older Spline Deformer step follows a curve drawn in a mesh instead.
use crate::mesh_stack_builtin::finite;
use crate::meshop_deformer_common::{FOLDER, deform_points, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::meshops::meshop_curve_deform_common::square_to;
use crate::meshops::meshop_recent::{self as recent, Recent};
use crate::{Mesh, Result, Scene};
use glam::{DMat3, DMat4, DQuat, DVec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const SPLINE_NODES_ID: &str = "deform.splineNodes.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct SplineNodesOp {
    /// The node items, along the curve.
    pub nodes: Vec<u64>,
    /// 1: the mesh stretches along with the curve; 0: it keeps its length,
    /// counted from the first node (SPB-13).
    pub elastic: f64,
    pub strength: f64,
}
impl Default for SplineNodesOp {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            elastic: 1.,
            strength: 1.,
        }
    }
}

/// Whether a scene holds this step (`scene-features/spline_nodes.feature`).
pub(crate) fn has_spline_nodes(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| op.kind.type_id() == SPLINE_NODES_ID)
}

/// Straight pieces between two nodes: close enough that the curve's bend
/// inside a piece doesn't show.
const PIECES: usize = 64;

/// A curve through nodes, cut into short pieces, with a frame at each cut
/// that is carried along without extra roll (SPB-11, SPB-14).
pub struct NodeCurve {
    points: Vec<DVec3>,
    /// The length up to each cut.
    lengths: Vec<f64>,
    /// Columns: along the curve, and two across it.
    frames: Vec<DQuat>,
}

/// SPB-11: the cuts, and the direction at each.
fn cuts(nodes: &[DVec3]) -> (Vec<DVec3>, Vec<DVec3>) {
    let last = nodes.len() - 1;
    let tangent = |n: usize| match n {
        0 => nodes[1] - nodes[0],
        n if n == last => nodes[n] - nodes[n - 1],
        n => (nodes[n + 1] - nodes[n - 1]) / 2.,
    };
    let (mut points, mut directions) = (vec![nodes[0]], vec![tangent(0)]);
    for n in 0..last {
        let (a, b, u, v) = (nodes[n], nodes[n + 1], tangent(n), tangent(n + 1));
        for k in 1..=PIECES {
            let t = k as f64 / PIECES as f64;
            let (t2, t3) = (t * t, t * t * t);
            points.push(
                a * (2. * t3 - 3. * t2 + 1.)
                    + u * (t3 - 2. * t2 + t)
                    + b * (3. * t2 - 2. * t3)
                    + v * (t3 - t2),
            );
            directions.push(
                (a - b) * (6. * t2 - 6. * t) + u * (3. * t2 - 4. * t + 1.) + v * (3. * t2 - 2. * t),
            );
        }
    }
    (points, directions)
}

impl NodeCurve {
    /// `None` when the nodes make no curve: fewer than two, or all in one
    /// place. `first` is the frame at the first node; its own when `None`.
    pub fn new(nodes: &[DVec3], first: Option<&NodeCurve>) -> Option<Self> {
        if nodes.len() < 2 || nodes.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let (points, directions) = cuts(nodes);
        let mut lengths = vec![0.];
        for w in points.windows(2) {
            lengths.push(lengths.last()? + w[0].distance(w[1]));
        }
        if *lengths.last()? < 1e-9 {
            return None;
        }
        // Two nodes in one place leave a cut without a direction: it keeps
        // the one before, or takes the first there is.
        let mut along = directions
            .iter()
            .copied()
            .find_map(DVec3::try_normalize)
            .unwrap_or(DVec3::X);
        let mut frames: Vec<DQuat> = Vec::with_capacity(points.len());
        for d in directions {
            let next = d.try_normalize().unwrap_or(along);
            let frame = match frames.last() {
                Some(before) => DQuat::from_rotation_arc(along, next) * *before,
                None => match first {
                    // SPB-14: the smallest turn from the setup direction.
                    Some(setup) => {
                        let was = setup.frames[0];
                        DQuat::from_rotation_arc(was * DVec3::X, next) * was
                    }
                    None => {
                        let across = square_to(next);
                        DQuat::from_mat3(&DMat3::from_cols(next, across, next.cross(across)))
                    }
                },
            };
            frames.push(frame.normalize());
            along = next;
        }
        Some(Self {
            points,
            lengths,
            frames,
        })
    }

    pub fn length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.)
    }

    /// The cuts, to draw it.
    pub fn points(&self) -> &[DVec3] {
        &self.points
    }

    /// The place and frame `s` along it; past either end straight on
    /// (SPB-15).
    fn at(&self, s: f64) -> (DVec3, DQuat) {
        let last = self.points.len() - 1;
        if s <= 0. {
            return (
                self.points[0] + self.frames[0] * DVec3::X * s,
                self.frames[0],
            );
        }
        if s >= self.length() {
            let past = s - self.length();
            let frame = self.frames[last];
            return (self.points[last] + frame * DVec3::X * past, frame);
        }
        let k = self.lengths.partition_point(|&l| l <= s).clamp(1, last) - 1;
        let piece = self.lengths[k + 1] - self.lengths[k];
        let t = if piece > 0. {
            (s - self.lengths[k]) / piece
        } else {
            0.
        };
        (
            self.points[k].lerp(self.points[k + 1], t),
            self.frames[k].slerp(self.frames[k + 1], t),
        )
    }

    /// How far along the nearest spot to `p` is, the straight parts past
    /// the ends included (SPB-12).
    fn nearest(&self, p: DVec3) -> f64 {
        let mut best = (f64::MAX, 0.);
        for (k, w) in self.points.windows(2).enumerate() {
            let d = w[1] - w[0];
            let whole = d.length_squared();
            let t = if whole > 0. {
                ((p - w[0]).dot(d) / whole).clamp(0., 1.)
            } else {
                0.
            };
            let far = (w[0] + d * t).distance_squared(p);
            if far < best.0 {
                best = (far, self.lengths[k] + whole.sqrt() * t);
            }
        }
        let last = self.points.len() - 1;
        for (end, way) in [(0, -1.), (last, 1.)] {
            let past = (p - self.points[end]).dot(self.frames[end] * DVec3::X) * way;
            if past > 0. {
                let s = if end == 0 {
                    -past
                } else {
                    self.length() + past
                };
                let far = self.at(s).0.distance_squared(p);
                if far < best.0 {
                    best = (far, s);
                }
            }
        }
        best.1
    }
}

/// Where a point hangs: how far along the setup curve, and its offset in
/// the frame there.
type Hung = (f64, DVec3);
static HUNG: Recent<Vec<Hung>> = Recent::new();

fn hang(points: &[DVec3], world: DMat4, setup: &NodeCurve) -> Vec<Hung> {
    (points.par_iter())
        .map(|&p| {
            let p = world.transform_point3(p);
            let s = setup.nearest(p);
            let (at, frame) = setup.at(s);
            (s, frame.inverse() * (p - at))
        })
        .collect()
}

/// The nodes `reads` holds: setup and current places in the world, those
/// that are gone left out.
fn places(reads: &[f64]) -> [Vec<DVec3>; 2] {
    let (mut setup, mut now) = (Vec::new(), Vec::new());
    for r in reads.as_chunks::<6>().0 {
        let (a, b) = (DVec3::from_slice(&r[..3]), DVec3::from_slice(&r[3..]));
        if a.is_finite() && b.is_finite() {
            setup.push(a);
            now.push(b);
        }
    }
    [setup, now]
}

fn node_reads(scene: &Scene, nodes: &[u64]) -> Vec<f64> {
    let place = |m: Result<DMat4>| m.map_or(DVec3::NAN, |m| m.w_axis.truncate());
    (nodes.iter().filter(|&&n| n != 0))
        .flat_map(|&n| {
            let setup = place(crate::skin::setup_world(scene, n));
            let now = place(scene.world_matrix(n));
            [setup, now].map(|p| p.to_array())
        })
        .flatten()
        .collect()
}

/// The setup and the current curve of the step's `nodes`, in the world;
/// `None` when they make none.
pub fn curves(scene: &Scene, nodes: &[u64]) -> Option<[NodeCurve; 2]> {
    let [setup, now] = places(&node_reads(scene, nodes));
    let setup = NodeCurve::new(&setup, None)?;
    let now = NodeCurve::new(&now, Some(&setup))?;
    Some([setup, now])
}

/// The step's own values.
pub fn own_values(values: &serde_json::Value) -> Result<SplineNodesOp> {
    let own = crate::meshops::meshop_deformer_influence::own_values(values);
    serde_json::from_value(own).map_err(|e| e.to_string())
}

impl TypedOp for SplineNodesOp {
    fn scene_reads(values: &serde_json::Value, scene: &Scene, item: u64) -> Vec<f64> {
        let (Ok(op), Ok(world)) = (
            serde_json::from_value::<Self>(values.clone()),
            scene.world_matrix(item),
        ) else {
            return Vec::new();
        };
        let mut out = world.to_cols_array().to_vec();
        out.extend(node_reads(scene, &op.nodes));
        out
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        finite(&[self.elastic], "Elastic")?;
        let pass = |text: &str| {
            ctx.note(OpNote {
                item: 0,
                text: text.into(),
                problem: true,
            });
            Ok(ctx.input.clone())
        };
        let Some((world, nodes)) = ctx.reads.split_at_checked(16) else {
            return pass("The mesh's place can't be read; nothing moves");
        };
        let world = DMat4::from_cols_slice(world);
        let back = world.inverse();
        if !back.is_finite() {
            return pass("The mesh item is squashed flat; nothing moves");
        }
        let [setup_places, now_places] = places(nodes);
        // SPB-01: nodes at their setup places change nothing at all.
        if setup_places == now_places && setup_places.len() > 1 {
            return Ok(ctx.input.clone());
        }
        let Some(setup) = NodeCurve::new(&setup_places, None) else {
            return pass("It needs two or more nodes, apart in Setup mode; nothing moves");
        };
        let Some(now) = NodeCurve::new(&now_places, Some(&setup)) else {
            return pass("Its nodes are all in one place; nothing moves");
        };
        let points = &ctx.input.vertices;
        let key = recent::key(
            &[points, &setup_places],
            world.to_cols_array().map(f64::to_bits),
        );
        let hung = HUNG.get(key, || hang(points, world, &setup));
        // SPB-13: Elastic goes evenly from the old length to the new.
        let stretch = 1. + (now.length() / setup.length() - 1.) * self.elastic;
        let to = |i: usize| {
            let (s, offset) = hung[i];
            let on = s.clamp(0., setup.length());
            let (at, frame) = now.at(on * stretch);
            // SPB-15: past an end, straight on from where the end goes.
            back.transform_point3(at + frame * (offset + DVec3::X * (s - on)))
        };
        let to: Vec<DVec3> = (0..points.len()).into_par_iter().map(to).collect();
        deform_points(ctx, self.strength, |i, _| to[i])
    }
}

impl Scene {
    /// New nodes at `places` in the world, listed after mesh item `mesh`,
    /// each at its setup place; drawn as rings of `radius` around `axis`.
    pub(crate) fn add_spline_nodes(
        &mut self,
        mesh: u64,
        places: &[DVec3],
        axis: usize,
        radius: f64,
    ) -> Result<Vec<u64>> {
        use crate::render::locator_shape::{CustomShape, DrawShape, LocatorShape};
        let mut after = mesh;
        let mut ids = Vec::with_capacity(places.len());
        for &p in places {
            let id = self.add_locator_kind(crate::locator::LocatorKind::Plain, "Spline Node")?;
            let item = self.item_mut(id).ok_or("Missing new node")?;
            item.transform.translation = p;
            item.common.locator_shape = Some(Box::new(LocatorShape {
                draw_shape: DrawShape::Custom,
                shape: CustomShape::Circle,
                solid: false,
                axis,
                radius,
                ..LocatorShape::default()
            }));
            crate::skin::ensure_setup_channels(self, id);
            self.place_after(after, id);
            after = id;
            ids.push(id);
        }
        Ok(ids)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(
        Typed::<SplineNodesOp>::new(
            SPLINE_NODES_ID,
            "Spline Nodes",
            FOLDER,
            true,
            vec![
                Field::new("nodes", "Nodes", FieldKind::Locators),
                Field::new("elastic", "Elastic", FieldKind::Percent),
                strength(),
            ],
        ),
    )])
}
