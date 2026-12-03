//! #447: the Items list's right-click Duplicate, Rename and Parent To /
//! Unparent act on every selected item, as Lock and Editor Color do.
//! Acceptance criteria:
//!
//! 1. Duplicate copies each selected item once, right after its source;
//!    the copies become the selection, the active item's copy active.
//! 2. With one item selected Duplicate still copies just that item.
//! 3. Parent To parents every listed item to the target in one undo step;
//!    Keep Position keeps each one's world position.
//! 4. Unparent puts every listed item back at the top level.
//! 5. A locked item, or a parent that is one of the items, refuses
//!    without changing the scene.
//! 6. Rename gives the first item the name and the others "Name (2)",
//!    "Name (3)", ... in one undo step; an empty name is refused.
use glam::DVec3;
use operandi_core::*;

/// Four meshes, "A".."D", in Item mode; A, B and C selected (A active).
fn scene() -> (Editor, [u64; 4]) {
    let mut e = Editor::default();
    for _ in 0..4 {
        e.dispatch(Command::NewMesh).unwrap();
    }
    for (item, name) in e.scene.items.iter_mut().zip(["A", "B", "C", "D"]) {
        item.name = name.into();
    }
    let ids: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
    let ids = [ids[0], ids[1], ids[2], ids[3]];
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItems(ids[..3].to_vec())).unwrap();
    (e, ids)
}

fn names(e: &Editor) -> Vec<String> {
    e.scene.items.iter().map(|i| i.name.clone()).collect()
}

#[test]
fn duplicate_copies_every_selected_item() {
    let (mut e, [a, ..]) = scene();
    e.dispatch(Command::DuplicateItem).unwrap();
    assert_eq!(
        names(&e),
        ["A", "A (2)", "B", "B (2)", "C", "C (2)", "D"],
        "each copy right after its source"
    );
    let selected = e.scene.selected_items();
    assert_eq!(selected.len(), 3);
    let active = e.scene.active().unwrap();
    assert_eq!(active.name, "A (2)", "the active item's copy is active");
    assert!(!selected.contains(&a));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(names(&e), ["A", "B", "C", "D"], "one undo step");
}

#[test]
fn duplicate_with_one_item_selected_copies_just_it() {
    let (mut e, [_, b, ..]) = scene();
    e.dispatch(Command::SelectItem(Some(b))).unwrap();
    e.dispatch(Command::DuplicateItem).unwrap();
    assert_eq!(names(&e), ["A", "B", "B (2)", "C", "D"]);
    assert_eq!(e.scene.selected_items().len(), 1);
}

#[test]
fn parent_to_parents_every_item_in_one_step() {
    let (mut e, [a, b, c, d]) = scene();
    e.scene.items[3].transform.translation = DVec3::new(5., 0., 0.);
    e.scene.items[1].transform.translation = DVec3::new(1., 0., 0.);
    e.dispatch(Command::SetParents {
        items: vec![a, b, c],
        parent: Some(d),
        keep_position: true,
    })
    .unwrap();
    for id in [a, b, c] {
        assert_eq!(e.scene.item(id).unwrap().parent, Some(d));
    }
    let world_b = e.scene.world_matrix(b).unwrap().w_axis.truncate();
    assert!(
        (world_b - DVec3::new(1., 0., 0.)).length() < 1e-9,
        "kept place"
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(
        e.scene.items.iter().all(|i| i.parent.is_none()),
        "one undo step"
    );

    // Without Keep Position the items keep their transforms and move.
    e.dispatch(Command::SetParents {
        items: vec![a, b],
        parent: Some(d),
        keep_position: false,
    })
    .unwrap();
    let world_b = e.scene.world_matrix(b).unwrap().w_axis.truncate();
    assert!((world_b - DVec3::new(6., 0., 0.)).length() < 1e-9);

    // Unparent puts them all back at the top level.
    e.dispatch(Command::SetParents {
        items: vec![a, b],
        parent: None,
        keep_position: true,
    })
    .unwrap();
    assert!(e.scene.items.iter().all(|i| i.parent.is_none()));
    let world_b = e.scene.world_matrix(b).unwrap().w_axis.truncate();
    assert!((world_b - DVec3::new(6., 0., 0.)).length() < 1e-9);
}

#[test]
fn parenting_refusals_leave_the_scene_alone() {
    let (mut e, [a, b, c, d]) = scene();
    let before = e.scene.clone();
    assert!(
        e.dispatch(Command::SetParents {
            items: vec![a, b],
            parent: Some(b),
            keep_position: false,
        })
        .is_err(),
        "a target can't be its own parent"
    );
    assert_eq!(e.scene, before);
    // With D under C, parenting C to D would loop. A goes first and must
    // not stay parented.
    e.dispatch(Command::SetParents {
        items: vec![d],
        parent: Some(c),
        keep_position: false,
    })
    .unwrap();
    let before = e.scene.clone();
    assert!(
        e.dispatch(Command::SetParents {
            items: vec![a, c],
            parent: Some(d),
            keep_position: false,
        })
        .is_err()
    );
    assert_eq!(e.scene, before, "all or nothing");
    // LCK-05: a locked item keeps its links.
    e.dispatch(Command::EditItemCommon {
        items: vec![b],
        edit: item_common::ItemCommonEdit::Lock(item_common::Choice::Yes),
    })
    .unwrap();
    let before = e.scene.clone();
    assert!(
        e.dispatch(Command::SetParents {
            items: vec![a, b],
            parent: Some(d),
            keep_position: false,
        })
        .is_err()
    );
    assert_eq!(e.scene, before);
}

#[test]
fn rename_numbers_the_items_after_the_first() {
    let (mut e, [a, b, c, _]) = scene();
    e.dispatch(Command::RenameItems {
        items: vec![a, b, c],
        name: " Bolt ".into(),
    })
    .unwrap();
    assert_eq!(names(&e), ["Bolt", "Bolt (2)", "Bolt (3)", "D"]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(names(&e), ["A", "B", "C", "D"], "one undo step");
    // A name another item already has is skipped for the numbered ones.
    e.scene.items[3].name = "Bolt (2)".into();
    e.dispatch(Command::RenameItems {
        items: vec![a, b],
        name: "Bolt".into(),
    })
    .unwrap();
    assert_eq!(names(&e), ["Bolt", "Bolt (3)", "C", "Bolt (2)"]);
    let before = e.scene.clone();
    assert!(
        e.dispatch(Command::RenameItems {
            items: vec![a, b],
            name: "  ".into(),
        })
        .is_err()
    );
    assert_eq!(e.scene, before);
}
