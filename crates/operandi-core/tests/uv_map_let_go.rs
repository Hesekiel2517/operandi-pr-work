//! No UV map selected (rules CUM-20..35).
use glam::{DVec2, DVec3};
use operandi_core::uv_maps::{UvMapEdit, current_map, none_selected, selected_map};
use operandi_core::*;
use serde_json::json;

fn run(e: &mut Editor, line: &str, args: serde_json::Value) -> Result<()> {
    command_exec::run(e, line, args.as_object().unwrap()).map(|_| ())
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

/// A new shape's way into the active mesh, or into a new one.
fn cube(e: &mut Editor) {
    if e.scene.active().is_none() {
        e.dispatch(Command::NewMesh).unwrap();
    }
    let mut mesh = mesh(e).clone();
    let mut new = primitive::segmented_cube(DVec3::ZERO, DVec3::ONE, [1; 3]).unwrap();
    let square = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)];
    let square = square.map(|(u, v)| Some(DVec2::new(u, v))).to_vec();
    let rows = vec![square; new.faces.len()];
    new.uv_maps.insert("Texture".into(), rows);
    primitive::append_geometry(&mut mesh, new).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
}

/// A cube with its Texture map, let go of.
fn let_go() -> Editor {
    let mut e = Editor::default();
    cube(&mut e);
    assert_eq!(selected_map(mesh(&e)).as_deref(), Some("Texture"));
    e.dispatch(Command::UvMap(UvMapEdit::LetGo)).unwrap();
    assert!(none_selected(mesh(&e)));
    e
}

#[test]
fn letting_go_is_one_undo_step_and_the_map_stays() {
    let mut e = Editor::default();
    cube(&mut e);
    let steps = e.history.undo.len();
    let uvs = mesh(&e).uv_maps.clone();
    run(&mut e, "operandi.uvMap.select", json!({})).unwrap();
    assert_eq!(selected_map(mesh(&e)), None);
    assert_eq!(mesh(&e).uv_maps, uvs);
    assert_eq!(e.history.undo.len(), steps + 1);
    // Again: nothing to do, no step.
    run(&mut e, "operandi.uvMap.select", json!({})).unwrap();
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(selected_map(mesh(&e)).as_deref(), Some("Texture"));
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(selected_map(mesh(&e)), None);
    // A click selects it again, though it is the one tools fall back to.
    e.dispatch(Command::UvMap(UvMapEdit::Select("Texture".into())))
        .unwrap();
    assert_eq!(selected_map(mesh(&e)).as_deref(), Some("Texture"));
}

#[test]
fn it_stays_that_way_over_saving_other_meshes_and_list_edits() {
    // CUM-35.
    let mut e = let_go();
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    assert!(none_selected(&e.scene.item(first).unwrap().mesh));
    let mut e = let_go();
    let file = format!("operandi-uv-let-go-{}.opscene", std::process::id());
    let path = std::env::temp_dir().join(file);
    persistence::save(&path, &e.scene).unwrap();
    let scene = persistence::load(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(none_selected(&scene.active().unwrap().mesh));
    e.dispatch(Command::UvMap(UvMapEdit::Rename {
        from: "Texture".into(),
        to: "Iris".into(),
    }))
    .unwrap();
    assert!(none_selected(mesh(&e)));
    e.dispatch(Command::UvMap(UvMapEdit::Delete(vec!["Iris".into()])))
        .unwrap();
    assert_eq!(selected_map(mesh(&e)), None);
}

#[test]
fn commands_on_the_selected_maps_uvs_are_refused() {
    // CUM-31.
    let mut e = let_go();
    e.scene.selection.mode = Mode::Polygon;
    let (steps, before) = (e.history.undo.len(), mesh(&e).clone());
    for (line, args) in [
        ("operandi.uv.copy", json!({})),
        ("operandi.uv.delete", json!({})),
        ("operandi.uv.fit", json!({})),
        ("uv.pack", json!({})),
    ] {
        let why = run(&mut e, line, args).unwrap_err();
        assert!(why.contains("No UV map is selected"), "{line}: {why}");
    }
    assert_eq!(e.history.undo.len(), steps);
    assert_eq!(mesh(&e), &before);
}

#[test]
fn unwrap_fills_texture_and_leaves_none_selected() {
    // CUM-32.
    let mut e = let_go();
    let before = mesh(&e).uv_maps["Texture"].clone();
    e.dispatch(Command::UvUnwrap(Default::default())).unwrap();
    assert_ne!(mesh(&e).uv_maps["Texture"], before);
    assert_eq!(mesh(&e).uv_maps.len(), 1);
    assert!(none_selected(mesh(&e)));
}

#[test]
fn a_new_cube_selects_texture_again() {
    // CUM-34.
    let mut e = let_go();
    let faces = mesh(&e).faces.len();
    cube(&mut e);
    let filled = |m: &Mesh| m.uv_maps["Texture"].iter().flatten().all(Option::is_some);
    let m = mesh(&e);
    assert_eq!(m.faces.len(), faces * 2, "into the same mesh");
    assert!(filled(m));
    assert_eq!(selected_map(m).as_deref(), Some("Texture"));
    // What UVs are made in, with none selected.
    assert_eq!(current_map(mesh(&let_go())).as_deref(), Some("Texture"));
}
