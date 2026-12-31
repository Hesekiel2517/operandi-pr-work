//! Jason, 2026-12-29: a die built 15 mm wide couldn't fill a flat view. The
//! zoom limit itself is #2889 (zoom_to_surface_tests.rs); here Fit frames
//! small objects as it does big ones, and a flat view hides the points
//! behind their thin walls.
use crate::camera::View;
use crate::*;

/// The die's width in metres.
const DIE: f64 = 0.015;
const VIEWS: [View; 8] = [
    View::Perspective,
    View::Orthographic,
    View::Top,
    View::Bottom,
    View::Front,
    View::Back,
    View::Right,
    View::Left,
];

fn view_rect() -> Rect {
    Rect::from_min_size(pos2(200., 50.), vec2(1200., 800.))
}

/// A cube `size` wide at the origin, in `view`.
fn cube(size: f64, view: View) -> Operandi {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(size))
            .unwrap()
            .into();
    a.camera.view = view;
    a.viewport_rect = view_rect();
    a
}

/// How much of the view's height a line `size` long at the orbit centre
/// covers.
fn share_of_height(a: &Operandi, size: f64) -> f64 {
    size * a.camera.lens / a.camera.distance
}

/// Fit and Fit Selected frame the die as they frame a cube a thousand times
/// its size, with all of it in front of the near clip. They stopped at a
/// 20 cm box, so the die came out a tenth of the size it should.
#[test]
fn fit_frames_a_small_die_like_a_big_one() {
    let r = view_rect();
    for view in VIEWS {
        for selection in [false, true] {
            for size in [DIE, 0.001] {
                let framed = |size: f64| {
                    let mut a = cube(size, view);
                    a.frame(selection);
                    a
                };
                let (small, big) = (framed(size), framed(size * 1000.));
                let (s, b) = (
                    share_of_height(&small, size),
                    share_of_height(&big, size * 1000.),
                );
                assert!((s / b - 1.).abs() < 1e-6, "{view:?}: {s} against {b}");
                for v in small.editor.scene.active().unwrap().mesh.vertices.iter() {
                    let (p, _) = small.camera.project(*v, r).expect("corner drawn");
                    assert!(r.contains(p), "{view:?}: {p:?}");
                }
            }
        }
    }
}

/// One selected point has no size to frame: it still frames as a 20 cm box.
#[test]
fn fit_on_one_point_is_unchanged() {
    let mut a = cube(DIE, View::Top);
    a.run(Command::Mode(Mode::Vertex));
    a.editor.scene.selection.vertices = vec![0].into();
    a.frame(true);
    let expected = a.units_preferences.fit_distance(0.2, 1200., 800.);
    assert!((a.camera.distance - expected).abs() < 1e-12);
}

/// A flat view of a thin plate hides the points of its far side, as it does
/// for a thick one.
#[test]
fn points_behind_a_thin_wall_stay_hidden_in_a_flat_view() {
    let r = view_rect();
    for thickness in [0.0005, 0.005, 0.5] {
        let mut a = cube(DIE, View::Top);
        a.editor.scene.active_mut().unwrap().mesh =
            operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(DIE, thickness, DIE))
                .unwrap()
                .into();
        a.frame(false);
        let surface = crate::picking::Surface::new(&a.editor.scene);
        for v in a.editor.scene.active().unwrap().mesh.vertices.iter() {
            assert_eq!(
                surface.visible(&a.camera, *v, r),
                v.y > 0.,
                "{thickness} m thick, {v}"
            );
        }
    }
}
