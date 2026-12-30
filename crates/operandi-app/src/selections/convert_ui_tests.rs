//! The status bar after Convert to Polygons (convert_ui.rs, CVS-13).
use crate::tests::{box_app, face};
use crate::*;
use operandi_core::Mesh;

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

/// #2959: only the edges that meet at the center of a triangle fan, without
/// the ring, then Alt+click on Polygons.
#[test]
fn a_fans_center_edges_give_every_triangle() {
    const SIDES: u32 = 6;
    let mut a = box_app();
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    **mesh = Mesh::default();
    mesh.vertices.push(DVec3::ZERO);
    for i in 0..SIDES {
        let angle = std::f64::consts::TAU * f64::from(i) / f64::from(SIDES);
        mesh.vertices.push(DVec3::new(angle.cos(), 0., angle.sin()));
        mesh.faces.push(face(vec![0, 1 + (i + 1) % SIDES, 1 + i]));
    }
    a.editor.scene.selection.mode = Mode::Edge;
    a.editor.scene.selection.edges = (1..=SIDES).map(|v| (0, v)).collect::<Vec<_>>().into();
    let convert = crate::button_variants::resolve(
        crate::button_variants::ButtonId::Polygons,
        crate::button_variants::Mods::ALT,
    );
    a.run_button_action(convert.action);
    let selection = &a.editor.scene.selection;
    assert_eq!(selection.mode, Mode::Polygon);
    assert_eq!(selection.faces, (0..SIDES).collect::<Vec<_>>());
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
