//! TX-03: the Transform tool hides the handles of a part that's switched
//! off (Translate: arrows and plane circles; Rotate: the rings; Scale: the
//! scale boxes), and a hidden handle can't be pressed. Translate off keeps
//! the centre, which still moves (research 9791660).
use super::plane_handles::PLANE_HANDLE_BASE;
use super::*;
use crate::camera::View;
use crate::tests::draw;
use operandi_core::editor::transform_options::TransformParts;

/// Transform on a 1 m cube, seen from above at an angle so every handle
/// shows.
fn transforming() -> Operandi {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.run(Command::Activate(Tool::Transform));
    let ctx = Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, vec2(1440., 900.), vec![]);
    }
    a.camera.view = View::Perspective;
    a.camera.target = DVec3::ZERO;
    a.camera.yaw = 35_f64.to_radians();
    a.camera.pitch = (-30_f64).to_radians();
    assert!(a.editor.session.live.is_some(), "{}", a.status);
    a
}

fn ids(a: &Operandi) -> Vec<usize> {
    a.handles(a.viewport_rect)
        .into_iter()
        .map(|h| h.0)
        .collect()
}

fn switch(a: &mut Operandi, set: impl FnOnce(&mut TransformParts)) {
    set(&mut a
        .editor
        .session
        .live
        .as_mut()
        .unwrap()
        .params
        .transform_parts);
}

#[test]
fn every_part_on_shows_every_handle() {
    let a = transforming();
    let shown = ids(&a);
    for id in (0..9).chain([FREE_HANDLE, PLANE_HANDLE_BASE + 2]) {
        assert!(shown.contains(&id), "handle {id} missing: {shown:?}");
    }
}

#[test]
fn translate_off_hides_arrows_and_circles_but_keeps_the_centre() {
    let mut a = transforming();
    let r = a.viewport_rect;
    let circle = a
        .plane_ellipse(PLANE_HANDLE_BASE + 2, r)
        .expect("XY circle");
    switch(&mut a, |p| p.translate = false);
    let shown = ids(&a);
    for id in [0, 1, 2] {
        assert!(!shown.contains(&id), "handle {id} still shown");
    }
    // The centre stays (a pale disc): a drag there still moves (TX-Q6).
    assert!(shown.contains(&FREE_HANDLE));
    assert!(shown.iter().all(|&id| !is_plane_handle(id)), "{shown:?}");
    assert!((3..9).all(|id| shown.contains(&id)), "{shown:?}");
    // The circle's spot no longer takes a press.
    assert_eq!(a.plane_handle_hit(circle.center, r), None);
    assert!(
        a.handle_hit(circle.center, r)
            .is_none_or(|id| !is_plane_handle(id))
    );
}

#[test]
fn rotate_and_scale_off_hide_their_own_handles() {
    let mut a = transforming();
    let r = a.viewport_rect;
    switch(&mut a, |p| p.rotate = false);
    let shown = ids(&a);
    assert!((3..6).all(|id| !shown.contains(&id)), "{shown:?}");
    assert!(
        (0..3).chain(6..9).all(|id| shown.contains(&id)),
        "{shown:?}"
    );
    // A press on where the X ring was turns nothing.
    switch(&mut a, |p| p.rotate = true);
    let ring = a.ring_handle_end(0, r).expect("X ring");
    assert_eq!(a.handle_hit(ring, r), Some(3));
    switch(&mut a, |p| p.rotate = false);
    assert_ne!(a.handle_hit(ring, r), Some(3));

    switch(&mut a, |p| {
        p.rotate = true;
        p.scale = false;
    });
    let shown = ids(&a);
    assert!((6..9).all(|id| !shown.contains(&id)), "{shown:?}");
    assert!((0..6).all(|id| shown.contains(&id)), "{shown:?}");
}

#[test]
fn other_tools_keep_their_handles_whatever_the_switches_say() {
    let mut a = transforming();
    a.run(Command::Activate(Tool::Move));
    switch(&mut a, |p| p.translate = false);
    assert!((0..3).all(|id| ids(&a).contains(&id)));
}

#[test]
fn a_drag_away_from_the_handles_still_moves_with_translate_off() {
    // TX-Q6 (research 9791660): Haul stays Translate, so an off-handle
    // drag moves the selection even with Translate switched off.
    let mut a = transforming();
    let r = a.viewport_rect;
    switch(&mut a, |p| p.translate = false);
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    let start = r.center() + vec2(200., 150.);
    a.update_free_handle(base, start, start + vec2(60., 0.), Tool::Transform, r);
    let live = a.editor.session.live.as_ref().unwrap();
    assert_ne!(live.params.delta, DVec3::ZERO, "{}", a.status);
    assert!(!live.params.transform_parts.translate);
}
