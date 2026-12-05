//! Apply in Tool Properties (research spec TPN-01..06, GitHub #545): none
//! with no tool; on a primitive it works while the tool is picked and not
//! drawn yet, and is greyed with the reason after. (Tools armed by Click
//! to Start: click_start_tests.rs.)
use crate::primitive_panel::PrimitiveFields;
use crate::tool_form::{Button, Item, ToolFields, ToolForm};
use crate::*;

/// The form's Apply button, wherever it sits.
fn apply_of<P>(form: &ToolForm<P>) -> Option<&Button<P>> {
    form.items.iter().find_map(|item| match item {
        Item::Wide(b) if b.label == "Apply" => Some(b),
        Item::Buttons(row) => row.iter().find(|b| b.label == "Apply"),
        _ => None,
    })
}

fn primitive_form(a: &Operandi) -> ToolForm<Parameters> {
    let p = PrimitiveFields::params(a).expect("a primitive is picked");
    PrimitiveFields::form(a, &p)
}

fn polygons(a: &Operandi) -> usize {
    a.editor.scene.active().unwrap().mesh.faces.len()
}

#[test]
fn apply_with_no_tool_is_refused_and_says_why() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let before = a.editor.scene.clone();
    a.run(Command::Apply);
    assert_eq!(a.editor.scene, before);
    assert_eq!(a.status, "Pick a tool before Apply");
}

#[test]
fn a_picked_primitive_applies_once_then_greys_apply_when_drawn() {
    for tool in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.activate(tool);
        let form = primitive_form(&a);
        let apply = apply_of(&form).expect("Apply row");
        assert!(apply.enabled, "{tool:?}: {}", apply.why);
        a.run(Command::Apply);
        let made = polygons(&a);
        assert!(made > 0, "{tool:?}: {}", a.status);
        assert_eq!(a.editor.history.undo.len(), 2, "{tool:?}: one step");
        // Still picked and ready: Apply is still on.
        let form = primitive_form(&a);
        assert!(apply_of(&form).unwrap().enabled, "{tool:?}");
        // A typed value draws the primitive: from then on edits change
        // that one, and Apply is greyed with the reason (UIC-117).
        let mut p = PrimitiveFields::params(&a).unwrap();
        p.size *= 2.;
        if let Some(r) = p.radial.as_mut() {
            r.radius *= 2.;
        }
        a.run(Command::Preview(p));
        let form = primitive_form(&a);
        let apply = apply_of(&form).unwrap();
        assert!(!apply.enabled, "{tool:?}");
        assert!(apply.why.contains("before the first drag"), "{}", apply.why);
        a.run(Command::Drop);
        assert_eq!(polygons(&a), 2 * made, "{tool:?}");
    }
}

/// TPN-09: a copy tool's Apply makes the copies once and stays on, the
/// tool un-started, so it can be pressed again.
#[test]
fn a_copy_tool_applies_once_and_its_apply_stays_on() {
    let mut a = crate::tests::box_app();
    a.run(Command::Mode(Mode::Polygon));
    let start = polygons(&a);
    a.activate(Tool::Clone);
    a.run(Command::Apply);
    let once = polygons(&a);
    assert!(once > start, "{}", a.status);
    let live = a.editor.session.live.as_ref().expect("Clone stays picked");
    assert!(!live.params.duplicate.placed, "un-started");
    assert!(a.editor.duplicate_not_placed());
    a.run(Command::Apply);
    assert!(polygons(&a) > once, "a second set");
}
