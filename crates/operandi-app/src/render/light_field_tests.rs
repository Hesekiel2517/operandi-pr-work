//! Typing and dragging the length fields of Light and Camera Properties:
//! what goes in is what the item gets, whatever the Distance Units are.
use crate::tests::{box_app, draw, key, pointer};
use crate::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::item_list::AddItemKind;
use operandi_core::units::{DistanceUnit, DistanceUnits};

const SIZE: Vec2 = vec2(1440., 2600.);

/// How the user leaves the field.
#[derive(Clone, Copy, Debug)]
enum Leave {
    Enter,
    Tab,
    ClickAway,
}

fn units(default_unit: DistanceUnit) -> DistanceUnits {
    DistanceUnits {
        default_unit,
        ..DistanceUnits::default()
    }
}

/// Item mode with a box, another light and a selected new item.
fn app_with(kind: AddItemKind, unit: DistanceUnit) -> (Operandi, Context, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    a.add_item(AddItemKind::Light(LightKind::Area));
    a.add_item(kind);
    let id = a.editor.scene.selection.item.unwrap();
    a.units_preferences.distance = units(unit);
    a.units_preferences.apply();
    a.upper_frame.show_page(0);
    let ctx = Context::default();
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx, id)
}

fn light(a: &Operandi, id: u64) -> LightSettings {
    a.editor.scene.item(id).unwrap().light.clone().unwrap()
}

/// The value text on the row labelled `label`, and its middle.
fn value_of(a: &mut Operandi, ctx: &Context, label: &str) -> (String, Pos2) {
    draw(a, ctx, SIZE, vec![]);
    let out = draw(a, ctx, SIZE, vec![]);
    let texts: Vec<(String, Rect)> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((
                t.galley.job.text.clone(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => None,
        })
        .collect();
    let row = texts
        .iter()
        .find(|(t, _)| t == label)
        .unwrap_or_else(|| panic!("no {label:?} in {texts:?}"))
        .1;
    let (text, rect) = texts
        .iter()
        .filter(|(_, r)| (r.center().y - row.center().y).abs() < 5. && r.left() > row.right())
        .min_by(|a, b| a.1.left().total_cmp(&b.1.left()))
        .unwrap_or_else(|| panic!("no value beside {label:?}"));
    (text.clone(), rect.center())
}

fn click(a: &mut Operandi, ctx: &Context, pos: Pos2) {
    let none = Modifiers::NONE;
    draw(a, ctx, SIZE, vec![Event::PointerMoved(pos)]);
    draw(a, ctx, SIZE, vec![pointer(pos, true, none)]);
    draw(a, ctx, SIZE, vec![pointer(pos, false, none)]);
    draw(a, ctx, SIZE, vec![]);
}

fn type_in(a: &mut Operandi, ctx: &Context, label: &str, text: &str, leave: Leave) {
    let (_, at) = value_of(a, ctx, label);
    click(a, ctx, at);
    draw(a, ctx, SIZE, vec![Event::Text(text.into())]);
    match leave {
        Leave::Enter => drop(draw(a, ctx, SIZE, vec![key(Key::Enter)])),
        Leave::Tab => drop(draw(a, ctx, SIZE, vec![key(Key::Tab)])),
        // Empty panel or view well above the row.
        Leave::ClickAway => click(a, ctx, at - vec2(0., 400.)),
    }
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn typed_light_sizes_are_kept_however_the_field_is_left() {
    use DistanceUnit::*;
    for (unit, text, metres) in [
        (Metre, "0.02", 0.02),
        (Metre, "2 cm", 0.02),
        (Metre, "0.0155", 0.0155),
        (Centimetre, "2", 0.02),
        (Millimetre, "15", 0.015),
        (Millimetre, "2 cm", 0.02),
        (Millimetre, "0.02 m", 0.02),
    ] {
        for leave in [Leave::Enter, Leave::Tab, Leave::ClickAway] {
            let (mut a, ctx, id) = app_with(AddItemKind::Light(LightKind::Area), unit);
            let steps = a.editor.history.undo.len();
            type_in(&mut a, &ctx, "Width", text, leave);
            let got = light(&a, id).width;
            assert!(
                close(got, metres),
                "{unit:?} {text:?} {leave:?}: {got}, {}",
                a.status
            );
            assert_eq!(a.editor.history.undo.len(), steps + 1);
            let shown = value_of(&mut a, &ctx, "Width").0;
            assert_eq!(shown, operandi_core::units::format_distance(metres));
        }
    }
}

/// Dragging Width: the value under the pointer at release is the one kept.
#[test]
fn a_dragged_light_size_keeps_the_value_it_showed() {
    for unit in [
        DistanceUnit::Metre,
        DistanceUnit::Centimetre,
        DistanceUnit::Millimetre,
    ] {
        let (mut a, ctx, id) = app_with(AddItemKind::Light(LightKind::Area), unit);
        let (_, at) = value_of(&mut a, &ctx, "Width");
        let none = Modifiers::NONE;
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
        draw(&mut a, &ctx, SIZE, vec![pointer(at, true, none)]);
        for i in 1..=10 {
            let to = at + vec2(i as f32 * 3., 0.);
            draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
        }
        let dragged = a.locator_draft.expect("the drag has a value").2;
        assert!(dragged > 1.1, "{dragged}");
        let to = at + vec2(30., 0.);
        draw(&mut a, &ctx, SIZE, vec![pointer(to, false, none)]);
        draw(&mut a, &ctx, SIZE, vec![]);
        let got = light(&a, id).width;
        assert!(close(got, dragged), "{unit:?}: {got}, dragged to {dragged}");
    }
}

/// The other lengths drawn by the same two row helpers.
#[test]
fn other_light_and_camera_lengths_take_units() {
    let unit = DistanceUnit::Millimetre;
    let (mut a, ctx, id) = app_with(AddItemKind::Light(LightKind::Point), unit);
    type_in(&mut a, &ctx, "Radius", "2 cm", Leave::Enter);
    assert!(close(light(&a, id).radius, 0.02), "{}", a.status);

    let (mut a, ctx, id) = app_with(AddItemKind::Light(LightKind::Cylinder), unit);
    type_in(&mut a, &ctx, "Length", "30", Leave::Enter);
    assert!(close(light(&a, id).length, 0.03), "{}", a.status);

    let (mut a, ctx, id) = app_with(AddItemKind::Camera, unit);
    type_in(&mut a, &ctx, "Target Distance", "25 cm", Leave::Enter);
    let camera = a.editor.scene.item(id).unwrap().camera.clone().unwrap();
    assert!(close(camera.target_distance, 0.25), "{}", a.status);
}

/// Fields that aren't lengths don't follow the Distance Units.
#[test]
fn light_intensity_ignores_the_distance_units() {
    let area = AddItemKind::Light(LightKind::Area);
    let (mut a, ctx, id) = app_with(area, DistanceUnit::Millimetre);
    let label = LightKind::Area.intensity_label();
    type_in(&mut a, &ctx, label, "7", Leave::Enter);
    assert!(close(light(&a, id).intensity, 7.), "{}", a.status);
}

/// The Channels panel's value fields write distances the same way.
#[test]
fn a_channel_value_in_metres_is_kept_in_any_unit() {
    let area = AddItemKind::Light(LightKind::Area);
    let (mut a, _, id) = app_with(area, DistanceUnit::Millimetre);
    let width = operandi_core::animation::ChannelKey::new(id, "width");
    let line = crate::anim::channel_row::set_line(&a.editor.scene, &width, 0.35);
    a.run_command_line(&line);
    assert!(close(light(&a, id).width, 0.35), "{line}: {}", a.status);
}

/// A key on the channel (Auto Key off) doesn't stop typing.
#[test]
fn a_keyed_light_size_still_takes_typing() {
    let area = AddItemKind::Light(LightKind::Area);
    let (mut a, ctx, id) = app_with(area, DistanceUnit::Millimetre);
    let width = operandi_core::animation::ChannelKey::new(id, "width");
    a.editor
        .key_channels(std::slice::from_ref(&width), "Set Key")
        .unwrap();
    assert!(a.editor.scene.animation.is_animated(&width), "{}", a.status);
    type_in(&mut a, &ctx, "Width", "20", Leave::Enter);
    assert!(close(light(&a, id).width, 0.02), "{}", a.status);
}
