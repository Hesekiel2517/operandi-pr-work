//! Arrange on a Node Material's graph (NG-212).
use super::super::material_canvas::tests::{app, model, node};
use crate::Operandi;
use crate::nodes::schematic_banks::COLUMNS;
use eframe::egui::Rect;

fn rects(app: &mut Operandi) -> Vec<(String, Rect)> {
    let boxes = model(app).boxes;
    boxes
        .iter()
        .filter(|b| b.movable)
        .map(|b| (b.id.0.clone(), b.page_rect()))
        .collect()
}

#[test]
fn ng212_every_node_goes_downstream_with_no_overlap_in_one_step() {
    let (mut app, _) = app();
    let before = rects(&mut app);
    let count = app.editor.history.undo.len();
    app.material_arrange();
    let m = model(&mut app);
    for w in m.wires.iter().filter(|w| w.to.node.0 != COLUMNS) {
        let x = |id: &str| node(&m, id).page_rect();
        assert!(
            x(&w.from.node.0).right() < x(&w.to.node.0).left(),
            "{}",
            w.id
        );
    }
    let after = rects(&mut app);
    for (i, (a, ra)) in after.iter().enumerate() {
        for (b, rb) in &after[i + 1..] {
            assert!(!ra.intersects(*rb), "{a} on {b}");
        }
    }
    assert_eq!(app.editor.history.undo.len(), count + 1);
    assert_eq!(app.editor.history.undo.last().unwrap().label, "Arrange");
    // Again: they are where it puts them already.
    app.material_arrange();
    assert_eq!(app.editor.history.undo.len(), count + 1, "no empty step");
    app.execute("app.undo");
    assert_eq!(rects(&mut app), before);
}

#[test]
fn ng212_with_a_selection_only_those_move() {
    let (mut app, _) = app();
    let before = rects(&mut app);
    app.graph_window.level.shell.selected = ["free:Noise", "free:Mix"].map(String::from).into();
    app.material_arrange();
    let after = rects(&mut app);
    for ((key, was), (_, now)) in before.iter().zip(&after) {
        if !["free:Noise", "free:Mix"].contains(&key.as_str()) {
            assert_eq!(was, now, "{key} moved");
        }
    }
    assert_ne!(before, after);
}

#[test]
fn ng272_arrange_leaves_the_columns_out() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    let before = rects(&mut app);
    app.material_arrange();
    // Its only node is laid out alone, so it stays where it was.
    for ((key, a), (_, b)) in before.iter().zip(rects(&mut app)) {
        assert!((a.min - b.min).length() < 1., "{key}: {a:?} {b:?}");
    }
}
