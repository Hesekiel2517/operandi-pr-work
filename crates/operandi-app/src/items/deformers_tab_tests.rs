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
