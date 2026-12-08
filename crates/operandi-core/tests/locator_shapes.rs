//! Locators and locator shapes (LS-01..LS-08, issue #148). Acceptance
//! criteria:
//!
//! 1. Add Item > Locator (`item.create locator`) makes a transform-only
//!    "Locator" (" (2)" on a clash) that never renders; one undo step.
//! 2. A new Locator and a Group Locator have every LS-03 default (Display
//!    Size 0, Shape Default, Replace, Box, Solid on, Align off, Z, Offset
//!    0, Size 1 m, Radius 0.5 m).
//! 3. Each edit is one undo step; undo and redo restore it; the same
//!    settings again, a bad value, a mesh or a locked locator are refused
//!    with no step.
//! 4. Shape Default then Custom keeps the custom values (LS-03).
//! 5. Save/reopen keeps every setting at native version 90; untouched
//!    defaults save as nothing, so an old scene's Group Locator opens with
//!    the defaults and keeps its older version; a file claiming an older
//!    version with a Locator is refused.
//! 6. Scripts reach the settings by their LS-03 names (`item.channel`).
use glam::DVec3;
use operandi_core::item_list::AddItemKind;
use operandi_core::locator_shape::{CustomShape, DrawShape, LocatorShape, ShapeStyle};
use operandi_core::*;

fn add(e: &mut Editor, kind: AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

fn shape(e: &Editor, id: u64) -> LocatorShape {
    e.scene.item(id).unwrap().locator_shape()
}

fn set(e: &mut Editor, id: u64, s: LocatorShape) -> Result<()> {
    e.dispatch(Command::EditLocatorShape {
        item: id,
        shape: Box::new(s),
    })
}

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a command line")
}

#[test]
fn add_item_makes_a_plain_locator() {
    let mut e = Editor::default();
    let one = add(&mut e, AddItemKind::Locator);
    let two = add(&mut e, AddItemKind::Locator);
    let item = e.scene.item(one).unwrap();
    assert!(item.is_plain_locator() && !item.is_group_locator() && !item.is_mesh());
    assert_eq!(item.name, "Locator");
    assert_eq!(e.scene.item(two).unwrap().name, "Locator (2)");
    assert_eq!(item_query::kind(e.scene.item(one).unwrap()), "locator");
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(two).is_none());
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(two).is_some());
    // The script name makes one too.
    line(&mut e, "item.create locator").unwrap();
    assert!(e.scene.active().unwrap().is_plain_locator());
}

#[test]
fn locators_and_group_locators_start_with_the_defaults() {
    let mut e = Editor::default();
    for kind in [AddItemKind::Locator, AddItemKind::GroupLocator] {
        let id = add(&mut e, kind);
        let s = shape(&e, id);
        assert_eq!(s, LocatorShape::default());
        assert_eq!(s.display_size, 0.0);
        assert_eq!(s.draw_shape, DrawShape::Default);
        assert_eq!(s.style, ShapeStyle::Replace);
        assert_eq!(s.shape, CustomShape::Box);
        assert!(s.solid && !s.align);
        assert_eq!(
            (s.axis, s.offset, s.size, s.radius),
            (2, [0.0; 3], [1.0; 3], 0.5)
        );
        assert!(e.scene.item(id).unwrap().common.locator_shape.is_none());
    }
}

#[test]
fn each_edit_is_one_undo_step() {
    let mut e = Editor::default();
    let id = add(&mut e, AddItemKind::Locator);
    let mut s = shape(&e, id);
    s.draw_shape = DrawShape::Custom;
    s.shape = CustomShape::Cone;
    s.radius = 2.0;
    set(&mut e, id, s.clone()).unwrap();
    assert_eq!(shape(&e, id), s);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(shape(&e, id), LocatorShape::default());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(shape(&e, id), s);
    // The same settings, a bad value, and a mesh are refused.
    assert!(set(&mut e, id, s.clone()).is_err());
    let mut bad = s.clone();
    bad.radius = -1.0;
    assert!(set(&mut e, id, bad).is_err());
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = e.scene.selection.item.unwrap();
    assert!(set(&mut e, mesh, s.clone()).is_err());
    // Lock (CP-A02) refuses it too.
    e.dispatch(Command::EditItemCommon {
        items: vec![id],
        edit: item_common::ItemCommonEdit::Lock(item_common::Choice::Yes),
    })
    .unwrap();
    let mut other = s.clone();
    other.radius = 3.0;
    assert!(set(&mut e, id, other).is_err());
    assert_eq!(shape(&e, id), s);
}

#[test]
fn shape_default_then_custom_keeps_the_custom_values() {
    let mut e = Editor::default();
    let id = add(&mut e, AddItemKind::GroupLocator);
    let mut s = shape(&e, id);
    s.draw_shape = DrawShape::Custom;
    s.shape = CustomShape::Sphere;
    s.radius = 2.0;
    set(&mut e, id, s.clone()).unwrap();
    s.draw_shape = DrawShape::Default;
    set(&mut e, id, s.clone()).unwrap();
    s.draw_shape = DrawShape::Custom;
    set(&mut e, id, s).unwrap();
    let back = shape(&e, id);
    assert_eq!((back.shape, back.radius), (CustomShape::Sphere, 2.0));
}

#[test]
fn settings_save_and_reopen_at_version_90() {
    let mut e = Editor::default();
    let id = add(&mut e, AddItemKind::Locator);
    let s = LocatorShape {
        display_size: 2.0,
        draw_shape: DrawShape::Custom,
        style: ShapeStyle::Add,
        shape: CustomShape::Rhombus,
        solid: false,
        align: true,
        axis: 0,
        offset: [1.0, -2.0, 3.0],
        size: [0.5, 4.0, 1.5],
        radius: 0.25,
    };
    set(&mut e, id, s.clone()).unwrap();
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(1.0, 2.0, 3.0);
    let bytes = persistence::encode(&e.scene).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("\"version\": 90"), "{}", &text[..200]);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    assert_eq!(back.item(id).unwrap().locator_shape(), s);
    // A file claiming an older version is refused.
    let older = text.replacen("\"version\": 90", "\"version\": 89", 1);
    assert!(persistence::decode(older.as_bytes()).is_err());
}

#[test]
fn an_untouched_group_locator_keeps_its_older_version() {
    let mut e = Editor::default();
    let id = add(&mut e, AddItemKind::GroupLocator);
    let text = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!text.contains("\"version\": 90"));
    assert!(!text.contains("locator_shape"));
    let back = persistence::decode(text.as_bytes()).unwrap();
    assert_eq!(
        back.item(id).unwrap().locator_shape(),
        LocatorShape::default()
    );
    // Setting the defaults back stores nothing again.
    let mut s = shape(&e, id);
    s.display_size = 1.0;
    set(&mut e, id, s).unwrap();
    assert!(e.scene.item(id).unwrap().common.locator_shape.is_some());
    set(&mut e, id, LocatorShape::default()).unwrap();
    assert!(e.scene.item(id).unwrap().common.locator_shape.is_none());
}

#[test]
fn scripts_use_the_ls03_names() {
    let mut e = Editor::default();
    let id = add(&mut e, AddItemKind::Locator);
    for text in [
        format!("item.channel name:size value:2 item:{id}"),
        format!("item.channel name:drawShape value:Custom item:{id}"),
        format!("item.channel name:isStyle value:Add item:{id}"),
        format!("item.channel name:isShape value:Cylinder item:{id}"),
        format!("item.channel name:isSolid value:false item:{id}"),
        format!("item.channel name:isAlign value:true item:{id}"),
        format!("item.channel name:isAxis value:Y item:{id}"),
        format!("item.channel name:isOffset.Y value:0.5 item:{id}"),
        format!("item.channel name:isSize.Y value:3 item:{id}"),
        format!("item.channel name:isRadius value:0.75 item:{id}"),
    ] {
        line(&mut e, &text).unwrap_or_else(|err| panic!("{text}: {err}"));
    }
    let s = shape(&e, id);
    assert_eq!(s.display_size, 2.0);
    assert_eq!(
        (s.draw_shape, s.style),
        (DrawShape::Custom, ShapeStyle::Add)
    );
    assert_eq!(s.shape, CustomShape::Cylinder);
    assert!(!s.solid && s.align);
    assert_eq!(s.axis, 1);
    assert_eq!((s.offset[1], s.size[1], s.radius), (0.5, 3.0, 0.75));
    // Each set was one undo step.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(shape(&e, id).radius, 0.5);
    // A bad value is refused.
    assert!(
        line(
            &mut e,
            &format!("item.channel name:isRadius value:-1 item:{id}")
        )
        .is_err()
    );
}
