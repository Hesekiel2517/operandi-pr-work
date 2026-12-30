//! Bridge as a Mesh Stack op (`edge.bridge.item`, TYPE-IDS.md "Bridge"):
//! joins two edge runs or loops with new polygons, through the direct
//! tool's engine (`edge_bridge`), or polygon islands (`bridge_geometry`),
//! as Selection Type says (BMO-01).
//!
//! With no Selection the op bridges the mesh's border edges and deletes
//! nothing, whatever Selection Type says (BMO-19, Operandi's own). Mode is
//! stored by position (0 Linear, 1 Curve, 2 Smooth; MOQ-25). The channels
//! Operandi's Bridge doesn't build yet are saved and kept, not shown.
use crate::mesh_stack::OpKind;
use crate::mesh_stack_builtin::{check, choice, count, finite};
use crate::mesh_stack_tools::{NEW_POLYGON, chosen_edges, hidden, new_polygons};
use crate::meshop_selection::{SelKind, SelOp};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, SelElement, Typed, TypedOp};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Saved type id.
pub(crate) const BRIDGE_OP: &str = "edge.bridge.item";
/// Selection Type's saved name, and its value for polygons (0 is edges).
const SELECTION_TYPE: &str = "selectionType";
const POLYGONS: u32 = 1;

fn is_edges(selection_type: &u32) -> bool {
    *selection_type == 0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BridgeOp {
    /// Selection Type: 0 Edges, 1 Polygons. Files without it are from
    /// before there was a choice and mean edges (BMO-04).
    #[serde(default, skip_serializing_if = "is_edges")]
    pub selection_type: u32,
    pub segments: u32,
    /// Whole turns of the pairing; a fraction is dropped.
    pub twist: f64,
    /// 0 Linear, 1 Curve, 2 Smooth.
    pub mode: u32,
    pub remove: bool,
    pub flip: bool,
    /// Reverse Direction.
    pub orient: bool,
    /// 1.0 = 100%.
    pub tension: f64,
    // Saved and kept, not built yet (continuous, close_loop and connect
    // are built; bridge-parity-2026-12-02).
    pub uvs: u32,
    pub inset: f64,
    pub reversex: bool,
    pub reversey: bool,
    pub aspect: bool,
    pub connect: bool,
    pub auto_step: bool,
    pub steps: u32,
    pub continuous: bool,
    pub guide_curve: bool,
    pub close_loop: bool,
}
impl Default for BridgeOp {
    fn default() -> Self {
        let p = crate::BridgeParameters::default();
        Self {
            selection_type: 0,
            segments: p.segments,
            twist: p.twist as f64,
            mode: 1,
            remove: p.remove,
            flip: p.flip,
            orient: p.reverse,
            tension: p.tension,
            uvs: 0,
            inset: 0.,
            reversex: false,
            reversey: false,
            aspect: true,
            connect: true,
            auto_step: false,
            steps: 10,
            continuous: true,
            guide_curve: false,
            close_loop: false,
        }
    }
}

/// The edges with a polygon on one side only.
fn border_edges(mesh: &Mesh) -> Vec<(u32, u32)> {
    let counts = mesh.edge_counts();
    mesh.edges()
        .into_iter()
        .filter(|e| counts.get(e).copied() == Some(1))
        .collect()
}

/// Whether a Bridge step in `scene` works on polygons.
pub(crate) fn has_polygon_bridges(scene: &crate::Scene) -> bool {
    let mut ops = (scene.items.iter())
        .filter_map(|i| i.mesh_stack.as_ref())
        .flat_map(|s| s.ops.iter());
    ops.any(|o| o.kind.type_id() == BRIDGE_OP && o.kind.values()[SELECTION_TYPE] == POLYGONS)
}

/// BMO-02: a Bridge added in Polygons mode works on polygons, and on edges
/// in every other mode. Other steps come back as they are.
pub(crate) fn for_mode(kind: OpKind, mode: crate::Mode) -> OpKind {
    if kind.type_id() != BRIDGE_OP || mode != crate::Mode::Polygon {
        return kind;
    }
    let polygons = [(SELECTION_TYPE.to_string(), POLYGONS.into())];
    kind.with_values(&polygons.into_iter().collect())
        .unwrap_or(kind)
}

/// BMO-15/16: why a Bridge does nothing when its Select by Index was made
/// from the other kind than Selection Type says. The row only stores how
/// many elements there were, which tells the two kinds apart.
pub(crate) fn wrong_kind_note(kind: &OpKind, rows: &[SelOp], input: &Mesh) -> Option<OpNote> {
    if kind.type_id() != BRIDGE_OP {
        return None;
    }
    let element = kind.selection_element();
    let other = match element {
        SelElement::Polygon => SelElement::Edge,
        _ => SelElement::Polygon,
    };
    let made_on_other = rows.iter().any(|r| match r.kind {
        SelKind::Index {
            made_on: Some(n), ..
        } => {
            r.counts()
                && r.convert.is_none()
                && n as usize != element.count(input)
                && n as usize == other.count(input)
        }
        _ => false,
    });
    made_on_other.then(|| OpNote {
        item: 0,
        text: format!(
            "Its Select by Index was made from {}, but Selection Type works on {}, so this step \
             does nothing. Change Selection Type, or select {} and press Set",
            other.plural(),
            element.plural(),
            element.plural()
        ),
        problem: false,
    })
}

/// How many polygons at the start of `out` came from `input`: a bridge
/// keeps them in order and puts its new ones after them.
fn kept(input: &Mesh, out: &Mesh) -> usize {
    let mut kept = 0;
    for face in &input.faces {
        if out
            .faces
            .get(kept)
            .is_some_and(|f| f.vertices == face.vertices)
        {
            kept += 1;
        }
    }
    kept
}

/// The chosen polygon islands joined in the order they were picked
/// (BMO-06..11), with the ends removed unless Remove Polygons is off.
fn bridge_islands(ctx: &OpContext, picked: &[u32], p: crate::BridgeParameters) -> Result<Mesh> {
    if picked.len() < 2 {
        return Err(
            "Bridge needs two separate selections (polygons or clusters that share no \
                    edge)"
                .into(),
        );
    }
    let mut mesh = crate::bridge_geometry(ctx.input, picked, p)?.mesh;
    let (start, end) = (kept(ctx.input, &mesh), mesh.faces.len());
    ctx.tag(&mut mesh, "new", start as u32..end as u32);
    Ok(mesh)
}

impl TypedOp for BridgeOp {
    fn validate(&self) -> Result<()> {
        if self.selection_type > POLYGONS {
            return Err("Bridge Selection Type must be 0 (Edges) or 1 (Polygons)".into());
        }
        Ok(())
    }
    fn selection_element_from(values: &serde_json::Value) -> Option<SelElement> {
        Some(if values[SELECTION_TYPE] == POLYGONS {
            SelElement::Polygon
        } else {
            SelElement::Edge
        })
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        finite(&[self.tension, self.twist], "Tension and Twist")?;
        let mode = match self.mode {
            0 => crate::BridgeMode::Linear,
            1 => crate::BridgeMode::Curve,
            2 => crate::BridgeMode::Smooth,
            _ => return Err("Bridge Mode must be 0 (Linear), 1 (Curve) or 2 (Smooth)".into()),
        };
        let p = crate::BridgeParameters {
            segments: self.segments,
            twist: crate::BridgeParameters::twist_field(self.twist)?,
            mode,
            remove: self.remove,
            flip: self.flip,
            reverse: self.orient,
            tension: self.tension,
            continuous: self.continuous,
            close: self.close_loop,
            connect: self.connect,
        };
        if let (Some(picked), SelElement::Polygon) = (ctx.selection, ctx.element) {
            return bridge_islands(ctx, picked, p);
        }
        let edges = if ctx.selection.is_some() {
            chosen_edges(ctx)
        } else {
            border_edges(ctx.input)
        };
        let (mesh, _) = crate::edge_commands::edge_bridge(ctx.input, &edges, p)?;
        Ok(new_polygons(ctx, mesh))
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let mut fields = vec![
        choice(SELECTION_TYPE, "Selection Type", &["Edges", "Polygons"]),
        count("segments", "Segments", 0, 256),
        Field::new("twist", "Twist", FieldKind::Number),
        choice("mode", "Mode", &["Linear", "Curve", "Smooth"]),
        check("remove", "Remove Polygons"),
        check("flip", "Flip Polygons"),
        check("orient", "Reverse Direction"),
        Field::new("tension", "Tension", FieldKind::Percent),
        check("continuous", "Continuous Bridges"),
        check("closeLoop", "Close Bridges"),
        check("connect", "Auto Connection"),
    ];
    fields.extend(
        [
            "uvs",
            "inset",
            "reversex",
            "reversey",
            "aspect",
            "autoStep",
            "steps",
            "guideCurve",
        ]
        .map(hidden),
    );
    crate::meshop_types::with_element(
        vec![Arc::new(
            Typed::<BridgeOp>::new(BRIDGE_OP, "Bridge", "Edit", true, fields)
                .with_groups(NEW_POLYGON),
        )],
        SelElement::Edge,
    )
}
