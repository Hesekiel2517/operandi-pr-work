use super::*;
use crate::tests::box_app;

fn state(a: &Operandi, line: &str) -> CommandState {
    a.line_state(line).unwrap()
}

fn picked(a: &Operandi) -> CommandRegion {
    a.editor.scene.picked_command_region().unwrap().clone()
}

#[test]
fn assign_opens_its_window_and_its_values_make_the_line() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let why = state(&a, ASSIGN).unavailable;
    assert_eq!(why.as_deref(), Some(NEED_POLYGONS));
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![1, 2].into();
    assert_eq!(state(&a, ASSIGN).unavailable, None);
    a.execute(ASSIGN);
    let mut dialog = a.assign_region_dialog.take().unwrap();
    let values = &mut dialog.form.values;
    values.set("name", form::Value::Text("Left \"arm\"".into()));
    values.set("item", form::Value::Choice(1));
    values.set("cmd", form::Value::Text("Rotate".into()));
    let line = assign_line(values, &dialog.items);
    a.execute(&line);
    let region = picked(&a);
    assert_eq!(region.name, "Left \"arm\"", "{line}: {}", a.status);
    assert_eq!(region.item, Some(dialog.items[0]));
    assert_eq!(region.command, "Rotate");
    assert_eq!(region.color, COLOR);
}

#[test]
fn a_changed_field_makes_only_its_own_line() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![1].into();
    a.execute("poly.pcrAssign Hand cmd:Rotate");
    let from = picked(&a);
    assert_eq!(changes(&from, &from), Vec::<String>::new());
    let to = CommandRegion {
        name: "Foot".into(),
        color: [1., 0.25, 0.],
        ..from.clone()
    };
    let lines = changes(&from, &to);
    assert_eq!(lines.len(), 2);
    for line in &lines {
        a.execute(line);
    }
    assert_eq!(picked(&a), to, "{lines:?}: {}", a.status);
}

#[test]
fn the_switches_toggle_and_take_a_word() {
    let mut a = box_app();
    assert!(!state(&a, DISABLE).on);
    assert!(state(&a, GESTURE).on, "the tool starts on");
    a.execute(DISABLE);
    assert!(state(&a, DISABLE).on);
    a.execute("cmdRegions.disable false");
    assert!(!state(&a, DISABLE).on);
    a.execute("gesture.enable state:false");
    assert!(!state(&a, GESTURE).on);
}
