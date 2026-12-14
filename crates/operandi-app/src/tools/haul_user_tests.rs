//! FreeHaul stage 2 (UIC-326): the user's own hauls, set on the haul icon
//! beside a Tool Properties number field, and how a drag in the 3D view
//! then drives them (several values at once, ahead of the tool's own drag,
//! a click keeping its old job).
use crate::tests::draw;
use crate::tools::haul_tests::{SIZE, haul, open_space, strip_app};
use crate::*;
use operandi_core::haul::{Axis, Button, Slot, feel};

const BEVEL: &str = "Tool:Bevel";
const RIGHT_SIDEWAYS: Slot = Slot {
    button: Button::Right,
    axis: Axis::Sideways,
};
const LEFT_SIDEWAYS: Slot = Slot {
    button: Button::Left,
    axis: Axis::Sideways,
};

/// Polygon Bevel live on the middle quad of the strip.
fn bevel_app(ctx: &Context) -> Operandi {
    let mut a = strip_app(ctx);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![1].into();
    draw(&mut a, ctx, SIZE, vec![]);
    a.activate(Tool::Bevel);
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

fn bevel(a: &Operandi) -> (u32, f64, f64) {
    let p = &a.editor.session.live.as_ref().unwrap().params;
    (p.bevel.segments, p.inset, p.shift)
}

fn assign(a: &mut Operandi, slot: Slot, key: &str, replace: bool) {
    let row = operandi_core::haul::row(Tool::Bevel);
    a.haul_overrides.assign(BEVEL, row, slot, key, replace);
}

#[test]
fn a_right_drag_drives_every_value_given_to_it_at_once() {
    let ctx = Context::default();
    let mut a = bevel_app(&ctx);
    // Right sideways is Segments from the factory; add Inset to it.
    assign(&mut a, RIGHT_SIDEWAYS, "inset", false);
    let (segments, inset, _) = bevel(&a);
    let from = open_space(&a);
    haul(
        &mut a,
        &ctx,
        PointerButton::Secondary,
        from,
        from + vec2(feel::WHOLE_STEP_PX * 2. + 1., 0.),
        Modifiers::NONE,
    );
    let (after_segments, after_inset, _) = bevel(&a);
    assert_eq!(after_segments, segments + 2, "{}", a.status);
    assert!(
        after_inset > inset,
        "{} -> {after_inset}: {}",
        inset,
        a.status
    );
    assert!(a.status.contains("Inset"), "{}", a.status);
}

#[test]
fn ctrl_replaces_and_clear_this_stops_a_value() {
    let ctx = Context::default();
    let mut a = bevel_app(&ctx);
    assign(&mut a, RIGHT_SIDEWAYS, "inset", true);
    let (segments, inset, _) = bevel(&a);
    let from = open_space(&a);
    let to = from + vec2(feel::WHOLE_STEP_PX * 2. + 1., 0.);
    haul(
        &mut a,
        &ctx,
        PointerButton::Secondary,
        from,
        to,
        Modifiers::NONE,
    );
    let (s1, i1, _) = bevel(&a);
    assert_eq!(s1, segments, "Segments no longer hauled");
    assert!(i1 > inset);
    // Clear This on Inset: the right drag drives nothing, so it falls
    // back to the tool's own right drag (DL-09) and Inset stays.
    let row = operandi_core::haul::row(Tool::Bevel);
    a.haul_overrides.clear_value(BEVEL, row, "inset");
    assert!(a.haul_tool(Button::Right).is_none());
    haul(
        &mut a,
        &ctx,
        PointerButton::Secondary,
        from,
        to,
        Modifiers::NONE,
    );
    assert_eq!(bevel(&a).1, i1, "{}", a.status);
}

#[test]
fn a_left_assignment_beats_the_tools_own_drag_off_the_handles() {
    let ctx = Context::default();
    let mut a = bevel_app(&ctx);
    assert!(a.haul_user_owner(Button::Left).is_none());
    assign(&mut a, LEFT_SIDEWAYS, "shift", false);
    assert!(a.haul_user_owner(Button::Left).is_some());
    let (_, inset, shift) = bevel(&a);
    let from = open_space(&a);
    haul(
        &mut a,
        &ctx,
        PointerButton::Primary,
        from,
        from + vec2(60., 0.),
        Modifiers::NONE,
    );
    let (_, after_inset, after_shift) = bevel(&a);
    assert!(
        after_shift > shift,
        "{shift} -> {after_shift}: {}",
        a.status
    );
    // The tool's own off-handle drag (Inset with Shift) didn't run.
    assert_eq!(after_inset, inset);
}

#[test]
fn one_drag_is_one_undo_step() {
    let ctx = Context::default();
    let mut a = bevel_app(&ctx);
    assign(&mut a, RIGHT_SIDEWAYS, "inset", false);
    let start = bevel(&a);
    let from = open_space(&a);
    haul(
        &mut a,
        &ctx,
        PointerButton::Secondary,
        from,
        from + vec2(feel::WHOLE_STEP_PX * 3. + 1., 0.),
        Modifiers::NONE,
    );
    assert_ne!(bevel(&a), start);
    a.run(Command::Undo);
    assert_eq!(bevel(&a), start, "{}", a.status);
}

#[test]
fn a_transform_tools_click_keeps_placing_the_action_center() {
    let ctx = Context::default();
    let mut a = strip_app(&ctx);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![1].into();
    draw(&mut a, &ctx, SIZE, vec![]);
    a.activate(Tool::Move);
    draw(&mut a, &ctx, SIZE, vec![]);
    let owner = a.haul_panel_owner().expect("Move is live");
    let key = {
        // Any haulable number field of Move's panel.
        let p =
            <crate::live_fields::LiveFields as crate::tool_form::ToolFields>::params(&a).unwrap();
        let form = <crate::live_fields::LiveFields as crate::tool_form::ToolFields>::form(&a, &p);
        form.fields()
            .into_iter()
            .find(|f| crate::window_layout::tool_form_haul::haulable(f))
            .map(|f| f.row.key.clone())
            .expect("Move has a number field")
    };
    a.haul_overrides
        .assign(&owner.id(), owner.row(), RIGHT_SIDEWAYS, &key, false);
    let from = open_space(&a);
    let kind = a
        .begin_user_haul(Button::Right, from, a.viewport_rect, Modifiers::NONE)
        .expect("the user's right haul takes the press");
    match kind {
        input::GestureKind::Haul(drag) => assert_eq!(
            drag.click,
            crate::haul_view::HaulClick::PlaceCenter(Tool::Move),
            "UIC-320: a right click still places the Action Center"
        ),
        _ => panic!("not a haul"),
    }
}

#[test]
fn a_drag_on_a_fields_haul_icon_assigns_and_a_click_offers_clear() {
    let ctx = Context::default();
    let mut a = bevel_app(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    let cell = ctx
        .data(|d| d.get_temp::<Rect>(crate::window_layout::tool_form_haul::cell_rect_id("inset")))
        .expect("Inset has a haul icon in Tool Properties");
    let field = a.field_rects["inset"];
    assert!(
        cell.right() <= field.left(),
        "the icon is left of the field"
    );
    // Right button, dragged up: Right up now hauls Inset.
    let from = cell.center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerButton {
            pos: from,
            button: PointerButton::Secondary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
    );
    for k in 1..=4 {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(from - vec2(0., 3. * k as f32))],
        );
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerButton {
            pos: from - vec2(0., 12.),
            button: PointerButton::Secondary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let right_up = Slot {
        button: Button::Right,
        axis: Axis::Up,
    };
    let row = operandi_core::haul::row(Tool::Bevel);
    assert_eq!(
        a.haul_overrides.slots_of(BEVEL, row, "inset"),
        vec![right_up],
        "{}",
        a.status
    );
    assert!(a.status.contains("Inset"), "{}", a.status);
    // The factory's Right sideways (Segments) is untouched.
    assert_eq!(
        a.haul_overrides.targets(BEVEL, row, RIGHT_SIDEWAYS),
        vec!["bevel_segments"]
    );
}

/// Jason, 2026-12-13: the bevel family's own drag shows on its fields'
/// haul icons (Polygon Bevel Shift and Inset had none).
#[test]
fn bevel_fields_show_their_own_drag() {
    use crate::haul_view::Owner;
    use crate::window_layout::tool_form_haul::own_drag_slots;
    let left = |axis| {
        vec![Slot {
            button: Button::Left,
            axis,
        }]
    };
    assert_eq!(
        own_drag_slots(Owner::Tool(Tool::Bevel), "shift"),
        left(Axis::Up)
    );
    assert_eq!(
        own_drag_slots(Owner::Tool(Tool::Bevel), "inset"),
        left(Axis::Sideways)
    );
    assert_eq!(
        own_drag_slots(Owner::Tool(Tool::EdgeBevel), "chamfer_offset"),
        left(Axis::Sideways)
    );
    assert_eq!(
        own_drag_slots(Owner::Tool(Tool::EdgeBevel), "ebc_mitering"),
        left(Axis::Up)
    );
    assert_eq!(
        own_drag_slots(Owner::Tool(Tool::SmoothShift), "sst_offset"),
        left(Axis::Sideways)
    );
    assert!(own_drag_slots(Owner::Tool(Tool::Move), "shift").is_empty());
}
