//! Parity batch 6 rows in the app (leftovers-parity-2026-12-03): Text
//! Split and Output Type (LO-04), Cone and Ellipsoid Flip Plane (LO-02) and
//! Ellipsoid Hole Size (LO-03). Each row reaches the tool's values, and
//! Bezier output drops outline curves into the mesh.
use crate::cone_panel::ConeFields;
use crate::ellipsoid_panel::EllipsoidFields;
use crate::shape_panel::ShapeFields;
use crate::tool_form::{Bind, ToolFields};
use crate::*;

fn app(tool: &str) -> Operandi {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.execute(tool);
    a
}
/// Sets a row through its panel binding: a checkbox flips, a choice takes
/// `index`.
fn set_row<F: ToolFields>(a: &mut Operandi, key: &str, index: usize) {
    let mut p = F::params(a).unwrap();
    let form = F::form(a, &p);
    let field = form
        .fields()
        .into_iter()
        .find(|f| f.row.key == key)
        .unwrap_or_else(|| panic!("no row {key}"));
    match &field.bind {
        Bind::Check { get, set } => {
            let on = get(&p);
            set(&mut p, !on);
        }
        Bind::Choice { set, .. } => set(&mut p, index),
        _ => panic!("{key} is neither a checkbox nor a choice"),
    }
    F::publish(a, p).unwrap();
}
fn text_params(a: &Operandi) -> TextParameters {
    match &a.editor.session.shape.as_ref().unwrap().requested {
        ShapeParameters::Text(t) => t.clone(),
        other => panic!("not Text: {other:?}"),
    }
}

#[test]
fn text_split_and_output_type_rows() {
    let mut a = app("Text");
    let p = text_params(&a);
    assert_eq!((p.split, p.output), (TextSplit::Line, TextOutput::Polygon));
    set_row::<ShapeFields>(&mut a, "txt-split", 2);
    assert_eq!(text_params(&a).split, TextSplit::Character);
    set_row::<ShapeFields>(&mut a, "txt-output", 1);
    assert_eq!(text_params(&a).output, TextOutput::Bezier);
    // Bezier output: "ab c" drops as five closed Bezier outlines.
    a.fields.insert("txt_text".into(), "ab c".into());
    assert!(a.confirm_fields(), "{}", a.status);
    a.run(Command::Drop);
    let m = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(m.faces.len(), 5);
    assert!(m.attributes.representations.iter().all(|r| matches!(
        r,
        PolygonRepresentation::Polyline {
            closed: true,
            curve: CurveKind::Bezier
        }
    )));
}

#[test]
fn cone_flip_plane_row() {
    let mut a = app("Cone");
    assert!(!ConeFields::params(&a).unwrap().flip_plane);
    set_row::<ConeFields>(&mut a, "cone-flip-plane", 0);
    assert!(ConeFields::params(&a).unwrap().flip_plane);
}

#[test]
fn ellipsoid_flip_plane_and_hole_size_rows() {
    let mut a = app("Ellipsoid");
    a.sync_form::<EllipsoidFields>(true);
    assert_eq!(EllipsoidFields::params(&a).unwrap().hole_size, 2.);
    set_row::<EllipsoidFields>(&mut a, "ell-flip-plane", 0);
    a.fields.insert("ell_hole_size".into(), "4".into());
    assert!(a.confirm_fields(), "{}", a.status);
    let p = EllipsoidFields::params(&a).unwrap();
    assert!(p.flip_plane);
    assert_eq!(p.hole_size, 4.);
}

#[test]
fn cone_bulge_row_reshapes_the_preview_and_refuses_below_the_floor() {
    let mut a = app("Cone");
    a.sync_form::<ConeFields>(true);
    a.fields.insert("cone_bulge".into(), "0.5".into());
    assert!(a.confirm_fields(), "{}", a.status);
    assert_eq!(ConeFields::params(&a).unwrap().bulge, 0.5);
    a.fields.insert("cone_bulge".into(), "-3".into());
    assert!(!a.confirm_fields());
    assert!(a.field_errors.contains_key("cone_bulge"));
    assert_eq!(ConeFields::params(&a).unwrap().bulge, 0.5);
}
