//! The transform tools' Duplicate Mode (#184, IT-PHY-04): what a Ctrl+Shift
//! handle drag copies before it drags. Acceptance criteria:
//!
//! 1. Duplicate copies every selected item in place; the copies are
//!    selected (the primary item's copy primary), the originals unchanged.
//! 2. Instance makes a Mesh Instance of each selected mesh item; an item
//!    that can't be instanced (a locator) is copied.
//! 3. Nothing selected is refused and leaves the scene as it was.
//! 4. One undo step; Undo takes every copy away.
//! 5. The mode is remembered for the session: a transform tool started
//!    later starts with the last one picked.
use glam::DVec3;
use operandi_core::item_list::AddItemKind;
use operandi_core::transform_duplicate::TransformDuplicate;
use operandi_core::*;

/// Items mode with a mesh item and a Group Locator, both selected (the
/// mesh primary).
fn two_items() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::new(1., 0., 0.), DVec3::ONE, 0)
        .unwrap()
        .into();
    let mesh = e.scene.items[0].id;
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::AddItem(AddItemKind::GroupLocator))
        .unwrap();
    let locator = e.scene.items.last().unwrap().id;
    e.scene.select_item(Some(mesh));
    e.scene.selection.also = vec![locator].into();
    (e, mesh, locator)
}

#[test]
fn duplicate_copies_every_selected_item() {
    let (mut e, mesh, locator) = two_items();
    let before = e.scene.items.clone();
    let steps = e.history.undo.len();
    e.dispatch(Command::DuplicateForDrag(TransformDuplicate::Duplicate))
        .unwrap();
    assert_eq!(e.scene.items.len(), 4);
    assert_eq!(&e.scene.items[..2], &before[..], "the originals stay");
    let (a, b) = (&e.scene.items[2], &e.scene.items[3]);
    assert_eq!(e.scene.selection.item, Some(a.id));
    assert_eq!(e.scene.selection.also, vec![b.id]);
    assert_eq!(a.instance_of, None);
    assert_eq!(a.mesh, before[0].mesh);
    assert!(b.locator.is_some());
    assert_eq!(a.name, format!("{} (2)", before[0].name));
    assert!(a.id != mesh && b.id != locator);
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Duplicate Items");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items, before);
}

#[test]
fn instance_makes_instances_of_the_meshes() {
    let (mut e, mesh, _) = two_items();
    e.dispatch(Command::DuplicateForDrag(TransformDuplicate::Instance))
        .unwrap();
    assert_eq!(e.scene.items.len(), 4);
    let (a, b) = (&e.scene.items[2], &e.scene.items[3]);
    assert_eq!(a.instance_of, Some(mesh));
    assert_eq!(a.mesh, e.scene.items[0].mesh);
    assert_eq!(b.instance_of, None, "a locator is copied");
    assert!(b.locator.is_some());
    // An instance of the instance points at the first source.
    e.scene.selection.also.clear();
    e.dispatch(Command::DuplicateForDrag(TransformDuplicate::Instance))
        .unwrap();
    assert_eq!(e.scene.items.last().unwrap().instance_of, Some(mesh));
}

#[test]
fn nothing_selected_is_refused() {
    let (mut e, _, _) = two_items();
    e.scene.select_item(None);
    e.scene.selection.also.clear();
    let scene = e.scene.clone();
    for mode in TransformDuplicate::ALL {
        assert!(e.dispatch(Command::DuplicateForDrag(mode)).is_err());
        assert_eq!(e.scene, scene);
    }
}

#[test]
fn the_mode_sticks_across_transform_tools() {
    let (mut e, _, _) = two_items();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    assert_eq!(p.transform_duplicate, TransformDuplicate::Duplicate);
    p.transform_duplicate = TransformDuplicate::Instance;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    for tool in [Tool::Rotate, Tool::Scale, Tool::Transform, Tool::Move] {
        e.dispatch(Command::Activate(tool)).unwrap();
        assert_eq!(
            e.session.live.as_ref().unwrap().params.transform_duplicate,
            TransformDuplicate::Instance,
            "{tool:?}"
        );
        e.dispatch(Command::Drop).unwrap();
    }
}
