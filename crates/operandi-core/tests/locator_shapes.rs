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
use operandi_core::item_common::ItemCommonEdit;
use operandi_core::item_extras::{DrawOptions, ExtraEdit, WireColor};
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

fn draw_options(scene: &Scene, id: u64) -> Option<&DrawOptions> {
    scene.item(id).unwrap().common.extras.draw_options.as_ref()
}

fn edit_draw(e: &mut Editor, items: Vec<u64>, edit: ExtraEdit) -> Result<()> {
    e.dispatch(Command::EditItemCommon {
        items,
        edit: ItemCommonEdit::Extra(edit),
    })
}

#[test]
fn locator_fill_channels_edit_query_and_undo() {
    let mut e = Editor::default();
    let id = add(&mut e, AddItemKind::Locator);
    line(&mut e, &format!("item.channel drawOptions true item:{id}")).unwrap();
    assert_eq!(draw_options(&e.scene, id), Some(&DrawOptions::default()));
    for channel in ["drawOptions", "fill", "fillColor.r"] {
        assert!(!animation::keyable(&e.scene, id, channel));
    }

    for mode in WireColor::ALL {
        let label = mode.label();
        line(&mut e, &format!("item.channel fill {{{label}}} item:{id}")).unwrap();
        assert_eq!(draw_options(&e.scene, id).unwrap().fill, mode);
    }
    line(
        &mut e,
        &format!("item.channel fillColor 0.25,0.5,0.75 item:{id}"),
    )
    .unwrap();
    assert_eq!(
        draw_options(&e.scene, id).unwrap().fill_color,
        [0.25, 0.5, 0.75]
    );
    let query = line(&mut e, &format!("item.channel fillColor ? item:{id}")).unwrap();
    assert_eq!(query.as_deref(), Some("0.25,0.5,0.75"));

    e.dispatch(Command::Undo).unwrap();
    assert_eq!(draw_options(&e.scene, id).unwrap().fill_color, [1.; 3]);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(
        draw_options(&e.scene, id).unwrap().fill_color,
        [0.25, 0.5, 0.75]
    );
    line(&mut e, &format!("item.channel drawOptions false item:{id}")).unwrap();
    assert!(draw_options(&e.scene, id).is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        draw_options(&e.scene, id).unwrap().fill,
        WireColor::BackgroundDark
    );
    assert_eq!(
        draw_options(&e.scene, id).unwrap().fill_color,
        [0.25, 0.5, 0.75]
    );
}

#[test]
fn locator_fill_multi_edit_is_atomic_and_undoable() {
    let mut e = Editor::default();
    let locator = add(&mut e, AddItemKind::Locator);
    let group = add(&mut e, AddItemKind::GroupLocator);
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = e.scene.selection.item.unwrap();
    edit_draw(&mut e, vec![locator, mesh], ExtraEdit::DrawOptions(true)).unwrap();
    let before = e.scene.clone();
    for (items, edit) in [
        (vec![], ExtraEdit::Fill(WireColor::User)),
        (vec![locator, group], ExtraEdit::Fill(WireColor::User)),
        (vec![locator, mesh], ExtraEdit::Fill(WireColor::User)),
        (vec![locator], ExtraEdit::FillColor([0., 0., 1.1])),
    ] {
        assert!(edit_draw(&mut e, items, edit).is_err());
        assert_eq!(e.scene, before);
    }
    edit_draw(&mut e, vec![group], ExtraEdit::DrawOptions(true)).unwrap();
    edit_draw(
        &mut e,
        vec![locator, group],
        ExtraEdit::Fill(WireColor::User),
    )
    .unwrap();
    for id in [locator, group] {
        assert_eq!(draw_options(&e.scene, id).unwrap().fill, WireColor::User);
    }
    e.dispatch(Command::Undo).unwrap();
    for id in [locator, group] {
        assert_eq!(draw_options(&e.scene, id).unwrap().fill, WireColor::Default);
    }
}

#[test]
fn locator_fill_settings_are_optional_and_versioned() {
    let mut e = Editor::default();
    let id = add(&mut e, AddItemKind::GroupLocator);
    edit_draw(&mut e, vec![id], ExtraEdit::DrawOptions(true)).unwrap();
    edit_draw(
        &mut e,
        vec![id],
        ExtraEdit::Wireframe(WireColor::BackgroundDark),
    )
    .unwrap();
    let old = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!old.contains("\"version\": 111"));
    assert!(!old.contains("\"fill\"") && !old.contains("\"fill_color\""));
    let reopened = persistence::decode(old.as_bytes()).unwrap();
    assert_eq!(draw_options(&reopened, id), draw_options(&e.scene, id));

    edit_draw(&mut e, vec![id], ExtraEdit::FillColor([0.25, 0.5, 0.75])).unwrap();
    // Keep a custom RGB even while the current mode leaves it unused.
    let saved = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(saved.contains("\"version\": 111"));
    assert_eq!(persistence::decode(saved.as_bytes()).unwrap(), e.scene);
    edit_draw(&mut e, vec![id], ExtraEdit::Fill(WireColor::User)).unwrap();
    let saved = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(persistence::decode(saved.as_bytes()).unwrap(), e.scene);
    let mislabeled = saved.replacen("\"version\": 111", "\"version\": 110", 1);
    assert!(persistence::decode(mislabeled.as_bytes()).is_err());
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
