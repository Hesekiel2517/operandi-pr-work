//! The Boolean seam (BOOL-30 and DRILL-22, Intersecting Edges): the edges a
//! Boolean or drill made where two surfaces cross, kept so one click can
//! select them again.
//!
//! The mesh carries only its latest cut's seam. It is stored the way UV
//! seam maps are (uv_seams.rs), in `MeshAttributes::edge_sets` under a key
//! the selection set lists leave out, so every edit that renumbers or
//! removes edges carries it and files need no new version.
use crate::topology::edge_key;
use crate::{Command, Editor, Mesh, Mode, Result};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Edges = BTreeSet<(u32, u32)>;

/// The edge-set key of the seam.
pub const BOOLEAN_SEAM_KEY: &str = "#booleanseam";
const SELECT_STEP: &str = "Select Boolean Seam";

/// The edges of the mesh's latest cut (low point first), `None` when it has
/// none left.
pub fn boolean_seam(mesh: &Mesh) -> Option<&Edges> {
    let edges = mesh.attributes.edge_sets.get(BOOLEAN_SEAM_KEY)?;
    (!edges.is_empty()).then_some(edges)
}

/// Make `edges` the mesh's seam in place of an earlier cut's.
pub(crate) fn set_boolean_seam(mesh: &mut Mesh, edges: Edges) {
    let sets = &mut mesh.attributes.edge_sets;
    if edges.is_empty() {
        sets.remove(BOOLEAN_SEAM_KEY);
    } else {
        sets.insert(BOOLEAN_SEAM_KEY.into(), edges);
    }
}

/// Where polygons from two different pieces of `inputs` meet in `result`,
/// whose polygons come from the input polygons `sources`. Within one piece
/// every edge was there before the cut.
pub(crate) fn crossing_edges(result: &Mesh, sources: &[usize], inputs: &Mesh) -> Edges {
    let mut piece_of = vec![0usize; inputs.faces.len()];
    for (k, piece) in crate::item_merge::pieces(inputs).iter().enumerate() {
        for &f in piece {
            piece_of[f] = k;
        }
    }
    let mut first: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut crossing = Edges::new();
    for (face, &source) in result.faces.iter().zip(sources) {
        let (v, piece) = (&face.vertices, piece_of[source]);
        for i in 0..v.len() {
            let edge = edge_key(v[i], v[(i + 1) % v.len()]);
            if *first.entry(edge).or_insert(piece) != piece {
                crossing.insert(edge);
            }
        }
    }
    crossing
}

/// `operandi.select.booleanSeam`: the selected meshes' seams replace, join
/// or leave the edge selection, in Edges mode. One undo step.
pub fn run(e: &mut Editor, _: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    e.require_idle()?;
    let mode = a.get("mode").and_then(Value::as_str).unwrap_or("set");
    if !matches!(mode, "set" | "add" | "remove") {
        return Err(format!("mode is set, add or remove, not {mode}"));
    }
    let meshes = e.scene.active_meshes();
    if meshes.is_empty() {
        return Err("Select a mesh".into());
    }
    let mut found = Vec::new();
    for &id in &meshes {
        let mesh = &e.scene.item(id).ok_or("Missing mesh")?.mesh;
        found.push((id, boolean_seam(mesh).cloned().unwrap_or_default()));
    }
    if found.iter().all(|(_, seam)| seam.is_empty()) {
        return Err("No Boolean seam here: run a Boolean or a drill on this mesh first".into());
    }
    let before = e.scene.clone();
    let s = &mut e.scene.selection;
    for (id, seam) in found {
        let mut parts = s.take_components(id);
        let mut edges: Vec<(u32, u32)> = parts.edges.to_vec();
        match mode {
            "add" => {
                let have: Edges = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
                edges.extend(seam.difference(&have));
            }
            "remove" => edges.retain(|&(a, b)| !seam.contains(&edge_key(a, b))),
            _ => edges = seam.into_iter().collect(),
        }
        parts.edges = edges.into();
        s.put_components(id, parts);
    }
    s.mode = Mode::Edge;
    s.tag = None;
    if e.scene != before {
        e.record_selection(SELECT_STEP.into(), before);
    }
    Ok(None)
}
