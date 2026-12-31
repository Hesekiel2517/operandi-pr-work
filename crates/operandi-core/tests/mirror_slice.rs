//! Mirror's Slice at Plane (#1701). Acceptance criteria:
//!
//! 1. Off to start with, and off changes nothing.
//! 2. On, a mesh across the plane is cut there: the far part goes and the
//!    copy welds to the rest exactly on the plane, closed and facing out.
//! 3. Keep Side picks the side that stays, on turned planes too, and in a
//!    placed, unevenly scaled or mirrored item.
//! 4. Selected polygons only: the others stay whole and none is lost.
//! 5. UVs, weights and materials survive the cut.
//! 6. A polygon lying in the plane goes with the part it closes.
//! 7. A curve across the plane is kept whole.
//! 8. A cut that would leave nothing is refused and changes nothing.
//! 9. One undo step; the Mesh Stack step gives the same mesh, saves and
//!    reopens, and only then needs the new scene version.
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;

const EPS: f64 = 1e-9;

/// A 1 m box from x = `from` on.
fn box_from(from: f64) -> Mesh {
    Mesh::box_mesh(DVec3::new(from + 0.5, 0., 0.), DVec3::ONE, 0).unwrap()
}
fn editor(mesh: Mesh, mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(mode)).unwrap();
    e
}
fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}
/// Open Mirror with Slice at Plane on, change `set` and place it.
fn preview(e: &mut Editor, set: impl FnOnce(&mut Mirror)) -> Result<()> {
    e.dispatch(Command::Activate(Tool::Mirror)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.duplicate.mirror.slice = true;
    set(&mut p.duplicate.mirror);
    p.duplicate.placed = true;
    e.dispatch(Command::Preview(p))
}
fn mirror(e: &mut Editor, set: impl FnOnce(&mut Mirror)) {
    preview(e, set).unwrap();
    e.dispatch(Command::Drop).unwrap();
}
fn volume(m: &Mesh) -> f64 {
    let fan = |f: &Face| -> f64 {
        let p = |i: usize| m.vertices[f.vertices[i] as usize];
        let tri = |i| p(0).dot(p(i).cross(p(i + 1))) / 6.;
        (1..f.vertices.len() - 1).map(tri).sum()
    };
    m.faces.iter().map(fan).sum()
}
fn closed(m: &Mesh) -> bool {
    m.edge_counts().values().all(|&c| c == 2)
}
fn span_x(m: &Mesh) -> (f64, f64) {
    let xs = || m.vertices.iter().map(|v| v.x);
    (
        xs().fold(f64::INFINITY, f64::min),
        xs().fold(f64::NEG_INFINITY, f64::max),
    )
}
fn about(got: (f64, f64), want: (f64, f64)) -> bool {
    (got.0 - want.0).abs() < EPS && (got.1 - want.1).abs() < EPS
}

#[test]
fn off_to_start_with_and_off_changes_nothing() {
    let start = Mirror::default();
    assert!(!start.slice && start.side == SymmetrizeSide::Positive);
    let run = |side| {
        let mut e = editor(box_from(-0.25), Mode::Polygon);
        mirror(&mut e, |m| {
            m.slice = false;
            m.side = side;
        });
        mesh(&e).clone()
    };
    let plain = run(SymmetrizeSide::Positive);
    assert_eq!(plain, run(SymmetrizeSide::Negative));
    assert_eq!(plain.faces.len(), 12, "two overlapping boxes, as before");
}

#[test]
fn a_box_across_the_plane_becomes_one_closed_box() {
    for (side, half) in [
        (SymmetrizeSide::Positive, 0.75),
        (SymmetrizeSide::Negative, 0.25),
    ] {
        let mut e = editor(box_from(-0.25), Mode::Polygon);
        mirror(&mut e, |m| m.side = side);
        let m = mesh(&e);
        m.validate().unwrap();
        assert!(closed(m), "{side:?}");
        // Four cut sides and an end on each half; the points on the plane
        // are shared.
        assert_eq!((m.faces.len(), m.vertices.len()), (10, 12));
        assert!(about(span_x(m), (-half, half)), "{side:?}: {:?}", span_x(m));
        assert!((volume(m) - 2. * half).abs() < EPS);
        assert_eq!(m.vertices.iter().filter(|v| v.x == 0.).count(), 4);
        // One undo step brings the whole box back.
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(mesh(&e), &box_from(-0.25));
    }
}

#[test]
fn keep_side_follows_a_turned_plane_and_a_placed_item() {
    // 45 degrees about Y: the plane faces between X and Z.
    let mut e = editor(box_from(-0.5), Mode::Polygon);
    mirror(&mut e, |m| {
        let up = DVec3::new(-1., 0., 1.);
        (m.mode, m.left, m.up) = (MirrorMode::FreeRotation, DVec3::Y, up);
    });
    let m = mesh(&e);
    assert!(closed(m));
    assert!((volume(m) - 1.).abs() < EPS);

    // The plane is a world plane, whatever the item's own axes do.
    for scale in [DVec3::new(2., 1., 0.5), DVec3::new(-2., 1., 1.)] {
        let mut e = editor(box_from(-0.5), Mode::Polygon);
        let t = &mut e.scene.active_mut().unwrap().transform;
        t.translation = DVec3::new(3., 0., 0.);
        t.scale = scale;
        let id = e.scene.active().unwrap().id;
        // The box runs from x = 2 to x = 4 in the world.
        mirror(&mut e, |m| m.center.x = 3.5);
        let world = e.scene.world_matrix(id).unwrap();
        let mut m = mesh(&e).clone();
        assert!(closed(&m));
        for v in &mut m.vertices {
            *v = world.transform_point3(*v);
        }
        assert!(about(span_x(&m), (3., 4.)), "{scale}: {:?}", span_x(&m));
    }
}

/// Four 1 m squares in a row from x = -2 to 2, two rows deep in Z.
fn sheet() -> Mesh {
    let at = |i: u32, j: u32| j * 5 + i;
    let mut m = Mesh::default();
    for j in 0..3 {
        for i in 0..5 {
            m.vertices.push(DVec3::new(i as f64 - 2., 0., j as f64));
        }
    }
    for j in 0..2 {
        for i in 0..4 {
            m.faces.push(Face {
                vertices: vec![at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)],
                uv: None,
                material: if i < 2 { "Left" } else { "Right" }.into(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    m.validate().unwrap();
    m
}

#[test]
fn only_the_selected_polygons_are_cut() {
    let mut e = editor(sheet(), Mode::Polygon);
    // The first row, cut half way across its third square (x = 0.5).
    e.scene.selection.faces = vec![0, 1, 2, 3].into();
    mirror(&mut e, |m| {
        m.center.x = 0.5;
        m.copies.merge = false;
    });
    let m = mesh(&e);
    m.validate().unwrap();
    let whole_row = |f: &&Face| {
        let inside = |v: &u32| m.vertices[*v as usize].z >= 1.;
        f.vertices.iter().all(inside)
    };
    assert_eq!(m.faces.iter().filter(whole_row).count(), 4, "row two stays");
    // Row one: half a square and a whole one, and a copy of each.
    assert_eq!(m.faces.len(), 4 + 2 * 2);
    // What is left of the selection stays selected, and nothing else.
    let mut left: Vec<f64> = (e.scene.selection.faces.iter())
        .map(|&f| m.center(f as usize).x)
        .collect();
    left.sort_by(f64::total_cmp);
    assert_eq!(left, [0.75, 1.5]);
}

#[test]
fn a_cut_keeps_uvs_weights_and_materials() {
    let mut m = sheet();
    for f in 0..m.faces.len() {
        let corners = m.faces[f].vertices.clone();
        let uv = |v: &u32| glam::DVec2::new(m.vertices[*v as usize].x, m.vertices[*v as usize].z);
        let uv: Vec<_> = corners.iter().map(uv).collect();
        m.faces[f].uv = Some(uv);
    }
    let weights = (0..m.vertices.len() as u32).map(|v| (v, m.vertices[v as usize].x));
    let weights = weights.collect();
    (m.attributes.point_weights).insert("Pull".into(), weights);
    // A morph that lifts each point by its X, as offsets and, on one row
    // only, as places.
    let lift = |v: u32| DVec3::Y * m.vertices[v as usize].x;
    let points = m.vertices.len() as u32;
    let offsets = (0..points).map(|v| (v, lift(v))).collect();
    let places = (0..5).map(|v| (v, m.vertices[v as usize] + lift(v)));
    let places = places.collect();
    (m.attributes.relative_morphs).insert("Lift".into(), offsets);
    (m.attributes.relative_morphs).insert("Place".into(), places);
    m.attributes.absolute_morphs.insert("Place".into());
    // An edge the plane cuts, in an edge set.
    (m.attributes.edge_sets).insert("Rim".into(), [(2, 3)].into());
    m.validate().unwrap();
    let mut e = editor(m, Mode::Polygon);
    mirror(&mut e, |m| {
        m.center.x = 0.5;
        m.copies.merge = false;
    });
    let m = mesh(&e);
    let mut on_seam = 0;
    for (v, p) in m.vertices.iter().enumerate() {
        // The copy's points carry their originals' values.
        let own = if p.x < 0.5 { 1. - p.x } else { p.x };
        let w = m.attributes.point_weights["Pull"][&(v as u32)];
        assert!((w - own).abs() < EPS, "{p}: {w}");
        let morphs = &m.attributes.relative_morphs;
        let lifted = morphs["Lift"][&(v as u32)];
        assert!((lifted - DVec3::Y * own).length() < EPS, "{p}: {lifted}");
        if p.x == 0.5 && p.z == 0. && v < m.vertices.len() / 2 {
            let place = morphs["Place"][&(v as u32)];
            assert!((place - DVec3::new(0.5, 0.5, 0.)).length() < EPS);
        }
        on_seam += usize::from((p.x - 0.5).abs() < EPS);
    }
    assert_eq!(on_seam, 6);
    // The kept half of the edge is still in its set.
    let rim = &m.attributes.edge_sets["Rim"];
    let is_half = |&(a, b): &(u32, u32)| {
        let (a, b) = (m.vertices[a as usize].x, m.vertices[b as usize].x);
        (a.min(b) - 0.5).abs() < EPS && (a.max(b) - 1.).abs() < EPS
    };
    assert!(rim.iter().any(is_half), "{rim:?}");
    for f in &m.faces {
        assert_eq!(f.material, "Right", "only the right half is left");
        for (v, uv) in f.vertices.iter().zip(f.uv.as_ref().unwrap()) {
            let p = m.vertices[*v as usize];
            let own = if p.x < 0.5 { 1. - p.x } else { p.x };
            assert!((uv[0] - own).abs() < EPS && (uv[1] - p.z).abs() < EPS);
        }
    }
}

#[test]
fn a_polygon_in_the_plane_goes_with_the_part_it_closes() {
    // Two boxes, one each side, touching the plane with a whole side. The
    // far box goes with that side; the near one mirrors to a hollow bar.
    let mut both = box_from(0.);
    append_mesh(&mut both, box_from(-1.)).unwrap();
    let mut e = editor(both, Mode::Polygon);
    mirror(&mut e, |_| {});
    let m = mesh(&e);
    assert_eq!((m.faces.len(), m.vertices.len()), (10, 12));
    assert!(closed(m));
    assert!((volume(m) - 2.).abs() < EPS);
    // A sheet lying in the plane belongs to neither side and stays.
    let mut flat = sheet();
    for v in &mut flat.vertices {
        *v = DVec3::new(0., v.x, v.z);
    }
    let mut e = editor(flat, Mode::Polygon);
    mirror(&mut e, |m| m.copies.merge = false);
    assert_eq!(mesh(&e).faces.len(), 16);
}

#[test]
fn points_a_hair_off_the_plane_still_weld() {
    let mut m = box_from(0.);
    for v in &mut m.vertices {
        if v.x == 0. {
            v.x = if v.y > 0. { 8e-7 } else { -8e-7 };
        }
    }
    let mut e = editor(m, Mode::Polygon);
    mirror(&mut e, |_| {});
    let m = mesh(&e);
    assert_eq!((m.faces.len(), m.vertices.len()), (10, 12));
    assert!(closed(m));
}

#[test]
fn a_curve_across_the_plane_stays_whole() {
    let line = |from: f64, to: f64| {
        let mut m = Mesh {
            vertices: vec![DVec3::new(from, 0., 0.), DVec3::new(to, 0., 0.)],
            ..Default::default()
        };
        m.faces.push(Face {
            vertices: vec![0, 1],
            uv: None,
            material: "M".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        m.attributes.representations = vec![PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Line,
        }];
        m
    };
    let mut m = line(-3., 1.);
    append_mesh(&mut m, line(-2., -1.)).unwrap();
    let mut e = editor(m, Mode::Polygon);
    mirror(&mut e, |m| m.copies.merge = false);
    // The one that crosses and its copy; the one on the far side is gone.
    let m = mesh(&e);
    assert_eq!((m.faces.len(), m.vertices.len()), (2, 4));
    assert!(about(span_x(m), (-3., 3.)));
}

#[test]
fn a_cut_that_leaves_nothing_is_refused() {
    let mut e = editor(box_from(-2.), Mode::Polygon);
    let error = preview(&mut e, |_| {}).unwrap_err();
    assert!(error.contains("Keep Side"), "{error}");
    assert_eq!(mesh(&e), &box_from(-2.));
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(mesh(&e), &box_from(-2.));
}

#[test]
fn the_mesh_stack_step_cuts_like_the_tool_and_reopens() {
    let version = |e: &Editor| {
        let saved = persistence::encode(&e.scene).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        saved["version"].as_u64().unwrap()
    };
    let needed = u64::from(scene_features::version_of("mirror_slice").unwrap());
    for (side, tool_side) in [(0, SymmetrizeSide::Positive), (1, SymmetrizeSide::Negative)] {
        let (mut plain, item) = with_base(box_from(-0.25));
        add(&mut plain, item, "mirror.clone.item", json!({}));
        assert!(
            version(&plain) < needed,
            "an old kind of step saves as before"
        );

        let (mut e, item) = with_base(box_from(-0.25));
        let values = json!({ "slice": true, "side": side });
        add(&mut e, item, "mirror.clone.item", values);
        let got = ok(&e, item);
        let mut tool = editor(box_from(-0.25), Mode::Polygon);
        mirror(&mut tool, |m| m.side = tool_side);
        assert_eq!(got.vertices, mesh(&tool).vertices);
        assert_eq!(got.faces, mesh(&tool).faces);

        assert_eq!(version(&e), needed);
        e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
        assert_eq!(ok(&e, item).vertices, got.vertices);
    }
}
