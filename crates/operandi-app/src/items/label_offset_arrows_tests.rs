//! Display tab, Label Offset X and Y (#948): their arrows step the offset
//! on a click and change it by the whole drag, one undo step per drag
//! (UIC-53), as the box itself does when typed into.
use crate::tests::box_app;
use crate::*;
use egui::accesskit::{self, Role};
use operandi_core::item_common::ItemCommonEdit;
use operandi_core::item_list::AddItemKind;

const SIZE: Vec2 = vec2(420., 900.);

fn context() -> Context {
    let ctx = Context::default();
    crate::theme::install(&ctx);
    ctx.enable_accesskit();
    ctx
}

/// One frame of the Display tab alone, with `events`.
fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<accesskit::Node> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.display_properties(ui));
    })
    .platform_output
    .accesskit_update
    .expect("AccessKit enabled")
    .nodes
    .into_iter()
    .map(|(_, n)| n)
    .collect()
}

fn bounds(n: &accesskit::Node) -> Rect {
    let b = n.bounds().expect("bounds");
    Rect::from_min_max(
        pos2(b.x0 as f32, b.y0 as f32),
        pos2(b.x1 as f32, b.y1 as f32),
    )
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// The centre of the arrows of the number field on the row `row`.
fn arrows_of(nodes: &[accesskit::Node], row: &str) -> Pos2 {
    let label = nodes
        .iter()
        .find(|n| {
            n.role() == Role::Label
                && n.label().or_else(|| n.value()) == Some(row)
                && n.bounds().is_some()
        })
        .map(bounds)
        .unwrap_or_else(|| panic!("no {row} row"));
    let field = nodes
        .iter()
        .filter(|n| n.role() == Role::SpinButton && n.bounds().is_some())
        .map(bounds)
        .filter(|b| b.y_range().contains(label.center().y) && b.min.x > label.max.x)
        .min_by(|x, y| x.min.x.total_cmp(&y.min.x))
        .unwrap_or_else(|| panic!("no field on {row}"));
    pos2(
        field.max.x + 2. + crate::scrub::HANDLE_WIDTH / 2.,
        field.center().y,
    )
}

/// A box scene with a selected locator that has a label.
fn app() -> (Operandi, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    a.run(Command::AddItem(AddItemKind::Locator));
    let id = a.editor.scene.selection.item.unwrap();
    a.run(Command::EditItemCommon {
        items: vec![id],
        edit: ItemCommonEdit::Label("Tag".into()),
    });
    (a, id)
}

fn offset(a: &Operandi, id: u64) -> [f64; 2] {
    a.editor.scene.item(id).unwrap().common.display.label_offset
}

#[test]
fn label_offset_arrows_step_on_a_click_and_drag_as_one_undo_step() {
    let ctx = context();
    let (mut a, id) = app();
    frame(&mut a, &ctx, vec![]);
    let nodes = frame(&mut a, &ctx, vec![]);
    for (axis, row) in [(0usize, "Label Offset X"), (1, "Label Offset Y")] {
        let at = arrows_of(&nodes, row);
        let start = offset(&a, id)[axis];
        // A click on the right half steps up, on the left half down.
        for (x, pressed) in [(3., true), (3., false)] {
            frame(&mut a, &ctx, vec![Event::PointerMoved(at + vec2(x, 0.))]);
            frame(&mut a, &ctx, vec![button(at + vec2(x, 0.), pressed)]);
        }
        frame(&mut a, &ctx, vec![]);
        let up = offset(&a, id)[axis];
        assert!(
            up > start,
            "{row}: a click did not step up ({start} -> {up})"
        );
        // A drag to the right raises it by the whole drag, as one undo
        // step.
        let steps = a.editor.history.undo.len();
        frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
        frame(&mut a, &ctx, vec![button(at, true)]);
        for i in 1..=6 {
            let p = at + vec2(8. * i as f32, 0.);
            frame(&mut a, &ctx, vec![Event::PointerMoved(p)]);
        }
        frame(&mut a, &ctx, vec![button(at + vec2(48., 0.), false)]);
        frame(&mut a, &ctx, vec![]);
        let dragged = offset(&a, id)[axis];
        assert!(
            dragged >= up + 40.,
            "{row}: drag of 48 px gave {up} -> {dragged}"
        );
        assert_eq!(
            a.editor.history.undo.len(),
            steps + 1,
            "{row}: one undo step per drag"
        );
        a.execute("app.undo");
        assert_eq!(offset(&a, id)[axis], up, "{row}: {}", a.status);
    }
}
