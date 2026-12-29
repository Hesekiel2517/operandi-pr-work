//! Which points a new vertex map's Init Value goes on (NMS-01..16), on the
//! spec's grid of 4 x 4 polygons, 25 points.
use glam::{DVec3, DVec4};
use operandi_core::color_maps::ColorKind;
use operandi_core::morph_maps::MorphKind;
use operandi_core::*;
use std::collections::BTreeMap;

const SIDE: u32 = 5;
const VALUE: f64 = 0.7;

fn grid() -> Mesh {
    let point = |i: u32| DVec3::new((i % SIDE) as f64, 0., (i / SIDE) as f64);
    let face = |i: u32| {
        let a = i / (SIDE - 1) * SIDE + i % (SIDE - 1);
        Face {
            vertices: vec![a, a + SIDE, a + SIDE + 1, a + 1],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }
    };
    Mesh {
        vertices: (0..SIDE * SIDE).map(point).collect(),
        faces: (0..(SIDE - 1) * (SIDE - 1)).map(face).collect(),
        ..Default::default()
    }
}

/// `N` grids, all selected, the first one active.
fn grids<const N: usize>() -> (Editor, [u64; N]) {
    let mut e = Editor::default();
    let ids = [(); N].map(|_| {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = grid().into();
        item.id
    });
    e.synchronize_identities().unwrap();
    e.scene.selection.item = Some(ids[0]);
    e.scene.selection.also = ids[1..].to_vec().into();
    e.scene.selection.mode = Mode::Vertex;
    e.history.undo.clear();
    (e, ids)
}

fn new_map(e: &mut Editor, value: Option<f64>) {
    let name = "W".into();
    e.dispatch(Command::NewWeightMap { name, value }).unwrap();
}

/// Map `W` of mesh `id`; a point without a value isn't in it.
fn weights(e: &Editor, id: u64) -> BTreeMap<u32, f64> {
    e.scene.item(id).unwrap().mesh.attributes.point_weights["W"].clone()
}

fn at(points: impl IntoIterator<Item = u32>, value: f64) -> BTreeMap<u32, f64> {
    points.into_iter().map(|p| (p, value)).collect()
}

fn everywhere() -> BTreeMap<u32, f64> {
    at(0..SIDE * SIDE, VALUE)
}

/// Makes the map with `select`'s selection and gives its values.
fn made_with(select: impl Fn(&mut Selection)) -> BTreeMap<u32, f64> {
    let (mut e, [id]) = grids();
    select(&mut e.scene.selection);
    new_map(&mut e, Some(VALUE));
    weights(&e, id)
}

#[test]
fn only_the_selected_components_points_get_the_value() {
    let points = made_with(|s| s.vertices = vec![0, 7, 24].into());
    assert_eq!(points, at([0, 7, 24], VALUE), "NMS-01, NMS-02");
    let edges = made_with(|s| {
        s.mode = Mode::Edge;
        s.edges = vec![(0, 1), (23, 24)].into();
    });
    assert_eq!(edges, at([0, 1, 23, 24], VALUE), "NMS-03");
    let polygons = made_with(|s| {
        s.mode = Mode::Polygon;
        s.faces = vec![0, 1].into();
    });
    assert_eq!(polygons, at([0, 1, 2, 5, 6, 7], VALUE), "NMS-04");
}

#[test]
fn nothing_selected_in_the_current_mode_means_every_point() {
    for mode in [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item] {
        assert_eq!(made_with(|s| s.mode = mode), everywhere(), "NMS-05");
    }
    for mode in [Mode::Polygon, Mode::Item] {
        let left_over = made_with(|s| {
            s.vertices = vec![12, 13, 14].into();
            s.mode = mode;
        });
        assert_eq!(left_over, everywhere(), "NMS-06, NMS-07: {mode:?}");
    }
    let one_polygon = made_with(|s| {
        s.vertices = vec![12, 13, 14].into();
        s.mode = Mode::Polygon;
        s.faces = vec![0].into();
    });
    assert_eq!(one_polygon, at([0, 1, 5, 6], VALUE), "NMS-07");
}

#[test]
fn a_zero_is_a_value_and_init_off_leaves_the_map_empty() {
    let (mut e, [id]) = grids();
    e.scene.selection.vertices = vec![3, 4].into();
    new_map(&mut e, Some(0.));
    assert_eq!(weights(&e, id), at([3, 4], 0.), "NMS-08");
    e.dispatch(Command::Undo).unwrap();
    let maps = &e.scene.item(id).unwrap().mesh.attributes.point_weights;
    assert!(!maps.contains_key("W"), "one undo step");
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(weights(&e, id), at([3, 4], 0.));

    let (mut e, [id]) = grids();
    e.scene.selection.vertices = vec![3, 4].into();
    new_map(&mut e, None);
    assert!(weights(&e, id).is_empty(), "NMS-09");
}

/// NMS-10: a selection on one active mesh limits all of them.
#[test]
fn a_selection_on_one_mesh_leaves_the_others_map_empty() {
    let (mut e, [a, b]) = grids();
    e.scene.selection.vertices = vec![6].into();
    new_map(&mut e, Some(VALUE));
    assert_eq!(weights(&e, a), at([6], VALUE));
    assert!(weights(&e, b).is_empty());

    let (mut e, [a, b]) = grids();
    e.scene.selection.vertices = vec![6].into();
    let on_b = ComponentSelection {
        vertices: vec![8, 9].into(),
        ..Default::default()
    };
    e.scene.selection.others.insert(b, on_b);
    new_map(&mut e, Some(VALUE));
    assert_eq!(weights(&e, a), at([6], VALUE));
    assert_eq!(weights(&e, b), at([8, 9], VALUE));

    let (mut e, [a, b]) = grids();
    new_map(&mut e, Some(VALUE));
    assert_eq!(weights(&e, a), everywhere());
    assert_eq!(weights(&e, b), everywhere());
}

/// NMS-Q5 (not measured): Materials mode still fills every point.
#[test]
fn materials_mode_still_fills_every_point() {
    let filled = made_with(|s| {
        s.mode = Mode::Polygon;
        s.faces = vec![0].into();
        s.tag = Some(TagSelection {
            kind: PolygonTagKind::Material,
            regions: Vec::new(),
        });
    });
    assert_eq!(filled, everywhere());
}

/// NMS-11: points only hidden or only locked polygons use are left out.
#[test]
fn points_of_hidden_or_locked_polygons_get_no_value() {
    // The 2 x 2 polygons at the corner; 0, 1, 5 and 6 are theirs alone.
    let corner = [0, 1, 4, 5];
    let left = at(
        (0..SIDE * SIDE).filter(|v| ![0, 1, 5, 6].contains(v)),
        VALUE,
    );
    for kind in [ElementKind::Hide, ElementKind::Lock] {
        let (mut e, [id]) = grids();
        e.scene.selection.mode = Mode::Polygon;
        e.scene.selection.faces = corner.to_vec().into();
        let op = ElementOp::Selected;
        e.dispatch(Command::EditElements { kind, op }).unwrap();
        assert!(e.scene.selection.faces.is_empty());
        new_map(&mut e, Some(VALUE));
        assert_eq!(weights(&e, id), left, "{kind:?}");
    }
}

/// NMS-15: colour maps, on the points and never on polygon corners.
#[test]
fn colour_maps_start_on_the_selection() {
    let color = DVec4::new(0.2, 0.4, 0.6, 1.);
    for kind in ColorKind::ALL {
        for (faces, want) in [(vec![0], vec![0, 1, 5, 6]), (vec![], (0..25).collect())] {
            let (mut e, [id]) = grids();
            e.scene.selection.mode = Mode::Polygon;
            e.scene.selection.faces = faces.into();
            e.dispatch(Command::NewColorMap {
                name: "C".into(),
                kind,
                value: Some(color),
            })
            .unwrap();
            let a = &e.scene.item(id).unwrap().mesh.attributes;
            let points = &a.point_colors["C"];
            assert_eq!(points.keys().copied().collect::<Vec<u32>>(), want);
            assert!(points.values().all(|c| *c == color));
            assert!(!a.corner_colors.contains_key("C"));
        }
    }
}

/// NMS-15, NMS-16: an absolute morph holds the selected points' positions;
/// a relative one starts empty.
#[test]
fn absolute_morphs_start_on_the_selection_and_relative_ones_empty() {
    for (kind, init, want) in [
        (MorphKind::Absolute, true, vec![7, 24]),
        (MorphKind::Absolute, false, vec![]),
        (MorphKind::Relative, true, vec![]),
    ] {
        let (mut e, [id]) = grids();
        e.scene.selection.vertices = vec![7, 24].into();
        let name = "M".into();
        e.dispatch(Command::NewMorph { name, kind, init }).unwrap();
        let mesh = &e.scene.item(id).unwrap().mesh;
        let want: BTreeMap<u32, DVec3> = want
            .into_iter()
            .map(|v| (v, mesh.vertices[v as usize]))
            .collect();
        assert_eq!(mesh.attributes.relative_morphs["M"], want, "{kind:?}");
    }
}
