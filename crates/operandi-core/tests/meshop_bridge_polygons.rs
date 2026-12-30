//! Bridge as a Mesh Stack step on polygon islands (#2916, BMO-01..20,
//! BRIDGE-OPERATION-POLYGONS.md): the measured cases on three closed cubes
//! of 1 m in one mesh, 1 m apart along X.
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use glam::DVec3;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::{IndexEdit, OpRef, SelOpEdit};
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::{Command, Editor, Face, Mesh, Mode, persistence};
use serde_json::json;

const BRIDGE: &str = "edge.bridge.item";

/// `parts` in one mesh, points and polygons in order.
fn joined(parts: &[Mesh]) -> Mesh {
    let mut out = Mesh::default();
    for part in parts {
        let first = out.vertices.len() as u32;
        out.vertices.extend(part.vertices.iter().copied());
        out.faces.extend(part.faces.iter().map(|f| {
            let mut f: Face = f.clone();
            f.uv = None;
            f.vertices.iter_mut().for_each(|v| *v += first);
            f
        }));
    }
    out
}
fn cubes() -> Mesh {
    joined(&[0., 2., 4.].map(|x| {
        let mut c = cube();
        c.vertices.iter_mut().for_each(|v| v.x += x);
        c
    }))
}
/// The polygon whose points all have this X.
fn side(m: &Mesh, x: f64) -> u32 {
    let at = |f: &Face| (f.vertices.iter()).all(|&v| (m.vertices[v as usize].x - x).abs() < 1e-9);
    m.faces.iter().position(at).unwrap() as u32
}
/// L, M1, M2 and R of the measurements.
fn sides(m: &Mesh) -> [u32; 4] {
    [0.5, 1.5, 2.5, 3.5].map(|x| side(m, x))
}
/// Bridge added in Polygons mode with `picks` selected, in that order.
fn bridged(m: &Mesh, picks: &[u32], values: serde_json::Value) -> (Editor, u64, OpRef) {
    let (mut e, id) = with_base(m.clone());
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = picks.to_vec().into();
    e.dispatch(Command::MeshOpCreate(BRIDGE.into())).unwrap();
    let op = OpRef {
        item: id,
        op: e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0].id,
    };
    let values = values.as_object().unwrap().clone();
    if !values.is_empty() {
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    }
    (e, id, op)
}
fn numbers(e: &Editor, op: OpRef) -> String {
    let ops = &e
        .scene
        .item(op.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops;
    match ops[0].selection_rows(&e.scene.selection_items)[0].as_ref() {
        Some(SelOp {
            kind: SelKind::Index { index, .. },
            ..
        }) => index.clone(),
        other => panic!("{other:?}"),
    }
}
fn notes(e: &Editor, item: u64) -> Vec<OpStatus> {
    let r = e.mesh_stack.current(&e.scene, e.scene.item(item).unwrap());
    r.unwrap().statuses.clone()
}
fn result(e: &Editor, item: u64) -> Mesh {
    let r = e.mesh_stack.current(&e.scene, e.scene.item(item).unwrap());
    (*r.unwrap().mesh).clone()
}
/// Polygons with a point on both of these sides.
fn between(m: &Mesh, x0: f64, x1: f64) -> usize {
    let has = |f: &Face, x: f64| {
        (f.vertices.iter()).any(|&v| (m.vertices[v as usize].x - x).abs() < 1e-9)
    };
    (m.faces.iter())
        .filter(|f| has(f, x0) && has(f, x1))
        .count()
}

/// BMO-02, 05, 08.
#[test]
fn polygons_mode_bridges_the_selected_polygons_and_removes_them() {
    let m = cubes();
    let [l, m1, ..] = sides(&m);
    let (e, id, _) = bridged(&m, &[l, m1], json!({}));
    let out = ok(&e, id);
    assert_eq!(out.faces.len(), 20);
    assert_eq!(between(&out, 0.5, 1.5), 4);
    let (e, id, _) = bridged(&m, &[l, m1], json!({ "remove": false }));
    assert_eq!(ok(&e, id).faces.len(), 22);
}

/// BMO-06: the picking order is the chain, and it is saved.
#[test]
fn the_picking_order_is_the_chain_and_is_saved() {
    let m = cubes();
    let [l, m1, _, r] = sides(&m);
    let picks = [r, l, m1];
    let (e, id, op) = bridged(&m, &picks, json!({}));
    let out = ok(&e, id);
    assert_eq!(between(&out, 3.5, 0.5), 4);
    assert_eq!(between(&out, 0.5, 1.5), 4);
    assert_eq!(between(&out, 1.5, 3.5), 0);
    assert_eq!(numbers(&e, op), picks.map(|n| n.to_string()).join(","));
    let again = Editor {
        scene: persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap(),
        ..Default::default()
    };
    assert_eq!(ok(&again, id), out);
}

/// Section 7 and the head of the spec: the step gives the tool's result.
#[test]
fn the_step_matches_the_tool() {
    let m = cubes();
    let [l, m1, m2, r] = sides(&m);
    let base = operandi_core::BridgeParameters::default();
    let cases = [
        (vec![l, m1], base, json!({})),
        (
            vec![r, l, m1],
            operandi_core::BridgeParameters {
                segments: 3,
                ..base
            },
            json!({ "segments": 3 }),
        ),
        (
            vec![l, m1, m2, r],
            operandi_core::BridgeParameters {
                continuous: false,
                ..base
            },
            json!({ "continuous": false }),
        ),
        (
            vec![l, m1, r],
            operandi_core::BridgeParameters {
                close: true,
                ..base
            },
            json!({ "closeLoop": true }),
        ),
    ];
    for (picks, p, values) in cases {
        let (e, id, _) = bridged(&m, &picks, values.clone());
        let tool = operandi_core::bridge_geometry(&m, &picks, p).unwrap().mesh;
        assert_eq!(ok(&e, id).faces, tool.faces, "{values}");
    }
}

/// BMO-10: an odd island isn't bridged, but its polygons go.
#[test]
fn an_odd_island_goes_without_a_bridge() {
    let m = cubes();
    let [l, m1, _, r] = sides(&m);
    let (e, id, _) = bridged(&m, &[l, m1, r], json!({ "continuous": false }));
    let out = ok(&e, id);
    assert_eq!(out.faces.len(), 18 - 3 + 4);
    assert_eq!(between(&out, 0.5, 1.5), 4);
}

/// BMO-07, 12: an island is bridged by its outline, straight.
#[test]
fn islands_of_two_polygons_bridge_by_their_outline() {
    let strip = |x: f64, flip: bool| {
        let point = |y: f64, z: f64| DVec3::new(x, y, z);
        let mut m = Mesh::default();
        m.vertices.extend(
            [0., 1.]
                .iter()
                .flat_map(|&y| [0., 1., 2.].map(|z| point(y, z))),
        );
        for quad in [[0u32, 1, 4, 3], [1, 2, 5, 4]] {
            let mut v = quad.to_vec();
            if flip {
                v.reverse();
            }
            m.faces.push(Face {
                vertices: v,
                ..cube().faces[0].clone()
            });
        }
        m
    };
    let m = joined(&[strip(0., false), strip(2., true)]);
    let (e, id, _) = bridged(&m, &[0, 1, 2, 3], json!({}));
    let out = ok(&e, id);
    assert_eq!(out.faces.len(), 6);
    // Straight across: each new polygon's points pair up by Y and Z.
    for f in &out.faces {
        let ends = |x: f64| {
            let mut p: Vec<_> = (f.vertices.iter().map(|&v| out.vertices[v as usize]))
                .filter(|p| p.x == x)
                .map(|p| (p.y as i32, p.z as i32))
                .collect();
            p.sort();
            p
        };
        assert_eq!(ends(0.), ends(2.));
    }
}

/// BMO-09: a rule works too, and one that finds nothing does nothing.
#[test]
fn a_rule_picks_the_polygons_or_nothing_happens() {
    let m = cubes();
    let rule = |x: f64, min: f64| {
        let (mut e, id, op) = bridged(&m, &[], json!({}));
        e.dispatch(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::Add(SelOp::new(SelKind::Distance {
                x,
                y: 0.,
                z: 0.,
                min,
                max: 0.55,
            })),
        })
        .unwrap();
        (result(&e, id), notes(&e, id))
    };
    // The two sides facing the middle of the first gap.
    assert_eq!(rule(1., 0.45).0.faces.len(), 20);
    let (out, _) = rule(100., 0.45);
    assert_eq!(out.faces.len(), 18);
}

/// BMO-02, 04: Edges in every other mode, and in files without the value.
#[test]
fn other_modes_and_older_files_mean_edges() {
    let (mut e, id) = with_base(cubes());
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let op = add(&mut e, id, BRIDGE, json!({}));
    let values = |e: &Editor| {
        let ops = &e
            .scene
            .item(op.item)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops;
        ops[0].kind.values()
    };
    assert!(values(&e).get("selectionType").is_none());
    let bad = json!({ "selectionType": 2 }).as_object().unwrap().clone();
    assert!(e.dispatch(Command::MeshOpSet { op, values: bad }).is_err());
    let polygons = json!({ "selectionType": 1 }).as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet {
        op,
        values: polygons,
    })
    .unwrap();
    assert_eq!(values(&e)["selectionType"], 1);
}

/// BMO-16: numbers captured from polygons aren't read as edges, nor back.
#[test]
fn numbers_from_the_other_kind_do_nothing_and_say_so() {
    let m = cubes();
    let [l, m1, ..] = sides(&m);
    let (e, id, _) = bridged(&m, &[l, m1], json!({ "selectionType": 0 }));
    assert_eq!(result(&e, id), m);
    let said = format!("{:?}", notes(&e, id));
    assert!(said.contains("was made from polygons"), "{said}");
}

/// BMO-19: with nothing linked, the open borders, and nothing deleted.
#[test]
fn nothing_linked_bridges_the_open_borders_and_keeps_the_mesh() {
    let m = cubes();
    let [l, m1, ..] = sides(&m);
    let open = operandi_core::polygon_remove::delete_geometry(&m, &[l, m1], &[]).unwrap();
    let (e, id, _) = bridged(&open, &[], json!({}));
    assert_eq!(ok(&e, id).faces.len(), 16 + 4);
}

/// MSS-43 with BMO-06: Add puts the new picks after the ones there.
#[test]
fn adding_to_the_selection_keeps_the_order() {
    let m = cubes();
    let [l, m1, _, r] = sides(&m);
    let (mut e, _, op) = bridged(&m, &[r, l], json!({}));
    e.dispatch(Command::MeshOpEditBase {
        item: op.item,
        on: true,
    })
    .unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![m1].into();
    e.dispatch(Command::MeshOpIndex {
        op,
        edit: IndexEdit::Add,
    })
    .unwrap();
    assert_eq!(numbers(&e, op), [r, l, m1].map(|n| n.to_string()).join(","));
}

/// Other steps still store their numbers sorted (MSS-43).
#[test]
fn other_steps_sort_their_numbers() {
    let (mut e, id) = with_base(cubes());
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![9, 2, 3].into();
    e.dispatch(Command::MeshOpCreate("poly.thicken.item".into()))
        .unwrap();
    let op = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    assert_eq!(numbers(&e, OpRef { item: id, op }), "2-3,9");
}

/// The saved file says it needs this feature only with Polygons.
#[test]
fn only_polygon_bridges_need_the_new_file_version() {
    let m = cubes();
    let [l, m1, ..] = sides(&m);
    let needs = operandi_core::scene_features::version_of("polygon_bridges").unwrap();
    let version = |e: &Editor| {
        let text = persistence::encode(&e.scene).unwrap();
        let v: serde_json::Value = serde_json::from_slice(text.as_ref()).unwrap();
        v["version"].as_u64().unwrap()
    };
    let (e, ..) = bridged(&m, &[l, m1], json!({}));
    assert!(version(&e) >= needs as u64);
    let (e, ..) = bridged(&m, &[], json!({ "selectionType": 0 }));
    assert!(version(&e) < needs as u64);
}
