//! The Work Plane button (WP-10..12) and its command lines: grey aligns
//! the plane to the selection (`operandi.workPlane.alignToSelection`), lit
//! resets it (`operandi.workPlane.reset`), and a click always shows the
//! plane (Jason, 2026-12-06).
use crate::*;
use operandi_core::workplane_fit::ALIGN_TO_SELECTION;

/// A 2 m cube around the origin with its +X face selected.
fn cube_app() -> Operandi {
    let mut a = Operandi::empty();
    a.editor.scene.new_mesh().unwrap();
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(2.))
            .unwrap()
            .into();
    a.editor.synchronize_identities().unwrap();
    a.editor.scene.selection.mode = Mode::Polygon;
    let mesh = &a.editor.scene.active().unwrap().mesh;
    let side = (0..mesh.faces.len())
        .find(|&f| mesh.normal(f).dot(DVec3::X) > 0.99)
        .unwrap() as u32;
    a.editor.scene.selection.faces = vec![side].into();
    a
}

#[test]
fn the_align_line_fits_the_work_plane() {
    let mut a = cube_app();
    a.execute(ALIGN_TO_SELECTION);
    let w = &a.editor.scene.workplane;
    assert!(w.fixed, "{}", a.status);
    assert_eq!(w.plane, 1);
    assert!(w.center.distance(DVec3::X) < 1e-9);

    // WP-13, WP-27: nothing selected still fixes a plane, through the
    // visible polygons.
    a.editor.scene.selection.faces.clear();
    a.execute(ALIGN_TO_SELECTION);
    let w = &a.editor.scene.workplane;
    assert!(w.fixed);
    assert!(w.center.length() < 1e-9);
}

#[test]
fn the_button_toggles_and_always_shows_the_plane() {
    let mut a = cube_app();
    a.viewport_preferences.workplane_display = false;
    a.display.settings.drawing.work_plane = crate::view::view_display::WorkPlaneShow::Never;
    a.toggle_workplane();
    assert!(a.editor.scene.workplane.fixed, "grey click aligns: lit");
    assert!(
        a.viewport_preferences.workplane_display,
        "the click shows the plane"
    );
    assert_ne!(
        a.display.settings.drawing.work_plane,
        crate::view::view_display::WorkPlaneShow::Never
    );
    let history = a.editor.history.undo.len();
    a.toggle_workplane();
    assert_eq!(
        a.editor.scene.workplane,
        operandi_core::Workplane::default(),
        "lit click resets: grey"
    );
    assert!(a.viewport_preferences.workplane_display, "still shown");
    assert_eq!(a.editor.history.undo.len(), history + 1, "an undo step");
}

#[test]
fn the_align_line_is_a_registered_ui_command() {
    let (entry, rest) = operandi_core::command_registry::find_line(ALIGN_TO_SELECTION).unwrap();
    assert!(rest.is_empty());
    assert_eq!(entry.name, ALIGN_TO_SELECTION);
    assert_eq!(
        operandi_core::command_record::class_of_line(ALIGN_TO_SELECTION),
        operandi_core::CommandClass::Ui
    );
}

/// The Setup toolset's Work Plane row: `operandi.workPlane.reset` puts a
/// fixed work plane back to automatic, as Reset / Automatic in the
/// settings, and is a UI command (no undo step).
#[test]
fn the_reset_line_puts_the_work_plane_back_to_automatic() {
    let mut a = Operandi::empty();
    a.run(Command::Workplane(operandi_core::Workplane {
        rotation: None,
        fixed: true,
        plane: 2,
        center: DVec3::new(1., 2., 3.),
    }));
    a.execute("operandi.workPlane.reset");
    assert_eq!(
        a.editor.scene.workplane,
        operandi_core::Workplane::default(),
        "{}",
        a.status
    );
    assert_eq!(
        operandi_core::command_record::class_of_line("operandi.workPlane.reset"),
        operandi_core::CommandClass::Ui
    );
}
