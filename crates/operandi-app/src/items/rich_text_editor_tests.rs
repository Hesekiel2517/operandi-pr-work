//! #160 / #161: the Rich Text op's text editor window and font rows.
use crate::tests::draw;
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;

fn rich_text() -> (Operandi, OpRef) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate(
        operandi_core::typeop_op::RICH_TEXT_ID.into(),
    ));
    let item = &a.editor.scene.items[0];
    let op = item.mesh_stack.as_ref().unwrap().ops[0].id;
    let r = OpRef { item: item.id, op };
    (a, r)
}

fn text(a: &Operandi, _r: OpRef) -> String {
    a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0]
        .kind
        .values()["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_editor_applies_typed_text_as_one_undo_step() {
    let (mut a, r) = rich_text();
    let before = text(&a, r);
    a.open_text_editor(r, "text", "Rich Text · Text".into());
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, vec2(1440., 900.), vec![]);
    assert!(a.text_editor.is_some(), "the window stays open");
    // Typing changes nothing until it's applied (UIC-51).
    a.text_editor.as_mut().unwrap().draft = "# Hello\n\nWorld".into();
    draw(&mut a, &ctx, vec2(1440., 900.), vec![]);
    assert_eq!(text(&a, r), before);
    let steps = a.editor.history.undo.len();
    a.apply_text_editor();
    assert_eq!(text(&a, r), "# Hello\n\nWorld");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    // Undo with nothing typed: the window follows the op.
    a.run(Command::Undo);
    draw(&mut a, &ctx, vec2(1440., 900.), vec![]);
    assert_eq!(a.text_editor.as_ref().unwrap().draft, before);
    // The op going away closes the window.
    a.run(Command::MeshOpDelete(vec![r]));
    draw(&mut a, &ctx, vec2(1440., 900.), vec![]);
    assert!(a.text_editor.is_none());
}

#[test]
fn rich_text_fonts_are_font_rows_and_its_text_a_long_text_row() {
    use operandi_core::meshop_types::FieldKind;
    let def = operandi_core::meshop_types::op_def(operandi_core::typeop_op::RICH_TEXT_ID).unwrap();
    let kind = |k: &str| {
        def.fields()
            .iter()
            .find(|f| &*f.key == k)
            .unwrap()
            .kind
            .clone()
    };
    assert_eq!(kind("text"), FieldKind::LongText);
    for k in ["fontRegular", "fontBold", "fontItalic", "fontBoldItalic"] {
        assert_eq!(kind(k), FieldKind::Font, "{k}");
    }
    // The list always has TypeOp's own faces, whatever the computer has.
    let names = operandi_core::typeop_fonts::font_names();
    assert!(names.iter().any(|n| n == "DejaVu Sans Bold"));
}
