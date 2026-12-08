//! CDT Triangulation dialog and command arguments (UIC-92, UIC-95, UIC-224).
use crate::*;
use operandi_core::polygons::cdt_triangulate::{
    EdgeSizeMode, MIN_ANGLE_RANGE, QuadRule, TriangulateOptions, TriangulateType,
};

/// CDT Triangulation's rows: the kit's arguments, greyed out where its
/// Type doesn't use them (UIC-92).
pub(super) fn triangulate_rows() -> Vec<form::Row> {
    use form::{Row, Unit, When};
    let d = TriangulateOptions::default();
    let types: Vec<&str> = TriangulateType::ALL.iter().map(|t| t.label()).collect();
    let quads: Vec<&str> = QuadRule::ALL.iter().map(|q| q.label()).collect();
    let edges: Vec<&str> = EdgeSizeMode::ALL.iter().map(|e| e.label()).collect();
    let conforming = || When::ChoiceIn("type", vec![1]);
    vec![
        Row::choice("type", "Type", &types, 0).tip(
            "Constrained Delaunay: triangles over the polygon's own corners. Conforming Delaunay: new points until triangles approach the target angle and size. Convex Partitioning: the fewest convex polygons",
        ),
        Row::choice("quad", "Quad Rule", &quads, 0)
            .when(When::ChoiceIn("type", vec![0]))
            .tip("How a convex quad is split (Constrained Delaunay)"),
        Row::choice("edge", "Maximum Edge Size", &edges, 0)
            .when(conforming())
            .tip("By Ratio: a share of each polygon's size. By Length: one length for all"),
        Row::number("edgeScale", "Scale", Unit::Percent, d.scale * 100.)
            .range(0., 100.)
            .when(When::All(vec![conforming(), When::ChoiceIn("edge", vec![0])]))
            .tip("Edge size as a share of the square root of the polygon's area; 0 sets no limit"),
        Row::number("edgeSize", "Size", Unit::Distance, d.size)
            .range(0., f64::MAX)
            .when(When::All(vec![conforming(), When::ChoiceIn("edge", vec![1])]))
            .tip("Edge size; 0 sets no limit"),
        Row::number("angle", "Minimum Angle", Unit::Angle, d.min_angle)
            .range(MIN_ANGLE_RANGE.0, MIN_ANGLE_RANGE.1)
            .when(conforming())
            .tip("Target angle for refinement. Existing corners and shared edges can limit it."),
    ]
}

pub(super) fn triangulate_options(v: &form::Values) -> TriangulateOptions {
    TriangulateOptions {
        kind: TriangulateType::ALL
            .get(v.choice("type"))
            .copied()
            .unwrap_or_default(),
        quad: QuadRule::ALL
            .get(v.choice("quad"))
            .copied()
            .unwrap_or_default(),
        edge: EdgeSizeMode::ALL
            .get(v.choice("edge"))
            .copied()
            .unwrap_or_default(),
        scale: v.number("edgeScale") / 100.,
        size: v.number("edgeSize"),
        min_angle: v.number("angle"),
    }
}

/// Bind names and positions exactly as other commands do (UIC-162).
pub(super) fn cdt_script_values(
    rows: &[form::Row],
    rest: &str,
) -> std::result::Result<form::Values, String> {
    use operandi_core::{command_args, command_line};
    let keys = ["type", "quad", "edge", "edgeScale", "edgeSize", "angle"];
    let tokens = command_line::tokens(rest)?;
    let args = command_args::bind("poly.cdt", &tokens, &keys)?;
    let mut values = form::Values::defaults(rows);
    for (key, value) in keys.into_iter().zip(args) {
        let Some(value) = value else {
            continue;
        };
        let choice = |names: &[&str],
                      labels: &[&str]|
         -> std::result::Result<form::Value, String> {
            let i = command_args::choice(key, value, names)
                .or_else(|_| command_args::choice(key, value, labels))
                .map_err(|_| format!("CDT Triangulation: {key} is one of {}", names.join(", ")))?;
            Ok(form::Value::Choice(i))
        };
        let parsed = match key {
            "type" => choice(
                &TriangulateType::ALL.map(TriangulateType::script_name),
                &TriangulateType::ALL.map(TriangulateType::label),
            )?,
            "quad" => choice(
                &QuadRule::ALL.map(QuadRule::script_name),
                &QuadRule::ALL.map(QuadRule::label),
            )?,
            "edge" => choice(
                &EdgeSizeMode::ALL.map(EdgeSizeMode::script_name),
                &EdgeSizeMode::ALL.map(EdgeSizeMode::label),
            )?,
            _ => form::Value::Number(
                value
                    .parse()
                    .map_err(|_| format!("CDT Triangulation: {key} must be a number"))?,
            ),
        };
        values.set(key, parsed);
    }
    Ok(values)
}

pub(super) fn triangulate_line(values: &form::Values) -> String {
    let o = triangulate_options(values);
    format!(
        "poly.cdt type:{} quad:{} edge:{} edgeScale:{} edgeSize:{} angle:{}",
        o.kind.script_name(),
        o.quad.script_name(),
        o.edge.script_name(),
        values.number("edgeScale"),
        o.size,
        o.min_angle
    )
}

impl Operandi {
    pub(super) fn run_cdt(&mut self, values: &form::Values) -> bool {
        let o = triangulate_options(values);
        let mark = self.editor.history_mark();
        let ok = self.run_ok(Command::Triangulate(o));
        let note = self.editor.command_note.take();
        if ok {
            let made = if self.editor.recorded_since(mark) {
                self.editor.scene.selection.faces.len()
            } else {
                0
            };
            self.status = format!(
                "CDT Triangulation ({}): {made} polygons made",
                o.kind.label()
            );
            if let Some(note) = note {
                self.status = format!("{}; {note}", self.status);
            }
        }
        ok
    }
}
