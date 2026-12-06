//! Missing tools group 2 (specifications/missing-tools-g2): Plane Item on
//! the Text button's Shift-click (MT5-04), and the Teapot tool and Teapot
//! Item from the command line and Item ▸ Primitive (MT6-08).
use crate::toolbox_form_tests::click_line;
use crate::*;

#[test]
fn shift_click_on_text_adds_a_plane_item() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let first = a.editor.scene.active().unwrap().id;
    a.category = toolbox::Category::Create;
    crate::tests::draw(&mut a, &ctx, vec2(1440., 1400.), vec![]);
    click_line(&mut a, &ctx, "Text", Modifiers::SHIFT);
    let item = a.editor.scene.active().unwrap();
    assert_eq!(item.name, "Plane", "{}", a.status);
    assert_ne!(item.id, first);
    assert_eq!(item.mesh.faces.len(), 1);
    assert!(
        a.editor.session.shape.is_none(),
        "no tool, no drag (MT5-01)"
    );
}

/// While Shift is held the Text button turns into a Plane: its Shift
/// variant wears the studio's plane icon, not the Text icon.
#[test]
fn the_text_buttons_shift_face_is_a_plane() {
    use crate::form::command_form::{Control, FormRef, Variant};
    let a = Operandi::empty();
    fn find(controls: &[Control]) -> Option<&Control> {
        controls.iter().find_map(|c| {
            if c.command.as_deref() == Some("Text") {
                Some(c)
            } else {
                match &c.form {
                    Some(FormRef::Inline(f)) => find(&f.controls),
                    _ => None,
                }
            }
        })
    }
    let form = a.forms.get(toolbox_form::CREATE_FORM).unwrap();
    let text = find(&form.controls).expect("the Create tab's Text button");
    match &text.variants.shift {
        Some(Variant::Shown { line, icon, .. }) => {
            assert_eq!(line, "Plane Item");
            assert_eq!(icons::Icon::from_slug(icon), Some(icons::Icon::PrimPlane));
            assert_eq!(
                crate::rendered_icons::slug(icons::Icon::PrimPlane),
                Some("prim-plane"),
                "drawn from the studio render"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn teapot_tool_and_items_run_from_their_command_lines() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.execute("Teapot");
    assert_eq!(
        a.editor.session.shape.as_ref().map(|s| s.kind()),
        Some(ShapeKind::Teapot),
        "{}",
        a.status
    );
    a.execute("Teapot");
    assert!(a.editor.session.shape.is_none(), "a second Teapot drops it");
    a.execute("Teapot Item");
    assert_eq!(a.editor.scene.active().unwrap().name, "Teapot");
    a.execute("Plane Item");
    assert_eq!(a.editor.scene.active().unwrap().name, "Plane");
    // Item ▸ Primitive lists them (MT6-08).
    let menu = &a.forms.get("menu.item.primitive").unwrap().controls;
    let lines: Vec<String> = menu.iter().filter_map(|c| c.command.clone()).collect();
    for line in ["Teapot", "Teapot Item", "Plane Item"] {
        assert!(lines.iter().any(|l| l == line), "{line} in {lines:?}");
    }
}
