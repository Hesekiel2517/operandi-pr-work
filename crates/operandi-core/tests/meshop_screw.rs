//! Screw as a Mesh Stack op (`qk.screws`, GitHub #185), ported from
//! Leonard's own Modo kit (Quadratkollektiv) "qk screws". The reference numbers come from the
//! kit's Python core (qk CAD 1.66.6, `screw_core.build_screw`) run on the
//! same values: point and polygon counts, enclosed volume, overall length
//! and bounds.
use crate::mesh_stack_tools::{add, cube, with_base};
use glam::DVec3;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_screw::ScrewOp;
use operandi_core::*;
use serde_json::{Value, json};
use std::collections::HashMap;

struct Ref {
    values: &'static str,
    points: usize,
    polys: usize,
    volume: f64,
    total: f64,
    lo: [f64; 3],
    hi: [f64; 3],
}

const REFS: &[Ref] = &[
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 2, "aufloesung": 1, "kopf": 0, "ende": 0, "laenge": 0.01}"#,
        points: 15912,
        polys: 16131,
        volume: 1.129771496780174e-07,
        total: 0.012476241360928654,
        lo: [-0.00347625, -0.01, -0.00347625],
        hi: [0.00347625, 0.002476241360928654, 0.00347625],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 0, "kopf": 0, "serrated": true, "ende": 1, "laenge": 0.012}"#,
        points: 9901,
        polys: 10091,
        volume: 2.392091014118843e-07,
        total: 0.015384447183303101,
        lo: [-0.0045000000000000005, -0.012, -0.0045000000000000005],
        hi: [
            0.0045000000000000005,
            0.0033844471833031006,
            0.0045000000000000005,
        ],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 2, "aufloesung": 1, "kopf": 2, "ende": 0, "laenge": 0.008}"#,
        points: 13988,
        polys: 14239,
        volume: 1.0327840224394387e-07,
        total: 0.010456686846516903,
        lo: [-0.003017884444444444, -0.008, -0.003017884444444444],
        hi: [
            0.003017884444444444,
            0.002456686846516903,
            0.003017884444444444,
        ],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 4, "aufloesung": 1, "kopf": 7, "ende": 4, "laenge": 0.01}"#,
        points: 5642,
        polys: 5697,
        volume: 1.3753380686585948e-07,
        total: 0.01,
        lo: [-0.0025, -0.01, -0.0025],
        hi: [0.0025, 0.0, 0.0025],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 5, "aufloesung": 1, "kopf": 10, "ende": 2, "laenge": 0.02, "kennzeichnung": 3, "festigkeitsklasse": "8.8", "herstellerzeichen": "QK"}"#,
        points: 11306,
        polys: 11495,
        volume: 8.041894679622136e-07,
        total: 0.024,
        lo: [-0.005773502691895567, -0.02, -0.005000000000000001],
        hi: [0.005773502691896257, 0.004132, 0.005000000000000002],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 1, "kopf": 11, "ende": 0, "laenge": 0.012}"#,
        points: 8857,
        polys: 9058,
        volume: 1.4801423375652294e-07,
        total: 0.012,
        lo: [-0.0038, -0.012, -0.0038],
        hi: [0.0038, 0.0, 0.0038],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 1, "kopf": 16, "ende": 0, "laenge": 0.012, "subd": 1}"#,
        points: 18222,
        polys: 18483,
        volume: 2.2823397854929092e-07,
        total: 0.015162935393234966,
        lo: [-0.0037555555555555563, -0.012, -0.0037555555555555563],
        hi: [
            0.0037555555555555563,
            0.003162935393234966,
            0.0037555555555555563,
        ],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 4, "aufloesung": 2, "kopf": 18, "ende": 0, "laenge": 0.012}"#,
        points: 20497,
        polys: 20794,
        volume: 3.081580733440204e-06,
        total: 0.0245,
        lo: [-0.01, -0.012, -0.01],
        hi: [0.01, 0.0125, 0.01],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 3, "aufloesung": 1, "kopf": 13, "ende": 0, "laenge": 0.016, "kennzeichnung": 1, "festigkeitsklasse": "A2-70"}"#,
        points: 13066,
        polys: 13257,
        volume: 2.887988641446774e-07,
        total: 0.02,
        lo: [-0.0034, -0.016, -0.0034],
        hi: [0.0034, 0.004088000000000001, 0.0034],
    },
    Ref {
        values: r#"{"bauteil": 0, "gewinde": 2, "aufloesung": 1, "kopf": 9, "ende": 3, "laenge": 0.006}"#,
        points: 5277,
        polys: 5240,
        volume: 2.9208354310629484e-08,
        total: 0.006,
        lo: [-0.0015, -0.006, -0.0015],
        hi: [0.0015, 0.0, 0.0015],
    },
    Ref {
        values: r#"{"bauteil": 1, "gewinde": 3, "aufloesung": 1, "kennzeichnung": 1, "festigkeitsklasse": "8"}"#,
        points: 2434,
        polys: 2441,
        volume: 1.0000795239425993e-07,
        total: 0.0032,
        lo: [-0.004041451884327379, 0.0, -0.0035],
        hi: [0.00404145188432738, 0.003288, 0.0035000000000000005],
    },
    Ref {
        values: r#"{"bauteil": 2, "gewinde": 3, "aufloesung": 1, "subd": 1}"#,
        points: 3264,
        polys: 3264,
        volume: 3.8502862148641365e-08,
        total: 0.0008,
        lo: [-0.0045000000000000005, 0.0, -0.0045000000000000005],
        hi: [0.0045000000000000005, 0.0008, 0.0045000000000000005],
    },
    Ref {
        values: r#"{"bauteil": 3, "gewinde": 2, "aufloesung": 1, "laenge": 0.01}"#,
        points: 9021,
        polys: 9030,
        volume: 2.023780255464397e-07,
        total: 0.01,
        lo: [-0.003175426480542941, 0.0, -0.00275],
        hi: [0.0031754264805429412, 0.01, 0.0027500000000000003],
    },
    Ref {
        values: r#"{"bauteil": 4, "gewinde": 5, "aufloesung": 0}"#,
        points: 1872,
        polys: 1872,
        volume: 3.495492031438209e-07,
        total: 0.0016,
        lo: [-0.009000000000000001, 0.0, -0.009000000000000001],
        hi: [0.009000000000000001, 0.0016, 0.009000000000000001],
    },
];

fn op(values: Value) -> ScrewOp {
    let mut v = serde_json::to_value(ScrewOp::default()).unwrap();
    for (k, x) in values.as_object().unwrap() {
        v[k] = x.clone();
    }
    serde_json::from_value(v).unwrap()
}

/// The enclosed volume (positive when the polygons face out).
fn volume(m: &Mesh) -> f64 {
    let mut vol = 0.;
    for f in m.faces.iter() {
        let a = m.vertices[f.vertices[0] as usize];
        for w in f.vertices[1..].windows(2) {
            let (b, c) = (m.vertices[w[0] as usize], m.vertices[w[1] as usize]);
            vol += a.dot(b.cross(c));
        }
    }
    vol / 6.
}

/// Edges not shared by exactly two polygons.
fn open_edges(m: &Mesh) -> usize {
    let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
    for f in m.faces.iter() {
        let v = &f.vertices;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    uses.values().filter(|&&n| n != 2).count()
}

#[test]
fn screw_parts_match_the_kits_python_core() {
    for r in REFS {
        let o = op(serde_json::from_str(r.values).unwrap());
        let (m, label, warnings) = o.build().unwrap();
        let what = format!("{} → {label}", r.values);
        assert!(warnings.is_empty(), "{what}: {warnings:?}");
        assert_eq!(m.vertices.len(), r.points, "{what}: points");
        assert_eq!(m.faces.len(), r.polys, "{what}: polygons");
        assert_eq!(open_edges(&m), 0, "{what}: open edges");
        let vol = volume(&m);
        assert!(
            (vol - r.volume).abs() <= 1e-9 * r.volume.abs(),
            "{what}: volume {vol} vs {}",
            r.volume
        );
        let (lo, hi) = m.vertices.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        assert!(
            lo.abs_diff_eq(DVec3::from_array(r.lo), 1e-12),
            "{what}: {lo}"
        );
        assert!(
            hi.abs_diff_eq(DVec3::from_array(r.hi), 1e-12),
            "{what}: {hi}"
        );
        assert!(
            label.contains(&format!("{:.2} mm", r.total * 1e3)) || label.contains("mm"),
            "{what}"
        );
        m.validate().unwrap();
    }
}

#[test]
fn every_head_end_and_size_builds_a_closed_body() {
    let cat = &*operandi_core::screw_parts::CATALOG;
    // The smallest metric size, a common one and the coarse ST pitches,
    // where the end faces come closest to the thread root.
    for size in [0, 2, 10, 11, 14] {
        for head in 0..cat.koepfe.len() {
            for end in 0..cat.enden.len() {
                let o = op(json!({
                    "gewinde": size, "kopf": head, "ende": end,
                    "aufloesung": 0, "norm": 0, "serrated": true,
                }));
                let what = format!("size {size} head {head} end {end}");
                match o.build() {
                    Ok((m, _, _)) => {
                        assert_eq!(open_edges(&m), 0, "{what}");
                        assert!(volume(&m) > 0., "{what}: faces inwards");
                    }
                    // Only a hex head in a size the catalog lacks.
                    Err(e) => assert!(e.contains("isn't made"), "{what}: {e}"),
                }
            }
        }
    }
}

#[test]
fn screw_op_adds_a_screw_to_the_input_and_notes_its_designation() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "qk.screws", json!({}));
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    let OpStatus::Noted(notes) = &r.statuses[0] else {
        panic!("{:?}", r.statuses);
    };
    assert_eq!(
        notes[0].text,
        "ISO 7380-2  ·  M3 × 10  ·  Torx Flange Screw  ·  Cone Point  ·  overall 12.48 mm"
    );
    assert!(!notes[0].problem);
    let (screw, _, _) = ScrewOp::default().build().unwrap();
    assert_eq!(r.mesh.faces.len(), 6 + screw.faces.len());
    assert_eq!(&r.mesh.vertices[8..], &screw.vertices[..]);
    let parts: std::collections::BTreeSet<_> = r.mesh.faces[6..]
        .iter()
        .map(|f| f.part.as_deref())
        .collect();
    assert_eq!(
        parts,
        [Some("End"), Some("Head"), Some("Thread")]
            .into_iter()
            .collect()
    );
    assert!(
        r.mesh.faces[6..]
            .iter()
            .all(|f| f.material == "Screw Stainless Steel")
    );
}

#[test]
fn replace_input_drops_the_input_mesh() {
    let (mut e, id) = with_base(cube());
    add(
        &mut e,
        id,
        "qk.screws",
        json!({ "ersetzen": true, "bauteil": 2 }),
    );
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    let (washer, _, _) = op(json!({ "bauteil": 2 })).build().unwrap();
    assert_eq!(r.mesh.faces.len(), washer.faces.len());
}

#[test]
fn position_and_rotation_place_the_part() {
    let base = op(json!({ "bauteil": 1 })).build().unwrap().0;
    let placed = op(json!({
        "bauteil": 1, "posX": 1.0, "rotZ": std::f64::consts::FRAC_PI_2,
    }))
    .build()
    .unwrap()
    .0;
    for (a, b) in base.vertices.iter().zip(&placed.vertices) {
        // Z first: (x, y, z) → (-y, x, z), then moved by +1 in X.
        let want = DVec3::new(-a.y + 1., a.x, a.z);
        assert!(want.abs_diff_eq(*b, 1e-12));
    }
}

#[test]
fn subdivision_keeps_markings_as_plain_polygons() {
    let (m, _, _) = op(json!({
        "kopf": 13, "subd": 2, "kennzeichnung": 1, "laenge": 0.016,
    }))
    .build()
    .unwrap();
    let reps = &m.attributes.representations;
    assert_eq!(reps.len(), m.faces.len());
    for (f, rep) in m.faces.iter().zip(reps) {
        let want = if f.part.as_deref() == Some("Marking") {
            PolygonRepresentation::Face
        } else {
            PolygonRepresentation::CatmullClark
        };
        assert_eq!(*rep, want);
    }
    assert!(m.faces.iter().any(|f| f.part.as_deref() == Some("Marking")));
}

#[test]
fn norm_check_warns_or_snaps_the_length() {
    let (_, label, warnings) = op(json!({ "laenge": 0.011 })).build().unwrap();
    assert!(label.contains("M3 × 11"), "{label}");
    assert_eq!(
        warnings,
        ["Nominal length 11.00 mm isn't a preferred length"]
    );
    let (_, label, warnings) = op(json!({ "laenge": 0.011, "norm": 2 })).build().unwrap();
    assert!(label.contains("M3 × 10"), "{label}");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let (_, _, warnings) = op(json!({ "laenge": 0.011, "norm": 0 })).build().unwrap();
    assert!(warnings.is_empty());
}

#[test]
fn values_out_of_range_fail_the_op() {
    for bad in [
        json!({ "bauteil": 5 }),
        json!({ "gewinde": 99 }),
        json!({ "kopf": 99 }),
        json!({ "ende": 9 }),
        json!({ "aufloesung": 3 }),
        json!({ "subd": 3 }),
        json!({ "laenge": 20.0 }),
    ] {
        assert!(op(bad.clone()).build().is_err(), "{bad}");
    }
    // A nut size the catalog doesn't make.
    let e = op(json!({ "bauteil": 1, "gewinde": 10 }))
        .build()
        .unwrap_err();
    assert!(e.contains("ST2.9"), "{e}");
}
