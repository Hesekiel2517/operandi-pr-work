use super::*;
use crate::tests::box_app;

fn state(a: &Operandi, line: &str) -> CommandState {
    a.line_state(line).unwrap()
}

#[test]
fn a_button_adds_a_deformer_and_selects_its_effector() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let mesh = a.editor.scene.selection.item.unwrap();
    assert_eq!(state(&a, "item.addDeformer deform.bend").unavailable, None);
    a.execute("item.addDeformer deform.bend");
    let stack = a.editor.scene.item(mesh).unwrap().mesh_stack.as_ref();
    assert_eq!(stack.unwrap().ops.len(), 1, "{}", a.status);
    assert!(a.editor.scene.active().unwrap().is_effector());
    // Nothing selected, or no morph map picked: greyed out, with why.
    let morph = state(&a, "item.addDeformer type:morphDeform");
    assert!(morph.unavailable.unwrap().contains("morph map"));
    a.run(Command::SelectItem(None));
    let why = state(&a, "weightMap.addDeformer").unavailable;
    assert_eq!(why.as_deref(), Some("Select a mesh to deform"));
}

#[test]
fn lattice_opens_its_window_and_its_values_make_the_line() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let mesh = a.editor.scene.selection.item.unwrap();
    a.execute(LATTICE);
    let dialog = a.lattice_dialog.take().unwrap();
    let line = line(&dialog.form.values, &dialog.parents);
    assert_eq!(
        line,
        "deform.lattice.create divX:2 divY:4 divZ:2 autoFit:true"
    );
    a.execute(&line);
    let effector = a.editor.scene.active().unwrap();
    assert!(effector.is_effector(), "{}", a.status);
    assert_eq!(effector.parent, Some(mesh));
}

#[test]
fn wrap_asks_for_the_cage_and_makes_the_step() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let mesh = a.editor.scene.selection.item.unwrap();
    // One mesh only: greyed out, with why, and no window.
    let why = state(&a, WRAP).unavailable;
    assert!(why.unwrap().contains("second mesh"));
    a.execute(WRAP);
    assert!(a.wrap_dialog.is_none());
    a.run(Command::DuplicateItem);
    let cage = a.editor.scene.selection.item.unwrap();
    assert_ne!(cage, mesh);
    a.run(Command::SelectItem(Some(mesh)));
    a.execute(WRAP);
    let dialog = a.wrap_dialog.take();
    let line = dialog
        .unwrap_or_else(|| panic!("{}", a.status))
        .line()
        .unwrap();
    assert_eq!(line, format!("deform.wrap.create cage:{cage}"));
    a.execute(&line);
    let stack = a.editor.scene.item(mesh).unwrap().mesh_stack.as_ref();
    let op = &stack.unwrap().ops[0];
    assert_eq!(op.kind.type_id(), "deform.meshWrap.item", "{}", a.status);
    assert!(crate::cage_ui::binder(op.kind.type_id()).is_some());
}
