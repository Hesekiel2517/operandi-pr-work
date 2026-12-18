//! Node graph 4.1 (#1403): a mesh item's Mesh Stack as the graph level
//! `stack:<item>` (spec page 05 section 4, NG-279..281, NG-286). The chain
//! is the stack order; other meshes come in as linked items; a branch
//! inside one stack is refused for now.
use operandi_core::*;
use serde_json::Value;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"))
}

fn refused(e: &mut Editor, text: &str) -> String {
    match line(e, text) {
        Err(err) => err.to_string(),
        Ok(_) => panic!("{text} should be refused"),
    }
}

fn read(e: &mut Editor, text: &str) -> Value {
    serde_json::from_str(&ok(e, text).expect("an answer")).unwrap()
}

/// A mesh (selected) with `types` added bottom to top; its id and the
/// steps' ids in stack order.
fn stack(types: &[&str]) -> (Editor, u64, Vec<u64>) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items[0].id;
    for t in types {
        e.dispatch(Command::MeshOpCreate((*t).into())).unwrap();
    }
    let ops = op_ids(&e, id);
    (e, id, ops)
}

fn op_ids(e: &Editor, id: u64) -> Vec<u64> {
    e.scene
        .item(id)
        .and_then(|i| i.mesh_stack.as_ref())
        .map_or_else(Vec::new, |s| s.ops.iter().map(|o| o.id).collect())
}

fn keys(q: &Value) -> Vec<String> {
    q["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["key"].as_str().unwrap().to_owned())
        .collect()
}

fn wires(q: &Value) -> Vec<(String, String)> {
    q["wires"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            (
                w["from"].as_str().unwrap().to_owned(),
                w["to"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

const CUBE: &str = "prim.cube.item";

#[test]
fn ng280_the_level_is_base_mesh_the_steps_in_order_then_result() {
    let (mut e, id, ops) = stack(&[CUBE, CUBE]);
    let levels = read(&mut e, "operandi.graph.levels");
    let level = format!("stack:{id}");
    assert!(
        levels
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["level"] == level.as_str() && l["domain"] == "mesh"),
        "{levels}"
    );
    ok(
        &mut e,
        &format!("deformer.enable deformer:op:{id}:{} enable:false", ops[1]),
    );
    let q = read(&mut e, &format!("operandi.graph.query level:{level}"));
    let (a, b) = (format!("op:{}", ops[0]), format!("op:{}", ops[1]));
    assert_eq!(keys(&q), ["base", a.as_str(), b.as_str(), "result"]);
    assert_eq!(
        wires(&q),
        [
            ("base.mesh".into(), format!("{a}.mesh")),
            (format!("{a}.mesh"), format!("{b}.mesh")),
            (format!("{b}.mesh"), "result.mesh".into()),
        ]
    );
    assert_eq!(q["nodes"][0]["locked"], true);
    assert_eq!(q["nodes"][1]["enabled"], true);
    assert_eq!(
        q["nodes"][2]["enabled"], false,
        "the eye is a node state (NG-286)"
    );
    assert_eq!(q["nodes"][1]["inputs"][0]["type"], "mesh");
    // A plain mesh has no stack level.
    e.scene.new_mesh().unwrap();
    let plain = e.scene.items.last().unwrap().id;
    let err = refused(&mut e, &format!("operandi.graph.query level:stack:{plain}"));
    assert!(err.contains("has no Mesh Stack"), "{err}");
}

#[test]
fn ng280_rewiring_the_chain_reorders_the_stack_in_one_undo_step() {
    let (mut e, id, ops) = stack(&[CUBE, CUBE, CUBE]);
    let level = format!("stack:{id}");
    let undo = e.history.undo.len();
    // C into A: C goes right below A.
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:op:{}.mesh to:op:{}.mesh",
            ops[2], ops[0]
        ),
    );
    assert_eq!(op_ids(&e, id), [ops[2], ops[0], ops[1]]);
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    // The Base Mesh into B: B goes first.
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:base.mesh to:op:{}.mesh",
            ops[1]
        ),
    );
    assert_eq!(op_ids(&e, id), [ops[1], ops[2], ops[0]]);
    // B into Result: B goes last.
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:op:{}.mesh to:result.mesh",
            ops[1]
        ),
    );
    assert_eq!(op_ids(&e, id), [ops[2], ops[0], ops[1]]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(op_ids(&e, id), [ops[1], ops[2], ops[0]]);
    // The chain can't just be cut.
    let err = refused(
        &mut e,
        &format!(
            "operandi.graph.disconnect level:{level} from:base.mesh to:op:{}.mesh",
            ops[1]
        ),
    );
    assert!(err.contains("stack order"), "{err}");
}

#[test]
fn ng281_other_meshes_come_in_as_linked_items_and_branches_are_refused() {
    let (mut e, id, ops) = stack(&[CUBE]);
    e.scene.new_mesh().unwrap();
    let other = e.scene.items.last().unwrap().id;
    e.scene.selection.item = Some(id);
    e.dispatch(Command::MeshOpSelect(None)).unwrap();
    e.dispatch(Command::MeshOpCreate("boolean.meshop.item".into()))
        .unwrap();
    let boolean = *op_ids(&e, id).last().unwrap();
    assert_ne!(boolean, ops[0]);
    let level = format!("stack:{id}");
    let to = format!("op:{boolean}.driver");
    // Another step of the same stack can't feed it (NG-281).
    let err = refused(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:op:{}.mesh to:{to}",
            ops[0]
        ),
    );
    assert!(err.contains("NG-281"), "{err}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.connect level:{level} from:base.mesh to:{to}"),
    );
    assert!(err.contains("NG-281"), "{err}");
    ok(
        &mut e,
        &format!("operandi.graph.connect level:{level} from:item:{other}.mesh to:{to}"),
    );
    let q = read(&mut e, &format!("operandi.graph.query level:{level}"));
    assert!(keys(&q).contains(&format!("item:{other}")), "{q}");
    assert!(wires(&q).contains(&(format!("item:{other}.mesh"), to.clone())));
    // Deleting the linked item's node unlinks it; the item stays (NG-12).
    ok(
        &mut e,
        &format!("operandi.graph.delete level:{level} nodes:{{item:{other}}}"),
    );
    let q = read(&mut e, &format!("operandi.graph.query level:{level}"));
    assert!(!keys(&q).contains(&format!("item:{other}")), "{q}");
    assert!(e.scene.item(other).is_some(), "the item itself stays");
}

#[test]
fn ng281_merge_meshes_keeps_a_list_of_linked_items() {
    let (mut e, id, _) = stack(&[CUBE]);
    let mut others = Vec::new();
    for _ in 0..2 {
        e.scene.new_mesh().unwrap();
        others.push(e.scene.items.last().unwrap().id);
    }
    e.scene.selection.item = Some(id);
    e.dispatch(Command::MeshOpCreate("pmodel.meshmerge".into()))
        .unwrap();
    let merge = *op_ids(&e, id).last().unwrap();
    let level = format!("stack:{id}");
    for o in &others {
        ok(
            &mut e,
            &format!(
                "operandi.graph.connect level:{level} from:item:{o}.mesh to:op:{merge}.sources"
            ),
        );
    }
    let sources = |e: &Editor| {
        e.scene
            .item(id)
            .unwrap()
            .mesh_stack
            .as_ref()
            .unwrap()
            .ops
            .last()
            .unwrap()
            .kind
            .values()["sources"]
            .clone()
    };
    assert_eq!(sources(&e), serde_json::json!(others));
    ok(
        &mut e,
        &format!(
            "operandi.graph.disconnect level:{level} from:item:{}.mesh to:op:{merge}.sources",
            others[0]
        ),
    );
    assert_eq!(sources(&e), serde_json::json!([others[1]]));
}

#[test]
fn ng279_deleting_steps_and_locked_nodes() {
    let (mut e, id, ops) = stack(&[CUBE, CUBE]);
    let level = format!("stack:{id}");
    let err = refused(
        &mut e,
        &format!("operandi.graph.delete level:{level} nodes:{{base}}"),
    );
    assert!(err.contains("locked"), "{err}");
    let undo = e.history.undo.len();
    ok(
        &mut e,
        &format!(
            "operandi.graph.delete level:{level} nodes:{{op:{}}}",
            ops[0]
        ),
    );
    assert_eq!(op_ids(&e, id), [ops[1]]);
    assert_eq!(e.history.undo.len(), undo + 1);
    let can = read(
        &mut e,
        &format!("operandi.graph.canConnect level:{level} from:base.mesh to:result.mesh"),
    );
    assert_eq!(can["ok"], false);
    let err = refused(
        &mut e,
        &format!("operandi.graph.pageAdd level:{level} name:Two"),
    );
    assert!(
        err.contains("isn't available on a Mesh Stack level"),
        "{err}"
    );
}

// Node graph 4.2 (#1404): mesh port types (NG-21a, Q1d, Q1e).

const BEVEL: &str = "poly.bevel.item";

/// The step `op`'s selection item ids and falloff item ids, bottom first.
fn sel_and_falloffs(e: &Editor, id: u64, op: u64) -> (Vec<u64>, Vec<u64>) {
    let step = e
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .iter()
        .find(|o| o.id == op)
        .unwrap()
        .clone();
    (
        step.selection.iter().map(|l| l.item).collect(),
        step.falloffs.iter().map(|l| l.falloff).collect(),
    )
}

/// The node `key`'s ports on `side` as (name, type, array).
fn ports(q: &Value, key: &str, side: &str) -> Vec<(String, String, bool)> {
    q["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["key"] == key)
        .unwrap_or_else(|| panic!("no node {key}: {q}"))[side]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap().to_owned(),
                p["type"].as_str().unwrap().to_owned(),
                p["array"].as_bool().unwrap(),
            )
        })
        .collect()
}

/// A cube and two bevels; the first has a selection and a falloff.
fn bevels() -> (Editor, u64, [u64; 2], u64, u64) {
    let (mut e, id, ops) = stack(&[CUBE, BEVEL, BEVEL]);
    let first = format!("op:{id}:{}", ops[1]);
    ok(
        &mut e,
        &format!("selop.create type:index.selop.item item:{first}"),
    );
    ok(&mut e, &format!("meshop.falloffAdd type:linear op:{first}"));
    let (sel, falloffs) = sel_and_falloffs(&e, id, ops[1]);
    (e, id, [ops[1], ops[2]], sel[0], falloffs[0])
}

#[test]
fn ng21a_steps_have_typed_selection_and_falloff_inputs() {
    let (mut e, id, [first, _], sel, falloff) = bevels();
    let q = read(&mut e, &format!("operandi.graph.query level:stack:{id}"));
    let inputs = ports(&q, &format!("op:{first}"), "inputs");
    let typed = |name: &str| inputs.iter().find(|p| p.0 == name).cloned();
    assert_eq!(typed("mesh"), Some(("mesh".into(), "mesh".into(), false)));
    assert_eq!(
        typed("selection"),
        Some(("selection".into(), "selection".into(), true))
    );
    assert_eq!(
        typed("falloff"),
        Some(("falloff".into(), "falloff".into(), true))
    );
    assert_eq!(
        ports(&q, &format!("sel:{sel}"), "outputs"),
        vec![("selection".into(), "selection".into(), false)]
    );
    assert_eq!(
        ports(&q, &format!("falloff:{falloff}"), "outputs"),
        vec![("falloff".into(), "falloff".into(), false)]
    );
    let w = wires(&q);
    assert!(w.contains(&(
        format!("sel:{sel}.selection"),
        format!("op:{first}.selection")
    )));
    assert!(w.contains(&(
        format!("falloff:{falloff}.falloff"),
        format!("op:{first}.falloff")
    )));
}

#[test]
fn ng21a_only_the_same_type_connects() {
    let (mut e, id, [_, second], sel, falloff) = bevels();
    let level = format!("stack:{id}");
    let err = refused(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:falloff:{falloff}.falloff to:op:{second}.selection"
        ),
    );
    assert!(err.contains("don't connect"), "{err}");
    let err = refused(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:sel:{sel}.selection to:op:{second}.mesh"
        ),
    );
    assert!(err.contains("don't connect"), "{err}");
}

#[test]
fn q1d_a_curve_input_takes_a_linked_item_s_curves_not_its_mesh() {
    let (mut e, id, _) = stack(&[CUBE]);
    e.scene.new_mesh().unwrap();
    let path = e.scene.items.last().unwrap().id;
    e.scene.selection.item = Some(id);
    e.dispatch(Command::MeshOpSelect(None)).unwrap();
    e.dispatch(Command::MeshOpCreate("deform.spline.item".into()))
        .unwrap();
    let spline = *op_ids(&e, id).last().unwrap();
    let level = format!("stack:{id}");
    let to = format!("op:{spline}.curveItem");
    let err = refused(
        &mut e,
        &format!("operandi.graph.connect level:{level} from:item:{path}.mesh to:{to}"),
    );
    assert!(err.contains("don't connect"), "{err}");
    ok(
        &mut e,
        &format!("operandi.graph.connect level:{level} from:item:{path}.curve to:{to}"),
    );
    let q = read(&mut e, &format!("operandi.graph.query level:{level}"));
    assert!(
        wires(&q).contains(&(format!("item:{path}.curve"), to)),
        "{q}"
    );
}

#[test]
fn ng283_ng284_a_selection_and_a_falloff_are_shared_by_wiring_them() {
    let (mut e, id, [first, second], sel, falloff) = bevels();
    let level = format!("stack:{id}");
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:sel:{sel}.selection to:op:{second}.selection"
        ),
    );
    ok(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:falloff:{falloff}.falloff to:op:{second}.falloff"
        ),
    );
    assert_eq!(sel_and_falloffs(&e, id, second), (vec![sel], vec![falloff]));
    // Wiring it twice into the same array input is refused.
    let err = refused(
        &mut e,
        &format!(
            "operandi.graph.connect level:{level} from:sel:{sel}.selection to:op:{second}.selection"
        ),
    );
    assert!(err.contains("already wired"), "{err}");
    // One undo takes one link back.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(sel_and_falloffs(&e, id, second), (vec![sel], vec![]));
    ok(
        &mut e,
        &format!("operandi.graph.disconnect level:{level} to:op:{second}.selection"),
    );
    assert_eq!(sel_and_falloffs(&e, id, second), (vec![], vec![]));
    // Deleting the reference nodes unlinks them; the items stay (NG-12).
    ok(
        &mut e,
        &format!("operandi.graph.delete level:{level} nodes:{{sel:{sel},falloff:{falloff}}}"),
    );
    assert_eq!(sel_and_falloffs(&e, id, first), (vec![], vec![]));
    assert!(e.scene.selection_items.get(sel).is_some());
    assert!(e.scene.item(falloff).is_some());
}

// Node graph 4.3 (#1405): Symmetry and Work Plane keep their place on the
// chain and show their reach (NG-285).

const SYMMETRY: &str = "symmetry.tool.item";
const WORK_PLANE: &str = "pmodel.workplane.item";

fn bands(q: &Value) -> Vec<(String, String, String, Vec<String>)> {
    q["bands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["kind"].as_str().unwrap().to_owned(),
                b["from"].as_str().unwrap().to_owned(),
                b["until"].as_str().unwrap().to_owned(),
                b["reaches"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| s.as_str().unwrap().to_owned())
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn ng285_a_pipe_step_reaches_up_to_the_next_of_its_kind() {
    // Cube, Symmetry, Bevel, Work Plane, Cube, Symmetry, Bevel.
    let (mut e, id, ops) = stack(&[CUBE, SYMMETRY, BEVEL, WORK_PLANE, CUBE, SYMMETRY, BEVEL]);
    let k = |i: usize| format!("op:{}", ops[i]);
    let q = read(&mut e, &format!("operandi.graph.query level:stack:{id}"));
    assert_eq!(
        bands(&q),
        vec![
            // The first Symmetry reaches the Bevel until the next Symmetry.
            ("symmetry".into(), k(1), k(5), vec![k(2)]),
            // Work Plane reaches the Cube it places, up to the Result.
            ("workPlane".into(), k(3), "result".into(), vec![k(4)]),
            ("symmetry".into(), k(5), "result".into(), vec![k(6)]),
        ]
    );
    // The pipe steps stay on the chain (NG-285).
    assert!(wires(&q).contains(&(format!("{}.mesh", k(1)), format!("{}.mesh", k(2)))));
}

#[test]
fn ng285_a_pipe_step_turned_off_has_no_band_and_replaces_nothing() {
    let (mut e, id, ops) = stack(&[CUBE, SYMMETRY, BEVEL, SYMMETRY, BEVEL]);
    ok(
        &mut e,
        &format!("deformer.enable deformer:op:{id}:{} enable:false", ops[3]),
    );
    let q = read(&mut e, &format!("operandi.graph.query level:stack:{id}"));
    let k = |i: usize| format!("op:{}", ops[i]);
    assert_eq!(
        bands(&q),
        vec![("symmetry".into(), k(1), "result".into(), vec![k(2), k(4)])]
    );
}
