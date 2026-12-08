//! #146: the Items list's transform-target column in Items mode.
use crate::items_tree::{EDIT, ItemKey, spec};
use crate::tree_list::{Cell, Heading};
use crate::*;

/// Two meshes and a Group Locator, apart from each other, in Items mode
/// with the two meshes selected (the first one primary).
fn three_items() -> (Operandi, [u64; 3]) {
    let mut a = Operandi::empty();
    let mut ids = [0; 3];
    for (n, x) in [(0, 0.), (1, 4.)] {
        a.run(Command::NewMesh);
        let item = a.editor.scene.active_mut().unwrap();
        item.transform.translation = DVec3::new(x, 0., 0.);
        ids[n] = item.id;
    }
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::GroupLocator,
    ));
    ids[2] = a.editor.scene.selection.item.unwrap();
    a.editor
        .scene
        .item_mut(ids[2])
        .unwrap()
        .transform
        .translation = DVec3::new(0., 0., 6.);
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItems(vec![ids[0], ids[1]]));
    (a, ids)
}

fn lit(a: &Operandi) -> Vec<u64> {
    a.item_rows()
        .into_iter()
        .filter_map(|row| match (row.key, row.cells.get(EDIT)) {
            (ItemKey::Item(_, id), Some(Cell::Toggle { on: true, .. })) => Some(id),
            _ => None,
        })
        .collect()
}

#[test]
fn items_mode_shows_a_cross_on_every_item() {
    assert_eq!(spec(Mode::Item).columns[EDIT].heading, Heading::Cross);
    assert!(matches!(
        spec(Mode::Polygon).columns[EDIT].heading,
        Heading::Icon(_)
    ));
    let (a, ids) = three_items();
    let rows = a.item_rows();
    for id in ids {
        assert!(
            rows.iter().any(|r| r.key == ItemKey::Item(r_scene(&a), id)
                && matches!(r.cells.get(EDIT), Some(Cell::Toggle { .. }))),
            "item {id} has a cross"
        );
    }
    assert_eq!(lit(&a), [ids[0]]);
}

fn r_scene(a: &Operandi) -> u64 {
    a.scenes.active_tab().id
}

#[test]
fn a_cross_makes_the_target_and_keeps_the_selection() {
    let (mut a, ids) = three_items();
    a.activate(Tool::Move);
    a.make_transform_target(ids[1]);
    let s = &a.editor.scene;
    assert_eq!(s.selection.item, Some(ids[1]));
    let mut selected = s.selected_items();
    selected.sort();
    assert_eq!(selected, [ids[0], ids[1]], "the selection is the same");
    assert_eq!(lit(&a), [ids[1]]);
    // The Move handle went to the new target's pivot.
    assert!(
        a.transform_handle_center().distance(DVec3::new(4., 0., 0.)) < 1e-9,
        "{}",
        a.transform_handle_center()
    );
    // An unselected item joins as the target; the others stay.
    a.make_transform_target(ids[2]);
    let s = &a.editor.scene;
    assert_eq!(s.selection.item, Some(ids[2]));
    assert_eq!(s.selected_items().len(), 3);
}

#[test]
fn component_modes_keep_the_active_mesh_column() {
    let (mut a, ids) = three_items();
    a.run(Command::Mode(Mode::Polygon));
    let rows = a.item_rows();
    let locator = rows
        .iter()
        .find(|r| r.key == ItemKey::Item(r_scene(&a), ids[2]))
        .unwrap();
    assert!(
        matches!(locator.cells.get(EDIT), None | Some(Cell::Empty)),
        "only meshes can be the active mesh"
    );
}
