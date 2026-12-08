//! Compare the view used during a drag with an independent full rebuild.
use super::*;
use speed_tests::big_uv_grid;
use std::rc::Rc;

fn matches_rebuild(item: &operandi_core::Item) -> Rc<uv_cache::UvData> {
    let cached = uv_cache::uv_data(item, "Texture");
    let fresh = uv_geometry(&item.mesh, "Texture");
    assert_eq!(cached.geometry.polygons, fresh.polygons);
    assert_eq!(cached.geometry.wire, fresh.wire);
    assert_eq!(cached.geometry.seams, fresh.seams);
    assert_eq!(cached.geometry.wire_starts, fresh.wire_starts);
    assert_eq!(cached.geometry.seam_starts, fresh.seam_starts);
    for ((_, _, corners), bounds) in fresh.polygons.iter().zip(&cached.bounds) {
        assert_eq!(*bounds, uv_patch::bounds(corners));
    }
    cached
}

#[test]
fn small_uv_edits_reuse_geometry_and_match_rebuilt_seams_and_picks() {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let item = app.editor.scene.active_mut().unwrap();
    item.mesh = big_uv_grid(51).into();
    let face = item.mesh.faces.len() - 1;
    let initial = matches_rebuild(item);
    let polygon_buffer = initial.geometry.polygons.as_ptr();
    let before_copies = initial.point_copies().to_vec();
    drop(initial);
    let shift = DVec2::new(-0.12, -0.23);
    for uv in item.mesh.uv_maps.get_mut("Texture").unwrap()[face]
        .iter_mut()
        .flatten()
    {
        *uv += shift;
    }
    let moved = matches_rebuild(item);
    assert_eq!(moved.geometry.polygons.as_ptr(), polygon_buffer);
    assert_ne!(moved.point_copies(), before_copies);
    assert_eq!(
        moved.point_copies(),
        uv_partners::point_copies(&moved.geometry)
    );
    drop(moved);
    // Pull one interior corner away from the other three on its point,
    // then sew it back. Both changes alter the number of wire segments.
    let original = item.mesh.uv_maps["Texture"][0][2];
    item.mesh.uv_maps.get_mut("Texture").unwrap()[0][2] = original.map(|p| p + shift);
    matches_rebuild(item);
    item.mesh.uv_maps.get_mut("Texture").unwrap()[0][2] = original;
    matches_rebuild(item);
    // A partially mapped polygon disappears from both rendering and picking.
    item.mesh.uv_maps.get_mut("Texture").unwrap()[0][2] = None;
    matches_rebuild(item);
}
