//! Create Polygons as a Mesh Stack op (`pmodel.createPolygons`,
//! meshops-full-pass 2026-12-16): builds new elements from points the
//! mesh already has, filling between them. It has no Selection input.
//!
//! Provisional (CPO-Q1, the spec gives only the rows): Point Mode says
//! which points: None the mesh's loose points (used by no element), in
//! point order, as one element; Line each straight line, and Curve each
//! smooth curve, as one element through its points (the line or curve
//! stays). Polygon Type says what is made: a Face, Subdivision or
//! Catmull-Clark polygon (closed, needing 3 points), or an open Curve or
//! Line (a closed source makes a closed one). A source with too few points
//! makes nothing. New elements take a source element's material and part;
//! from loose points they take the defaults. Deform Behavior, Rotation and
//! the unlabelled shape size are kept, not shown (their meaning is not in
//! the spec).
use crate::curves::CurveKind;
use crate::mesh_stack_builtin::choice;
use crate::mesh_stack_tools::hidden;
use crate::meshop_curve_common::kind_of;
use crate::meshop_types::{OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, PolygonRepresentation, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePolygonsOp {
    /// 0 Face, 1 Subdivision, 2 Catmull-Clark, 3 Curve, 4 Line.
    #[serde(rename = "polygonType")]
    pub polygon_type: u32,
    /// 0 In/Out, 1 Propagate (kept, not used).
    #[serde(rename = "deformMode")]
    pub deform_mode: u32,
    #[serde(rename = "rotate")]
    pub rotate: f64,
    #[serde(rename = "shapeSize")]
    pub shape_size: f64,
    /// 0 None, 1 Line, 2 Curve.
    #[serde(rename = "pointsOnly")]
    pub points_only: u32,
}
impl Default for CreatePolygonsOp {
    fn default() -> Self {
        Self {
            polygon_type: 0,
            deform_mode: 0,
            rotate: 0.,
            shape_size: 0.25,
            points_only: 0,
        }
    }
}

/// What Polygon Type makes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Made {
    Polygon(PolygonRepresentation),
    Curve(CurveKind),
}
impl Made {
    fn of(i: u32) -> Result<Self> {
        Ok(match i {
            0 => Self::Polygon(PolygonRepresentation::Face),
            1 => Self::Polygon(PolygonRepresentation::Subdivs),
            2 => Self::Polygon(PolygonRepresentation::CatmullClark),
            3 => Self::Curve(CurveKind::Curve {
                start_control: false,
                end_control: false,
            }),
            4 => Self::Curve(CurveKind::Line),
            _ => {
                return Err("Polygon Type must be 0 (Face), 1 (Subdivision), \
                     2 (Catmull-Clark), 3 (Curve) or 4 (Line)"
                    .into());
            }
        })
    }
    /// The fewest points an element of this kind needs.
    fn min_points(self) -> usize {
        match self {
            Self::Polygon(_) => 3,
            Self::Curve(kind) => kind.minimum_points(),
        }
    }
}

/// One run of points to fill: its points, whether its source was closed,
/// and the element whose material and part it takes.
struct Source {
    points: Vec<u32>,
    closed: bool,
    template: Option<usize>,
}

/// The point runs Point Mode picks in `mesh`.
fn sources(mesh: &Mesh, mode: u32) -> Result<Vec<Source>> {
    let want_line = match mode {
        0 => {
            let loose = mesh
                .used_points()
                .iter()
                .enumerate()
                .filter(|(_, used)| !**used)
                .map(|(v, _)| v as u32)
                .collect();
            return Ok(vec![Source {
                points: loose,
                closed: false,
                template: None,
            }]);
        }
        1 => true,
        2 => false,
        _ => return Err("Point Mode must be 0 (None), 1 (Line) or 2 (Curve)".into()),
    };
    Ok((0..mesh.faces.len())
        .filter(|&f| mesh.is_polyline(f))
        .filter_map(|f| {
            let (kind, closed) = kind_of(mesh, f);
            (kind.is_line() == want_line).then(|| Source {
                points: mesh.faces[f].vertices.clone(),
                closed,
                template: Some(f),
            })
        })
        .collect())
}

/// Adds one element of kind `made` through `src`'s points.
fn fill(out: &mut Mesh, src: &Source, made: Made) {
    crate::vertex_commands::append_face(out, src.points.clone(), src.template);
    let f = out.faces.len() - 1;
    let rep = match made {
        Made::Polygon(rep) => rep,
        Made::Curve(curve) => PolygonRepresentation::Polyline {
            closed: src.closed,
            curve,
        },
    };
    // An all-Face mesh keeps the compact empty list.
    if rep != PolygonRepresentation::Face {
        crate::curve_commands::set_representation(out, f, rep);
    }
}

impl TypedOp for CreatePolygonsOp {
    fn validate(&self) -> Result<()> {
        Made::of(self.polygon_type)?;
        if self.points_only > 2 {
            return Err("Point Mode must be 0 (None), 1 (Line) or 2 (Curve)".into());
        }
        Ok(())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let made = Made::of(self.polygon_type)?;
        let mut out = ctx.input.clone();
        for src in sources(ctx.input, self.points_only)? {
            if src.points.len() >= made.min_points() {
                fill(&mut out, &src, made);
            }
        }
        out.validate()?;
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(Typed::<CreatePolygonsOp>::new(
        "pmodel.createPolygons",
        "Create Polygons",
        "Polygon",
        false,
        vec![
            choice("pointsOnly", "Point Mode", &["None", "Line", "Curve"]),
            choice(
                "polygonType",
                "Polygon Type",
                &["Face", "Subdivision", "Catmull-Clark", "Curve", "Line"],
            ),
            hidden("deformMode"),
            hidden("rotate"),
            hidden("shapeSize"),
        ],
    ))]
}
