//! Cable Grow as a Mesh Stack op (`cable.grow`, Operandi's own id; from
//! Leonard Billeke's qkCableKit for Modo, ported with the author's consent
//! under MIT; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! Every curve and line of the mesh becomes lines that grow along it:
//! where curves touch they form a tree, a branch starts when its parent's
//! front reaches the junction, and at any Growth value the lines are an
//! exact piece of the drawn curve. The core is `cable_grow_tree`; the
//! kit's Modo glue (channels, mesh access, selection sets) is rewritten
//! here against Operandi's mesh. Weight and colour maps of the curves are
//! carried onto the new points, so `cable_radius` reaches Cable Geometry
//! below.
//!
//! Provisional: Growth is a plain value (it can't be keyed yet; the
//! maintainer chose a static op for now, 2026-11-28), and the Selection
//! input stands in for the kit's root selection set.
use crate::cable_grow_tree::{
    self as tree, DIR_FROM_ROOT, DIR_TO_ROOT, GROW_FIXED, GROW_STRETCH, Piece, ROOT_SELECTION,
    TreeSettings, WEIGHT_NAMES,
};
use crate::curves::{self, CurveKind};
use crate::mesh_stack_builtin::{check, choice, count, distance};
use crate::meshop_curve_common::{drop_faces, kind_of, points_of, push_curve};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result};
use glam::{DMat3, DVec3, DVec4};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const ID: &str = "cable.grow";
/// Samples per span when a drawn curve is measured.
const DENSE_STEPS: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct CableGrowOp {
    pub growth: f64,
    pub trail: f64,
    /// 0 From Root, 1 To Root.
    pub direction: u32,
    /// 0 Linear, 1 Smoothstep, 2 Ease In, 3 Ease Out.
    pub easing: u32,
    pub hierarchy: bool,
    /// 0 Selection, 1 Lowest Point, 2 Longest Curve.
    pub root_mode: u32,
    /// 0 X, 1 Y, 2 Z.
    pub root_axis: u32,
    pub attach_tolerance: f64,
    /// 0 Arc Length, 1 Normalized, 2 Simultaneous.
    pub timing: u32,
    pub branch_delay: f64,
    pub delay_variation: f64,
    pub seed: u32,
    /// 0 Stretch, 1 Fixed.
    pub grow_mode: u32,
    /// 0 Count, 1 Length.
    pub segment_mode: u32,
    /// Segments per curve (by count).
    pub samples: u32,
    pub segment_length: f64,
    pub weight_maps: bool,
    pub pass_maps: bool,
    pub min_tip: f64,
}
impl Default for CableGrowOp {
    fn default() -> Self {
        Self {
            growth: 1.,
            trail: 0.,
            direction: 0,
            easing: 0,
            hierarchy: true,
            root_mode: 1,
            root_axis: 1,
            attach_tolerance: 0.01,
            timing: 0,
            branch_delay: 0.,
            delay_variation: 0.,
            seed: 0,
            grow_mode: 0,
            segment_mode: 0,
            samples: 32,
            segment_length: 0.02,
            weight_maps: false,
            pass_maps: true,
            min_tip: 0.,
        }
    }
}

/// One input curve.
struct Entry {
    face: usize,
    /// Its control points.
    positions: Vec<DVec3>,
    vertices: Vec<u32>,
}

impl CableGrowOp {
    /// Sampling density: finer than the output so small Growth values sit
    /// on the curve, capped for the contact search.
    fn sample_count(&self) -> usize {
        if self.segment_mode == 1 {
            128
        } else {
            (self.samples as usize * 2).clamp(48, 256)
        }
    }

    fn tree_settings(&self) -> TreeSettings {
        TreeSettings {
            tolerance: self.attach_tolerance.max(1e-6),
            root_mode: self.root_mode.min(2),
            root_axis: self.root_axis.min(2) as usize,
            timing: self.timing.min(2),
            delay: self.branch_delay,
            hierarchy: self.hierarchy,
            variation: self.delay_variation,
            seed: i64::from(self.seed),
        }
    }

    fn check_values(&self) -> Result<()> {
        crate::mesh_stack_builtin::finite(
            &[
                self.growth,
                self.trail,
                self.attach_tolerance,
                self.branch_delay,
                self.delay_variation,
                self.segment_length,
                self.min_tip,
            ],
            "Cable Grow",
        )
    }
}

/// Rigid motion (R, b): p' = R p + b.
type Motion = (DMat3, DVec3);

impl TypedOp for CableGrowOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        self.check_values()?;
        let input = ctx.input;
        let marked: BTreeSet<u32> = if self.root_mode == ROOT_SELECTION {
            ctx.selection
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default()
        } else {
            BTreeSet::new()
        };

        // The curves and their samples, evenly spaced by arc length.
        let count = self.sample_count();
        let mut entries = Vec::new();
        let mut curves = Vec::new();
        for f in 0..input.faces.len() {
            if !input.is_polyline(f) || input.faces[f].vertices.len() < 2 {
                continue;
            }
            let (kind, closed) = kind_of(input, f);
            let mut positions = points_of(input, f);
            let mut vertices = input.faces[f].vertices.clone();
            if closed && kind == CurveKind::Line {
                positions.push(positions[0]);
                vertices.push(vertices[0]);
            }
            let (samples, length) = if kind == CurveKind::Line {
                let (s, l, _) = tree::polyline_samples(&positions, count);
                (s, l)
            } else {
                let mut dense = curves::sample(&positions, kind, closed, DENSE_STEPS);
                if closed && let Some(&first) = dense.first() {
                    dense.push(first);
                }
                let (s, l, _) = tree::polyline_samples(&dense, count);
                (s, l)
            };
            let index = curves.len();
            let closed = tree::is_closed_by_geometry(&samples, length);
            let mut piece =
                Piece::new(index, samples, length, closed, marked.contains(&(f as u32)));
            piece.entry = index;
            curves.push(piece);
            entries.push(Entry {
                face: f,
                positions,
                vertices,
            });
        }
        if curves.is_empty() {
            return Ok(input.clone());
        }
        let (pieces, total, _) = tree::prepare(&curves, &self.tree_settings());
        let wctx = tree::weight_context(&pieces);

        // Ease once, for all pieces: per piece it would break the coupling
        // between a branch and its parent.
        let direction = if self.direction == 1 {
            DIR_TO_ROOT
        } else {
            DIR_FROM_ROOT
        };
        let head = tree::ease(self.growth.clamp(0., 1.), self.easing);
        let trail = self.trail.clamp(0., 1.);
        let tail = (trail > 0.).then_some(head - trail);
        let seg_len = if self.segment_mode == 1 {
            self.segment_length.max(0.)
        } else {
            0.
        };
        let mode = if self.grow_mode == 1 {
            GROW_FIXED
        } else {
            GROW_STRETCH
        };
        let segments = self.samples.clamp(2, 512) as usize;

        // Visible share per piece, with the Min Tip floor.
        let locals: Vec<f64> = pieces
            .iter()
            .map(|p| {
                let mut l = tree::progress(p, head, total, direction);
                if self.min_tip > 0. && p.length > 1e-12 {
                    l = l.max((self.min_tip / p.length).min(1.));
                }
                l
            })
            .collect();
        // Until the parent's front reaches the junction, a Min Tip stub
        // rides on the parent's growing tip as a rigid body (composed over
        // the tree); identity once the front arrives.
        let mut motions: Vec<Option<Motion>> = vec![None; pieces.len()];
        fn motion(
            i: usize,
            pieces: &[Piece],
            locals: &[f64],
            direction: u32,
            memo: &mut [Option<Motion>],
        ) -> Motion {
            if let Some(m) = memo[i] {
                return m;
            }
            let mut out = (DMat3::IDENTITY, DVec3::ZERO);
            if let Some(pi) = pieces[i].parent
                && pieces[pi].length > 1e-12
            {
                let (a_p, b_p) = motion(pi, pieces, locals, direction, memo);
                let from_start = tree::grows_from_start(&pieces[pi], direction);
                let front = if from_start {
                    locals[pi]
                } else {
                    1. - locals[pi]
                };
                let jf = pieces[i].parent_frac;
                let reached = if from_start { front >= jf } else { front <= jf };
                out = if reached {
                    (a_p, b_p)
                } else {
                    let (rot, goal, now) = tree::ride_transform(&pieces[pi], jf, front);
                    let b_l = now - rot * goal;
                    (a_p * rot, a_p * b_l + b_p)
                };
            }
            memo[i] = Some(out);
            out
        }

        // Maps on the curves' points, read for the pass-through.
        let pass = self.pass_maps;
        let weights_in: Vec<(&String, &BTreeMap<u32, f64>)> = if pass {
            input
                .attributes
                .point_weights
                .iter()
                .filter(|(n, _)| !n.starts_with("CG_"))
                .collect()
        } else {
            Vec::new()
        };
        let colors_in: Vec<(&String, &BTreeMap<u32, DVec4>)> = if pass {
            input.attributes.point_colors.iter().collect()
        } else {
            Vec::new()
        };
        let chord: Vec<Vec<f64>> = entries
            .iter()
            .map(|e| tree::chord_fractions(&e.positions))
            .collect();

        // New lines on a copy of the input (tags from their curve), then
        // the curves go.
        let mut work = input.clone();
        let mut new_weights: BTreeMap<String, Vec<Vec<f64>>> = BTreeMap::new();
        let mut new_colors: BTreeMap<String, Vec<Vec<DVec4>>> = BTreeMap::new();
        let mut cg_rows: Vec<Vec<[f64; 5]>> = Vec::new();
        let mut groups: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        for (k, p) in pieces.iter().enumerate() {
            let local = locals[k];
            let tail_local = tail.map_or(0., |t| tree::progress(p, t, total, direction));
            let fr =
                tree::polyline_fractions(p, local, direction, segments, mode, tail_local, seg_len);
            let (m, b) = motion(k, &pieces, &locals, direction, &mut motions);
            let pts: Vec<DVec3> = fr.iter().map(|&f| m * p.pos_at(f) + b).collect();
            let e = &entries[p.entry];
            push_curve(&mut work, &pts, CurveKind::Line, false, Some(e.face));
            let n = k as u32;
            if p.is_root() {
                groups.entry("root").or_default().push(n);
            }
            if wctx.terminal[p.index] {
                groups.entry("terminal").or_default().push(n);
            }
            let state = if local <= 0. || tail_local >= 1. {
                "waiting"
            } else if local >= 1. {
                "done"
            } else {
                "growing"
            };
            groups.entry(state).or_default().push(n);
            if self.weight_maps {
                cg_rows.push(tree::polyline_weights(
                    p, &fr, direction, &wctx, head, total,
                ));
            }
            let span = p.span_hi - p.span_lo;
            let u: Vec<f64> = fr.iter().map(|f| p.span_lo + f * span).collect();
            for (name, map) in &weights_in {
                let vals: Vec<Option<[f64; 1]>> = e
                    .vertices
                    .iter()
                    .map(|v| map.get(v).map(|&x| [x]))
                    .collect();
                let rows = tree::interp_fraction_values(&chord[p.entry], &vals, &u);
                let list = new_weights
                    .entry((*name).clone())
                    .or_insert_with(|| vec![Vec::new(); pieces.len()]);
                list[k] = rows
                    .map(|r| r.iter().map(|x| x[0]).collect())
                    .unwrap_or_default();
            }
            for (name, map) in &colors_in {
                let vals: Vec<Option<[f64; 4]>> = e
                    .vertices
                    .iter()
                    .map(|v| map.get(v).map(|c| c.to_array()))
                    .collect();
                let rows = tree::interp_fraction_values(&chord[p.entry], &vals, &u);
                let list = new_colors
                    .entry((*name).clone())
                    .or_insert_with(|| vec![Vec::new(); pieces.len()]);
                list[k] = rows
                    .map(|r| r.iter().map(|c| DVec4::from_array(*c)).collect())
                    .unwrap_or_default();
            }
        }
        let gone: BTreeSet<usize> = entries.iter().map(|e| e.face).collect();
        let mut out = drop_faces(&work, &gone)?;
        let first = out.faces.len() - pieces.len();
        let ids: Vec<Vec<u32>> = (0..pieces.len())
            .map(|k| out.faces[first + k].vertices.clone())
            .collect();
        let at = &mut out.attributes;
        for (name, per) in new_weights {
            let map = at.point_weights.entry(name).or_default();
            for (k, vals) in per.iter().enumerate() {
                map.extend(ids[k].iter().copied().zip(vals.iter().copied()));
            }
        }
        for (name, per) in new_colors {
            let map = at.point_colors.entry(name).or_default();
            for (k, vals) in per.iter().enumerate() {
                map.extend(ids[k].iter().copied().zip(vals.iter().copied()));
            }
        }
        for (w, name) in WEIGHT_NAMES.iter().enumerate() {
            if cg_rows.is_empty() {
                break;
            }
            let map = at.point_weights.entry((*name).to_owned()).or_default();
            for (k, rows) in cg_rows.iter().enumerate() {
                map.extend(ids[k].iter().copied().zip(rows.iter().map(|r| r[w])));
            }
        }
        let first = first as u32;
        for (group, faces) in &groups {
            ctx.tag(&mut out, group, faces.iter().map(|f| first + f));
        }
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(
        Typed::<CableGrowOp>::new(
            ID,
            "Cable Grow",
            "Curves",
            true,
            vec![
                Field::new("growth", "Growth", FieldKind::Percent),
                Field::new("trail", "Trail", FieldKind::Percent),
                choice("direction", "Direction", &["From Root", "To Root"]),
                choice(
                    "easing",
                    "Easing",
                    &["Linear", "Smoothstep", "Ease In", "Ease Out"],
                ),
                check("hierarchy", "Hierarchy"),
                choice(
                    "rootMode",
                    "Root Mode",
                    &["Selection", "Lowest Point", "Longest Curve"],
                ),
                choice("rootAxis", "Root Axis", &["X", "Y", "Z"]),
                distance("attachTolerance", "Attach Tolerance"),
                choice(
                    "timing",
                    "Timing",
                    &["Arc Length", "Normalized", "Simultaneous"],
                ),
                Field::new("branchDelay", "Branch Delay", FieldKind::Percent),
                Field::new("delayVariation", "Delay Variation", FieldKind::Percent),
                count("seed", "Seed", 0, 100_000),
                choice("growMode", "Grow Mode", &["Stretch", "Fixed"]),
                choice("segmentMode", "Segments By", &["Count", "Length"]),
                count("samples", "Segments", 2, 512),
                distance("segmentLength", "Segment Length"),
                check("weightMaps", "Weight Maps"),
                check("passMaps", "Pass Maps"),
                distance("minTip", "Min Tip"),
            ],
        )
        .with_groups(&[
            ("root", "Root"),
            ("terminal", "Terminal"),
            ("waiting", "Waiting"),
            ("growing", "Growing"),
            ("done", "Done"),
        ]),
    )]
}
