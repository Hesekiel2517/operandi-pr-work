//! #54: several selected channels copied and pasted onto another item's
//! channels, or onto other selected channels, as one undo step.
use glam::DVec3;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::camera_light::LightKind;
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}

/// Two meshes: the first moved to (1, 2, 3) and turned 30° about Y.
fn two_items() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    e.scene.item_mut(a).unwrap().transform.translation = DVec3::new(1., 2., 3.);
    e.scene.item_mut(a).unwrap().transform.rotation = DVec3::new(0., 30., 0.);
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    (e, a, b)
}
fn read(e: &Editor, item: u64, name: &str) -> f64 {
    animation::read(&e.scene, &ChannelKey::new(item, name)).unwrap()
}

#[test]
fn copied_channels_paste_onto_another_item_by_name() {
    let (mut e, a, b) = two_items();
    for name in ["pos.X", "pos.Y", "rot.Y"] {
        ok(
            &mut e,
            &format!("operandi.channel.select channel:{a}:{name} add:true"),
        );
    }
    ok(&mut e, "operandi.channel.copy");
    let undo = e.history.undo.len();
    // Onto item b's channels of the same names.
    ok(
        &mut e,
        &format!("operandi.channel.paste channels:{b}:pos.X,{b}:pos.Y,{b}:rot.Y"),
    );
    assert_eq!(read(&e, b, "pos.X"), 1.);
    assert_eq!(read(&e, b, "pos.Y"), 2.);
    assert_eq!(read(&e, b, "rot.Y"), 30.);
    assert_eq!(read(&e, b, "pos.Z"), 0., "not copied, not touched");
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(read(&e, b, "pos.X"), 0.);
}

#[test]
fn pasting_onto_other_names_goes_in_order_and_nothing_copied_says_so() {
    let (mut e, a, b) = two_items();
    let err = line(
        &mut e,
        &format!("operandi.channel.paste channels:{b}:pos.X"),
    )
    .unwrap_err();
    assert!(err.contains("Copy"), "{err}");
    ok(&mut e, &format!("operandi.channel.copy channels:{a}:pos.Z"));
    // One value onto a differently named channel: taken in order.
    ok(
        &mut e,
        &format!("operandi.channel.paste channels:{b}:pos.Y"),
    );
    assert_eq!(read(&e, b, "pos.Y"), 3.);
    // No channels given and none selected: the selected item's channels of
    // the copied names.
    e.anim.selected_channels.clear();
    ok(&mut e, "operandi.channel.paste");
    assert_eq!(read(&e, b, "pos.Z"), 3.);
}

/// Pasting onto selected items skips a copied channel an item doesn't
/// have (a light's Intensity onto a mesh) instead of failing the whole
/// paste.
#[test]
fn pasting_onto_items_skips_channels_they_lack() {
    let mut e = Editor::default();
    e.dispatch(Command::NewLight(LightKind::Point)).unwrap();
    let light = e.scene.active().unwrap().id;
    e.scene.item_mut(light).unwrap().transform.translation = DVec3::new(4., 0., 0.);
    ok(
        &mut e,
        &format!("operandi.channel.copy channels:{light}:pos.X,{light}:intensity"),
    );
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = e.scene.active().unwrap().id;
    assert!(
        animation::read(&e.scene, &ChannelKey::new(mesh, "intensity")).is_none(),
        "a mesh has no Intensity"
    );
    e.anim.selected_channels.clear();
    ok(&mut e, "operandi.channel.paste");
    assert_eq!(read(&e, mesh, "pos.X"), 4.);
    // Nothing that fits: says so.
    ok(
        &mut e,
        &format!("operandi.channel.copy channels:{light}:intensity"),
    );
    let err = line(&mut e, "operandi.channel.paste").unwrap_err();
    assert!(err.contains("None of the copied"), "{err}");
}

/// #133: a Shift-click range or label sweep selects every row named, none
/// toggled off; `add` keeps the selection there was.
#[test]
fn a_channel_range_selects_all_its_rows_without_toggling() {
    let (mut e, a, _) = two_items();
    let k = |n: &str| ChannelKey::new(a, n);
    ok(
        &mut e,
        &format!("operandi.channel.select channel:{a}:pos.Y"),
    );
    ok(
        &mut e,
        &format!("operandi.channel.select channels:{a}:pos.X,{a}:pos.Y,{a}:pos.Z add:true"),
    );
    let want: std::collections::BTreeSet<_> = [k("pos.X"), k("pos.Y"), k("pos.Z")].into();
    assert_eq!(e.anim.selected_channels, want, "pos.Y stays selected");
    // Without add, the range replaces the selection.
    ok(
        &mut e,
        &format!("operandi.channel.select channels:{a}:rot.X,{a}:rot.Y"),
    );
    let want: std::collections::BTreeSet<_> = [k("rot.X"), k("rot.Y")].into();
    assert_eq!(e.anim.selected_channels, want);
}

/// #133: channels selected and copied on one item, then another item
/// selected: Paste goes onto that item, not back onto the first.
#[test]
fn paste_after_selecting_another_item_goes_onto_that_item() {
    let (mut e, a, b) = two_items();
    e.dispatch(Command::SelectItem(Some(a))).unwrap();
    ok(
        &mut e,
        &format!("operandi.channel.select channels:{a}:pos.X,{a}:pos.Y,{a}:pos.Z"),
    );
    ok(&mut e, "operandi.channel.copy");
    assert_eq!(e.anim.note.as_deref(), Some("Copied 3 channels"));
    e.dispatch(Command::SelectItem(Some(b))).unwrap();
    let undo = e.history.undo.len();
    ok(&mut e, "operandi.channel.paste");
    assert_eq!(
        [
            read(&e, b, "pos.X"),
            read(&e, b, "pos.Y"),
            read(&e, b, "pos.Z")
        ],
        [1., 2., 3.]
    );
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    // Selected rows on the new item still narrow the paste to them.
    e.dispatch(Command::Undo).unwrap();
    ok(
        &mut e,
        &format!("operandi.channel.select channel:{b}:pos.Y"),
    );
    ok(&mut e, "operandi.channel.paste");
    assert_eq!(read(&e, b, "pos.Y"), 2.);
    assert_eq!(read(&e, b, "pos.X"), 0., "not selected on b");
}
