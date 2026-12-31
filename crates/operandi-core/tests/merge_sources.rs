//! Merge Meshes' sources (GitHub #3034, MERGE-SOURCES.md, MMS-xx): item
//! groups, the order meshes come in, Index, and the Mesh Layer.
use glam::DVec3;
use operandi_core::merge_sources::{BASE_MESH, FINISHED, idle_group, mesh_layer_choices};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::mesh_stack_items::MERGE_MESHES_OP;
use operandi_core::{Command, Editor, Mesh, persistence};
use serde_json::{Value, json};

/// A cube 1 cm wide at `x`, so a result tells its sources apart.
fn cube_at(x: f64) -> Mesh {
    operandi_core::cube_geometry(DVec3::new(x, 0., 0.), DVec3::splat(0.01)).unwrap()
}
fn mesh(e: &mut Editor, m: Mesh) -> u64 {
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = m.into();
    id
}
/// An empty target and one mesh per name, the first at x = 1, the next 2...
fn scene<const N: usize>() -> (Editor, u64, [u64; N]) {
    let mut e = Editor::default();
    let target = mesh(&mut e, Mesh::default());
    let mut x = 0.;
    let meshes = [(); N].map(|()| {
        x += 1.;
        mesh(&mut e, cube_at(x))
    });
    (e, target, meshes)
}
fn group(e: &mut Editor, members: &[u64]) -> u64 {
    let members = members.to_vec();
    e.dispatch(Command::NewGroup {
        name: Some("Rocks".into()),
        members,
    })
    .unwrap();
    e.scene.groups.last().unwrap().id
}
fn add(e: &mut Editor, item: u64, type_id: &str, values: Value) -> OpRef {
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate(type_id.into())).unwrap();
    let stack = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap();
    let op = OpRef {
        item,
        op: stack.ops.last().unwrap().id,
    };
    set(e, op, values).unwrap();
    op
}
fn set(e: &mut Editor, op: OpRef, values: Value) -> operandi_core::Result<()> {
    let values = values.as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values })
}
fn values(e: &Editor, op: OpRef) -> Value {
    let stack = e.scene.item(op.item).unwrap().mesh_stack.as_ref().unwrap();
    let row = stack.ops.iter().find(|o| o.id == op.op).unwrap();
    row.kind.values()
}
fn result(e: &Editor, item: u64) -> operandi_core::mesh_stack::Evaluated {
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    assert!(r.statuses.iter().all(|s| *s == OpStatus::Ok));
    r
}
/// Which cubes the result holds, by their whole-number x, in order.
fn order(e: &Editor, item: u64) -> Vec<i64> {
    let m = result(e, item).mesh;
    let cubes = m.vertices.to_vec();
    cubes.chunks(8).map(|c| c[0].x.round() as i64).collect()
}
fn child(e: &mut Editor, item: u64, parent: u64) {
    e.scene.set_parent(item, Some(parent), false).unwrap();
}

#[test]
fn a_group_adds_its_members_in_list_order_with_merge_hierarchy_on() {
    let (mut e, target, [a, b, c]) = scene();
    let rocks = group(&mut e, &[b, a, c]);
    let op = add(&mut e, target, MERGE_MESHES_OP, json!({"sources": [rocks]}));
    assert!(order(&e, target).is_empty(), "MMS-20: off, it adds nothing");
    let why = idle_group(&e.scene, MERGE_MESHES_OP, &values(&e, op)).unwrap();
    assert!(why.contains("Rocks"), "{why}");
    set(&mut e, op, json!({"hierarchy": true})).unwrap();
    assert_eq!(order(&e, target), [2, 1, 3], "MMS-11");
    assert_eq!(idle_group(&e.scene, MERGE_MESHES_OP, &values(&e, op)), None);
    // MMS-21: members taken out and put back.
    let items = vec![b];
    e.dispatch(Command::RemoveFromGroup {
        group: rocks,
        items: items.clone(),
    })
    .unwrap();
    assert_eq!(order(&e, target), [1, 3]);
    e.dispatch(Command::AddToGroup {
        group: rocks,
        items,
    })
    .unwrap();
    assert_eq!(order(&e, target), [1, 3, 2]);
    // MMS-52: hidden members merge all the same.
    e.scene.item_mut(a).unwrap().visible = false;
    assert_eq!(order(&e, target), [1, 3, 2]);
    // Saved and opened again.
    let bytes = persistence::encode(&e.scene).unwrap();
    let again = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(order(&again, target), [1, 3, 2]);
}

#[test]
fn children_follow_their_parent_and_each_mesh_comes_once() {
    let (mut e, target, [a, b, c, f]) = scene();
    child(&mut e, c, b);
    child(&mut e, f, c);
    let all = group(&mut e, &[b, a]);
    let on = json!({"sources": [all], "hierarchy": true});
    let op = add(&mut e, target, MERGE_MESHES_OP, on);
    assert_eq!(order(&e, target), [2, 3, 4, 1], "MMS-12: depth first");
    // MMS-13: linked by itself, a mesh stands at its own link, and so do
    // the children under it.
    set(&mut e, op, json!({"sources": [all, c]})).unwrap();
    assert_eq!(order(&e, target), [2, 1, 3, 4]);
    // MMS-31: a mesh in two groups belongs to the first, for Index too.
    let more = group(&mut e, &[a, f]);
    set(&mut e, op, json!({"sources": [all, more], "index": "1"})).unwrap();
    assert!(order(&e, target).is_empty(), "all of them are in the first");
    e.scene.set_parent(f, None, false).unwrap();
    assert_eq!(order(&e, target), [4], "MMS-25: followed at once");
}

#[test]
fn index_counts_a_group_as_one_link() {
    let (mut e, target, [a, b, c, d]) = scene();
    let g = group(&mut e, &[b, a, c]);
    let empty = group(&mut e, &[]);
    let on = json!({"sources": [g, empty, d], "hierarchy": true});
    let op = add(&mut e, target, MERGE_MESHES_OP, on);
    for (index, want) in [
        ("", vec![2, 1, 3, 4]),
        ("0", vec![2, 1, 3]),
        ("1", vec![]),
        ("2", vec![4]),
        ("1...", vec![4]),
    ] {
        set(&mut e, op, json!({"index": index})).unwrap();
        assert_eq!(order(&e, target), want, "MMS-26, MMS-30: {index:?}");
    }
    // MMS-27: a deleted group's link goes and the later ones move up.
    set(&mut e, op, json!({"index": "1"})).unwrap();
    e.dispatch(Command::DeleteGroup(g)).unwrap();
    assert_eq!(values(&e, op)["sources"], json!([empty, d]));
    assert_eq!(order(&e, target), [4]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(values(&e, op)["sources"], json!([g, empty, d]));
    assert!(order(&e, target).is_empty());
}

#[test]
fn the_target_in_its_own_group_is_left_out() {
    let (mut e, target, [a, b]) = scene();
    let g = group(&mut e, &[a, target, b]);
    let on = json!({"sources": [g], "hierarchy": true});
    let op = add(&mut e, target, MERGE_MESHES_OP, on);
    assert_eq!(order(&e, target), [1, 2], "MMS-24");
    // Linked by itself it is still refused (MMS-02).
    assert!(set(&mut e, op, json!({"sources": [g, target]})).is_err());
    // So is a new member that reads the target.
    let reader = mesh(&mut e, Mesh::default());
    add(
        &mut e,
        reader,
        MERGE_MESHES_OP,
        json!({"sources": [target]}),
    );
    let before = e.scene.clone();
    let grown = e.dispatch(Command::AddToGroup {
        group: g,
        items: vec![reader],
    });
    assert!(grown.is_err());
    assert!(e.scene == before, "nothing changed");
}

/// Target, and a source of three steps, each merging one more cube.
fn stacked() -> (Editor, OpRef, u64, [OpRef; 3]) {
    let (mut e, target, [source, x, y, z]) = scene();
    let steps = [x, y, z].map(|id| add(&mut e, source, MERGE_MESHES_OP, json!({"sources": [id]})));
    let op = add(
        &mut e,
        target,
        MERGE_MESHES_OP,
        json!({"sources": [source]}),
    );
    (e, op, source, steps)
}
fn layer(op: OpRef) -> Value {
    json!({"filterIdent": format!("{}:{}", op.item, op.op)})
}

#[test]
fn a_mesh_layer_stops_at_a_step_of_the_source() {
    let (mut e, op, source, steps) = stacked();
    assert_eq!(order(&e, op.item), [1, 2, 3, 4], "MMS-41: finished");
    set(&mut e, op, layer(steps[1])).unwrap();
    assert_eq!(order(&e, op.item), [1, 2, 3]);
    assert_eq!(order(&e, source), [1, 2, 3, 4], "the source stays whole");
    set(&mut e, op, json!({"filterIdent": BASE_MESH})).unwrap();
    assert_eq!(order(&e, op.item), [1]);
    // MMS-43: one below it off is left out; itself off or gone is no limit.
    set(&mut e, op, layer(steps[1])).unwrap();
    let eye = |e: &mut Editor, at: usize, on: bool| {
        let i = e.scene.item_mut(source).unwrap();
        i.mesh_stack.as_mut().unwrap().ops[at].enabled = on;
    };
    eye(&mut e, 0, false);
    assert_eq!(order(&e, op.item), [1, 3]);
    eye(&mut e, 0, true);
    eye(&mut e, 1, false);
    assert_eq!(order(&e, op.item), [1, 2, 4]);
    set(&mut e, op, json!({"filterIdent": "nonsense"})).unwrap();
    assert_eq!(order(&e, op.item), [1, 2, 4]);
}

#[test]
fn a_step_limits_its_own_mesh_and_base_mesh_limits_all() {
    let (mut e, op, source, steps) = stacked();
    let other = mesh(&mut e, cube_at(6.));
    let extra = mesh(&mut e, cube_at(7.));
    let last = add(&mut e, other, MERGE_MESHES_OP, json!({"sources": [extra]}));
    let both = group(&mut e, &[source, other]);
    let on = json!({"sources": [both], "hierarchy": true});
    set(&mut e, op, on).unwrap();
    set(&mut e, op, layer(steps[0])).unwrap();
    assert_eq!(order(&e, op.item), [1, 2, 6, 7], "MMS-44, MMS-45");
    set(&mut e, op, json!({"filterIdent": BASE_MESH})).unwrap();
    assert_eq!(order(&e, op.item), [1, 6]);

    // What the panel lists.
    let texts = |e: &Editor| -> Vec<String> {
        let choices = mesh_layer_choices(&e.scene, &values(e, op));
        choices.into_iter().map(|(text, _)| text).collect()
    };
    let step = |s: OpRef| format!("{}:{}", s.item, s.op);
    assert_eq!(texts(&e), [FINISHED, BASE_MESH], "MMS-45: a group");
    set(&mut e, op, json!({"sources": [source, other]})).unwrap();
    let [a, b, c] = steps.map(step);
    let want = [FINISHED.into(), step(last), c, b, a, BASE_MESH.into()];
    assert_eq!(texts(&e), want, "MMS-44: the last link on top");
    set(&mut e, op, json!({"sources": []})).unwrap();
    assert_eq!(texts(&e), [FINISHED]);
}

/// MMS-48: File > Import gives every item a new id; the layer follows.
#[test]
fn an_imported_scene_keeps_its_mesh_layer() {
    let (mut e, op, _, steps) = stacked();
    set(&mut e, op, layer(steps[0])).unwrap();
    let mut into = Editor::default();
    for _ in 0..3 {
        mesh(&mut into, cube_at(9.));
    }
    let scene = Box::new(e.scene.clone());
    into.dispatch(Command::ImportScene { scene }).unwrap();
    let merged = into.scene.items.iter().filter(|i| i.mesh_stack.is_some());
    let lists: Vec<Vec<i64>> = merged.map(|i| order(&into, i.id)).collect();
    assert!(lists.contains(&vec![1, 2]), "{lists:?}");
}
