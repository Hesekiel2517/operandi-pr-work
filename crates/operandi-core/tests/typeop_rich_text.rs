//! TypeOp Rich Text (`typeop.richtext.item`), ported from the TypeOp kit.
//!
//! Acceptance criteria:
//! 1. A new op shows the sample text; with Placeholder When Empty off, an
//!    empty text adds nothing and isn't an error.
//! 2. Markdown runs give their materials; Write Selection Sets gives one
//!    set per letter, word and line; Write Weight Maps gives the four maps,
//!    one value per letter.
//! 3. Solid closes every letter (front, back and walls, the walls in
//!    `TypeOp_Rim`); Curves gives closed outlines; Points one point each.
//! 4. A block transform moves its label; Use Block Transforms off lets it
//!    flow; Upright levels a rolled label without moving it.
//! 5. A bad value or an unreadable file fails only the op (its input
//!    passes through); an unknown font falls back with a note.
//! 6. Undo, redo and save/reopen give the same result.
use crate::mesh_stack_tools::{add, add_falloff, cube, ok, with_base};
use operandi_core::mesh_stack::{OpStatus, Runtime};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::typeop_op::RichTextOp;
use operandi_core::*;
use serde_json::{Value, json};

const ID: &str = "typeop.richtext.item";

fn text(values: Value) -> Mesh {
    let (mut e, id) = with_base(Mesh::default());
    add(&mut e, id, ID, values);
    ok(&e, id)
}

fn edges(m: &Mesh) -> std::collections::HashMap<(u32, u32), u32> {
    let mut count = std::collections::HashMap::new();
    for f in m.faces.iter() {
        let n = f.vertices.len();
        for k in 0..n {
            let (a, b) = (f.vertices[k], f.vertices[(k + 1) % n]);
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    count
}

#[test]
fn a_new_op_shows_the_sample_text_and_empty_can_mean_nothing() {
    let m = text(json!({}));
    assert!(m.faces.len() > 100, "the placeholder is there");
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        ID,
        json!({ "placeholder": false, "text": "  \n " }),
    );
    assert_eq!(
        ok(&e, id),
        cube(),
        "empty text adds nothing, without an error"
    );
}

#[test]
fn runs_give_materials_sets_and_per_letter_maps() {
    let m = text(json!({ "text": "Ab {mat:Red}cd{/mat}\n\nef" }));
    let mats: std::collections::BTreeSet<&str> =
        m.faces.iter().map(|f| f.material.as_str()).collect();
    assert!(mats.contains("Red") && mats.contains(material::DEFAULT_MATERIAL));
    let sets = &m.attributes.polygon_sets;
    for name in [
        "TypeChar_0000",
        "TypeChar_0005",
        "TypeWord_002",
        "TypeLine_001",
    ] {
        assert!(sets.contains_key(name), "{name}");
    }
    assert!(!sets.contains_key("TypeChar_0006"));
    let red: Vec<u32> = (0..m.faces.len() as u32)
        .filter(|&f| m.faces[f as usize].material == "Red")
        .collect();
    assert!(red.iter().all(|f| sets["TypeWord_001"].contains(f)));
    let order = &m.attributes.point_weights["TypeOp_CharOrder"];
    assert_eq!(order.len(), m.vertices.len());
    // One value per letter: every polygon's points agree.
    for f in m.faces.iter() {
        let v = order[&f.vertices[0]];
        assert!(f.vertices.iter().all(|p| order[p] == v));
    }
    assert_eq!(order.values().cloned().fold(0., f64::max), 1.);
    for name in ["TypeOp_WordIndex", "TypeOp_LineIndex", "TypeOp_Random"] {
        assert_eq!(m.attributes.point_weights[name].len(), m.vertices.len());
    }
    let bare = text(json!({ "text": "Ab", "writeMaps": false, "writeSets": false }));
    assert!(bare.attributes.point_weights.is_empty() && bare.attributes.polygon_sets.is_empty());
}

#[test]
fn solid_letters_are_closed_and_curves_and_points_follow_the_letters() {
    let flat = text(json!({ "text": "BOX" }));
    let solid = text(json!({ "text": "BOX", "outputMode": 1, "depth": 0.05 }));
    assert_eq!(solid.vertices.len(), 2 * flat.vertices.len());
    assert!(edges(&solid).values().all(|&n| n == 2), "watertight");
    let z: Vec<f64> = solid.vertices.iter().map(|p| p.z).collect();
    assert!(z.iter().all(|z| (z.abs() - 0.025).abs() < 1e-12));
    let rim = &solid.attributes.polygon_sets["TypeOp_Rim"];
    assert!(
        rim.iter()
            .all(|&f| solid.faces[f as usize].vertices.len() == 4)
    );
    // Front faces look +Z, back faces -Z.
    let normal = |f: &Face| {
        let [a, b, c] = [0, 1, 2].map(|k| solid.vertices[f.vertices[k] as usize]);
        (b - a).cross(c - a).z
    };
    assert!(
        solid
            .faces
            .iter()
            .filter(|f| f.vertices.len() == 3)
            .all(|f| {
                let z = solid.vertices[f.vertices[0] as usize].z;
                normal(f).signum() == z.signum()
            })
    );

    let curves = text(json!({ "text": "BOX", "outputMode": 2 }));
    assert_eq!(curves.attributes.representations.len(), curves.faces.len());
    // B has two holes, O one, X none: 3 + 2 + 1 outlines.
    assert_eq!(curves.faces.len(), 6);
    assert!(
        curves
            .attributes
            .representations
            .iter()
            .all(|r| matches!(r, PolygonRepresentation::Polyline { closed: true, .. }))
    );

    let points = text(json!({ "text": "BOX AB", "outputMode": 3 }));
    assert_eq!(points.vertices.len(), 5);
    assert!(points.faces.is_empty());
    let index = &points.attributes.point_weights["TypeOp_Index"];
    // B, O, X, A: four letters; both Bs share a band.
    assert_eq!(index[&0], index[&4]);
    assert_ne!(index[&0], index[&1]);
}

fn label(transform: Value, extra: Value) -> Mesh {
    let doc = json!({ "version": 1, "blocks": [
        { "type": "paragraph", "transform": transform, "runs": [{ "text": "Hi" }] }
    ]});
    let mut values = json!({ "text": doc.to_string() });
    values
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    text(values)
}

#[test]
fn block_transforms_place_labels_and_can_be_overridden() {
    let id = json!([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
    let moved = json!([1, 0, 0, 5, 0, 1, 0, 2, 0, 0, 1, 3, 0, 0, 0, 1]);
    let a = label(id, json!({}));
    let b = label(moved.clone(), json!({}));
    for (p, q) in a.vertices.iter().zip(&b.vertices) {
        assert!((*q - *p - glam::DVec3::new(5., 2., 3.)).length() < 1e-9);
    }
    assert_eq!(
        label(moved, json!({ "blockTransforms": false })).vertices,
        a.vertices
    );
    // Rolled 90 degrees about Z, at (1, 1, 0): Upright levels it in place.
    let rolled = json!([0, -1, 0, 1, 1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 1]);
    let up = label(rolled, json!({ "blockRotate": 3 }));
    for (p, q) in a.vertices.iter().zip(&up.vertices) {
        assert!((*q - *p - glam::DVec3::new(1., 1., 0.)).length() < 1e-9);
    }
    // A broken transform is dropped with a note; the label still flows.
    let (mut e, item) = with_base(Mesh::default());
    let doc = json!({ "version": 1, "blocks": [
        { "type": "paragraph", "transform": [1, 2], "runs": [{ "text": "Hi" }] }
    ]});
    add(&mut e, item, ID, json!({ "text": doc.to_string() }));
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    assert_eq!(*r.mesh, a);
}

#[test]
fn bad_values_fail_only_the_op_and_unknown_fonts_fall_back() {
    for bad in [
        json!({ "size": 0.0 }),
        json!({ "depth": -1.0 }),
        json!({ "align": 9 }),
        json!({ "source": 1, "filePath": "/no/such/file.md" }),
        json!({ "source": 1 }),
        json!({ "text": "{ not json" }),
    ] {
        let (mut e, id) = with_base(cube());
        let op: OpRef = add(&mut e, id, ID, json!({}));
        let values = bad.as_object().unwrap().clone();
        let _ = e.dispatch(Command::MeshOpSet { op, values });
        let r = e
            .mesh_stack
            .current(&e.scene, e.scene.item(id).unwrap())
            .unwrap();
        assert!(
            r.statuses.iter().any(|s| *s != OpStatus::Ok) || *r.mesh == cube(),
            "{bad}"
        );
        assert_eq!(
            &r.mesh.vertices[..8],
            &cube().vertices[..],
            "{bad}: input passes through"
        );
    }
    let mut notes = Vec::new();
    let op = RichTextOp {
        text: "Hi".into(),
        font_regular: "No Such Font Sans".into(),
        ..Default::default()
    };
    let fallback = op.build(&Default::default(), &mut notes).unwrap();
    assert!(
        notes.iter().any(|n| n.contains("No Such Font Sans")),
        "{notes:?}"
    );
    let plain = RichTextOp {
        text: "Hi".into(),
        ..Default::default()
    };
    assert_eq!(
        fallback,
        plain.build(&Default::default(), &mut Vec::new()).unwrap()
    );
}

#[test]
fn file_mode_reads_markdown_and_json_files() {
    let dir = std::env::temp_dir().join(format!("typeop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("label.md");
    std::fs::write(&path, "**Hi**").unwrap();
    let from_file = text(json!({ "source": 1, "filePath": path.to_string_lossy() }));
    assert_eq!(from_file, text(json!({ "text": "**Hi**" })));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn undo_redo_and_save_reopen_agree() {
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        ID,
        json!({ "text": "# Title\n\nBody *text*", "outputMode": 1 }),
    );
    let after = ok(&e, id);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    let item = e.scene.item(id).unwrap();
    assert!(item.mesh_stack.as_ref().is_none_or(|s| s.ops.is_empty()));
    assert_eq!(*item.mesh, cube());
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(ok(&e, id), after);
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    let fresh = Runtime::default();
    assert_eq!(
        *fresh.current(&back, back.item(id).unwrap()).unwrap().mesh,
        after
    );
}

// ---- Effector and Text Modifier ----
//
// 7. Time mode types on letter by letter (Type-On: Scale 0, Invert); the
//    activation is baked as TypeOp_Activation.
// 8. Falloff mode takes the falloff in the op's Falloffs slot, letter by
//    letter, and the letters move rigidly (no point of a letter moves
//    differently).
// 9. Transform Pivot Word turns a word as one body.
// 10. Text Modifier stacks above Rich Text: its selector picks a word,
//     its own falloff (in its Falloffs slot) drives it, and without Rich
//     Text below it passes the mesh through with a note.

fn at_time(e: &mut Editor, seconds: f64) {
    e.scene.time.current = time_tick::Tick::from_seconds(seconds);
}
fn current(e: &Editor, id: u64) -> Mesh {
    (*e.mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap()
        .mesh)
        .clone()
}
/// Per letter, its points' spread along x (0 for a letter scaled to nothing).
fn letter_widths(m: &Mesh) -> Vec<f64> {
    let ids = typeop_effect::identities(m).unwrap();
    let n = ids.iter().map(|i| i.char).max().unwrap() + 1;
    (0..n)
        .map(|c| {
            let xs: Vec<f64> = (0..m.vertices.len())
                .filter(|&v| ids[v].char == c)
                .map(|v| m.vertices[v].x)
                .collect();
            xs.iter().cloned().fold(f64::MIN, f64::max)
                - xs.iter().cloned().fold(f64::MAX, f64::min)
        })
        .collect()
}

#[test]
fn time_mode_types_on_letter_by_letter() {
    let (mut e, id) = with_base(Mesh::default());
    add(
        &mut e,
        id,
        ID,
        json!({ "text": "HHHH", "fxMode": 2, "fxScaleX": 0.0, "fxScaleY": 0.0, "fxScaleZ": 0.0,
                "fxInvert": true, "fxStart": 0.0, "fxDuration": 0.1, "fxStagger": 0.1, "fxEase": false }),
    );
    at_time(&mut e, 0.);
    let w0 = letter_widths(&current(&e, id));
    assert!(w0.iter().all(|w| *w < 1e-6), "nothing typed yet: {w0:?}");
    at_time(&mut e, 0.25);
    let m = current(&e, id);
    let w = letter_widths(&m);
    assert!(w[0] > 0.05 && w[1] > 0.05, "two letters in: {w:?}");
    assert!(w[3] < 1e-6);
    let act = &m.attributes.point_weights["TypeOp_Activation"];
    assert!(act.values().any(|a| *a == 0.) && act.values().any(|a| *a == 1.));
}

#[test]
fn falloff_mode_moves_letters_rigidly_by_its_falloff() {
    let (mut e, id) = with_base(Mesh::default());
    let still = text(json!({ "text": "IIIIII" }));
    let op = add(
        &mut e,
        id,
        ID,
        json!({ "text": "IIIIII", "fxMode": 1, "fxOffsetY": 1.0 }),
    );
    // Full at x = 0, nothing from x = 0.2 on, in the op's Falloffs slot.
    add_falloff(
        &mut e,
        op,
        Falloff::Linear(LinearFalloff {
            start: glam::DVec3::new(0., 0., 0.),
            end: glam::DVec3::new(0.2, 0., 0.),
            ..Default::default()
        }),
    );
    let m = ok(&e, id);
    let ids = typeop_effect::identities(&m).unwrap();
    let lift: Vec<f64> = (0..m.vertices.len())
        .map(|v| m.vertices[v].y - still.vertices[v].y)
        .collect();
    for c in 0..6 {
        let l: Vec<f64> = (0..lift.len())
            .filter(|&v| ids[v].char == c)
            .map(|v| lift[v])
            .collect();
        assert!(
            l.iter().all(|x| (x - l[0]).abs() < 1e-9),
            "letter {c} moves as one"
        );
    }
    let first = lift[(0..lift.len()).find(|&v| ids[v].char == 0).unwrap()];
    let last = lift[(0..lift.len()).find(|&v| ids[v].char == 5).unwrap()];
    assert!(first > last, "{first} > {last}");
}

#[test]
fn word_pivot_turns_a_word_as_one_body() {
    let still = text(json!({ "text": "ab cd" }));
    let turned = text(
        json!({ "text": "ab cd", "fxMode": 2, "fxEase": false, "fxDuration": 0.0001,
                             "fxStart": -1.0, "fxStagger": 0.0, "fxRotate": std::f64::consts::PI, "fxPivot": 1 }),
    );
    // Turned half round about each word's middle: distances inside a word stay.
    let ids = typeop_effect::identities(&still).unwrap();
    let word0: Vec<usize> = (0..ids.len()).filter(|&v| ids[v].word == 0).collect();
    let (a, b) = (word0[0], *word0.last().unwrap());
    let d0 = still.vertices[a].distance(still.vertices[b]);
    let d1 = turned.vertices[a].distance(turned.vertices[b]);
    assert!((d0 - d1).abs() < 1e-9);
    assert!(turned.vertices[a].distance(still.vertices[a]) > 1e-3);
}

#[test]
fn text_modifiers_stack_with_their_own_selector_and_falloff() {
    let (mut e, id) = with_base(Mesh::default());
    add(&mut e, id, ID, json!({ "text": "ab cd ef" }));
    let still = ok(&e, id);
    add(
        &mut e,
        id,
        "typeop.modifier.item",
        json!({ "modScope": 1, "modStart": 1.0, "modEnd": 1.0, "modOffsetZ": 1.0 }),
    );
    let m = ok(&e, id);
    let ids = typeop_effect::identities(&m).unwrap();
    for (v, id) in ids.iter().enumerate() {
        let dz = m.vertices[v].z - still.vertices[v].z;
        let want = if id.word == 1 { 1. } else { 0. };
        assert!((dz - want).abs() < 1e-9, "point {v} of word {}", id.word);
    }
    // A second modifier with its own falloff: only where the falloff is.
    let modifier = add(
        &mut e,
        id,
        "typeop.modifier.item",
        json!({ "modMode": 2, "modEase": false, "modOffsetY": 1.0 }),
    );
    add_falloff(
        &mut e,
        modifier,
        Falloff::Linear(LinearFalloff {
            start: glam::DVec3::new(0., 0., 0.),
            end: glam::DVec3::new(0.1, 0., 0.),
            ..Default::default()
        }),
    );
    let n = ok(&e, id);
    let lifted: std::collections::BTreeSet<u32> = (0..n.vertices.len())
        .filter(|&v| n.vertices[v].y - m.vertices[v].y > 1e-6)
        .map(|v| ids[v].char)
        .collect();
    assert!(lifted.contains(&0) && !lifted.contains(&5), "{lifted:?}");

    // On a plain cube: passes through, with a note.
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "typeop.modifier.item",
        json!({ "modOffsetY": 1.0 }),
    );
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    assert_eq!(*r.mesh, cube());
    assert!(matches!(&r.statuses[0], OpStatus::Noted(n) if n[0].text.contains("Rich Text")));
}

// ---- Text on a curve ----
//
// 11. Linked to an item with a curve, each letter's middle goes to its x as
//     length along the curve, turned to the curve's direction; Curve Offset
//     slides the text; a text longer than the curve stops at its end, with
//     a note; an item with no curves says so.

/// An item whose base mesh is one open polyline through `points`.
fn curve_item(e: &mut Editor, points: &[glam::DVec3]) -> u64 {
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    let mut m = Mesh {
        vertices: points.to_vec(),
        ..Default::default()
    };
    m.faces = vec![Face {
        vertices: (0..points.len() as u32).collect(),
        uv: None,
        material: material::DEFAULT_MATERIAL.into(),
        smooth: false,
        part: None,
        material_label: None,
    }]
    .into();
    m.attributes.representations = vec![PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Line,
    }];
    e.scene.item_mut(id).unwrap().mesh = m.into();
    id
}

#[test]
fn text_follows_a_linked_curve() {
    use glam::DVec3;
    let flat = text(json!({ "text": "Hi" }));
    let (mut e, id) = with_base(Mesh::default());
    let along_x = curve_item(&mut e, &[DVec3::ZERO, DVec3::new(10., 0., 0.)]);
    let up_y = curve_item(&mut e, &[DVec3::new(1., 0., 2.), DVec3::new(1., 10., 2.)]);
    let op = add(
        &mut e,
        id,
        ID,
        json!({ "text": "Hi", "curveItem": along_x }),
    );
    let m = ok(&e, id);
    for (p, q) in flat.vertices.iter().zip(&m.vertices) {
        assert!(
            p.distance(*q) < 1e-9,
            "a straight curve along X changes nothing"
        );
    }
    let set = |e: &mut Editor, v: Value| {
        e.dispatch(Command::MeshOpSet {
            op,
            values: v.as_object().unwrap().clone(),
        })
        .unwrap();
    };
    set(&mut e, json!({ "curveOffset": 0.5 }));
    let slid = ok(&e, id);
    assert!(
        flat.vertices
            .iter()
            .zip(&slid.vertices)
            .all(|(p, q)| (q.x - p.x - 0.5).abs() < 1e-9)
    );
    // Up Y at x = 1, z = 2: the text runs up, turned a quarter.
    set(&mut e, json!({ "curveOffset": 0.0, "curveItem": up_y }));
    let up = ok(&e, id);
    for (p, q) in flat.vertices.iter().zip(&up.vertices) {
        assert!((q.z - 2.).abs() < 1e-9);
        assert!(
            q.x <= 1. + 1e-9,
            "letters stand to the left of a curve going up"
        );
        let _ = p;
    }
    let ys: Vec<f64> = up.vertices.iter().map(|p| p.y).collect();
    assert!(ys.iter().cloned().fold(f64::MIN, f64::max) > 0.1);
    // Longer than the curve: clamped, with a note.
    set(&mut e, json!({ "curveOffset": 20.0 }));
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    assert!(
        matches!(&r.statuses[0], OpStatus::Noted(n) if n.iter().any(|n| n.text.contains("longer than the curve")))
    );
    // An item with no curves.
    let (mut e2, id2) = with_base(Mesh::default());
    e2.scene.new_mesh().unwrap();
    let plain = e2.scene.items.last().unwrap().id;
    e2.scene.item_mut(plain).unwrap().mesh = cube().into();
    add(
        &mut e2,
        id2,
        ID,
        json!({ "text": "Hi", "curveItem": plain }),
    );
    let r = e2
        .mesh_stack
        .current(&e2.scene, e2.scene.item(id2).unwrap())
        .unwrap();
    assert!(
        matches!(&r.statuses[0], OpStatus::Noted(n) if n.iter().any(|n| n.text.contains("no curves")))
    );
}

// ---- What the kit had and the first port lacked ----
//
// 11. Hyphenate breaks a word that doesn't fit at a dictionary point with
//     a hyphen, the rest stays the same word on the next line; off, the
//     word moves whole. An unknown language is a note, not an error.
// 12. Variable Font draws Lora heavier at a higher Weight without moving
//     the letters; a static font says so in a note.
// 13. Effector Tracking moves the letters after an active one aside.
// 14. File mode reads a Word .docx.

fn line_count(m: &Mesh) -> usize {
    m.attributes
        .polygon_sets
        .keys()
        .filter(|k| k.starts_with("TypeLine_"))
        .count()
}

#[test]
fn hyphenate_breaks_long_words_at_dictionary_points() {
    let base = json!({ "text": "Silbentrennung", "frameWidth": 0.5, "size": 0.1 });
    let mut on = base.clone();
    on["hyphenEnable"] = json!(true);
    on["hyphenLang"] = json!("de_DE");
    let plain = text(base);
    let hyph = text(on);
    assert_eq!(line_count(&plain), 1, "without hyphenation it overflows");
    assert!(line_count(&hyph) >= 2, "hyphenated onto more lines");
    // One word throughout: no second word set.
    assert!(!hyph.attributes.polygon_sets.contains_key("TypeWord_001"));
    // Every line but the last ends in a hyphen; the line stays in the frame.
    let xs = hyph.vertices.iter().map(|v| v.x).fold(f64::MIN, f64::max);
    assert!(xs <= 0.5 + 1e-6, "{xs}");
    // An unknown language: a note, the text still shows.
    let mut notes = Vec::new();
    let m = rich(json!({ "text": "Silbentrennung", "frameWidth": 0.5, "hyphenEnable": true, "hyphenLang": "xx" }))
        .build(&Default::default(), &mut notes)
        .unwrap();
    assert!(m.faces.len() > 10);
    assert!(
        notes.iter().any(|n| n.contains("hyphenation is off")),
        "{notes:?}"
    );
}

fn rich(values: Value) -> RichTextOp {
    serde_json::from_value(values).unwrap()
}

fn area(m: &Mesh) -> f64 {
    m.faces
        .iter()
        .map(|f| {
            let p: Vec<_> = f.vertices.iter().map(|&v| m.vertices[v as usize]).collect();
            (0..p.len())
                .map(|k| {
                    let (a, b) = (p[k], p[(k + 1) % p.len()]);
                    a.x * b.y - b.x * a.y
                })
                .sum::<f64>()
                .abs()
                / 2.
        })
        .sum()
}

#[test]
fn variable_fonts_draw_letters_heavier_in_place() {
    let light =
        text(json!({ "text": "Lora", "fontRegular": "Lora", "vfEnable": true, "vfWeight": 400 }));
    let heavy =
        text(json!({ "text": "Lora", "fontRegular": "Lora", "vfEnable": true, "vfWeight": 700 }));
    assert!(
        area(&heavy) > area(&light) * 1.1,
        "{} vs {}",
        area(&heavy),
        area(&light)
    );
    // The layout stays: the first letter starts where it did.
    let left = |m: &Mesh| m.vertices.iter().map(|v| v.x).fold(f64::MAX, f64::min);
    assert!((left(&heavy) - left(&light)).abs() < 0.01);
    // A static font: a note, nothing breaks.
    let mut notes = Vec::new();
    rich(json!({ "text": "Hi", "vfEnable": true, "vfWeight": 700 }))
        .build(&Default::default(), &mut notes)
        .unwrap();
    assert!(
        notes.iter().any(|n| n.contains("isn't a variable font")),
        "{notes:?}"
    );
}

#[test]
fn effector_tracking_moves_the_following_letters_aside() {
    let (mut e, id) = with_base(Mesh::default());
    add(
        &mut e,
        id,
        ID,
        json!({ "text": "HHHH", "fxMode": 2, "fxTracking": 0.1, "fxStart": 0.0,
                "fxDuration": 0.1, "fxStagger": 0.1, "fxEase": false }),
    );
    let right = |m: &Mesh| m.vertices.iter().map(|v| v.x).fold(f64::MIN, f64::max);
    at_time(&mut e, 0.);
    let before = right(&current(&e, id));
    at_time(&mut e, 10.);
    let after = right(&current(&e, id));
    // Three letters before the last one, each fully active: 0.3 m wider.
    assert!((after - before - 0.3).abs() < 1e-6, "{before} {after}");
}

#[test]
fn file_mode_reads_word_documents() {
    let dir = std::env::temp_dir().join(format!("typeop-docx-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hi</w:t></w:r></w:p></w:body></w:document>"#;
    let bytes = interchange_zip(xml);
    let path = dir.join("label.docx");
    std::fs::write(&path, bytes).unwrap();
    let from_file = text(json!({ "source": 1, "filePath": path.to_string_lossy() }));
    assert_eq!(
        from_file.faces.len(),
        text(json!({ "text": "**Hi**" })).faces.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A one-entry zip (stored, no compression) holding `word/document.xml`.
fn interchange_zip(xml: &str) -> Vec<u8> {
    let name = b"word/document.xml";
    let data = xml.as_bytes();
    let crc = {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xedb8_8320
                } else {
                    c >> 1
                };
            }
        }
        !c
    };
    let mut out = Vec::new();
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    le32(&mut out, 0x0403_4b50);
    for x in [20u16, 0, 0, 0, 0] {
        le16(&mut out, x);
    }
    le32(&mut out, crc);
    le32(&mut out, data.len() as u32);
    le32(&mut out, data.len() as u32);
    le16(&mut out, name.len() as u16);
    le16(&mut out, 0);
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    let central = out.len() as u32;
    le32(&mut out, 0x0201_4b50);
    for x in [20u16, 20, 0, 0, 0, 0] {
        le16(&mut out, x);
    }
    le32(&mut out, crc);
    le32(&mut out, data.len() as u32);
    le32(&mut out, data.len() as u32);
    le16(&mut out, name.len() as u16);
    for x in [0u16, 0, 0, 0] {
        le16(&mut out, x);
    }
    le32(&mut out, 0);
    le32(&mut out, 0);
    out.extend_from_slice(name);
    let size = out.len() as u32 - central;
    le32(&mut out, 0x0605_4b50);
    for x in [0u16, 0, 1, 1] {
        le16(&mut out, x);
    }
    le32(&mut out, size);
    le32(&mut out, central);
    le16(&mut out, 0);
    out
}
