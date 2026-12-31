//! Unbevel must not leave a wrong mesh: bevels it can't take back yet are
//! refused with nothing changed. And a point or polygon selection left over
//! from another mode doesn't stop an edge command.
use glam::DVec3;
use operandi_core::*;

/// A 1 m cube with `picked` edges beveled 0.1 m, and its long edges (the
/// bevels' rows run along them).
fn beveled(rows: u32, picked: impl Fn(&Mesh) -> Vec<(u32, u32)>) -> (Mesh, Vec<(u32, u32)>) {
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let (mesh, _) = edge_bevel_geometry(&cube, &picked(&cube), 0.1, rows, 100., false).unwrap();
    let long =
        |&(a, b): &(u32, u32)| mesh.vertices[a as usize].distance(mesh.vertices[b as usize]) > 0.5;
    let edges = mesh.edges().into_iter().filter(long).collect();
    (mesh, edges)
}

fn editor(mesh: Mesh, edges: Vec<(u32, u32)>) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = edges.into();
    e
}

#[test]
fn a_bevel_on_every_edge_of_a_cube_is_refused() {
    for (rows, long) in [(1, 24), (2, 36), (4, 60)] {
        let (mesh, edges) = beveled(rows, |m| m.edges().to_vec());
        assert_eq!(edges.len(), long);
        let mut e = editor(mesh, edges);
        let before = e.clone();
        let why = e
            .dispatch(Command::EdgeCommand(EdgeCommand::Unbevel))
            .unwrap_err();
        assert!(why.contains("Nothing changed"), "{rows}: {why}");
        assert!(e == before, "{rows}");
    }
}

/// One beveled edge with one segment: the strip's own two long edges.
fn one_edge() -> (Mesh, Vec<(u32, u32)>) {
    let (mesh, mut edges) = beveled(1, |m| vec![m.edges()[0]]);
    let strip = |f: &Face| {
        let p = |i: usize| mesh.vertices[f.vertices[i % 4] as usize];
        f.vertices.len() == 4 && (0..4).any(|i| p(i).distance(p(i + 1)) < 0.5)
    };
    let strip = mesh
        .faces
        .iter()
        .find(|f| strip(f))
        .unwrap()
        .vertices
        .clone();
    edges.retain(|(a, b)| strip.contains(a) && strip.contains(b));
    assert_eq!(edges.len(), 2);
    (mesh, edges)
}

#[test]
fn one_beveled_edge_comes_back_whatever_the_other_modes_hold() {
    let (mesh, edges) = one_edge();
    let points = mesh.vertices.len() as u32;
    let faces = mesh.faces.len() as u32;
    for leftover in [false, true] {
        let mut e = editor(mesh.clone(), edges.clone());
        if leftover {
            e.scene.selection.vertices = (0..points).collect();
            e.scene.selection.faces = (0..faces).collect();
        }
        let before = e.scene.clone();
        e.dispatch(Command::EdgeCommand(EdgeCommand::Unbevel))
            .unwrap();
        let out = &e.scene.active().unwrap().mesh;
        assert_eq!((out.vertices.len(), out.faces.len()), (8, 6));
        for v in out.vertices.iter() {
            assert!(v.abs().abs_diff_eq(DVec3::splat(0.5), 1e-9), "{v}");
        }
        // The old numbers mean other points and polygons now.
        assert!(e.scene.selection.vertices.is_empty());
        assert!(e.scene.selection.faces.is_empty());
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before);
    }
}
