//! The timeline's Time Settings popover (TK-03, #215): its dropdowns open
//! and pick without closing it, and its range fields' arrows step on a
//! click and change the value live on a drag, one undo step per drag
//! (UIC-53, UIC-182).
use crate::tests::{box_app, draw};
use crate::*;
use egui::accesskit::{self, Role};
use operandi_core::animation;

const SIZE: Vec2 = vec2(1400., 900.);

fn context() -> Context {
    let ctx = Context::default();
    crate::theme::install(&ctx);
    ctx.enable_accesskit();
    ctx
}

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) -> Vec<accesskit::Node> {
    draw(a, ctx, SIZE, events)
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

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) -> Vec<accesskit::Node> {
    frame(a, ctx, vec![Event::PointerMoved(at)]);
    frame(a, ctx, vec![button(at, true)]);
    frame(a, ctx, vec![button(at, false)]);
    frame(a, ctx, vec![])
}

/// The node labelled `label` (with `role`), if drawn.
fn find<'n>(nodes: &'n [accesskit::Node], role: Role, label: &str) -> Option<&'n accesskit::Node> {
    nodes
        .iter()
        .find(|n| n.role() == role && text(n) == Some(label) && n.bounds().is_some())
}

/// A node's text: its label, or a plain label's value.
fn text(n: &accesskit::Node) -> Option<&str> {
    n.label().or_else(|| n.value())
}

fn labels(nodes: &[accesskit::Node]) -> Vec<String> {
    nodes
        .iter()
        .filter_map(|n| text(n).map(|l| format!("{:?} {l}", n.role())))
        .collect()
}

/// A box scene with the timeline open and its Time Settings popover shown.
fn open_settings(ctx: &Context) -> (Operandi, Vec<accesskit::Node>) {
    let mut a = box_app();
    a.execute("operandi.anim.timeline");
    let nodes = frame(&mut a, ctx, vec![]);
    let _ = nodes;
    let nodes = frame(&mut a, ctx, vec![]);
    assert!(a.timeline.open, "{}", a.status);
    let gear =
        find(&nodes, Role::Button, "⚙").unwrap_or_else(|| panic!("no gear: {:?}", labels(&nodes)));
    click(&mut a, ctx, bounds(gear).center());
    // Its size is known from its first frame on; read it once settled.
    let nodes = frame(&mut a, ctx, vec![]);
    assert!(is_open(&nodes), "{:?}", labels(&nodes));
    (a, nodes)
}

fn is_open(nodes: &[accesskit::Node]) -> bool {
    find(nodes, Role::Label, "Scene End").is_some()
}

/// The value box on the same row as label `row`, right of it.
fn field_of(nodes: &[accesskit::Node], row: &str) -> Rect {
    let label = bounds(find(nodes, Role::Label, row).expect("row label"));
    nodes
        .iter()
        .filter(|n| n.role() == Role::SpinButton && n.bounds().is_some())
        .map(bounds)
        .filter(|b| b.y_range().contains(label.center().y) && b.min.x > label.max.x)
        .min_by(|x, y| x.min.x.total_cmp(&y.min.x))
        .unwrap_or_else(|| panic!("no field on {row}: {:?}", labels(nodes)))
}

/// The centre of the arrows right of the field `field` (scrub::split).
fn arrows(field: Rect) -> Pos2 {
    pos2(
        field.max.x + 2. + crate::scrub::HANDLE_WIDTH / 2.,
        field.center().y,
    )
}

fn scene_end(a: &Operandi) -> f64 {
    animation::frames(a.editor.scene.time.rate, a.editor.scene.time.end)
}

#[test]
fn a_dropdown_in_time_settings_opens_and_picks_without_closing_it() {
    let ctx = context();
    let (mut a, nodes) = open_settings(&ctx);
    // Time Display's dropdown: the combo box on its row.
    let row = bounds(find(&nodes, Role::Label, "Time Display").expect("row"));
    let combo = nodes
        .iter()
        .filter(|n| n.role() == Role::ComboBox && n.bounds().is_some())
        .map(bounds)
        .find(|b| b.y_range().contains(row.center().y))
        .unwrap_or_else(|| panic!("no combo: {:?}", labels(&nodes)));
    let nodes = click(&mut a, &ctx, combo.center());
    assert!(is_open(&nodes), "opening the dropdown closed the popover");
    let seconds = find(&nodes, Role::Button, "Seconds")
        .unwrap_or_else(|| panic!("no Seconds: {:?}", labels(&nodes)));
    let nodes = click(&mut a, &ctx, bounds(seconds).center());
    assert_eq!(
        a.editor.scene.animation.settings.display,
        animation::TimeDisplay::Seconds,
        "{}",
        a.status
    );
    assert!(is_open(&nodes), "picking an option closed the popover");
    // A click away from it still closes it.
    let nodes = click(&mut a, &ctx, pos2(700., 300.));
    assert!(!is_open(&nodes));
}

#[test]
fn time_settings_range_arrows_step_on_a_click_and_drag_live_as_one_undo_step() {
    let ctx = context();
    let (mut a, nodes) = open_settings(&ctx);
    let end = scene_end(&a);
    let at = arrows(field_of(&nodes, "Scene End"));
    // A click on the right half steps up by one, on the left half down.
    let nodes = click(&mut a, &ctx, at + vec2(3., 0.));
    assert_eq!(scene_end(&a), end + 1., "{}", a.status);
    assert!(is_open(&nodes));
    click(&mut a, &ctx, at - vec2(3., 0.));
    assert_eq!(scene_end(&a), end, "{}", a.status);
    // A drag to the right raises it live, frame by frame.
    let steps = a.editor.history.undo.len();
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    frame(&mut a, &ctx, vec![button(at, true)]);
    let mut seen = Vec::new();
    for i in 1..=6 {
        frame(
            &mut a,
            &ctx,
            vec![Event::PointerMoved(at + vec2(8. * i as f32, 0.))],
        );
        seen.push(scene_end(&a));
    }
    assert!(seen[2] > end, "not live during the drag: {seen:?}");
    let last = at + vec2(48., 0.);
    frame(&mut a, &ctx, vec![button(last, false)]);
    frame(&mut a, &ctx, vec![]);
    let dragged = scene_end(&a);
    assert!(dragged >= end + 10., "{end} -> {dragged}");
    assert_eq!(
        a.editor.history.undo.len(),
        steps + 1,
        "one undo step per drag"
    );
    a.execute("app.undo");
    assert_eq!(scene_end(&a), end, "{}", a.status);
}
