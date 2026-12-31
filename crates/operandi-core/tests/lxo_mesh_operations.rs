//! Mesh Operations in LXO scenes (`lxo/mesh_stack_import.rs`, spec
//! lxo-mesh-operations LMO-xx): the steps, their order, names, settings
//! and sources, and the finished mesh's counts as measured.
//! `stack-three-ops.lxo` was made for these tests; the other files are
//! written here from the format's layout.
use super::lxo_textures::Set::{N, T};
use super::lxo_textures::{File, left_out};
use operandi_core::animation::ChannelKey;
use operandi_core::lxo::{self, Candidate, Control};
use operandi_core::mesh_stack::{MeshOp, OpKind, OpStatus};
use operandi_core::{Command, Editor, Scene, persistence};
use serde_json::{Value, json};
use std::path::Path;

fn open(name: &str) -> Candidate {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lxo-mesh-operations");
    lxo::load(&folder.join(name), &mut Control::new(&mut |_| true)).expect(name)
}
fn id(scene: &Scene, name: &str) -> u64 {
    let item = scene.items.iter().find(|i| i.name == name);
    item.expect(name).id
}
fn steps<'a>(scene: &'a Scene, name: &str) -> &'a [MeshOp] {
    let item = scene.item(id(scene, name)).unwrap();
    item.mesh_stack.as_ref().map_or(&[], |s| &s.ops)
}
/// Setting `key` of the only step on `mesh`.
fn value(c: &Candidate, mesh: &str, key: &str) -> Value {
    let [step] = steps(&c.scene, mesh) else {
        panic!("one step on {mesh}: {:?}", c.report.omissions)
    };
    step.kind.values()[key].clone()
}
/// Points of the finished mesh, whose steps all ran.
fn points(e: &Editor, name: &str) -> usize {
    let result = e.stack_result(id(&e.scene, name)).expect("a stack");
    let failed = |s: &OpStatus| matches!(s, OpStatus::Failed(_));
    assert!(!result.statuses.iter().any(failed), "{:?}", result.statuses);
    result.mesh.vertices.len()
}
/// A file with mesh "Box" (10) and one step (20) on it.
fn on_box(kind: &str, settings: &[(&str, super::lxo_textures::Set)]) -> File {
    let mut f = File::with_paint();
    f.item("mesh", "Box", 10, &[], &[]);
    f.item(kind, "Step", 20, &[("deformers", 10, 0)], settings);
    f
}

/// LMO-02/04: Subdivide is step 0 although the file lists it last, and the
/// mesh ends with the reference's count: also after File > Import, undo
/// and save and reopen.
#[test]
fn a_stack_runs_in_the_files_order() {
    let c = open("stack-three-ops.lxo");
    let names: Vec<_> = steps(&c.scene, "A")
        .iter()
        .map(|o| o.name.as_deref().unwrap())
        .collect();
    assert_eq!(names, ["Sub", "Cub", "Cub2"]);
    let base = c.scene.item(id(&c.scene, "A")).unwrap();
    assert_eq!(base.mesh.vertices.len(), 8);

    let mut editor = Editor::default();
    let before = editor.scene.clone();
    let scene = Box::new(c.scene);
    editor.dispatch(Command::ImportScene { scene }).unwrap();
    editor.scene.validate().unwrap();
    assert_eq!(points(&editor, "A"), 42);
    let merged = &steps(&editor.scene, "T")[0].kind.values()["sources"];
    assert_eq!(merged, &json!([id(&editor.scene, "A")]));

    let saved = persistence::encode(&editor.scene).unwrap();
    let again = persistence::decode(&saved).unwrap();
    assert_eq!(steps(&again, "A"), steps(&editor.scene, "A"));
    editor.dispatch(Command::Undo).unwrap();
    assert!(editor.scene == before);
}

/// Numbers, switches, axes and texts keep their values (LMO-05, LMO-07).
#[test]
fn a_step_keeps_its_settings() {
    let cube = [
        ("sizeX", N(2.5)),
        ("segmentsY", N(3.)),
        ("axis", N(2.)),
        ("flip", N(1.)),
        ("handleMode", T("center")),
    ];
    let c = on_box("prim.cube.item", &cube).import();
    assert_eq!(value(&c, "Box", "sizeX"), json!(2.5));
    assert_eq!(value(&c, "Box", "segmentsY"), json!(3));
    assert_eq!(value(&c, "Box", "axis"), json!(2));
    assert_eq!(value(&c, "Box", "flip"), json!(true));
    assert_eq!(left_out(&c, "Cube"), 0, "{:?}", c.report.omissions);
}

/// A choice comes in from its word or from its number, also where
/// Operandi's list has another order.
#[test]
fn choices_match_by_name() {
    let choice = |kind: &str, key: &str, set| {
        let c = on_box(kind, &[(key, set)]).import();
        (value(&c, "Box", key), left_out(&c, key))
    };
    let circle = "curve.circle.item";
    assert_eq!(
        choice("subdivide.tool.item", "type", T("sds")),
        (json!(2), 0)
    );
    assert_eq!(choice("subdivide.tool.item", "type", N(1.)), (json!(1), 0));
    assert_eq!(choice(circle, "type", T("spline")), (json!(3), 0));
    assert_eq!(choice(circle, "type", N(1.)), (json!(3), 0));
    // One Operandi doesn't have: it keeps its start value and is listed.
    assert_eq!(choice("cRebuild.mOp", "ptMode", T("exact")), (json!(0), 1));
}

/// Settings with another name here, and ones Operandi's step doesn't have.
#[test]
fn renamed_and_missing_settings() {
    let c = on_box("poly.bevel.item", &[("segs", N(4.)), ("profRotate", N(1.))]).import();
    assert_eq!(value(&c, "Box", "segments"), json!(4));
    assert_eq!(left_out(&c, "Polygon Bevel setting “profRotate”"), 1);
    // Round Level 0 is one segment, 3 is six (EBC-B3-02).
    for (level, segments) in [(0., 1), (3., 6)] {
        let c = on_box("edge.bevel.item", &[("level", N(level))]).import();
        assert_eq!(value(&c, "Box", "segments"), json!(segments));
        assert_eq!(left_out(&c, "Edge Bevel"), 0, "{:?}", c.report.omissions);
    }
}

/// An Array is a grid generator and a clone effector in the file, one step
/// here; without a known generator it stays a step that does nothing.
#[test]
fn a_step_saved_as_two_items() {
    let effector = [("dist", N(0.5)), ("merge", N(1.)), ("scalePivot", T("top"))];
    let mut f = on_box("effector.clone.item", &effector);
    let grid = [("numX", N(5.)), ("offX", N(2.))];
    f.item("pmodel.array", "Grid", 21, &[("tool", 20, 0)], &grid);
    let c = f.import();
    assert_eq!(steps(&c.scene, "Box")[0].kind.type_id(), "array.clone.item");
    assert_eq!(value(&c, "Box", "numX"), json!(5));
    assert_eq!(value(&c, "Box", "offX"), json!(2.));
    assert_eq!(value(&c, "Box", "dist"), json!(0.5));
    assert_eq!(value(&c, "Box", "scalePivot"), json!(1));
    assert!(steps(&c.scene, "Box")[0].enabled);
    assert_eq!(left_out(&c, "falloff"), 0);

    let c = on_box("effector.clone.item", &effector).import();
    let [step] = steps(&c.scene, "Box") else {
        panic!()
    };
    assert!(matches!(step.kind, OpKind::Placeholder { .. }));
    assert_eq!(left_out(&c, "effector.clone.item"), 1);
}

/// The meshes a step reads are linked in link order, wherever in the file
/// they are; one that can't be is listed.
#[test]
fn linked_meshes() {
    let mut f = on_box("pmodel.meshmerge", &[]);
    let source = |f: &mut File, name, id, place| {
        let link = [("pmodel.meshmerge.graph", 20, place)];
        f.item("mesh", name, id, &link, &[]);
    };
    source(&mut f, "Second", 11, 1);
    source(&mut f, "First", 12, 0);
    f.item(
        "group",
        "Set",
        13,
        &[("pmodel.meshmerge.graph", 20, 2)],
        &[],
    );
    let c = f.import();
    let sources = [id(&c.scene, "First"), id(&c.scene, "Second")];
    assert_eq!(value(&c, "Box", "sources"), json!(sources));
    assert_eq!(left_out(&c, "Merge Meshes source (group)"), 1);

    let mut f = on_box("boolean.meshop.item", &[("mode", T("subtract"))]);
    f.item("mesh", "Cutter", 11, &[("boolean.graph", 20, 0)], &[]);
    let c = f.import();
    assert_eq!(value(&c, "Box", "driver"), json!(id(&c.scene, "Cutter")));
    assert_eq!(value(&c, "Box", "mode"), json!(2));
}

/// Two steps that read each other's mesh don't hang the scene.
#[test]
fn a_loop_between_meshes_is_broken() {
    let mut f = File::with_paint();
    let graph = "pmodel.meshmerge.graph";
    f.item("mesh", "A", 10, &[(graph, 21, 0)], &[]);
    f.item("mesh", "B", 11, &[(graph, 20, 0)], &[]);
    f.item("pmodel.meshmerge", "", 20, &[("deformers", 10, 0)], &[]);
    f.item("pmodel.meshmerge", "", 21, &[("deformers", 11, 0)], &[]);
    let c = f.import();
    let on = |name| steps(&c.scene, name)[0].enabled;
    assert!(!(on("A") && on("B")));
}

/// A step whose selection or falloff can't be read would change the whole
/// mesh: it comes in switched off and the report says so. A type Operandi
/// doesn't know keeps its place and its values.
#[test]
fn what_cannot_come_in_is_listed() {
    let mut f = on_box("poly.bevel.item", &[("shift", N(0.5))]);
    f.item("index.selop.item", "", 30, &[("selops", 20, 0)], &[]);
    let c = f.import();
    assert!(!steps(&c.scene, "Box")[0].enabled);
    assert_eq!(left_out(&c, "mesh operation selections"), 1);

    let c = on_box("some.new.item", &[("amount", N(3.))]).import();
    let [step] = steps(&c.scene, "Box") else {
        panic!()
    };
    assert_eq!(step.kind.values(), json!({"amount": 3.}));
    assert_eq!(left_out(&c, "some.new.item"), 1);

    let mut f = on_box("prim.cube.item", &[]);
    f.item("deform.bend", "Bend", 21, &[("deformers", 22, 0)], &[]);
    let c = f.import();
    assert_eq!(steps(&c.scene, "Box").len(), 1);
    assert_eq!(left_out(&c, "“deform.bend” deformers"), 1);

    let mut f = File::with_paint();
    f.item("prim.cube.item", "Loose", 20, &[], &[]);
    assert_eq!(left_out(&f.import(), "aren't on an imported mesh"), 1);
}

/// Keys on a step's setting drive the step.
#[test]
fn keys_on_a_setting() {
    let mut f = on_box("prim.cube.item", &[]);
    f.envelope(1, &[(0., 1.), (1., 3.)]);
    let mut record = f.channel("sizeX").to_be_bytes().to_vec();
    record.extend(0x12u16.to_be_bytes());
    record.extend(1u16.to_be_bytes());
    record.extend(1f32.to_be_bytes());
    f.action("scene", 81, 20, &[(*b"CHAN", record)]);
    let c = f.import();
    let step = steps(&c.scene, "Box")[0].id;
    let key = ChannelKey::new(id(&c.scene, "Box"), &format!("op{step}.sizeX"));
    let keys = c.scene.animation.channels.get(&key).expect("keys");
    assert_eq!(keys.curve.keys.len(), 2);
}
