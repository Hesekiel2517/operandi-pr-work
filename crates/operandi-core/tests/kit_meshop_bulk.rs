use operandi_core::kits::kit_contract::KitContract;
use operandi_core::kits::kit_meshop_bulk::{PositionCall, WorkerMeshOps};
use operandi_core::mesh_stack::OpKind;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_core::{
    Command, Editor, Falloff, LinearFalloff, Mesh, ShapeWeights, evaluate::Purpose,
};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const MANIFEST: &str = include_str!("../../../fixtures/kit-api/lift/kit.toml");

fn test_manifest(step: &str) -> String {
    // Keep fixture registrations out of the built-in stack stress and scaling tests.
    MANIFEST
        .replace("toy_ops", "test")
        .replace("name = \"lift\"", &format!("name = {step:?}"))
}

fn contract(step: &str) -> KitContract {
    KitContract::parse(&test_manifest(step)).unwrap()
}

fn editor() -> (Editor, u64) {
    let mut e = Editor::default();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .unwrap()
        .unwrap();
    let id = e.scene.selection.item.unwrap();
    e.set_mesh_data(
        None,
        vec![[0.0, 0.0, 0.0], [1.0, 0.5, 0.0], [0.0, 1.0, 0.0]],
        Some(vec![vec![0, 1, 2]]),
    )
    .unwrap();
    (e, id)
}

fn add(e: &mut Editor, id: u64, step: &str) -> OpRef {
    e.dispatch(Command::MeshOpCreate(format!("test.{step}.item")))
        .unwrap();
    let item = e.scene.item(id).unwrap();
    let op = item.mesh_stack.as_ref().unwrap().ops.last().unwrap().id;
    OpRef { item: id, op }
}

fn evaluated(e: &Editor, id: u64, purpose: Purpose) -> Mesh {
    e.evaluated(purpose).item(id).unwrap().mesh.open().clone()
}

fn lift(call: PositionCall<'_>) -> operandi_core::Result<Vec<[f64; 3]>> {
    assert_eq!(call.callback, "lift");
    assert_eq!(call.time, None);
    let height = call.values["height"].as_f64().unwrap();
    Ok(call
        .mesh
        .positions
        .into_iter()
        .zip(call.weights)
        .map(|([x, y, z], weight)| [x, y + height * weight, z])
        .collect())
}

fn link_vertical_falloff(e: &mut Editor, op: OpRef) {
    let falloff = e
        .scene
        .add_falloff_item(
            None,
            ShapeWeights::new(
                Falloff::Linear(LinearFalloff::default().reversed()),
                Vec::new(),
            )
            .unwrap(),
        )
        .unwrap();
    e.dispatch(Command::MeshOpFalloff(Box::new(FalloffEdit::Link {
        op,
        falloff,
    })))
    .unwrap();
}

#[test]
fn kit_meshop_bulk_weighted_preview_order_and_undo() {
    let registration = contract("weightedLift");
    let runs = Arc::new(AtomicUsize::new(0));
    let count = runs.clone();
    let _active = WorkerMeshOps::register(
        &registration,
        Box::new(move |call| {
            count.fetch_add(1, Ordering::Relaxed);
            assert_eq!(call.mesh.face_offsets, [0, 3]);
            assert_eq!(call.mesh.corner_points, [0, 1, 2]);
            let tags = &call.mesh.face_tags[0];
            assert_eq!(call.mesh.tag_names[tags.material as usize], "Copper");
            assert_eq!(call.mesh.tag_names[tags.part.unwrap() as usize], "Lid");
            assert!(!tags.smooth);
            lift(call)
        }),
    )
    .unwrap();
    let (mut e, id) = editor();
    let mut original = e.scene.item(id).unwrap().mesh.open().clone();
    original.faces[0].smooth = false;
    original.faces[0].material = "Copper".into();
    original.faces[0].part = Some("Lid".into());
    original.faces[0].uv = Some(vec![glam::DVec2::ZERO, glam::DVec2::X, glam::DVec2::Y]);
    original.uv_maps.insert(
        "Layout".into(),
        vec![vec![Some(glam::DVec2::Y), None, Some(glam::DVec2::X)]],
    );
    original
        .attributes
        .point_weights
        .insert("Mask".into(), [(1, 0.3)].into());
    e.scene.items[0].mesh = original.clone().into();

    let weighted = add(&mut e, id, "weightedLift");
    link_vertical_falloff(&mut e, weighted);
    let preview = Purpose::Display { base_edit: None };
    e.mesh_stack.set_background(true, None);
    e.mesh_stack.forget_results();
    runs.store(0, Ordering::Relaxed);
    let _ = evaluated(&e, id, preview);
    e.mesh_stack.wait();
    let shown = evaluated(&e, id, preview);
    assert_eq!(shown, evaluated(&e, id, Purpose::Final));
    assert_eq!(
        shown.vertices.iter().map(|p| p.y).collect::<Vec<_>>(),
        [0.0, 1.5, 3.0]
    );
    assert_eq!(shown.faces, original.faces);
    assert_eq!(shown.uv_maps, original.uv_maps);
    assert_eq!(shown.attributes, original.attributes);
    assert_eq!(
        runs.load(Ordering::Relaxed),
        1,
        "preview and final share the batch"
    );

    let full = add(&mut e, id, "weightedLift");
    assert_eq!(evaluated(&e, id, Purpose::Final).vertices[1].y, 3.5);
    e.dispatch(Command::MeshOpMove {
        op: full,
        position: 0,
    })
    .unwrap();
    assert_eq!(evaluated(&e, id, Purpose::Final).vertices[1].y, 4.5);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(evaluated(&e, id, Purpose::Final).vertices[1].y, 3.5);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(evaluated(&e, id, Purpose::Final).vertices[1].y, 4.5);
}

#[test]
fn kit_meshop_bulk_reopen_offline_and_freeze_replay() {
    let manifest = contract("savedLift");
    let active = WorkerMeshOps::register(&manifest, Box::new(lift)).unwrap();
    let (mut e, id) = editor();
    let op = add(&mut e, id, "savedLift");
    e.dispatch(Command::MeshOpSet {
        op,
        values: [("height".into(), json!(3.0))].into_iter().collect(),
    })
    .unwrap();
    let raised = evaluated(&e, id, Purpose::Final);
    let bytes = operandi_core::persistence::encode(&e.scene).unwrap();
    e.dispatch(Command::MeshOpFreeze {
        op,
        duplicate: false,
    })
    .unwrap();
    assert_eq!(*e.scene.item(id).unwrap().mesh.open(), raised);
    drop(active);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(evaluated(&e, id, Purpose::Final).vertices[2].y, 1.0);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(evaluated(&e, id, Purpose::Final), raised);

    let mut reopened = Editor {
        scene: operandi_core::persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    let kind = &reopened.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].kind;
    assert!(matches!(kind, OpKind::Placeholder { .. }));
    assert_eq!(kind.values()["height"], 3.0);
    assert_eq!(evaluated(&reopened, id, Purpose::Final).vertices[2].y, 1.0);
    let active = WorkerMeshOps::register(&manifest, Box::new(lift)).unwrap();
    assert_eq!(evaluated(&reopened, id, Purpose::Final), raised);
    reopened
        .dispatch(Command::MeshOpSet {
            op,
            values: [("height".into(), json!(4.0))].into_iter().collect(),
        })
        .unwrap();
    assert_eq!(evaluated(&reopened, id, Purpose::Final).vertices[2].y, 5.0);
    drop(active);
    // No visit to the missing-worker state: the new generation invalidates the old result.
    let _new_generation =
        WorkerMeshOps::register(&manifest, Box::new(|call| Ok(call.mesh.positions))).unwrap();
    assert_eq!(evaluated(&reopened, id, Purpose::Final).vertices[2].y, 1.0);
}

#[test]
fn kit_meshop_bulk_invalid_reply_passes_the_input_through() {
    let manifest = contract("brokenLift");
    let _active = WorkerMeshOps::register(
        &manifest,
        Box::new(|call| {
            let mut points = call.mesh.positions;
            match call.values["height"].as_f64().unwrap() {
                1.0 => {
                    points.pop();
                }
                2.0 => points[1][1] = f64::NAN,
                _ => points[0][1] += 1.0,
            }
            Ok(points)
        }),
    )
    .unwrap();
    let (mut e, id) = editor();
    let original = e.scene.item(id).unwrap().mesh.open().clone();
    let op = add(&mut e, id, "brokenLift");
    link_vertical_falloff(&mut e, op);
    for (height, problem) in [
        (1.0, "one position"),
        (2.0, "non-finite"),
        (3.0, "zero weight"),
    ] {
        e.dispatch(Command::MeshOpSet {
            op,
            values: [("height".into(), json!(height))].into_iter().collect(),
        })
        .unwrap();
        let result = e
            .mesh_stack
            .current(&e.scene, e.scene.item(id).unwrap())
            .unwrap();
        assert_eq!(*result.mesh, original);
        assert!(format!("{:?}", result.statuses).contains(problem));
    }
}

#[test]
fn kit_meshop_bulk_selection_masks_the_batch_and_empty_pick_skips_it() {
    use operandi_core::mesh_stack_editor::SelOpEdit;
    use operandi_core::meshop_selection::{SelKind, SelOp};

    let manifest = contract("pickedLift");
    let _active = WorkerMeshOps::register(
        &manifest,
        Box::new(|call| {
            assert_eq!(call.selection, Some([0].as_slice()));
            assert_eq!(call.weights, [1.0, 1.0, 1.0, 0.0]);
            lift(call)
        }),
    )
    .unwrap();
    let (mut e, id) = editor();
    e.set_mesh_data(
        None,
        vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
        Some(vec![vec![0, 1, 2], vec![1, 3, 2]]),
    )
    .unwrap();
    let original = e.scene.item(id).unwrap().mesh.open().clone();
    let op = add(&mut e, id, "pickedLift");
    let by_index = |index: &str| {
        SelOp::new(SelKind::Index {
            index: index.into(),
            made_on: None,
        })
    };
    e.dispatch(Command::MeshOpSelOp {
        op,
        edit: SelOpEdit::Add(by_index("0")),
    })
    .unwrap();
    let shown = evaluated(&e, id, Purpose::Final);
    assert_eq!(shown.vertices[2].y, 3.0);
    assert_eq!(shown.vertices[3], original.vertices[3]);
    e.dispatch(Command::MeshOpSelOp {
        op,
        edit: SelOpEdit::Set(0, by_index("42")),
    })
    .unwrap();
    let result = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    assert_eq!(*result.mesh, original);
    assert!(matches!(
        result.statuses.as_slice(),
        [operandi_core::mesh_stack::OpStatus::Noted(_)]
    ));
}

#[test]
fn kit_meshop_bulk_manifest_keeps_the_worker_and_legacy_forms_separate() {
    let manifest = contract("manifestLift");
    assert_eq!(manifest.meshops.len(), 1);
    for (from, to, message) in [
        (
            "callback = \"lift\"",
            "callback = \"bad name\"",
            "worker callback name",
        ),
        ("effect = \"positions\"", "effect = \"topology\"", "effect"),
        (
            "folder = \"Deform\"",
            "function = \"legacy\"",
            "uses callback",
        ),
    ] {
        let text = MANIFEST.replace(from, to);
        assert!(
            KitContract::parse(&text).unwrap_err().contains(message),
            "{text}"
        );
    }
    let legacy = MANIFEST.replace("api_version = 4", "api_version = 2");
    assert!(operandi_core::kit_manifest::KitManifest::parse(&legacy).is_err());
    let _active = WorkerMeshOps::register(&manifest, Box::new(lift)).unwrap();
    let other = test_manifest("manifestLift").replace(
        "[[meshop]]", "[[meshop]]\nname = \"other\"\nlabel = \"Other\"\neffect = \"positions\"\ncallback = \"lift\"\n\n[[meshop]]",
    );
    let other = KitContract::parse(&other).unwrap();
    assert!(WorkerMeshOps::register(&other, Box::new(lift)).is_err());
    assert!(operandi_core::meshop_types::op_def("test.other.item").is_none());
}

#[test]
fn kit_meshop_bulk_cache_tracks_linked_mesh_and_declared_time() {
    let manifest = test_manifest("linkedLift")
        .replace("selection = true", "selection = true\ntime = true")
        + "\n[[meshop.field]]\nkey = \"source\"\nlabel = \"Source\"\nkind = \"item\"\n";
    let manifest = KitContract::parse(&manifest).unwrap();
    let (mut e, id) = editor();
    operandi_core::command_line::run_line(&mut e, "mesh.new")
        .unwrap()
        .unwrap();
    let source = e.scene.selection.item.unwrap();
    e.set_mesh_data(
        None,
        vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        Some(vec![vec![0, 1, 2]]),
    )
    .unwrap();
    e.scene.item_mut(source).unwrap().transform.translation.x = 2.0;
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let count = runs.clone();
    let _active = WorkerMeshOps::register(
        &manifest,
        Box::new(move |call| {
            let linked = &call.links[0];
            assert_eq!(linked.item, source);
            count.fetch_add(1, Ordering::Relaxed);
            let lift = call.time.unwrap() + linked.mesh.positions[0][0];
            Ok(call
                .mesh
                .positions
                .into_iter()
                .map(|[x, y, z]| [x, y + lift, z])
                .collect())
        }),
    )
    .unwrap();
    let op = add(&mut e, id, "linkedLift");
    e.dispatch(Command::MeshOpSet {
        op,
        values: [("source".into(), json!(source))].into_iter().collect(),
    })
    .unwrap();

    let y = |e: &Editor| evaluated(e, id, Purpose::Final).vertices[0].y;
    assert_eq!(y(&e), 2.0);
    e.scene.item_mut(id).unwrap().name = "Renamed".into();
    assert_eq!(y(&e), 2.0);
    assert_eq!(runs.load(Ordering::Relaxed), 1);
    e.scene.time.current = operandi_core::time_tick::Tick::from_seconds(1.0);
    assert_eq!(y(&e), 3.0);
    e.scene.item_mut(source).unwrap().transform.translation.x = 4.0;
    assert_eq!(y(&e), 5.0);
    assert_eq!(runs.load(Ordering::Relaxed), 3);
}

#[test]
fn kit_meshop_bulk_upgrades_a_saved_legacy_step_after_the_old_kit_is_off() {
    use operandi_core::kits::{kit_manifest::KitManifest, kit_meshop};

    let kit = "test_lift_upgrade";
    let name = "liftUpgrade";
    let original = test_manifest(name).replace("id = \"test\"", &format!("id = {kit:?}"));
    let legacy = original
        .replace("api_version = 4", "api_version = 2")
        .replace("callback = \"lift\"", "function = \"lift\"")
        .replace("effect = \"positions\"\n", "");
    let legacy = KitManifest::parse(&format!("{legacy}\n[python]\n")).unwrap();
    assert!(kit_meshop::register_kit_ops(kit, "Lift", &legacy.meshops).is_empty());
    let (mut editor, item) = editor();
    editor
        .dispatch(Command::MeshOpCreate(kit_meshop::type_id(kit, name)))
        .unwrap();
    let contract = KitContract::parse(&original).unwrap();
    kit_meshop::set_kit_on(kit, true);
    let occupied = WorkerMeshOps::register(&contract, Box::new(lift));
    kit_meshop::set_kit_on(kit, false);
    assert!(occupied.is_err());
    let active = WorkerMeshOps::register(&contract, Box::new(lift)).unwrap();
    assert_eq!(evaluated(&editor, item, Purpose::Final).vertices[0].y, 2.0);
    drop(active);
    assert_eq!(evaluated(&editor, item, Purpose::Final).vertices[0].y, 0.0);
}
