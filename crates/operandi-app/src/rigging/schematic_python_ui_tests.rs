//! The Schematic's Python Expression window (schematic_python_ui.rs): a
//! new one opens with the default script, Apply Script writes and
//! approves in one undo step, and the window draws without the
//! interpreter (the outcome says why it can't run).
use super::schematic_python_ui::apply_args;
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::rig_python;

#[test]
fn edit_script_writes_and_approves_in_one_undo_step() {
    let mut a = box_app();
    a.editor.scene.new_mesh().unwrap();
    let b = a.editor.scene.items.last().unwrap().id;
    a.execute(&format!("operandi.rig.pythonAdd item:{b}"));
    let p = a.editor.scene.animation.rig.pieces[0].id;
    a.open_script_edit(p);
    let edit = a.schematic.script_edit.clone().unwrap();
    assert_eq!(edit.text, rig_python::DEFAULT_CODE);
    let piece = |a: &Operandi| a.editor.scene.animation.rig.piece(p).unwrap().clone();
    assert!(!rig_python::approved(&piece(&a)));
    let code = "# inputs: x\n\ndef run(inputs):\n    return {'a': 1}['a'] * inputs['x']\n";
    let undo = a.editor.history.undo.len();
    operandi_core::command_exec::run(
        &mut a.editor,
        "operandi.rig.pythonSet",
        &apply_args(p, code),
    )
    .unwrap();
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    assert_eq!(rig_python::code(&piece(&a)), code);
    assert!(rig_python::approved(&piece(&a)));
    a.execute("Undo");
    assert_eq!(rig_python::code(&piece(&a)), rig_python::DEFAULT_CODE);
    // The window draws.
    a.schematic.open = true;
    a.open_script_edit(p);
    let ctx = egui::Context::default();
    let _ = draw(&mut a, &ctx, egui::vec2(1400., 900.), vec![]);
    assert!(a.schematic.script_edit.is_some());
}
