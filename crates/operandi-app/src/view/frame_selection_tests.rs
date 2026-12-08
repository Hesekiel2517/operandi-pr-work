//! #164 (Leo, 2026-11-29): Shift+A frames the selection. In Items mode
//! that is every selected item, where it really is (its parents' moves
//! included), and an item with no points frames by its position.
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1200., 800.);

fn shift_a(a: &mut Operandi) {
    let ctx = Context::default();
    draw(a, &ctx, SIZE, vec![Event::PointerMoved(pos2(600., 400.))]);
    for pressed in [true, false] {
        draw(
            a,
            &ctx,
            SIZE,
            vec![Event::Key {
                key: Key::A,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::SHIFT,
            }],
        );
    }
}

/// The 2 m box (centred on its item) under a Group Locator moved to
/// x = 10, and a second Group Locator at z = -8.
fn parented_box() -> (Operandi, u64, u64, u64) {
    let mut a = box_app();
    let boxed = a.editor.scene.selection.item.unwrap();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::GroupLocator,
    ));
    let parent = a.editor.scene.selection.item.unwrap();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::GroupLocator,
    ));
    let lone = a.editor.scene.selection.item.unwrap();
    let scene = &mut a.editor.scene;
    scene.item_mut(parent).unwrap().transform.translation = DVec3::new(10., 0., 0.);
    scene.item_mut(lone).unwrap().transform.translation = DVec3::new(0., 0., -8.);
    scene.item_mut(boxed).unwrap().parent = Some(parent);
    a.run(Command::Mode(Mode::Item));
    (a, boxed, parent, lone)
}

#[test]
fn shift_a_frames_a_child_item_where_it_is() {
    let (mut a, boxed, _, _) = parented_box();
    a.run(Command::SelectItems(vec![boxed]));
    let centre = a
        .editor
        .scene
        .world_matrix(boxed)
        .unwrap()
        .transform_point3(DVec3::ZERO);
    assert!((centre.x - 10.).abs() < 1e-9, "{centre}");
    shift_a(&mut a);
    assert!(
        a.camera.target.distance(centre) < 1e-6,
        "{} vs {centre}: {}",
        a.camera.target,
        a.status
    );
}

#[test]
fn shift_a_frames_every_selected_item_and_point_less_ones() {
    let (mut a, boxed, _, lone) = parented_box();
    // A locator alone: its position.
    a.run(Command::SelectItems(vec![lone]));
    shift_a(&mut a);
    assert!(
        a.camera.target.distance(DVec3::new(0., 0., -8.)) < 1e-6,
        "{}: {}",
        a.camera.target,
        a.status
    );
    // The box and the locator: the middle of both.
    a.run(Command::SelectItems(vec![boxed, lone]));
    shift_a(&mut a);
    let target = a.camera.target;
    assert!(
        (target.x - 5.5).abs() < 1e-6 && (target.z - -3.5).abs() < 1e-6,
        "{target}"
    );
}
