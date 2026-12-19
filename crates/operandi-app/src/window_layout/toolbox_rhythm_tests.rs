//! Taller toolbox rows (2026-12-18): the measured sizes TBH-01..07, read
//! back from where the Polygon and Vertex tabs drew their rows in Open.
use crate::tests::draw;
use crate::toolbox::{self, command_icon, command_row_height, command_text, row_icon, row_text};
use crate::window_layout::toolbox_rhythm as rhythm;
use crate::*;
use glam::DVec3;

const TALL: Vec2 = vec2(1440., 2000.);

fn drawn(category: toolbox::Category, mode: Mode) -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE * 2., 1)
            .unwrap()
            .into();
    a.category = category;
    a.run(Command::Mode(mode));
    draw(&mut a, &ctx, TALL, vec![]);
    draw(&mut a, &ctx, TALL, vec![]);
    (a, ctx)
}

fn rect(a: &Operandi, key: &str) -> Rect {
    *a.toolbox_rects
        .get(key)
        .or_else(|| a.form_rects.get(key))
        .unwrap_or_else(|| panic!("nothing drawn as {key:?}"))
}

/// The gap from `upper`'s bottom to `lower`'s top.
fn gap(a: &Operandi, upper: &str, lower: &str) -> f32 {
    rect(a, lower).top() - rect(a, upper).bottom()
}

#[test]
fn row_sizes_at_normal_and_their_scaling() {
    toolbox::set_icon_scale(1.);
    // TBH-01, TBH-02: 32 pt tool rows with a 32 pt icon, name at 35 pt.
    assert_eq!(toolbox::row_height(), 32.);
    assert_eq!(row_icon(), 32.);
    assert_eq!(row_text(), 35.);
    let row = Rect::from_min_size(pos2(10., 100.), vec2(200., 32.));
    assert_eq!(
        toolbox::row_icon_rect(row, row_icon()),
        Rect::from_min_size(row.min, vec2(32., 32.))
    );
    // TBH-04: 20 pt command rows, a 20 pt icon column, name at 23 pt.
    assert_eq!(command_row_height(), 20.);
    assert_eq!(command_icon(), 20.);
    assert_eq!(command_text(), 23.);
    // Large icons scale the rows; the name stays 3 pt after the icon.
    toolbox::set_icon_scale(1.25);
    assert_eq!(toolbox::row_height(), 40.);
    assert_eq!(row_text(), 43.);
    assert_eq!(command_row_height(), 25.);
    toolbox::set_icon_scale(1.);
}

#[test]
fn polygon_tab_rows_groups_and_headers() {
    toolbox::set_icon_scale(1.);
    let (a, _ctx) = drawn(toolbox::Category::Polygon, Mode::Polygon);
    // TBH-07: the Tools header is 16 pt with 4 pt above and below (plus
    // the group's 1 pt edge below, TBH-05).
    let tools = rect(&a, "Polygon Tools");
    assert_eq!(tools.height(), rhythm::HEADER_HEIGHT);
    let drawer = rect(&a, crate::tool_tab_cycle::DRAWER);
    assert_eq!(tools.top() - drawer.top(), 4.);
    assert_eq!(gap(&a, "Polygon Tools", "Polygon Pen"), 5.);
    // TBH-01, TBH-05: 32 pt tool rows, 2 pt apart, tools and commands
    // with icons alike.
    for key in [
        "Polygon Pen",
        "Bevel",
        "Extrude",
        "Spike",
        "Polygon Reduction",
    ] {
        assert_eq!(rect(&a, key).height(), 32., "{key}");
    }
    assert_eq!(gap(&a, "Polygon Pen", "Bevel"), 2.);
    assert_eq!(gap(&a, "Bevel", "Twist Bevel"), 2.);
    // TBH-07: the Commands header between the groups.
    assert_eq!(rect(&a, "Commands").height(), 16.);
    assert_eq!(gap(&a, "Polygon Reduction", "Commands"), 5.);
    assert_eq!(gap(&a, "Commands", "Make"), 5.);
    // TBH-04: command rows are 20 pt, with or without an icon, whatever
    // their look (Split and Flip are natural, Triple has an icon).
    for key in [
        "Make",
        "Set Position",
        "Triple",
        "Flip",
        "Split",
        "Set Material",
    ] {
        let row = rect(&a, key);
        assert_eq!(row.height(), 20., "{key}");
        assert_eq!(row.width(), rect(&a, "Make").width(), "{key} is full width");
    }
    assert_eq!(gap(&a, "Make", "Set Position"), 2.);
    assert_eq!(gap(&a, "Set Position", "Triple"), 2.);
}

#[test]
fn vertex_tab_divider_and_command_rows() {
    toolbox::set_icon_scale(1.);
    let (a, _ctx) = drawn(toolbox::Category::Vertex, Mode::Vertex);
    assert_eq!(rect(&a, "Vertex Tools").height(), 16.);
    assert_eq!(rect(&a, "Vertex Bevel").height(), 32.);
    assert_eq!(rect(&a, "Vertex Commands").height(), 16.);
    assert_eq!(rect(&a, "New Vertex").height(), 20.);
    assert_eq!(gap(&a, "New Vertex", "Make"), 2.);
}

/// TBH-06: two groups split by a divider are 12 pt apart edge to edge,
/// plus each group's 1 pt edge; the line sits 6 pt below the upper group.
#[test]
fn divider_between_groups() {
    let ctx = Context::default();
    let mut ui_rects = Vec::new();
    let _ = ctx.run(RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let mut groups = rhythm::Groups::default();
            let row = |ui: &mut Ui| ui.allocate_exact_size(vec2(100., 20.), Sense::hover()).0;
            groups.before(ui, &crate::form::command_form::Item::Space(0.));
            let button = crate::form::command_form::Item::Widget(String::new());
            groups.before(ui, &button);
            ui_rects.push(row(ui));
            groups.before(ui, &crate::form::command_form::Item::Separator);
            ui_rects.push(rhythm::divider(ui));
            groups.before(ui, &button);
            ui_rects.push(row(ui));
        });
    });
    let [upper, divider, lower] = ui_rects[..] else {
        panic!("three rects")
    };
    assert_eq!(divider.top() - upper.bottom(), rhythm::GROUP_EDGE);
    assert_eq!(divider.height(), 12.);
    assert_eq!(lower.top() - divider.bottom(), rhythm::GROUP_EDGE);
    assert_eq!(lower.top() - upper.bottom(), 14.);
}
