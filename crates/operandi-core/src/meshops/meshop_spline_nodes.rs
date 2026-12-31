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
//! Bezier Nodes (`deform.bezierNodes.item`, SPB-40..44) is the same step
//! with a Bezier curve, whose nodes hold tangents (node_tangents.rs).
//!
//! The older Spline Deformer step follows a curve drawn in a mesh instead.
use crate::mesh_stack_builtin::finite;
use crate::meshop_deformer_common::{FOLDER, deform_points, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::meshops::meshop_curve_deform_common::square_to;
use crate::meshops::meshop_recent::{self as recent, Recent};
use crate::meshops::node_tangents::{add_tangents, tangents};
use crate::{Mesh, Result, Scene};
use glam::{DMat3, DMat4, DQuat, DVec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const SPLINE_NODES_ID: &str = "deform.splineNodes.item";
pub const BEZIER_NODES_ID: &str = "deform.bezierNodes.item";

/// Whether a step of type `id` bends along node items.
pub fn is_node_step(id: &str) -> bool {
    id == SPLINE_NODES_ID || id == BEZIER_NODES_ID
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct SplineNodesOp {
    /// The node items, along the curve.
    pub nodes: Vec<u64>,
    /// 1: the mesh stretches along with the curve; 0: it keeps its length,
    /// counted from the first node (SPB-13).
    pub elastic: f64,
    /// Meters the mesh is shifted along the curve (SPB-25).
    pub slide: f64,
    /// Off: Use Twist turns about the Curve Axis itself instead of about
    /// the curve (SPB-27).
    pub align: bool,
    /// The nodes' turns about the Curve Axis roll the mesh (SPB-21).
    pub twist: bool,
    /// The nodes' sizes stretch the mesh away from the curve (SPB-22).
    pub scale: bool,
    /// Which of a node's axes lies along the curve: 0 X, 1 Y, 2 Z.
    pub axis: u32,
    pub strength: f64,
}
impl Default for SplineNodesOp {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            elastic: 1.,
            slide: 0.,
            align: true,
            twist: false,
            scale: false,
            axis: 0,
            strength: 1.,
        }
    }
}

/// The same step along a Bezier curve (SPB-41).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BezierNodesOp(pub SplineNodesOp);

/// Whether a scene holds this step (`scene-features/spline_nodes.feature`).
pub(crate) fn has_spline_nodes(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| op.kind.type_id() == SPLINE_NODES_ID)
}

/// Whether a scene holds Bezier Nodes, or the settings both kinds have
/// (`scene-features/bezier_nodes.feature`).
pub(crate) fn has_node_settings(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| is_node_step(op.kind.type_id()))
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

/// One node of a curve: its place, and its tangents (SPB-40), counted from
/// that place and only read for a Bezier curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knot {
    pub at: DVec3,
    pub tangents: Option<[DVec3; 2]>,
}

/// SPB-11: a cubic from 0 to 1 between `a` and `b`, leaving by `u` and
/// arriving by `v`.
fn hermite(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        2. * t3 - 3. * t2 + 1.,
        t3 - 2. * t2 + t,
        3. * t2 - 2. * t3,
        t3 - t2,
    ]
}

/// SPB-11: the tangent at `n` through evenly counted values.
fn through<T>(values: &[T], n: usize) -> T
where
    T: Copy + std::ops::Sub<Output = T> + std::ops::Div<f64, Output = T>,
{
    let last = values.len() - 1;
    match n {
        0 => values[1] - values[0],
        n if n == last => values[n] - values[n - 1],
        n => (values[n + 1] - values[n - 1]) / 2.,
    }
}

/// The cuts, and the direction at each.
fn cuts(nodes: &[Knot]) -> (Vec<DVec3>, Vec<DVec3>) {
    let places: Vec<DVec3> = nodes.iter().map(|k| k.at).collect();
    // SPB-41: a Bezier curve is the same cubic with three times the
    // tangents; the arriving one points back.
    let tangent = |n: usize, side: usize| match nodes[n].tangents {
        Some(t) if side == 0 => t[0] * -3.,
        Some(t) => t[1] * 3.,
        None => through(&places, n),
    };
    let (mut points, mut directions) = (vec![places[0]], vec![tangent(0, 1)]);
    for n in 0..places.len() - 1 {
        let (a, b, u, v) = (places[n], places[n + 1], tangent(n, 1), tangent(n + 1, 0));
        for k in 1..=PIECES {
            let t = k as f64 / PIECES as f64;
            let t2 = t * t;
            let [ha, hu, hb, hv] = hermite(t);
            points.push(a * ha + u * hu + b * hb + v * hv);
            directions.push(
                (a - b) * (6. * t2 - 6. * t) + u * (3. * t2 - 4. * t + 1.) + v * (3. * t2 - 2. * t),
            );
        }
    }
    (points, directions)
}

/// SPB-23: `values` at the nodes, blended at `part` (0 at the first node, 1
/// at the second), an end node's own past the ends.
fn blended(values: &[DVec3], part: f64) -> DVec3 {
    let last = values.len() - 1;
    let part = part.clamp(0., last as f64);
    let n = (part as usize).min(last - 1);
    let [a, u, b, v] = hermite(part - n as f64);
    values[n] * a + through(values, n) * u + values[n + 1] * b + through(values, n + 1) * v
}

impl NodeCurve {
    /// `None` when the nodes make no curve: fewer than two, or all in one
    /// place. `first` is the frame at the first node; its own when `None`.
    pub fn new(nodes: &[Knot], first: Option<&NodeCurve>) -> Option<Self> {
        if nodes.len() < 2 || nodes.iter().any(|k| !k.at.is_finite()) {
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
                        let across = across_from(next);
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

    /// Which node the place `s` along it is at, or between which two.
    fn part(&self, s: f64) -> f64 {
        let (k, t) = self.cut(s.clamp(0., self.length()));
        (k as f64 + t) / PIECES as f64
    }

    /// The piece `s` is on, and how far along the piece.
    fn cut(&self, s: f64) -> (usize, f64) {
        let last = self.points.len() - 1;
        let k = self.lengths.partition_point(|&l| l <= s).clamp(1, last) - 1;
        let piece = self.lengths[k + 1] - self.lengths[k];
        let t = if piece > 0. {
            (s - self.lengths[k]) / piece
        } else {
            0.
        };
        (k, t)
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
        let (k, t) = self.cut(s);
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

/// A direction square to `along` for the first frame: the world axis Use
/// Scale's first size belongs to (SPB-22: Y for a curve along X; along Y or
/// Z isn't measured, ours takes X and Y).
fn across_from(along: DVec3) -> DVec3 {
    let axis = match along.abs().max_position() {
        1 => DVec3::X,
        _ => DVec3::Y,
    };
    (axis - along * axis.dot(along))
        .try_normalize()
        .unwrap_or_else(|| square_to(along))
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

/// What a step reads of one node: setup and current place, turn (degrees)
/// and size, setup and current tangents.
const NODE_READS: usize = 24;

/// The nodes a step reads, those that are gone left out.
#[derive(Default)]
struct Nodes {
    setup: Vec<Knot>,
    now: Vec<Knot>,
    turns: Vec<DVec3>,
    sizes: Vec<DVec3>,
}

impl Nodes {
    fn from_reads(reads: &[f64], bezier: bool) -> Self {
        let mut out = Self::default();
        for r in reads.as_chunks::<NODE_READS>().0 {
            let at = |n: usize| DVec3::from_slice(&r[n * 3..n * 3 + 3]);
            if !r.iter().all(|v| v.is_finite()) {
                continue;
            }
            let knot = |place, tangents: usize| Knot {
                at: at(place),
                tangents: bezier.then(|| [at(tangents), at(tangents + 1)]),
            };
            out.setup.push(knot(0, 4));
            out.now.push(knot(1, 6));
            out.turns.push(at(2));
            out.sizes.push(at(3));
        }
        out
    }
}

fn node_reads(scene: &Scene, nodes: &[u64]) -> Vec<f64> {
    let place = |m: Result<DMat4>| m.map_or(DVec3::NAN, |m| m.w_axis.truncate());
    (nodes.iter().filter(|&&n| n != 0))
        .flat_map(|&n| {
            let setup = place(crate::skin::setup_world(scene, n));
            let now = place(scene.world_matrix(n));
            let own = scene
                .item(n)
                .map(|i| (i.transform.rotation, i.transform.scale));
            let (turn, size) = own.unwrap_or((DVec3::ZERO, DVec3::ONE));
            let [a, b] = tangents(scene, n, true);
            let [c, d] = tangents(scene, n, false);
            [setup, now, turn, size, a, b, c, d].map(|p| p.to_array())
        })
        .flatten()
        .collect()
}

/// The setup and the current curve of the step's `nodes`, in the world;
/// `None` when they make none.
pub fn curves(scene: &Scene, nodes: &[u64], bezier: bool) -> Option<[NodeCurve; 2]> {
    let nodes = Nodes::from_reads(&node_reads(scene, nodes), bezier);
    let setup = NodeCurve::new(&nodes.setup, None)?;
    let now = NodeCurve::new(&nodes.now, Some(&setup))?;
    Some([setup, now])
}

/// The step's own values.
pub fn own_values(values: &serde_json::Value) -> Result<SplineNodesOp> {
    let own = crate::meshops::meshop_deformer_influence::own_values(values);
    serde_json::from_value(own).map_err(|e| e.to_string())
}

impl SplineNodesOp {
    fn reads(&self, scene: &Scene, item: u64) -> Vec<f64> {
        let Ok(world) = scene.world_matrix(item) else {
            return Vec::new();
        };
        let mut out = world.to_cols_array().to_vec();
        out.extend(node_reads(scene, &self.nodes));
        out
    }

    /// The curve's direction as a turned or stretched offset needs it: which
    /// of a node's sizes go with the frame's two sides (SPB-22, SPB-30).
    fn sides(&self) -> [usize; 2] {
        match self.axis {
            0 => [1, 2],
            1 => [0, 2],
            _ => [1, 0],
        }
    }

    /// Whether the nodes themselves change the mesh, not only their places.
    fn turns_or_stretches(&self, nodes: &Nodes) -> bool {
        let axis = self.axis.min(2) as usize;
        let sides = self.sides();
        self.twist && nodes.turns.iter().any(|t| t[axis] != 0.)
            || self.scale
                && nodes
                    .sizes
                    .iter()
                    .any(|s| sides.iter().any(|&k| s[k] != 1.))
    }

    /// `offset` in the frame at `part` of the curve, stretched and rolled,
    /// as the way from the curve in the world.
    fn placed(&self, nodes: &Nodes, part: f64, frame: DQuat, offset: DVec3) -> DVec3 {
        let axis = self.axis.min(2) as usize;
        let mut offset = offset;
        if self.scale {
            let size = blended(&nodes.sizes, part);
            let [y, z] = self.sides();
            offset *= DVec3::new(1., size[y], size[z]);
        }
        if !self.twist {
            return frame * offset;
        }
        let roll = blended(&nodes.turns, part)[axis].to_radians();
        if self.align {
            frame * (DQuat::from_rotation_x(roll) * offset)
        } else {
            DQuat::from_axis_angle(DVec3::AXES[axis], roll) * (frame * offset)
        }
    }

    fn bend(&self, ctx: &OpContext, bezier: bool) -> Result<Mesh> {
        finite(&[self.elastic, self.slide], "Elastic and Slide")?;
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
        let nodes = Nodes::from_reads(nodes, bezier);
        // SPB-01: nodes at their setup places change nothing at all.
        let rest = nodes.setup == nodes.now && self.slide == 0.;
        if rest && nodes.setup.len() > 1 && !self.turns_or_stretches(&nodes) {
            return Ok(ctx.input.clone());
        }
        let Some(setup) = NodeCurve::new(&nodes.setup, None) else {
            return pass("It needs two or more nodes, apart in Setup mode; nothing moves");
        };
        let Some(now) = NodeCurve::new(&nodes.now, Some(&setup)) else {
            return pass("Its nodes are all in one place; nothing moves");
        };
        let points = &ctx.input.vertices;
        let key = recent::key(
            &[points, setup.points()],
            world.to_cols_array().map(f64::to_bits),
        );
        let hung = HUNG.get(key, || hang(points, world, &setup));
        // SPB-13, SPB-26: Elastic goes evenly from the old length to the new.
        let stretch = 1. + (now.length() / setup.length() - 1.) * self.elastic;
        let to = |i: usize| {
            let (s, offset) = hung[i];
            let on = s.clamp(0., setup.length());
            let place = on * stretch + self.slide;
            let (at, frame) = now.at(place);
            // SPB-15: past an end, straight on from where the end goes.
            let past = frame * DVec3::X * (s - on);
            let part = now.part(place);
            back.transform_point3(at + past + self.placed(&nodes, part, frame, offset))
        };
        let to: Vec<DVec3> = (0..points.len()).into_par_iter().map(to).collect();
        deform_points(ctx, self.strength, |i, _| to[i])
    }
}

impl TypedOp for SplineNodesOp {
    fn scene_reads(values: &serde_json::Value, scene: &Scene, item: u64) -> Vec<f64> {
        let op = serde_json::from_value::<Self>(values.clone());
        op.map_or_else(|_| Vec::new(), |op| op.reads(scene, item))
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        self.bend(ctx, false)
    }
}

impl TypedOp for BezierNodesOp {
    fn scene_reads(values: &serde_json::Value, scene: &Scene, item: u64) -> Vec<f64> {
        SplineNodesOp::scene_reads(values, scene, item)
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        self.0.bend(ctx, true)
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
        bezier: bool,
    ) -> Result<Vec<u64>> {
        use crate::render::locator_shape::{CustomShape, DrawShape, LocatorShape};
        let mut after = mesh;
        let mut ids = Vec::with_capacity(places.len());
        let name = if bezier { "Bezier Node" } else { "Spline Node" };
        for (n, &p) in places.iter().enumerate() {
            // SPB-40: a third of the way to the next node.
            let third = through(places, n) / 3.;
            let id = self.add_locator_kind(crate::locator::LocatorKind::Plain, name)?;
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
            if bezier {
                add_tangents(self, id, third)?;
            }
            crate::skin::ensure_setup_channels(self, id);
            self.place_after(after, id);
            after = id;
            ids.push(id);
        }
        Ok(ids)
    }
}

fn fields() -> Vec<Field> {
    vec![
        Field::new("nodes", "Nodes", FieldKind::Locators),
        Field::new("elastic", "Elastic", FieldKind::Percent),
        Field::new("slide", "Slide", FieldKind::Distance),
        Field::new("align", "Align To Spline", FieldKind::Check),
        Field::new("twist", "Use Twist", FieldKind::Check),
        Field::new("scale", "Use Scale", FieldKind::Check),
        Field::new(
            "axis",
            "Curve Axis",
            FieldKind::Choice(["X", "Y", "Z"].map(Into::into).to_vec()),
        ),
        strength(),
    ]
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![
        Arc::new(Typed::<SplineNodesOp>::new(
            SPLINE_NODES_ID,
            "Spline Nodes",
            FOLDER,
            true,
            fields(),
        )),
        Arc::new(Typed::<BezierNodesOp>::new(
            BEZIER_NODES_ID,
            "Bezier Nodes",
            FOLDER,
            true,
            fields(),
        )),
    ])
}
