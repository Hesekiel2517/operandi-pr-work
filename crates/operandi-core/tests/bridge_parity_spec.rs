//! Bridge against `specifications/bridge-parity-2026-12-02` (BR2-01..07):
//! chains of three or more sections, Continuous and Close Bridges, uneven
//! loops with Segments, pairing, Mode paths and edge runs.
#![cfg_attr(not(operandi_specs), allow(dead_code, unused_imports))]
#[path = "support/clean_spec.rs"]
mod clean_spec;

use clean_spec::*;
use operandi_core::*;
use serde_json::Value;

const SPEC: &str = "bridge-parity-2026-12-02";

/// Cases Operandi deliberately or provisionally answers differently, with
/// why. Each is still checked by `known_differences_keep_their_shape`.
const KNOWN: &[(&str, &str)] = &[
    // BR2-03: the reference's inner-ring points for uneven loops follow no
    // rule we could find from these cases (some columns head for a corner
    // of the smaller loop, others for an edge midpoint, and the 4→8 case
    // starts a quarter turn round). Operandi shares the smaller loop's
    // points out evenly; counts and the triangles' row match (Q-BR2-01).
    ("BRP-uneven-4-6-s3", "Q-BR2-01 uneven inner rings"),
    ("BRP-uneven-4-6-s3-linear", "Q-BR2-01 uneven inner rings"),
    ("BRP-uneven-6-4-s3", "Q-BR2-01 uneven inner rings"),
    ("BRP-uneven-4-8-s2", "Q-BR2-01 uneven inner rings"),
    ("BRP-uneven-4-3-s2", "Q-BR2-01 uneven inner rings"),
    // BR2-04: the closing bridge of four squares ties two pairings; the
    // reference takes the other one than every other tie measured
    // (Q-BR2-03).
    ("BRP-ms4-close", "Q-BR2-03 closing tie"),
    // BR2-06: the reference bridges two closed edge loops on two sides only;
    // the spec says bridge them fully, as polygon mode does.
    ("BRP-e-closed-loops", "BR2-06 quirk not copied"),
    // BR2-06: two edges inside one surface would give each edge three
    // polygons; Operandi refuses with a reason.
    ("BRP-e-same-surface-connect", "inner edges refused"),
    ("BRP-e-same-surface-noconnect", "inner edges refused"),
    // BR2-07: nothing to bridge. The reference stays silent; Operandi says
    // why (UIC refusal rule), and nothing changes either way.
    ("BRP-err-adjacent", "refused with a message"),
    ("BRP-e-one-run", "refused with a message"),
    ("BRP-e-touching", "refused with a message"),
];

fn flag(o: &Value, key: &str, default: bool) -> bool {
    o.get(key).map_or(default, |v| v.as_i64() == Some(1))
}

/// The case's options over the reset values. Options the reference refused
/// (profile ones without a profile) and ones with no measured effect
/// (Make UVs, Automatic/Steps) don't change the geometry, so they aren't
/// carried (BR2-01).
fn params(o: &Value) -> BridgeParameters {
    let d = BridgeParameters::default();
    BridgeParameters {
        segments: o
            .get("segments")
            .map_or(d.segments, |v| v.as_u64().unwrap() as u32),
        twist: o
            .get("twist")
            .map_or(d.twist, |v| v.as_i64().unwrap() as i32),
        mode: match o.get("mode").and_then(Value::as_str) {
            Some("linear") => BridgeMode::Linear,
            Some("smooth") => BridgeMode::Smooth,
            _ => BridgeMode::Curve,
        },
        tension: o.get("tension").map_or(d.tension, |v| v.as_f64().unwrap()),
        remove: flag(o, "remove", d.remove),
        flip: flag(o, "flip", d.flip),
        reverse: flag(o, "orient", d.reverse),
        continuous: flag(o, "continuous", d.continuous),
        close: flag(o, "closeLoop", d.close),
        connect: flag(o, "connect", d.connect),
    }
}

fn edges_of(v: &Value) -> Vec<(u32, u32)> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| {
            let x = indices(x);
            (x[0], x[1])
        })
        .collect()
}

/// A result mesh with its selected polygons and selected edges.
type Bridged = (Mesh, Vec<u32>, Vec<(u32, u32)>);

/// The result mesh and its selection (polygons, or edges in edge mode).
fn bridge(c: &Value) -> Result<Bridged> {
    let source = mesh(&c["input"]);
    let p = params(&c["options"]);
    if c["selection_mode"] == "edge" {
        let (out, edges) = edge_bridge(&source, &edges_of(&c["selection"]), p)?;
        return Ok((out, vec![], edges));
    }
    let r = bridge_geometry(&source, &indices(&c["selection"]), p)?;
    Ok((r.mesh, r.selected, vec![]))
}

fn run(c: &Value) -> std::result::Result<(), String> {
    let e = &c["expected"];
    let tol = 1e-5;
    let (out, selected, edges) = bridge(c).map_err(|e| format!("refused: {e}"))?;
    out.validate().map_err(|e| format!("invalid: {e}"))?;
    same_mesh(&out, e, tol)?;
    if c["selection_mode"] == "edge" {
        let mut want: Vec<(u32, u32)> = edges_of(&e["selection"]["sel_edges"])
            .into_iter()
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
        let mut got = edges;
        want.sort();
        got.sort();
        // Input points keep their numbers, so edges compare by index.
        return if got == want {
            Ok(())
        } else {
            Err(format!("selected edges {got:?}, expected {want:?}"))
        };
    }
    same_selected_polygons(&out, &selected, e, &e["selection"]["sel_polygons"], tol)
}

#[test]
#[cfg(operandi_specs)]
fn every_admitted_case_matches() {
    let mut failures = Vec::new();
    for c in cases(SPEC) {
        let id = c["id"].as_str().unwrap();
        if KNOWN.iter().any(|(k, _)| *k == id) {
            continue;
        }
        if let Err(e) = run(&c) {
            failures.push(format!("{id}: {e}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Polygon count by corner count.
fn shape(m: &Mesh) -> std::collections::BTreeMap<usize, usize> {
    let mut by = std::collections::BTreeMap::new();
    for f in &m.faces {
        *by.entry(f.vertices.len()).or_default() += 1;
    }
    by
}

/// The known differences still agree on what they can: uneven bridges
/// make the same points and polygons of each size with every triangle on
/// the smaller loop; refusals change nothing; closed edge loops close.
#[test]
#[cfg(operandi_specs)]
fn known_differences_keep_their_shape() {
    for c in cases(SPEC) {
        let id = c["id"].as_str().unwrap();
        let Some((_, why)) = KNOWN.iter().find(|(k, _)| *k == id) else {
            continue;
        };
        let want = mesh(&c["expected"]);
        let result = bridge(&c);
        if why.starts_with("Q-BR2-01") {
            let (out, _, _) = result.unwrap();
            out.validate().unwrap();
            assert_eq!(out.vertices.len(), want.vertices.len(), "{id} points");
            assert_eq!(shape(&out), shape(&want), "{id} polygon sizes");
            let small: Vec<u32> = {
                let input = mesh(&c["input"]);
                let f = input.faces.iter().min_by_key(|f| f.vertices.len()).unwrap();
                f.vertices.clone()
            };
            for f in out.faces.iter().filter(|f| f.vertices.len() == 3) {
                assert!(
                    f.vertices.iter().any(|v| small.contains(v)),
                    "{id}: triangle {:?} off the smaller loop",
                    f.vertices
                );
            }
        } else if why.starts_with("Q-BR2-03") {
            let (out, _, _) = result.unwrap();
            out.validate().unwrap();
            assert_eq!(shape(&out), shape(&want), "{id} polygon sizes");
        } else if id == "BRP-e-closed-loops" {
            let (out, _, _) = result.unwrap();
            out.validate().unwrap();
            // Both squares and all four sides: a closed box.
            assert_eq!(out.faces.len(), 6, "{id}");
        } else {
            assert!(result.is_err(), "{id}: {why}");
        }
    }
}

/// BRP-err-one: one polygon does nothing, silently (BR2-07).
#[test]
#[cfg(operandi_specs)]
fn one_polygon_changes_nothing() {
    let all = cases(SPEC);
    let c = case(&all, "BRP-err-one");
    let (out, selected, _) = bridge(c).unwrap();
    same_mesh(&out, &c["expected"], 1e-9).unwrap();
    assert_eq!(selected, indices(&c["selection"]));
}

#[test]
fn chain_defaults() {
    let p = BridgeParameters::default();
    assert!(p.continuous && !p.close && p.connect);
}
