//! Offset Cut from its button to the bevel after it (GitHub #928).
use crate::edges::boolean_seam_tests::holed;
use crate::tests::draw;
use crate::toolbox_form_tests::click_line;
use crate::*;

const SIZE: Vec2 = vec2(1440., 1400.);

fn faces(a: &Operandi) -> usize {
    a.editor.scene.active().unwrap().mesh.faces.len()
}

/// Right after a Boolean, with nothing selected: the button starts the tool
/// on the seam, a drag to the right widens the strip, Drop keeps it, and
/// Edge Bevel then works on the seam it left selected.
#[test]
fn the_button_the_drag_and_the_bevel_after_it() {
    let ctx = Context::default();
    let mut a = holed(&ctx, toolbox::Category::Edge);
    a.run(Command::Mode(Mode::Edge));
    draw(&mut a, &ctx, SIZE, vec![]);
    let (before, steps) = (faces(&a), a.editor.history.undo.len());
    click_line(&mut a, &ctx, "Offset Cut", Modifiers::NONE);
    let width = |a: &Operandi| {
        let live = a.editor.session.live.as_ref();
        live.filter(|l| l.tool == Tool::OffsetCut)
            .map(|l| l.params.offset_cut.width)
    };
    assert!(width(&a).is_some(), "{}", a.status);

    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let from = a.viewport_rect.left_top() + vec2(60., 200.);
    let to = from + vec2(30., 0.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(&mut a, &ctx, SIZE, vec![press(from, true)]);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(&mut a, &ctx, SIZE, vec![press(to, false)]);
    assert!(width(&a).unwrap() > 0., "{}", a.status);
    // Two outlines of four edges, a strip on both sides of each.
    assert_eq!(faces(&a), before + 16, "{}", a.status);
    a.run(Command::Drop);
    assert_eq!(a.editor.history.undo.len(), steps + 1);

    a.execute("tool.set edge.bevel on");
    let live = a.editor.session.live.as_ref();
    assert_eq!(live.map(|l| l.tool), Some(Tool::EdgeBevel), "{}", a.status);
    assert_eq!(a.editor.scene.selection.edges.len(), 8);
}
