//! SVG import as curves (svg_read.rs, issue #267).
use super::svg_read::{METRES_PER_PX, import as read};
use super::*;
use crate::{CurveKind, PolygonRepresentation};
use glam::DMat3;

fn svg(body: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\" viewBox=\"0 0 100 100\">{body}</svg>"
    )
}

fn scene_of(text: &str) -> (Scene, Vec<String>) {
    let mut notes = Vec::new();
    let scene = read(text.as_bytes(), "drawing", DMat3::IDENTITY, &mut notes).unwrap();
    (scene, notes)
}

fn mesh_of(scene: &Scene) -> &Mesh {
    &scene.items[0].mesh
}

/// Element `f`'s points, in pixels of the 100 px page (y up).
fn px(mesh: &Mesh, f: usize) -> Vec<DVec2> {
    mesh.faces[f]
        .vertices
        .iter()
        .map(|&v| mesh.vertices[v as usize].truncate() / METRES_PER_PX)
        .collect()
}

fn kind(mesh: &Mesh, f: usize) -> (bool, CurveKind) {
    match mesh.attributes.representations[f] {
        PolygonRepresentation::Polyline { closed, curve } => (closed, curve),
        other => panic!("element {f} is {other:?}, not a curve"),
    }
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn a_rectangle_is_one_closed_straight_curve_at_real_size_in_the_front_plane() {
    let (scene, notes) = scene_of(&svg("<rect x=\"10\" y=\"20\" width=\"30\" height=\"40\"/>"));
    assert_eq!(scene.items.len(), 1);
    assert_eq!(scene.items[0].name, "drawing");
    assert_eq!(scene.selected_items(), vec![scene.items[0].id]);
    let mesh = mesh_of(&scene);
    assert_eq!(mesh.faces.len(), 1);
    assert_eq!(kind(mesh, 0), (true, CurveKind::Line));
    // SVG y grows downward; the page's bottom-left corner is the origin.
    let expected = [(10., 80.), (40., 80.), (40., 40.), (10., 40.)];
    let got = px(mesh, 0);
    assert_eq!(got.len(), 4, "no repeated closing point: {got:?}");
    for (p, (x, y)) in got.iter().zip(expected) {
        assert!(near(*p, DVec2::new(x, y)), "{got:?}");
    }
    assert!(mesh.vertices.iter().all(|p| p.z == 0.));
    // 30 px is 30/96 inch.
    let width = mesh.vertices[1].x - mesh.vertices[0].x;
    assert!((width - 30. * 0.0254 / 96.).abs() < 1e-9);
    assert!(notes.iter().any(|n| n == "Read 1 curve(s)"));
}

#[test]
fn a_circle_is_a_closed_bezier_that_stays_on_the_circle() {
    let (scene, _) = scene_of(&svg("<circle cx=\"50\" cy=\"50\" r=\"25\"/>"));
    let mesh = mesh_of(&scene);
    assert_eq!(kind(mesh, 0), (true, CurveKind::Bezier));
    let points: Vec<DVec3> = px(mesh, 0).iter().map(|p| p.extend(0.)).collect();
    assert_eq!(points.len() % 3, 0, "closed Bezier layout");
    let drawn = crate::curves::sample(&points, CurveKind::Bezier, true, 16);
    assert!(drawn.len() >= 4 * 16);
    for p in drawn {
        let r = p.truncate().distance(DVec2::new(50., 50.));
        assert!((r - 25.).abs() < 0.05, "off the circle: {r}");
    }
}

#[test]
fn an_open_path_keeps_its_curve_and_quadratics_become_cubics() {
    let (scene, _) = scene_of(&svg("<path d=\"M 0 100 Q 50 0 100 100 L 100 50\"/>"));
    let mesh = mesh_of(&scene);
    assert_eq!(kind(mesh, 0), (false, CurveKind::Bezier));
    let got = px(mesh, 0);
    // a0, out, in, a1, out, in, a2
    assert_eq!(got.len(), 7);
    assert!(near(got[0], DVec2::new(0., 0.)));
    assert!(near(got[3], DVec2::new(100., 0.)));
    assert!(near(got[6], DVec2::new(100., 50.)));
    // The quadratic's top (t = 0.5) is halfway to its control point.
    let points: Vec<DVec3> = got.iter().map(|p| p.extend(0.)).collect();
    let mid = crate::curves::point_at(&points, CurveKind::Bezier, false, 0.5).unwrap();
    assert!(near(mid.truncate(), DVec2::new(50., 50.)), "{mid}");
    // The straight span's handles sit on the line.
    assert!(near(got[4], DVec2::new(100., 0. + 50. / 3.)));
}

#[test]
fn each_subpath_is_its_own_element_and_a_path_back_to_its_start_closes_there() {
    let (scene, _) = scene_of(&svg(
        "<path d=\"M 0 0 L 10 0 L 10 10 Z M 20 0 C 30 0 30 10 20 10 C 10 10 10 0 20 0 Z\"/>",
    ));
    let mesh = mesh_of(&scene);
    assert_eq!(mesh.faces.len(), 2);
    assert_eq!(kind(mesh, 0), (true, CurveKind::Line));
    assert_eq!(px(mesh, 0).len(), 3);
    // The second ends on its start: two anchors, no third on top of the first.
    assert_eq!(kind(mesh, 1), (true, CurveKind::Bezier));
    assert_eq!(px(mesh, 1).len(), 6);
}

#[test]
fn transforms_view_boxes_and_units_are_applied() {
    // A 10 mm page whose viewBox units are millimetres, a group moved
    // 2 mm right, and a line from (1, 1) to (3, 1) in it.
    let text = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10mm\" height=\"10mm\" viewBox=\"0 0 10 10\">\
        <g transform=\"translate(2 0)\"><line x1=\"1\" y1=\"1\" x2=\"3\" y2=\"1\" stroke=\"black\"/></g></svg>";
    let (scene, _) = scene_of(text);
    let mesh = mesh_of(&scene);
    assert_eq!(kind(mesh, 0), (false, CurveKind::Line));
    let mm = |p: DVec3| p.truncate() * 1000.;
    assert!(
        near(mm(mesh.vertices[0]), DVec2::new(3., 9.)),
        "{}",
        mesh.vertices[0]
    );
    assert!(
        near(mm(mesh.vertices[1]), DVec2::new(5., 9.)),
        "{}",
        mesh.vertices[1]
    );
}

#[test]
fn the_up_axis_turn_is_applied() {
    let turn = io_options().file_to_scene();
    let mut notes = Vec::new();
    let text = svg("<line x1=\"0\" y1=\"0\" x2=\"0\" y2=\"100\" stroke=\"black\"/>");
    let scene = read(text.as_bytes(), "up", turn, &mut notes).unwrap();
    let mesh = mesh_of(&scene);
    let top = turn * DVec3::new(0., 100. * METRES_PER_PX, 0.);
    assert!((mesh.vertices[0] - top).length() < 1e-9);
}

#[test]
fn element_ids_become_parts() {
    let (scene, _) = scene_of(&svg(
        "<rect id=\"door\" width=\"10\" height=\"10\"/><rect x=\"20\" width=\"10\" height=\"10\"/>",
    ));
    let mesh = mesh_of(&scene);
    assert_eq!(mesh.faces[0].part.as_deref(), Some("door"));
    assert_eq!(mesh.faces[1].part, None);
}

#[test]
fn hidden_shapes_are_left_out_and_text_and_images_are_reported() {
    let (scene, notes) = scene_of(&svg("<rect width=\"10\" height=\"10\"/>\
         <rect x=\"20\" width=\"10\" height=\"10\" visibility=\"hidden\"/>\
         <text x=\"0\" y=\"50\">Hello</text>"));
    assert_eq!(mesh_of(&scene).faces.len(), 1);
    assert!(
        notes.iter().any(|n| n == "1 text element(s) left out"),
        "{notes:?}"
    );
}

#[test]
fn a_file_with_nothing_to_draw_or_not_svg_is_refused() {
    let mut notes = Vec::new();
    let only_text = svg("<text x=\"0\" y=\"50\">Hello</text>");
    let err = read(only_text.as_bytes(), "t", DMat3::IDENTITY, &mut notes).unwrap_err();
    assert!(err.contains("no paths or shapes"), "{err}");
    for junk in [&b""[..], b"not svg", b"<svg", &[0xff, 0xfe, 0, 1]] {
        assert!(read(junk, "j", DMat3::IDENTITY, &mut notes).is_err());
    }
}

#[test]
fn a_path_too_long_for_one_element_is_cut_into_pieces_that_meet() {
    // 3,000 cubic spans: 9,001 points, more than one element can hold.
    let mut d = String::from("M 0 0");
    for i in 0..3000 {
        let x = f64::from(i) * 0.03;
        d.push_str(&format!(" C {} 1 {} 1 {} 0", x + 0.01, x + 0.02, x + 0.03));
    }
    let (scene, notes) = scene_of(&svg(&format!("<path d=\"{d}\"/>")));
    let mesh = mesh_of(&scene);
    assert!(mesh.faces.len() >= 3);
    for f in 0..mesh.faces.len() {
        assert_eq!(kind(mesh, f), (false, CurveKind::Bezier));
        assert_eq!(
            mesh.faces[f].vertices.len() % 3,
            1,
            "starts and ends on anchors"
        );
    }
    for pair in 0..mesh.faces.len() - 1 {
        let end = *px(mesh, pair).last().unwrap();
        let start = px(mesh, pair + 1)[0];
        assert!(near(end, start));
    }
    let total: usize = mesh.faces.iter().map(|f| f.vertices.len()).sum();
    assert_eq!(total, 9001 + mesh.faces.len() - 1);
    assert!(notes.iter().any(|n| n.contains("split")), "{notes:?}");
}

#[test]
fn import_reads_svg_and_svgz_files_by_extension() {
    let dir = std::env::temp_dir().join(format!("operandi-svg-read-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = svg("<rect width=\"10\" height=\"10\"/>");
    let plain = dir.join("Logo.SVG");
    std::fs::write(&plain, &text).unwrap();
    let packed = dir.join("logo.svgz");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut gz, text.as_bytes()).unwrap();
    std::fs::write(&packed, gz.finish().unwrap()).unwrap();
    assert!(is_importable(&plain) && is_importable(&packed));
    for (path, name) in [(&plain, "Logo"), (&packed, "logo")] {
        let imported = import(path).unwrap();
        assert_eq!(imported.scene.items[0].name, name);
        assert_eq!(imported.scene.items[0].mesh.faces.len(), 1);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_exported_svg_comes_back_as_curves() {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items[0].mesh = crate::primitive::cube_geometry(DVec3::ZERO, DVec3::ONE)
        .unwrap()
        .into();
    let dir = std::env::temp_dir().join(format!("operandi-svg-trip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cube.svg");
    export(&path, &scene, ExportFormat::Svg).unwrap();
    let back = import(&path).unwrap();
    let mesh = &back.scene.items[0].mesh;
    assert_eq!(mesh.faces.len(), 6, "one outline per drawn polygon");
    assert!((0..6).all(|f| kind(mesh, f) == (true, CurveKind::Line)));
    std::fs::remove_dir_all(&dir).ok();
}
