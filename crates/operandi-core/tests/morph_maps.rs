//! Morph maps: making, picking, editing through, drawing, Apply Morph,
//! Set Value and Clear (SPEC-MORPHS v1.1; cases-morphs.json MRF-CASE-xx on
//! the spec's 1 × 1 × 1 cube, points numbered as in the spec).
use glam::DVec3;
use operandi_core::evaluate::Purpose;
use operandi_core::morph_maps::MorphKind;
use operandi_core::*;

const CUBE: [[f64; 3]; 8] = [
    [-0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5],
    [0.5, -0.5, 0.5],
    [-0.5, -0.5, 0.5],
    [-0.5, 0.5, -0.5],
    [0.5, 0.5, -0.5],
    [0.5, 0.5, 0.5],
    [-0.5, 0.5, 0.5],
];

fn cube_mesh() -> Mesh {
    let faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    Mesh {
        vertices: CUBE.iter().map(|p| DVec3::from_array(*p)).collect(),
        faces: faces
            .iter()
            .map(|f| Face {
                vertices: f.to_vec(),
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    }
}

fn cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = cube_mesh().into();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn base_is_cube(e: &Editor) {
    let want: Vec<DVec3> = CUBE.iter().map(|p| DVec3::from_array(*p)).collect();
    assert_eq!(mesh(e).vertices, want, "the base points stay put");
}

/// Morph `name`'s value on every point (`None` = no value).
fn values(e: &Editor, name: &str) -> Vec<Option<DVec3>> {
    let m = mesh(e);
    let map = &m.attributes.relative_morphs[name];
    (0..m.vertices.len() as u32)
        .map(|v| map.get(&v).copied())
        .collect()
}

fn close(a: Option<DVec3>, b: [f64; 3]) -> bool {
    a.is_some_and(|a| a.abs_diff_eq(DVec3::from_array(b), 1e-9))
}

fn new_morph(e: &mut Editor, name: &str, kind: MorphKind) {
    e.dispatch(Command::NewMorph {
        name: name.into(),
        kind,
    })
    .unwrap();
}

fn pick(e: &mut Editor, names: &[&str]) {
    e.dispatch(Command::PickMorphs(
        names.iter().map(|n| n.to_string()).collect(),
    ))
    .unwrap();
}

fn select_points(e: &mut Editor, points: &[u32]) {
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = points.to_vec().into();
}

/// The Move tool on the selected points, by `delta`, dropped.
fn move_points(e: &mut Editor, points: &[u32], delta: [f64; 3]) {
    select_points(e, points);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::from_array(delta);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

#[test]
fn case_01_a_new_relative_morph_is_empty_and_takes_a_move() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    assert!(values(&e, "M").iter().all(Option::is_none), "MRF-11");
    pick(&mut e, &["M"]);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    base_is_cube(&e);
    let m = values(&e, "M");
    assert!(close(m[6], [0., 0.25, 0.]));
    assert!(
        m.iter().enumerate().all(|(v, x)| v == 6 || x.is_none()),
        "MRF-14"
    );
}

#[test]
fn case_02_two_moves_add_up() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    move_points(&mut e, &[6], [0.1, 0., 0.]);
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0.1, 0.25, 0.]));
}

#[test]
fn case_03_moving_back_stores_a_zero() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    move_points(&mut e, &[6], [0., -0.25, 0.]);
    assert!(close(values(&e, "M")[6], [0., 0., 0.]), "MRF-03: kept");
}

#[test]
fn case_04_base_edits_leave_relative_offsets_alone() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    pick(&mut e, &[]);
    move_points(&mut e, &[6], [1., 0., 0.]);
    assert_eq!(mesh(&e).vertices[6], DVec3::new(1.5, 0.5, 0.5));
    assert!(close(values(&e, "M")[6], [0., 0.25, 0.]), "MRF-16");
}

#[test]
fn case_05_absolute_morph_starts_at_the_points_and_stores_positions() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    for (v, p) in values(&e, "A").into_iter().enumerate() {
        assert!(close(p, CUBE[v]), "MRF-11: point {v}");
    }
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    base_is_cube(&e);
    assert!(close(values(&e, "A")[6], [0.5, 0.75, 0.5]));
    pick(&mut e, &[]);
    move_points(&mut e, &[6], [1., 0., 0.]);
    assert_eq!(mesh(&e).vertices[6], DVec3::new(1.5, 0.5, 0.5));
    assert!(close(values(&e, "A")[6], [0.5, 0.75, 0.5]), "MRF-16");
}

#[test]
fn case_11_tools_work_on_the_morphed_points() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    select_points(&mut e, &[6, 7]);
    e.dispatch(Command::Activate(Tool::Scale)).unwrap();
    e.dispatch(Command::SetActionCenter(DVec3::ZERO)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    // The Scale tool reads its factors from `delta`.
    p.delta = DVec3::new(1., 2., 1.);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    base_is_cube(&e);
    let m = values(&e, "M");
    assert!(close(m[6], [0., 1., 0.]), "{:?}", m[6]);
    assert!(close(m[7], [0., 0.5, 0.]), "{:?}", m[7]);
}

#[test]
fn case_12_13_edits_go_to_the_first_picked_morph() {
    for (order, edited, other) in [(["M", "N"], "M", "N"), (["N", "M"], "N", "M")] {
        let mut e = cube();
        new_morph(&mut e, "M", MorphKind::Relative);
        new_morph(&mut e, "N", MorphKind::Relative);
        pick(&mut e, &order);
        move_points(&mut e, &[6], [0., 0.25, 0.]);
        assert!(close(values(&e, edited)[6], [0., 0.25, 0.]));
        assert!(values(&e, other).iter().all(Option::is_none));
    }
}

#[test]
fn undo_takes_the_morph_edit_back_and_redo_restores_it() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    e.dispatch(Command::Undo).unwrap();
    base_is_cube(&e);
    assert!(values(&e, "M")[6].is_none());
    e.dispatch(Command::Redo).unwrap();
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0., 0.25, 0.]));
}

#[test]
fn cancel_leaves_the_morph_as_it_was() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    select_points(&mut e, &[6]);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::Y;
    e.dispatch(Command::Preview(p)).unwrap();
    assert!(
        close(values(&e, "M")[6], [0., 1., 0.]),
        "the preview writes the morph"
    );
    base_is_cube(&e);
    e.dispatch(Command::Cancel).unwrap();
    assert!(values(&e, "M")[6].is_none());
}

#[test]
fn views_and_picking_show_the_picked_morph_and_renders_the_base() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    let shown = |e: &Editor, purpose| e.evaluated(purpose).active().unwrap().mesh.vertices[6];
    let morphed = DVec3::new(0.5, 0.75, 0.5);
    assert_eq!(shown(&e, Purpose::Pick), morphed);
    assert_eq!(shown(&e, Purpose::Display { base_edit: None }), morphed);
    assert_eq!(
        shown(&e, Purpose::Final),
        DVec3::splat(0.5),
        "renders read the base"
    );
    pick(&mut e, &[]);
    assert_eq!(shown(&e, Purpose::Pick), DVec3::splat(0.5), "MRF-22");
}

#[test]
fn case_06_apply_morph_into_the_base() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    pick(&mut e, &[]);
    e.dispatch(Command::ApplyMorph {
        source: "M".into(),
        amount: 0.5,
    })
    .unwrap();
    assert_eq!(mesh(&e).vertices[6], DVec3::new(0.5, 0.625, 0.5));
    assert!(
        close(values(&e, "M")[6], [0., 0.25, 0.]),
        "source unchanged"
    );
}

#[test]
fn case_07_apply_morph_into_the_picked_relative_morph() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    new_morph(&mut e, "T", MorphKind::Relative);
    move_points(&mut e, &[5], [0., 0., 0.5]);
    e.dispatch(Command::ApplyMorph {
        source: "M".into(),
        amount: 2.,
    })
    .unwrap();
    base_is_cube(&e);
    let t = values(&e, "T");
    assert!(close(t[5], [0., 0., 0.5]));
    assert!(close(t[6], [0., 0.5, 0.]));
}

#[test]
fn case_15_apply_absolute_morph_into_the_base() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    pick(&mut e, &[]);
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.5,
    })
    .unwrap();
    assert_eq!(mesh(&e).vertices[6], DVec3::new(0.5, 0.75, 0.5));
    assert_eq!(mesh(&e).vertices[5], DVec3::from_array(CUBE[5]));
    assert!(close(values(&e, "A")[6], [0.5, 1., 0.5]));
}

#[test]
fn case_16_apply_relative_morph_into_the_picked_absolute_morph() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    new_morph(&mut e, "A", MorphKind::Absolute);
    e.dispatch(Command::ApplyMorph {
        source: "M".into(),
        amount: 1.,
    })
    .unwrap();
    assert!(close(values(&e, "A")[6], [0.5, 0.75, 0.5]));
    assert!(close(values(&e, "A")[5], CUBE[5]));
}

#[test]
fn case_51_absolute_into_the_picked_relative_morph_adds_the_moves() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    new_morph(&mut e, "M", MorphKind::Relative);
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.5,
    })
    .unwrap();
    let m = values(&e, "M");
    assert!(close(m[6], [0., 0.25, 0.]), "MRF-D01");
    assert!(m.iter().enumerate().all(|(v, x)| v == 6 || x.is_none()));
    base_is_cube(&e);
}

#[test]
fn case_61_absolute_into_the_picked_absolute_morph_moves_toward_it() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    new_morph(&mut e, "T", MorphKind::Absolute);
    move_points(&mut e, &[6, 7], [0.2, 0., 0.]);
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.25,
    })
    .unwrap();
    // MRF-30: T += Amount × (S − T). (Point 7 waits on research: the
    // case keeps it, the rule as written moves it toward A's value.)
    assert!(close(values(&e, "T")[6], [0.65, 0.625, 0.5]));
    base_is_cube(&e);
}

#[test]
fn case_62_a_picked_point_without_a_value_starts_at_its_base() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    new_morph(&mut e, "T", MorphKind::Absolute);
    let id = e.scene.active().unwrap().id;
    let mut mesh = (*e.scene.item(id).unwrap().mesh).clone();
    mesh.attributes
        .relative_morphs
        .get_mut("T")
        .unwrap()
        .remove(&6);
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.5,
    })
    .unwrap();
    assert!(close(values(&e, "T")[6], [0.5, 0.75, 0.5]), "MRF-D04");
    base_is_cube(&e);
}

#[test]
fn case_08_and_17_clear_removes_every_value() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    command_exec::run(
        &mut e,
        "operandi.statistics.clear",
        serde_json::json!({"row": "vertices.map:morph:M"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    assert!(
        mesh(&e).attributes.relative_morphs.contains_key("M"),
        "the map stays"
    );
    assert!(values(&e, "M").iter().all(Option::is_none));
    // MRF-31 for weights too.
    e.dispatch(Command::NewWeightMap {
        name: "W".into(),
        value: Some(1.),
    })
    .unwrap();
    command_exec::run(
        &mut e,
        "operandi.statistics.clear",
        serde_json::json!({"row": "vertices.map:weight:W"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    assert!(mesh(&e).attributes.point_weights["W"].is_empty());
}

#[test]
fn case_18_and_50_set_value() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    select_points(&mut e, &[6, 7]);
    e.dispatch(Command::SetMorphValue {
        axis: 1,
        value: 0.3,
    })
    .unwrap();
    assert!(close(values(&e, "M")[6], [0., 0.3, 0.]));
    assert!(close(values(&e, "M")[7], [0., 0.3, 0.]));
    new_morph(&mut e, "A", MorphKind::Absolute);
    select_points(&mut e, &[6, 7]);
    e.dispatch(Command::SetMorphValue {
        axis: 1,
        value: 0.3,
    })
    .unwrap();
    assert!(close(values(&e, "A")[6], [0.5, 0.3, 0.5]));
    assert!(close(values(&e, "A")[7], [-0.5, 0.3, 0.5]));
    base_is_cube(&e);
}

#[test]
fn script_lines_make_pick_and_apply_morphs() {
    let mut e = cube();
    let run = |e: &mut Editor, name: &str, args: serde_json::Value| {
        command_exec::run(e, name, args.as_object().unwrap())
    };
    run(
        &mut e,
        "vertMap.new",
        serde_json::json!({"name": "M", "type": "morf"}),
    )
    .unwrap();
    run(
        &mut e,
        "vertMap.new",
        serde_json::json!({"name": "A", "type": "spot"}),
    )
    .unwrap();
    assert!(mesh(&e).attributes.absolute_morphs.contains("A"));
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"name": "M", "type": "morf", "mode": "set"}),
    )
    .unwrap();
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"name": "A", "type": "morf", "mode": "add"}),
    )
    .unwrap();
    assert_eq!(e.picked_morphs, ["M", "A"]);
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"name": "M", "type": "morf", "mode": "remove"}),
    )
    .unwrap();
    assert_eq!(e.picked_morphs, ["A"]);
    select_points(&mut e, &[6]);
    run(
        &mut e,
        "operandi.morph.setValue",
        serde_json::json!({"axis": 0, "value": 2}),
    )
    .unwrap();
    assert!(close(values(&e, "A")[6], [2., 0.5, 0.5]));
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"type": "morf"}),
    )
    .unwrap();
    assert!(e.picked_morphs.is_empty());
    run(
        &mut e,
        "operandi.morph.apply",
        serde_json::json!({"source": "A", "amount": 1}),
    )
    .unwrap();
    assert_eq!(mesh(&e).vertices[6], DVec3::new(2., 0.5, 0.5));
}

#[test]
fn absolute_morphs_survive_save_and_reopen() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    let bytes = persistence::encode(&e.scene).unwrap();
    let reopened = persistence::decode(&bytes).unwrap();
    let m = &reopened.active().unwrap().mesh;
    assert!(m.attributes.absolute_morphs.contains("A"));
    assert_eq!(
        m.attributes.relative_morphs["A"][&6],
        DVec3::new(0.5, 0.75, 0.5)
    );
}

#[test]
fn mrf_04_a_mesh_can_hold_more_than_64_morphs() {
    let mut e = cube();
    for n in 0..100 {
        new_morph(&mut e, &format!("M{n}"), MorphKind::Relative);
    }
    assert_eq!(mesh(&e).attributes.relative_morphs.len(), 100);
    e.scene.validate().unwrap();
}

#[test]
fn a_sculpt_stroke_writes_the_picked_morph() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    let id = e.scene.active().unwrap().id;
    e.dispatch(Command::SculptStroke(Box::new(SculptEdit {
        label: "Push Stroke".into(),
        items: vec![sculpt::SculptItemEdit {
            item: id,
            points: vec![(6, DVec3::new(0.5, 0.75, 0.5))],
        }],
    })))
    .unwrap();
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0., 0.25, 0.]));
}

#[test]
fn case_25_26_a_new_point_goes_into_the_base_with_no_morph_value() {
    for picked in ["M", "A"] {
        let mut e = cube();
        new_morph(&mut e, "M", MorphKind::Relative);
        move_points(&mut e, &[6], [0., 0.25, 0.]);
        new_morph(&mut e, "A", MorphKind::Absolute);
        pick(&mut e, &[picked]);
        e.dispatch(Command::NewVertex(DVec3::new(0., 2., 0.)))
            .unwrap();
        let m = mesh(&e);
        assert_eq!(m.vertices.len(), 9);
        assert_eq!(m.vertices[8], DVec3::new(0., 2., 0.), "MRF-17: in the base");
        assert!(
            values(&e, "M")[8].is_none() && values(&e, "A")[8].is_none(),
            "MRF-43"
        );
        assert!(close(values(&e, "M")[6], [0., 0.25, 0.]));
    }
}
