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
