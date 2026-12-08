//! GitHub #586: Vertex Slide shows an arrow along every edge of its point,
//! and pressing one slides along that edge (research
//! vertex-slide-edge-choice v0.2, VS-EDGE-11..18). It used to show one
//! arrow, along the first edge in the mesh's edge list, so a sphere point
//! only ever slid one way.
use super::pointer_press::Press;
use super::vertex_slide_drag::{
    VERTEX_SLIDE_EDGE_HANDLE, VERTEX_SLIDE_NORMAL_HANDLE, is_vertex_slide_edge_handle,
};
use crate::tests::box_app;
use crate::*;

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))
}

/// Vertex Slide on `points` of the 2 m box, seen from an angle so every
/// corner's three edges show on screen.
fn sliding_app(points: &[u32]) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    a.editor.scene.selection.vertices = points.to_vec().into();
    a.activate(Tool::VertexSlide);
    a.camera.view = View::Perspective;
    a.camera.yaw = 0.6;
    a.camera.pitch = 0.4;
    a.camera.distance = 8.;
    a
}

fn point(a: &Operandi, v: usize) -> DVec3 {
    a.editor.scene.active().unwrap().mesh.vertices[v]
}

fn live(a: &Operandi) -> Parameters {
    a.editor.session.live.as_ref().unwrap().params.clone()
}

/// The edge arrows: (id, from, tip).
fn arrows(a: &Operandi) -> Vec<(usize, Pos2, Pos2)> {
    a.handles(rect())
        .into_iter()
        .filter(|h| is_vertex_slide_edge_handle(h.0))
        .map(|(id, from, tip, _)| (id, from, tip))
        .collect()
}

/// The world direction of edge arrow `id`.
fn edge(a: &Operandi, id: usize) -> DVec3 {
    a.vertex_slide_frame_in(&a.editor.scene).unwrap().edges[id - VERTEX_SLIDE_EDGE_HANDLE].1
}

/// Press arrow `id` at its tip and drag by each of `moves` in turn (one
/// drag, samples from the same press).
fn drag_arrow(a: &mut Operandi, id: usize, moves: &[Vec2]) {
    let (_, _, tip) = arrows(a).into_iter().find(|h| h.0 == id).expect("arrow");
    assert_eq!(
        a.handle_hit(tip, rect()),
        Some(id),
        "the tip grabs its arrow"
    );
    let l = a.editor.session.live.clone().unwrap();
    a.vertex_slide_press(&l);
    let base = live(a);
    for &m in moves {
        a.update_handle(id, base.clone(), tip, tip + m, Tool::VertexSlide, rect());
    }
}

#[test]
fn every_edge_of_the_point_gets_an_arrow_and_the_rail_arrow_is_gone() {
    let a = sliding_app(&[0]);
    let handles = a.handles(rect());
    assert!(handles.iter().all(|h| h.0 != 0), "no single rail arrow");
    let arrows = arrows(&a);
    assert_eq!(arrows.len(), 3, "a box corner has three edges");
    let at = a.camera.project(point(&a, 0), rect()).unwrap().0;
    for (id, from, tip) in arrows {
        assert!(from.distance(at) < 0.5, "arrow {id} starts on the point");
        // VS-EDGE-11: it never reaches the neighbour.
        let d = edge(&a, id);
        let neighbour = a.camera.project(point(&a, 0) + d * 2., rect()).unwrap().0;
        assert!(tip.distance(from) < neighbour.distance(from) * 0.8);
    }
}

#[test]
fn the_pressed_arrow_picks_the_edge_whatever_way_the_drag_goes() {
    let a0 = sliding_app(&[0]);
    for (id, from, tip) in arrows(&a0) {
        let mut a = sliding_app(&[0]);
        let before = point(&a, 0);
        let along = (tip - from).normalized();
        let across = vec2(-along.y, along.x);
        // Mostly sideways (VS-EDGE-14): still this arrow's edge.
        let d = edge(&a, id);
        drag_arrow(&mut a, id, &[along * 30. + across * 60.]);
        assert!(live(&a).delta.distance(d) < 1e-9, "{}", a.status);
        let moved = point(&a, 0) - before;
        assert!(
            moved.length() > 1e-3,
            "arrow {id} moved nothing ({})",
            a.status
        );
        assert!(
            moved.normalize().dot(d) > 0.999,
            "moved {moved:?} along {d:?}"
        );
    }
}

#[test]
fn turning_mid_drag_keeps_the_pressed_edge() {
    let mut a = sliding_app(&[0]);
    let all = arrows(&a);
    let (first, f_from, f_tip) = all[0];
    let (_, s_from, s_tip) = all[1];
    let towards_first = (f_tip - f_from).normalized();
    let towards_second = (s_tip - s_from).normalized();
    let d = edge(&a, first);
    drag_arrow(&mut a, first, &[towards_first * 40., towards_second * 80.]);
    assert!(live(&a).delta.distance(d) < 1e-9);
}

#[test]
fn a_new_press_keeps_the_last_slide_and_starts_another() {
    let mut a = sliding_app(&[0]);
    let start = point(&a, 0);
    let all = arrows(&a);
    let (first, f_from, f_tip) = all[0];
    let d1 = edge(&a, first);
    drag_arrow(&mut a, first, &[(f_tip - f_from).normalized() * 40.]);
    let after_first = point(&a, 0);
    let first_move = (after_first - start).dot(d1);
    assert!(first_move > 1e-3);
    // The arrows now start where the point went; take an edge across the
    // first one.
    let (second, s_from, s_tip) = arrows(&a)
        .into_iter()
        .find(|h| edge(&a, h.0).dot(d1).abs() < 0.5)
        .expect("an edge across the first");
    let d2 = edge(&a, second);
    drag_arrow(&mut a, second, &[(s_tip - s_from).normalized() * 40.]);
    let moved = point(&a, 0) - after_first;
    assert!(moved.length() > 1e-3, "{}", a.status);
    assert!(
        moved.normalize().dot(d2) > 0.999,
        "second slide along its edge"
    );
    // The second slide started where the first one left the point.
    let base = &a.editor.session.live.as_ref().unwrap().base;
    let from = base.active().unwrap().mesh.vertices[0];
    assert!(from.distance(after_first) < 1e-9, "the first slide is kept");
    assert!(from.distance(start) > 1e-3);
}

#[test]
fn an_edge_arrow_slides_in_percent_of_its_edge() {
    let mut a = sliding_app(&[0]);
    let mut p = live(&a);
    p.edge_slide_distance = true;
    a.run(Command::Preview(p));
    let (id, from, tip) = arrows(&a)[0];
    let d = edge(&a, id);
    let before = point(&a, 0);
    drag_arrow(&mut a, id, &[(tip - from).normalized() * 50.]);
    let p = live(&a);
    assert!(!p.edge_slide_distance, "Interpolation becomes Percent");
    let moved = (point(&a, 0) - before).dot(d);
    assert!(moved > 1e-3);
    assert!(
        (moved - p.shift * 2.).abs() < 1e-6,
        "moved {moved}, shift {}",
        p.shift
    );
}

#[test]
fn a_press_off_the_arrows_does_not_slide() {
    assert!(!super::off_handle_drag(Tool::VertexSlide));
    assert!(super::off_handle_drag(Tool::EdgeSlide));
}

#[test]
fn only_the_first_selected_point_gets_arrows() {
    for (order, first) in [([0u32, 1], 0usize), ([1, 0], 1)] {
        let a = sliding_app(&order);
        let at = a.vertex_slide_frame_in(&a.editor.scene).unwrap().position;
        assert!(at.distance(point(&a, first)) < 1e-9, "{order:?}");
        assert_eq!(arrows(&a).len(), 3);
    }
}

#[test]
fn the_normal_arrow_moves_the_points_along_their_normals_in_distance() {
    let mut a = sliding_app(&[0, 6]);
    let normal = a
        .vertex_slide_frame_in(&a.editor.scene)
        .unwrap()
        .normal
        .expect("a box corner has a normal");
    let (_, from, tip, label) = a
        .handles(rect())
        .into_iter()
        .find(|h| h.0 == VERTEX_SLIDE_NORMAL_HANDLE)
        .expect("normal arrow");
    assert_eq!(label, "Normal");
    // VS-EDGE-12: a press on the point itself takes the normal arrow.
    assert_eq!(a.handle_hit(from, rect()), Some(VERTEX_SLIDE_NORMAL_HANDLE));
    let normal_of = |a: &Operandi, v: u32| {
        operandi_core::vertex_commands::point_normal(&a.editor.scene.active().unwrap().mesh, v)
            .unwrap()
    };
    let other = normal_of(&a, 6);
    let before = [point(&a, 0), point(&a, 6)];
    let l = a.editor.session.live.clone().unwrap();
    a.vertex_slide_press(&l);
    let base = live(&a);
    let along = (tip - from).normalized() * 40.;
    a.update_handle(
        VERTEX_SLIDE_NORMAL_HANDLE,
        base,
        tip,
        tip + along,
        Tool::VertexSlide,
        rect(),
    );
    let p = live(&a);
    assert!(p.edge_slide_distance, "Interpolation becomes Distance");
    assert!(p.delta.distance(normal) < 1e-9);
    assert!(p.shift > 1e-3, "{}", a.status);
    // Each point along its own normal, by the Distance.
    for (v, n, b) in [(0, normal, before[0]), (6, other, before[1])] {
        let moved = point(&a, v) - b;
        assert!((moved.length() - p.shift).abs() < 1e-6, "point {v}");
        assert!(moved.normalize().dot(n) > 0.999, "point {v}");
    }
    // An edge arrow afterwards slides along edges again, in Percent.
    let (id, e_from, e_tip) = arrows(&a)[0];
    drag_arrow(&mut a, id, &[(e_tip - e_from).normalized() * 30.]);
    let p = live(&a);
    assert!(!p.vertex_slide_along_normal && !p.edge_slide_distance);
}

fn assert_arrows_start_on_point(a: &Operandi, point: DVec3) -> Pos2 {
    let at = a.camera.project(point, rect()).unwrap().0;
    let handles = a.handles(rect());
    assert_eq!(handles.len(), 4, "three edge arrows and the normal arrow");
    for (id, origin, _, _) in handles {
        assert!(origin.distance(at) < 0.5, "arrow {id} starts on the point");
    }
    at
}

fn press_arrow_or_orbit(a: &mut Operandi, ui: &Ui, pos: Pos2, modifiers: Modifiers) {
    a.primary_press(
        ui,
        Press {
            pos,
            r: rect(),
            button: PointerButton::Primary,
            modifiers,
            press_time: 0.,
            double_click_delay: 0.,
        },
    );
}

fn move_gesture(a: &mut Operandi, pos: Pos2) {
    let mut g = a.navigation.take().expect("a live gesture");
    a.gesture_move(&g, pos, rect());
    g.last = pos;
    a.navigation = Some(g);
}

fn with_view_ui(mut test: impl FnMut(&Ui)) {
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| test(ui));
    });
}

/// GitHub #887 (VS-EDGE-15): the handles follow the preview in both gestures.
#[test]
fn the_arrows_follow_the_point_during_a_drag_and_an_orbit() {
    let mut a = sliding_app(&[0]);
    a.display.settings.drawing.orbit_selected = false;
    let before = point(&a, 0);
    let (id, from, tip) = arrows(&a)[0];
    let end = tip + (tip - from).normalized() * 40.;
    with_view_ui(|ui| {
        press_arrow_or_orbit(&mut a, ui, tip, Modifiers::NONE);
        assert!(matches!(a.navigation.as_ref().unwrap().kind,
            input::GestureKind::Handle(grabbed, _, Tool::VertexSlide) if grabbed == id));
        move_gesture(&mut a, end);
        let moved = point(&a, 0);
        assert!(moved.distance(before) > 1e-3, "{}", a.status);
        assert_arrows_start_on_point(&a, moved);
        a.pointer_released(ui, rect(), end, PointerButton::Primary);
        assert!(a.navigation.is_none());
        let before_orbit = assert_arrows_start_on_point(&a, moved);

        let orbit_start = rect().center();
        let orbit_end = orbit_start + vec2(55., 24.);
        press_arrow_or_orbit(&mut a, ui, orbit_start, Modifiers::ALT);
        assert!(matches!(
            a.navigation.as_ref().unwrap().kind,
            input::GestureKind::Navigate(input::NavigationKind::Orbit)
        ));
        move_gesture(&mut a, orbit_end);
        assert_eq!(point(&a, 0), moved);
        let after_orbit = assert_arrows_start_on_point(&a, moved);
        assert!(after_orbit.distance(before_orbit) > 1.);
        a.pointer_released(ui, rect(), orbit_end, PointerButton::Primary);
        assert!(a.navigation.is_none());
        assert_arrows_start_on_point(&a, moved);
    });
}

#[test]
fn a_collapsed_edge_does_not_highlight_the_arrow_that_reuses_its_slot() {
    for merge in [false, true] {
        let mut a = sliding_app(&[0]);
        let (id, _, tip) = arrows(&a)[0];
        let start_count = a.editor.scene.active().unwrap().mesh.vertices.len();
        with_view_ui(|ui| {
            press_arrow_or_orbit(&mut a, ui, tip, Modifiers::NONE);
        });
        let mut params = live(&a);
        params.delta = edge(&a, id);
        params.vertex_slide_merge = merge;
        params.shift = 0.5;
        a.run(Command::Preview(params.clone()));
        assert!(a.vertex_slide_edge_still_grabbed(id));

        // Set an exact endpoint so both the welded and unwelded case drop the edge.
        params.shift = 1.;
        a.run(Command::Preview(params.clone()));
        let count = a.editor.scene.active().unwrap().mesh.vertices.len();
        assert_eq!(count, start_count - usize::from(merge), "{}", a.status);
        assert!(arrows(&a).iter().any(|arrow| arrow.0 == id));
        assert!(!a.vertex_slide_edge_still_grabbed(id), "merge={merge}");

        params.shift = 0.5;
        a.run(Command::Preview(params));
        assert!(a.vertex_slide_edge_still_grabbed(id));
    }
}
