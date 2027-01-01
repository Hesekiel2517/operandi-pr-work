//! Morph Push dragged in the view (MCG-12, MCG-13).
use super::*;
use crate::tests::box_app;
use crate::tool_form::ToolFields;

const VIEW: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(800., 600.),
};

/// The box with an empty morph picked and the tool on.
fn app() -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::NewMorph {
        name: "Out".into(),
        kind: operandi_core::morph_maps::MorphKind::Relative,
        init: true,
    });
    a.run(Command::PickMorphs(vec!["Out".into()]));
    a.execute("Morph Push");
    assert!(a.line_state("Morph Push").unwrap().on, "{}", a.status);
    a
}

fn distance(a: &Operandi) -> f64 {
    match a.utility {
        Some(Utility::MorphPush(p)) => p.distance,
        _ => panic!("the tool is off"),
    }
}

/// How far the morph moves its first point.
fn moved(a: &Operandi) -> f64 {
    let mesh = &a.editor.scene.active().unwrap().mesh;
    let morph = &mesh.attributes.relative_morphs["Out"];
    morph.get(&0).map_or(0., |v| v.length())
}

fn drag(a: &mut Operandi, by: Vec2, let_go: bool) {
    let at = VIEW.center();
    let kind = a.utility_press(at, VIEW, Modifiers::NONE, false);
    let Some(input::GestureKind::Utility(drag)) = kind else {
        panic!("{}", a.status);
    };
    for part in [0.5, 1.] {
        a.utility_drag(&drag, at, at + by * part, VIEW);
    }
    if let_go {
        a.utility_release(&drag, at + by, VIEW);
    }
}

#[test]
fn dragging_right_pushes_out_and_a_second_drag_goes_on() {
    let mut a = app();
    drag(&mut a, vec2(100., 0.), true);
    let once = distance(&a);
    assert!(once > 0.01, "{once}");
    assert!((moved(&a) - once).abs() < 1e-9);
    // Up and down do nothing.
    drag(&mut a, vec2(0., 80.), true);
    assert_eq!(distance(&a), once);
    drag(&mut a, vec2(50., 0.), true);
    assert!((distance(&a) - once * 1.5).abs() < 1e-9);
    assert!((moved(&a) - once * 1.5).abs() < 1e-9);
    a.run(Command::Undo);
    assert!((moved(&a) - once).abs() < 1e-9, "one step per drag");
    a.run(Command::Undo);
    assert_eq!(moved(&a), 0.);
}

#[test]
fn a_dropped_drag_leaves_the_scene_as_it_was() {
    let mut a = app();
    let before = a.editor.scene.clone();
    drag(&mut a, vec2(-60., 0.), false);
    assert!(moved(&a) > 0.);
    a.drop_utility();
    assert!(a.editor.scene == before);
    a.editor.picked_morphs.clear();
    a.execute("Morph Push");
    let press = a.utility_press(VIEW.center(), VIEW, Modifiers::NONE, false);
    assert!(matches!(press, Some(input::GestureKind::Blocked)));
    assert_eq!(a.status, "Select a morph map first");
}

#[test]
fn a_typed_distance_pushes_by_the_difference() {
    use crate::create_utility::UtilityFields;
    let mut a = app();
    let mut push = MorphPush {
        distance: 0.2,
        ..Default::default()
    };
    UtilityFields::publish(&mut a, Utility::MorphPush(push)).unwrap();
    push.distance = 0.05;
    UtilityFields::publish(&mut a, Utility::MorphPush(push)).unwrap();
    assert!((moved(&a) - 0.05).abs() < 1e-9);
    // Absolute sets the whole move.
    push.absolute = true;
    push.distance = 0.3;
    UtilityFields::publish(&mut a, Utility::MorphPush(push)).unwrap();
    assert!((moved(&a) - 0.3).abs() < 1e-9);
}
