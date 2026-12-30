//! Join at Center (JC-01..31, issue #2583). The numbered acceptance checks
//! are the brief's; the rest cover its other rules.
use glam::{DVec2, DVec3, dvec3};
use operandi_core::background_constraint::BackgroundConstraint;
use operandi_core::*;

const MINUS_BORDER: [u32; 3] = [6, 7, 8];
const PLUS_BORDER: [u32; 3] = [0, 1, 2];

fn face(vertices: &[u32]) -> Face {
    Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn mesh_of(vertices: Vec<DVec3>, polygons: &[&[u32]]) -> Mesh {
    Mesh {
        vertices,
        faces: polygons.iter().map(|p| face(p)).collect(),
        ..Default::default()
    }
}

/// Two strips of two quads, `gap` from the X plane on either side: points
/// 0-2 and 6-8 are the borders, 3-5 and 9-11 the outer edges.
fn strips(gap: f64) -> Mesh {
    let mut points = Vec::new();
    for side in [1., -1.] {
        for x in [gap, 1.5] {
            points.extend((0..3).map(|y| dvec3(side * x, f64::from(y), 0.)));
        }
    }
    mesh_of(
        points,
        &[
            &[0, 3, 4, 1],
            &[1, 4, 5, 2],
            &[6, 7, 10, 9],
            &[7, 8, 11, 10],
        ],
    )
}

fn joining(axis: usize) -> Symmetry {
    Symmetry {
        axis: Some(axis),
        join_at_center: true,
        ..Symmetry::OFF
    }
}

fn editor(mesh: Mesh, symmetry: Symmetry) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Symmetry(symmetry)).unwrap();
    e
}

fn select(e: &mut Editor, points: &[u32]) {
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = points.to_vec().into();
}

fn both_borders(e: &mut Editor) {
    select(e, &[PLUS_BORDER, MINUS_BORDER].concat());
}

fn mesh(e: &Editor) -> Mesh {
    Mesh::clone(&e.scene.active().unwrap().mesh)
}

fn count(e: &Editor) -> usize {
    mesh(e).vertices.len()
}

fn on_plane(e: &Editor) -> usize {
    mesh(e).vertices.iter().filter(|p| p.x == 0.).count()
}

fn preview(e: &mut Editor, delta: DVec3) {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = delta;
    e.dispatch(Command::Preview(p)).unwrap();
}

fn release(e: &mut Editor) {
    e.dispatch(Command::CommitViewportTransformStep).unwrap();
}

/// One drag with `tool`, released with the tool still open.
fn drag(e: &mut Editor, tool: Tool, delta: DVec3) {
    e.dispatch(Command::Activate(tool)).unwrap();
    preview(e, delta);
    release(e);
}

fn exactly_symmetric(m: &Mesh, symmetry: Symmetry) {
    m.validate().unwrap();
    let bad = symmetry::unpaired_points(m, symmetry, 0.);
    assert!(bad.is_empty(), "unpaired {bad:?}: {:?}", m.vertices);
}

#[test]
fn check_1_borders_that_reach_the_center_join() {
    for distance in [0.5, 0.8] {
        let mut e = editor(strips(0.5), joining(0));
        both_borders(&mut e);
        drag(&mut e, Tool::Move, dvec3(-distance, 0., 0.));
        assert_eq!((count(&e), on_plane(&e)), (9, 3), "drag of {distance}");
        assert_eq!(mesh(&e).faces.len(), 4);
        exactly_symmetric(&mesh(&e), Symmetry::x());
    }
    let mut e = editor(strips(0.5), joining(0));
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.49, 0., 0.));
    assert_eq!((count(&e), on_plane(&e)), (12, 0));
}

#[test]
fn check_2_off_is_as_before() {
    let mut e = editor(strips(0.5), Symmetry::x());
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!(count(&e), 12);
    assert!((mesh(&e).vertices[0].x + 0.3).abs() < 1e-12);
    // The option does nothing while Symmetry itself is off (JC-03).
    let mut e = editor(strips(0.5), joining(0));
    let off = e.symmetry.off_like();
    e.dispatch(Command::Symmetry(off)).unwrap();
    select(&mut e, &PLUS_BORDER);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert!((mesh(&e).vertices[0].x + 0.3).abs() < 1e-12);
}

#[test]
fn check_3_dragging_back_frees_the_points() {
    let mut e = editor(strips(0.5), joining(0));
    both_borders(&mut e);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    preview(&mut e, dvec3(-0.8, 0.25, 0.));
    assert_eq!((count(&e), on_plane(&e)), (12, 6));
    // Only the part across the plane is lost.
    assert_eq!(mesh(&e).vertices[1], dvec3(0., 1.25, 0.));
    preview(&mut e, dvec3(-0.2, 0., 0.));
    assert_eq!((count(&e), on_plane(&e)), (12, 0));
    assert!((mesh(&e).vertices[0].x - 0.3).abs() < 1e-12);
    // Escape leaves the mesh as it was (JC-23).
    preview(&mut e, dvec3(-0.8, 0., 0.));
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(mesh(&e), strips(0.5));
}

#[test]
fn check_4_one_undo_takes_back_the_drag_and_the_join() {
    let mut e = editor(strips(0.5), joining(0));
    both_borders(&mut e);
    let before = e.scene.clone();
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    let joined = e.scene.clone();
    // With the tool still open.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, joined);
    // And as the tool's one step.
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e), strips(0.5));
    assert_eq!(e.scene.selection.vertices, before.selection.vertices);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, joined);
}

#[test]
fn a_joined_mesh_saves_and_opens_again() {
    let mut e = editor(strips(0.5), joining(0));
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    e.dispatch(Command::Drop).unwrap();
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.active().unwrap().mesh, e.scene.active().unwrap().mesh);
}

#[test]
fn check_5_a_polygon_across_the_center_disappears() {
    let points = [-1.5, -0.5, 0.5, 1.5]
        .iter()
        .flat_map(|&x| [dvec3(x, 0., 0.), dvec3(x, 1., 0.)])
        .collect();
    let strip = mesh_of(points, &[&[0, 2, 3, 1], &[2, 4, 5, 3], &[4, 6, 7, 5]]);
    let mut e = editor(strip, joining(0));
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![(2, 3), (4, 5)].into();
    drag(&mut e, Tool::Move, dvec3(-0.7, 0., 0.));
    let m = mesh(&e);
    assert_eq!((m.vertices.len(), m.faces.len()), (6, 2));
    exactly_symmetric(&m, Symmetry::x());
    // The two edges are one now, and it is selected (JC-22).
    assert_eq!(e.scene.selection.edges, vec![(2, 3)]);
}

#[test]
fn check_6_closed_shapes_stop_but_stay_apart() {
    let cube = |x| primitive::segmented_cube(dvec3(x, 0., 0.), DVec3::ONE, [1; 3]).unwrap();
    let mut both = cube(1.);
    append_mesh(&mut both, cube(-1.)).unwrap();
    let mut e = editor(both, joining(0));
    let all: Vec<u32> = (0..16).collect();
    select(&mut e, &all);
    // 0.5 to the plane; the far faces stay clear of it.
    drag(&mut e, Tool::Move, dvec3(-0.7, 0., 0.));
    let m = mesh(&e);
    m.validate().unwrap();
    assert_eq!((m.vertices.len(), m.faces.len()), (16, 12));
    assert_eq!(on_plane(&e), 8);
    let said = e.symmetry_note.as_deref().unwrap();
    assert!(said.starts_with("Can't join at the center"), "{said}");
    assert_eq!(e.scene.selection.vertices.len(), 16);
}

#[test]
fn rows_pushed_flat_stay_apart_and_nothing_is_deleted() {
    // JC-29: joining would put four polygons on the outer edge.
    let mut points = Vec::new();
    for side in [1., -1.] {
        for x in [0.5, 1., 1.5] {
            points.extend([dvec3(side * x, 0., 0.), dvec3(side * x, 1., 0.)]);
        }
    }
    let rows = mesh_of(
        points,
        &[&[0, 2, 3, 1], &[2, 4, 5, 3], &[6, 7, 9, 8], &[8, 9, 11, 10]],
    );
    let mut e = editor(rows, joining(0));
    select(&mut e, &[0, 1, 2, 3, 6, 7, 8, 9]);
    drag(&mut e, Tool::Move, dvec3(-1.2, 0., 0.));
    assert_eq!((count(&e), mesh(&e).faces.len()), (12, 4));
    assert_eq!(on_plane(&e), 8);
    assert!(e.symmetry_note.is_some());
}

#[test]
fn check_7_points_without_a_moved_twin_only_stop() {
    let mut e = editor(strips(0.5), joining(0));
    select(&mut e, &PLUS_BORDER);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!((count(&e), on_plane(&e)), (12, 3));

    let mut lopsided = strips(0.5);
    lopsided.vertices[6].y = -0.25;
    let mut e = editor(lopsided, joining(0));
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    // Points 0 and 6 aren't twins; the other two pairs join.
    assert_eq!((count(&e), on_plane(&e)), (10, 4));
}

#[test]
fn check_8_points_already_on_the_plane_stay_two() {
    let mut touching = strips(0.5);
    for v in [2, 8] {
        touching.vertices[v].x = 0.;
    }
    let mut e = editor(touching, joining(0));
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!((count(&e), on_plane(&e)), (10, 4));
}

/// Check 9: each tool, about the origin.
#[test]
fn rotate_scale_and_transform_join_too() {
    let run = |tool: Tool, change: &dyn Fn(&mut Parameters)| {
        let mut e = editor(strips(0.5), joining(0));
        both_borders(&mut e);
        e.dispatch(Command::Activate(tool)).unwrap();
        e.dispatch(Command::SetActionCenter(DVec3::ZERO)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        change(&mut p);
        e.dispatch(Command::Preview(p)).unwrap();
        release(&mut e);
        mesh(&e).validate().unwrap();
        (count(&e), on_plane(&e))
    };
    // A quarter turn puts the point at the origin's height on the plane and
    // carries the two above it past.
    let turned = run(Tool::Rotate, &|p| p.delta = dvec3(0., 0., 90.));
    assert_eq!(turned.1 + 12, turned.0 + 2 * turned.1, "{turned:?}");
    assert!(turned.1 > 0);
    assert_eq!(run(Tool::Scale, &|p| p.delta = dvec3(0., 1., 1.)), (9, 3));
    let negative = |p: &mut Parameters| {
        p.negative_scale = true;
        p.delta = dvec3(-0.5, 1., 1.);
    };
    assert_eq!(run(Tool::Scale, &negative), (9, 3));
    let moved = |p: &mut Parameters| p.delta = dvec3(0.8, 0., 0.);
    // The placed center is on the plane, so the minus side leads.
    assert_eq!(run(Tool::Transform, &moved), (9, 3));
}

#[test]
fn a_falloff_joins_only_the_pairs_that_arrive() {
    let mut e = editor(strips(0.5), joining(0));
    both_borders(&mut e);
    let falloff = LinearFalloff {
        start: DVec3::ZERO,
        end: dvec3(0., 2., 0.),
        ..Default::default()
    };
    e.dispatch(Command::SpatialFalloff(Some(falloff.into())))
        .unwrap();
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!((count(&e), on_plane(&e)), (11, 1));
    // JC-29b: a plain drag goes on from the joined points.
    assert!(!e.next_drag_adds_up(transform_repeat::DragPart::Move));
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e), strips(0.5));
}

#[test]
fn every_axis_an_offset_and_the_work_plane() {
    for axis in 0..3 {
        for offset in [0., 0.3] {
            // The strips turned so their gap runs along `axis`.
            let mut turned = strips(0.5);
            for p in &mut turned.vertices {
                let q = *p;
                p[axis] = q.x + offset;
                p[(axis + 1) % 3] = q.y;
                p[(axis + 2) % 3] = q.z;
            }
            let symmetry = Symmetry {
                offset,
                ..joining(axis)
            };
            let mut e = editor(turned, symmetry);
            both_borders(&mut e);
            let mut inward = DVec3::ZERO;
            inward[axis] = -0.8;
            drag(&mut e, Tool::Move, inward);
            assert_eq!(count(&e), 9, "axis {axis}, offset {offset}");
            let m = mesh(&e);
            assert_eq!(m.vertices.iter().filter(|p| p[axis] == offset).count(), 3);
            m.validate().unwrap();
        }
    }
    let mut shifted = strips(0.5);
    for p in &mut shifted.vertices {
        p.x += 2.;
    }
    let mut e = editor(shifted, Symmetry::OFF);
    e.scene.workplane = Workplane {
        fixed: true,
        center: dvec3(2., 0., 0.),
        ..e.scene.workplane
    };
    e.dispatch(Command::Symmetry(Symmetry {
        work_plane: true,
        ..joining(0)
    }))
    .unwrap();
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!(count(&e), 9);
    let there = mesh(&e).vertices.iter().filter(|p| p.x == 2.).count();
    assert_eq!(there, 3);
}

#[test]
fn a_moved_and_turned_item_uses_its_own_plane() {
    let mut e = editor(strips(0.5), joining(0));
    let item = e.scene.active_mut().unwrap();
    item.transform.translation = dvec3(3., 1., -2.);
    item.transform.rotation = dvec3(0., 0., std::f64::consts::FRAC_PI_2);
    both_borders(&mut e);
    // The item's X runs along the world's Y.
    drag(&mut e, Tool::Move, dvec3(0., -0.8, 0.));
    assert_eq!((count(&e), on_plane(&e)), (9, 3));
}

#[test]
fn element_move_stops_and_joins_an_edge_pair() {
    let mut e = editor(strips(0.5), joining(0));
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    let item = e.scene.active().unwrap().id;
    e.dispatch(Command::Activate(Tool::Tweak)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.tweak = Some(TweakGrab {
        item,
        element: TweakElement::Edge(0, 1),
    });
    p.delta = dvec3(-0.8, 0., 0.);
    e.dispatch(Command::Preview(p)).unwrap();
    assert_eq!((count(&e), on_plane(&e)), (12, 4));
    release(&mut e);
    assert_eq!((count(&e), on_plane(&e)), (10, 2));
    // Its Position field still reworks that drag.
    let mut held = e.held_element_params().unwrap();
    held.delta = dvec3(-0.2, 0., 0.);
    e.dispatch(Command::AdjustTransformStep(held)).unwrap();
    assert_eq!((count(&e), on_plane(&e)), (12, 0));
}

#[test]
fn check_10_a_morph_stops_but_never_joins() {
    let mut e = editor(strips(0.5), joining(0));
    e.dispatch(Command::NewMorph {
        name: "M".into(),
        kind: morph_maps::MorphKind::Relative,
        init: true,
    })
    .unwrap();
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    e.dispatch(Command::Drop).unwrap();
    let m = mesh(&e);
    assert_eq!(m.vertices, strips(0.5).vertices);
    let moved = &m.attributes.relative_morphs["M"];
    assert_eq!(moved[&0], dvec3(-0.5, 0., 0.));
    assert_eq!(moved[&6], dvec3(0.5, 0., 0.));
}

#[test]
fn check_10_items_mode_and_uv_views_are_unchanged() {
    let mut e = editor(strips(0.5), joining(0));
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    drag(&mut e, Tool::Move, dvec3(-3., 0., 0.));
    assert_eq!(mesh(&e), strips(0.5));
    assert_eq!(e.scene.active().unwrap().transform.translation.x, -3.);

    let corners = |x: f64| {
        let at = |x, y| Some(DVec2::new(x, y));
        vec![at(x, 0.), at(x + 0.4, 0.), at(x + 0.4, 1.), at(x, 1.)]
    };
    let mut with_uvs = strips(0.5);
    let rows = [0.1, 0.1, -0.5, -0.5].map(corners).to_vec();
    with_uvs.uv_maps.insert("Texture".into(), rows);
    let mut results = Vec::new();
    for symmetry in [joining(0), Symmetry::x()] {
        let mut e = editor(with_uvs.clone(), symmetry);
        both_borders(&mut e);
        e.dispatch(Command::Activate(Tool::Move)).unwrap();
        e.dispatch(Command::UvToolSpace(Some(None))).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.delta = dvec3(-0.3, 0., 0.);
        e.dispatch(Command::Preview(p)).unwrap();
        release(&mut e);
        results.push(mesh(&e));
    }
    assert_ne!(results[0], with_uvs);
    assert_eq!(results[0], results[1]);
}

#[test]
fn several_meshes_each_join_at_their_own_plane() {
    let mut e = editor(strips(0.5), joining(0));
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    let second = e.scene.active().unwrap().id;
    let item = e.scene.active_mut().unwrap();
    item.mesh = strips(0.6).into();
    item.transform.translation.y = 5.;
    e.synchronize_identities().unwrap();
    e.dispatch(Command::SelectItems(vec![second, first]))
        .unwrap();
    both_borders(&mut e);
    assert_eq!(e.scene.selection.item, Some(second));
    let borders = e.scene.selection.vertices.clone();
    let other = ComponentSelection {
        vertices: borders,
        ..Default::default()
    };
    e.scene.selection.others.insert(first, other);
    // One handle for both meshes sits on the plane, so the minus side leads.
    drag(&mut e, Tool::Move, dvec3(0.8, 0., 0.));
    for id in [first, second] {
        assert_eq!(e.scene.item(id).unwrap().mesh.vertices.len(), 9, "{id}");
        assert_eq!(e.scene.selection.vertices_of(id), PLUS_BORDER);
    }
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(first).unwrap().mesh.vertices.len(), 12);
}

#[test]
fn the_tool_stays_and_works_on_the_joined_points() {
    let mut e = editor(strips(0.5), joining(0));
    // One more pair farther out that doesn't arrive.
    select(&mut e, &[0, 1, 2, 3, 6, 7, 8, 9]);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!(count(&e), 9);
    let still = e.scene.selection.vertices.len();
    assert_eq!(still, 5, "three joined points and the outer pair");
    // JC-28: the handle is back in the middle of the selection's plus half, so the next
    // drag still leads from that side.
    let handle = e.handle_frame().unwrap().center;
    assert!((handle.x - 0.35).abs() < 1e-12, "{handle:?}");
    let far = |e: &Editor| mesh(e).vertices[3].x;
    let before = far(&e);
    preview(&mut e, dvec3(0.1, 0.5, 0.));
    release(&mut e);
    assert!((far(&e) - before - 0.1).abs() < 1e-12);
    assert_eq!(on_plane(&e), 3);
    assert_eq!(mesh(&e).vertices[0], dvec3(0., 0.5, 0.));
}

#[test]
fn typed_values_join_when_they_are_kept() {
    // Dropping the tool keeps a value nobody committed.
    let mut e = editor(strips(0.5), joining(0));
    both_borders(&mut e);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    preview(&mut e, dvec3(-0.8, 0., 0.));
    assert_eq!(count(&e), 12);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(count(&e), 9);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e), strips(0.5));

    // The fields rework the last drag from its start.
    let mut e = editor(strips(0.5), joining(0));
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    let mut p = e.transform_field_params().unwrap().clone();
    p.delta.x = -0.1;
    e.dispatch(Command::AdjustTransformStep(p.clone())).unwrap();
    assert_eq!(count(&e), 12);
    p.delta.x = -0.6;
    e.dispatch(Command::AdjustTransformStep(p)).unwrap();
    assert_eq!((count(&e), on_plane(&e)), (9, 3));
}

#[test]
fn uvs_and_weights_follow_vertex_merge() {
    let mut m = strips(0.5);
    let at = |x, y| Some(DVec2::new(x, y));
    let row = vec![at(0., 0.), at(1., 0.), at(1., 1.), at(0., 1.)];
    m.uv_maps.insert("Texture".into(), vec![row; 4]);
    let weights = (0..12).map(|v| (v, if v < 6 { 1. } else { 0. })).collect();
    m.attributes.point_weights.insert("W".into(), weights);
    let mut by_hand = m.clone();
    for v in PLUS_BORDER.iter().chain(&MINUS_BORDER) {
        by_hand.vertices[*v as usize].x = 0.;
    }
    let points = [PLUS_BORDER, MINUS_BORDER].concat();
    let (merged, _) = vertex_commands::vertex_merge_geometry(&by_hand, &points, 1e-6).unwrap();
    let mut e = editor(m, joining(0));
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!(mesh(&e), merged);
}

#[test]
fn the_plane_wins_over_the_background() {
    // JC-11: the last word, after Constrain to Background.
    let mut e = editor(strips(0.5), joining(0));
    let ours = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    let wall = mesh_of(
        vec![
            dvec3(-9., -9., 1.),
            dvec3(9., -9., 1.),
            dvec3(9., 9., 1.),
            dvec3(-9., 9., 1.),
        ],
        &[&[0, 1, 2, 3]],
    );
    e.scene.active_mut().unwrap().mesh = wall.into();
    e.dispatch(Command::SelectItem(Some(ours))).unwrap();
    e.dispatch(Command::BackgroundConstraint(Some(
        BackgroundConstraint::default(),
    )))
    .unwrap();
    both_borders(&mut e);
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!((count(&e), on_plane(&e)), (9, 3));
    assert!((mesh(&e).vertices[0].z - 1.).abs() < 1e-9);
}

#[test]
fn tools_that_join_later_say_so() {
    let mut e = editor(strips(0.5), joining(0));
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![(0, 1), (6, 7)].into();
    e.dispatch(Command::Activate(Tool::EdgeExtend)).unwrap();
    let label = Tool::EdgeExtend.label();
    let said = format!("{label} doesn't join at the center yet");
    assert_eq!(e.symmetry_notice(), Some(said));
    e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
    assert_eq!(e.symmetry_notice(), None);
    e.dispatch(Command::Symmetry(joining(0))).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    assert_eq!(e.symmetry_notice(), None);
}

#[test]
fn scripts_set_and_read_the_option() {
    let mut e = editor(strips(0.5), Symmetry::OFF);
    // Left out, it stays (JC-02).
    for line in [
        "symmetry.set axis:x join_at_center:true",
        "symmetry.set axis:y offset:1",
    ] {
        command_line::run_line(&mut e, line).unwrap().unwrap();
    }
    assert_eq!(
        (e.symmetry.axis, e.symmetry.join_at_center),
        (Some(1), true)
    );
    // So does turning Symmetry off and on.
    e.dispatch(Command::ToggleSymmetry).unwrap();
    assert!(e.symmetry.axis.is_none() && e.symmetry.join_at_center);
    e.dispatch(Command::ToggleSymmetry).unwrap();
    assert_eq!(
        (e.symmetry.axis, e.symmetry.join_at_center),
        (Some(1), true)
    );
    assert!(!Symmetry::default().join_at_center, "off by default");
}

#[test]
fn an_element_falloffs_pick_follows_the_join() {
    let mut e = editor(strips(0.5), joining(0));
    let item = e.scene.active().unwrap().id;
    both_borders(&mut e);
    let place = mesh(&e).vertices[10];
    let element = TweakElement::Vertex(10);
    e.falloff_element = Some(TweakGrab { item, element });
    drag(&mut e, Tool::Move, dvec3(-0.8, 0., 0.));
    assert_eq!(count(&e), 9);
    let Some(TweakGrab {
        element: TweakElement::Vertex(v),
        ..
    }) = e.falloff_element
    else {
        panic!("the pick is gone");
    };
    assert_eq!(mesh(&e).vertices[v as usize], place);
}
