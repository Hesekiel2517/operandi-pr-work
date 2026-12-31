//! Text as a Mesh Stack op (`prim.text.item`).
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use operandi_core::*;
use serde_json::json;

#[test]
fn text_op_adds_the_text_tools_letters() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "prim.text.item", json!({ "text": "Hi" }));
    let m = ok(&e, id);
    let p = TextParameters {
        text: "Hi".into(),
        ..Default::default()
    };
    let letters = text::text_geometry(&p).unwrap();
    assert!(!letters.faces.is_empty());
    assert_eq!(m.faces.len(), 6 + letters.faces.len());
    assert_eq!(&m.vertices[8..], &letters.vertices[..]);
}

#[test]
fn text_op_with_no_text_adds_nothing() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "prim.text.item", json!({}));
    assert_eq!(ok(&e, id), cube());
}

#[test]
fn text_op_type_bezier_adds_outline_curves() {
    // LO-04: Output Type Bezier writes one closed Bezier per contour.
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "prim.text.item",
        json!({ "text": "ab c", "type": 1 }),
    );
    let m = ok(&e, id);
    assert_eq!(m.faces.len(), 6 + 5);
    let curves = (6..m.faces.len())
        .filter(|&f| {
            matches!(
                m.attributes.representations.get(f),
                Some(PolygonRepresentation::Polyline {
                    closed: true,
                    curve: CurveKind::Bezier
                })
            )
        })
        .count();
    assert_eq!(curves, 5);
}

#[test]
fn text_op_split_keeps_the_same_polygons() {
    // LO-04 Split: every choice gives the same polygons (LO-Q3).
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "prim.text.item",
        json!({ "text": "ab c", "split": 2 }),
    );
    let by_char = ok(&e, id);
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "prim.text.item", json!({ "text": "ab c" }));
    assert_eq!(ok(&e, id), by_char);
}

#[test]
fn text_op_font_is_a_font_field_and_empty_means_the_default() {
    // #2408: the step lists fonts by name; an empty name is the default.
    use operandi_core::meshop_types::{FieldKind, op_def};
    let def = op_def("prim.text.item").unwrap();
    let font = def.fields().iter().find(|f| &*f.key == "font").unwrap();
    assert_eq!(font.kind, FieldKind::Font);
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "prim.text.item",
        json!({ "text": "Hi", "font": "" }),
    );
    let empty = ok(&e, id);
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "prim.text.item", json!({ "text": "Hi" }));
    assert_eq!(empty, ok(&e, id));
}
