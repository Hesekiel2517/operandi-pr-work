//! The `graph.*` edits in the Command History (node graph 1.9b): their rig lines are
//! recorded as sub-commands of the edit, in one undo step (NG-353,
//! NG-354, UIC-227); a refusal records no step (NG-355).
use crate::*;

/// A box item and the page Main it sits on. Returns the item's id.
fn app() -> (Operandi, u64) {
    let mut a = crate::tests::box_app();
    let id = a.editor.scene.items[0].id;
    a.execute(&format!(
        "operandi.rig.workspaceAdd name:Main place:{{item:{id}@0/0}}"
    ));
    (a, id)
}

#[test]
fn an_edit_records_its_rig_lines_as_sub_commands_in_one_step() {
    let (mut a, _) = app();
    let undo = a.editor.history.undo.len();
    let id = a.editor.scene.next_id;
    a.execute("operandi.graph.add kind:math page:Main along:300 across:40");
    let record = a.history.log.records.back().unwrap().clone();
    assert!(record.ok, "{}", a.status);
    assert!(
        record.line.starts_with("operandi.graph.add"),
        "{}",
        record.line
    );
    assert_eq!(record.sub.len(), 2, "{:?}", record.sub);
    assert!(record.sub[0].starts_with("operandi.rig.modifierAdd"));
    assert!(record.sub[1].starts_with("operandi.rig.schematicPlace"));
    assert!(
        record.sub[1].contains(&format!("piece:{id}@300/40")),
        "{:?}",
        record.sub
    );
    assert_eq!(a.editor.history.undo.len(), undo + 1, "one step");
    assert_eq!(a.editor.history.undo.last().unwrap().label, "Add Node");
    a.execute("Undo");
    assert_eq!(a.editor.history.undo.len(), undo);
}

#[test]
fn a_refused_edit_records_no_step_and_says_why() {
    let (mut a, id) = app();
    let (undo, rig) = (
        a.editor.history.undo.len(),
        a.editor.scene.animation.rig.clone(),
    );
    a.execute(&format!("operandi.graph.disconnect to:item:{id}.pos.X"));
    let record = a.history.log.records.back().unwrap();
    assert!(!record.ok);
    assert!(a.status.contains("Nothing is wired into"), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), undo);
    assert_eq!(a.editor.scene.animation.rig, rig);
}
