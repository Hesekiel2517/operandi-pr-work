//! The status bar after Convert to Polygons (convert_ui.rs, CVS-13).
use crate::tests::box_app;
use crate::*;

/// A box app in Edges mode with the first `count` edges of polygon 0.
fn with_edges(count: usize) -> Operandi {
    let mut a = box_app();
    let ring = a.editor.scene.active().unwrap().mesh.faces[0]
        .vertices
        .clone();
    let edge = |i: usize| {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        (p.min(q), p.max(q))
    };
    a.editor.scene.selection.mode = Mode::Edge;
    a.editor.scene.selection.edges = (0..count).map(edge).collect::<Vec<_>>().into();
    a
}

#[test]
fn an_empty_result_says_why_and_where_the_edges_are() {
    let mut a = with_edges(2);
    let edges = a.editor.scene.selection.edges.clone();
    a.execute("Convert to Polygons");
    assert_eq!(a.editor.scene.selection.mode, Mode::Polygon);
    assert!(a.editor.scene.selection.faces.is_empty());
    assert_eq!(
        a.status,
        "No polygon has all its corners on the selected edges. \
         Your edges are still selected in Edges mode."
    );
    a.run(Command::Mode(Mode::Edge));
    assert_eq!(a.editor.scene.selection.edges, edges);
}

#[test]
fn a_mode_button_with_alt_says_the_same() {
    let mut by_line = with_edges(2);
    by_line.execute("Convert to Polygons");
    let mut by_button = with_edges(2);
    let convert = SelectionOperation::Convert(Mode::Polygon);
    by_button.run_button_action(crate::button_variants::ButtonAction::Selection(convert));
    assert_eq!(by_button.status, by_line.status);
}

#[test]
fn a_result_or_an_empty_selection_adds_no_message() {
    for count in [0, 3] {
        let mut a = with_edges(count);
        a.execute("Convert to Polygons");
        assert_eq!(a.editor.scene.selection.mode, Mode::Polygon);
        assert_eq!(a.editor.scene.selection.faces.len(), usize::from(count > 0));
        assert!(!a.status.contains("still selected"), "{}", a.status);
    }
}
