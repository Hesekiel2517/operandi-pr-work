//! Issue #142: the Work Plane button and Work Plane Settings run
//! `operandi.workPlane.alignToSelection` (UIC-220/221), which fits the work
//! plane to the selection and goes back to automatic with nothing selected.
use crate::*;
use operandi_core::workplane_fit::ALIGN_TO_SELECTION;

#[test]
fn the_align_line_fits_the_work_plane_and_resets_it() {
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

    a.execute(ALIGN_TO_SELECTION);
    let w = &a.editor.scene.workplane;
    assert!(w.fixed, "{}", a.status);
    assert_eq!(w.plane, 1);
    assert!(w.center.distance(DVec3::X) < 1e-9);

    a.editor.scene.selection.faces.clear();
    a.execute(ALIGN_TO_SELECTION);
    assert_eq!(
        a.editor.scene.workplane,
        operandi_core::Workplane::default()
    );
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
