//! The active meshes the views keep ready to edit
//! (`Scene::ready_to_edit_meshes`): all of them, unless a great deal is
//! selected.
use glam::DVec3;
use operandi_core::last_mesh::READY_TO_EDIT_POLYGONS;
use operandi_core::*;

/// A mesh of `polygons` triangles (all on the same three points: only
/// the count matters here).
fn mesh(polygons: usize) -> Mesh {
    let triangle = Face {
        vertices: vec![0, 1, 2],
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
        faces: vec![triangle; polygons].into(),
        ..Default::default()
    }
}

/// A scene of meshes of these sizes, all selected, the first the primary.
fn all_selected(sizes: &[usize]) -> (Scene, Vec<u64>) {
    let mut scene = Scene::default();
    let mut ids = Vec::new();
    for &size in sizes {
        scene.new_mesh().unwrap();
        let item = scene.items.last_mut().unwrap();
        item.mesh = mesh(size).into();
        ids.push(item.id);
    }
    scene.select_item(Some(ids[0]));
    scene.selection.also = ids[1..].to_vec().into();
    (scene, ids)
}

#[test]
fn a_few_selected_meshes_are_all_ready() {
    let (scene, ids) = all_selected(&[10, 2000, 30]);
    let mut ready = scene.ready_to_edit_meshes();
    ready.sort_unstable();
    assert_eq!(ready, ids);
    assert_eq!(scene.shown_active_meshes().len(), 3);
}

#[test]
fn a_great_deal_selected_keeps_the_primary_and_what_fits() {
    let half = READY_TO_EDIT_POLYGONS / 2;
    // The primary, one that fits beside it, one that doesn't, a small one
    // that still does.
    let (scene, ids) = all_selected(&[half, half - 100, half, 100]);
    assert_eq!(
        scene.ready_to_edit_meshes(),
        vec![ids[0], ids[1], ids[3]],
        "in selection order, the primary first"
    );
    // Every one of them still draws as active.
    assert_eq!(scene.shown_active_meshes().len(), 4);
}

#[test]
fn one_huge_mesh_being_edited_is_always_ready() {
    let (scene, ids) = all_selected(&[READY_TO_EDIT_POLYGONS + 1, 10]);
    assert_eq!(scene.ready_to_edit_meshes(), vec![ids[0]]);
    let (scene, ids) = all_selected(&[READY_TO_EDIT_POLYGONS + 1]);
    assert_eq!(scene.ready_to_edit_meshes(), ids);
}
