//! Smoothing groups (missing-tools-2026-12-30 SMOOTHING-GROUPS.md).
use glam::DVec3;
use operandi_core::command_line::run_line;
use operandi_core::shading::{SmoothingGroups, SmoothingSettings, mesh_corner_normals};
use operandi_core::*;

/// Five quads in a row along X, one mesh, labelled `labels`.
fn strip(labels: [Option<&str>; 5]) -> Mesh {
    let mut m = Mesh {
        vertices: (0..6)
            .flat_map(|x| [DVec3::new(x as f64, 0., 0.), DVec3::new(x as f64, 0., 1.)])
            .collect(),
        ..Default::default()
    };
    for x in 0..5u32 {
        let i = x * 2;
        m.faces.push(quad(vec![i, i + 1, i + 3, i + 2]));
    }
    if labels.iter().any(Option::is_some) {
        m.attributes.smoothing_labels = labels.map(|l| l.map(str::to_owned)).to_vec();
    }
    m
}
fn quad(vertices: Vec<u32>) -> Face {
    let mut f = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().faces[0].clone();
    f.vertices = vertices;
    f
}
fn editor(meshes: &[Mesh], mode: Mode) -> (Editor, Vec<u64>) {
    let mut e = Editor::default();
    let mut ids = Vec::new();
    for m in meshes {
        e.dispatch(Command::NewMesh).unwrap();
        e.scene.active_mut().unwrap().mesh = m.clone().into();
        ids.push(e.scene.selection.item.unwrap());
    }
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.scene.select_item(Some(ids[0]));
    for &id in &ids[1..] {
        e.dispatch(Command::AddItemSelection(id)).unwrap();
    }
    e.dispatch(Command::Mode(mode)).unwrap();
    (e, ids)
}
fn run(e: &mut Editor, line: &str) -> Result<()> {
    run_line(e, line).expect("a command").map(|_| ())
}
fn labels(e: &Editor, id: u64) -> Vec<Option<String>> {
    e.scene
        .item(id)
        .unwrap()
        .mesh
        .attributes
        .smoothing_labels
        .clone()
}
fn texts(e: &Editor, id: u64) -> Vec<String> {
    labels(e, id)
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect()
}
fn picked(e: &Editor) -> Vec<u32> {
    let mut f = e.scene.selection.faces.to_vec();
    f.sort_unstable();
    f
}
const MIXED: [Option<&str>; 5] = [Some("A"), Some("A"), Some("B"), Some("AB"), None];

/// SMG-01, 02, 03, 10.
#[test]
fn a_label_is_a_sorted_set_and_empty_removes_it() {
    let (mut e, ids) = editor(&[strip([None; 5])], Mode::Item);
    for (typed, stored) in [
        ("BA", "AB"),
        ("hello", "ehlo"),
        ("AAAA", "A"),
        ("aA", "Aa"),
        ("\"b a\"", "ab"),
        ("7", "7"),
        ("-", "-"),
    ] {
        run(&mut e, &format!("poly.setSmooth {typed}")).unwrap();
        assert_eq!(texts(&e, ids[0]), [stored; 5], "{typed}");
    }
    let steps = e.history.undo.len();
    run(&mut e, "poly.setSmooth name:-").unwrap();
    assert_eq!(e.history.undo.len(), steps, "no change, no step");
    run(&mut e, "poly.setSmooth name:\"\"").unwrap();
    assert!(
        labels(&e, ids[0]).is_empty(),
        "nothing stored, not empty labels"
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(texts(&e, ids[0]), ["-"; 5]);
}

/// SMG-11 and SMG-12: which polygons change.
#[test]
fn the_right_polygons_change() {
    let two = [strip([None; 5]), strip([None; 5]), strip([None; 5])];
    // Polygons mode, one selected on the first mesh only.
    let (mut e, ids) = editor(&two[..2], Mode::Polygon);
    let first = e.scene.selection.item.unwrap();
    e.scene.selection.faces = vec![3].into();
    run(&mut e, "poly.setSmooth A").unwrap();
    assert_eq!(texts(&e, first), ["", "", "", "A", ""]);
    let other = *ids.iter().find(|&&i| i != first).unwrap();
    assert!(labels(&e, other).is_empty());
    // None selected: all polygons of all selected meshes, one undo step.
    e.scene.selection.faces.clear();
    let steps = e.history.undo.len();
    run(&mut e, "poly.setSmooth B").unwrap();
    assert_eq!(texts(&e, first), ["B"; 5]);
    assert_eq!(texts(&e, other), ["B"; 5]);
    assert_eq!(e.history.undo.len(), steps + 1);
    // Items mode ignores the polygons picked before.
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    run(&mut e, "poly.setSmooth C").unwrap();
    assert_eq!(texts(&e, first), ["C"; 5]);
    // A point selected: nothing changes, and it says why.
    let (mut e, ids) = editor(&two[..1], Mode::Vertex);
    e.scene.selection.vertices = vec![0].into();
    let why = run(&mut e, "poly.setSmooth A").unwrap_err();
    assert_eq!(why, smoothing_groups::NEEDS_POLYGONS);
    assert!(labels(&e, ids[0]).is_empty());
    e.scene.selection.vertices.clear();
    run(&mut e, "poly.setSmooth A").unwrap();
    assert_eq!(texts(&e, ids[0]), ["A"; 5]);
}

/// SMG-21: letters come and go one at a time.
#[test]
fn single_letters_join_and_leave() {
    use smoothing_groups::LetterState::*;
    let (mut e, ids) = editor(&[strip(MIXED)], Mode::Polygon);
    let state = |e: &Editor, c| e.scene.smoothing_letters().of(c);
    assert_eq!((state(&e, 'A'), state(&e, 'C')), (Mixed, Off));
    run(&mut e, "poly.smgp smgp:A mode:add").unwrap();
    assert_eq!(texts(&e, ids[0]), ["A", "A", "AB", "AB", "A"]);
    assert_eq!(state(&e, 'A'), On);
    run(&mut e, "poly.smgp smgp:A mode:remove").unwrap();
    assert_eq!(
        labels(&e, ids[0]),
        [None, None, Some("B".into()), Some("B".into()), None]
    );
    // Toggle, the letter button: on where some lack it, off where all have it.
    run(&mut e, "poly.smgp B set:true").unwrap();
    assert_eq!(texts(&e, ids[0]), ["B"; 5]);
    run(&mut e, "poly.smgp smgp:B mode:toggle").unwrap();
    assert!(labels(&e, ids[0]).is_empty());
    e.dispatch(Command::Undo).unwrap();
    // Mode set with an empty text changes nothing, unlike poly.setSmooth.
    let before = labels(&e, ids[0]);
    run(&mut e, "poly.smgp smgp:\"\" mode:set").unwrap();
    assert_eq!(labels(&e, ids[0]), before);
    run(&mut e, "poly.smgp smgp:B mode:remove").unwrap();
    assert!(labels(&e, ids[0]).is_empty());
}

/// SMG-30..33.
#[test]
fn selecting_by_group() {
    let (mut e, _) = editor(&[strip(MIXED)], Mode::Item);
    for (line, faces) in [
        ("select.smgp mode:set smgp:A", vec![0, 1, 3]),
        ("select.smgp mode:set smgp:B", vec![2, 3]),
        ("select.smgp mode:set smgp:AB", vec![0, 1, 2, 3]),
        ("select.smgp mode:set smgp:A exact:true", vec![0, 1]),
        ("select.smgp mode:set smgp:BA exact:true", vec![3]),
        ("select.smgp mode:set smgp:\"\"", vec![4]),
        ("select.smgp mode:add smgp:B", vec![2, 3, 4]),
        ("select.smgp mode:remove smgp:A", vec![2, 4]),
        ("select.smgp mode:set smgp:z", vec![]),
    ] {
        run(&mut e, line).unwrap();
        assert_eq!(picked(&e), faces, "{line}");
        assert_eq!(e.scene.selection.mode, Mode::Polygon);
    }
    // Every selected mesh.
    let (mut e, ids) = editor(&[strip(MIXED), strip(MIXED)], Mode::Item);
    run(&mut e, "select.smgp mode:set smgp:B").unwrap();
    let first = e.scene.selection.item.unwrap();
    let other = *ids.iter().find(|&&i| i != first).unwrap();
    assert_eq!(picked(&e), [2, 3]);
    assert_eq!(e.scene.selection.others[&other].faces.to_vec(), [2, 3]);
}

/// SMG-34.
#[test]
fn expanding_by_group() {
    let from = |labels, start: Vec<u32>| {
        let (mut e, _) = editor(&[strip(labels)], Mode::Polygon);
        e.scene.selection.faces = start.into();
        run(&mut e, "select.smgp mode:expand").unwrap();
        picked(&e)
    };
    let chain = [Some("A"), Some("AB"), Some("B"), None, Some("B")];
    assert_eq!(
        from(chain, vec![0]),
        [0, 1, 2],
        "over AB to B, not past the gap"
    );
    assert_eq!(from(chain, vec![3]), [3], "no label adds nothing");
    assert_eq!(from(chain, vec![]), Vec::<u32>::new());
    // Two quads that touch at one point are neighbors; two separate points
    // at one place aren't.
    let corner = |shared: bool| {
        let p = |x: f64, z: f64| DVec3::new(x, 0., z);
        let mut m = Mesh {
            vertices: vec![
                p(0., 0.),
                p(0., 1.),
                p(1., 1.),
                p(1., 0.),
                p(1., 2.),
                p(2., 2.),
                p(2., 1.),
                p(1., 1.),
            ],
            faces: vec![
                quad(vec![0, 1, 2, 3]),
                quad(vec![if shared { 2 } else { 7 }, 4, 5, 6]),
            ]
            .into(),
            ..Default::default()
        };
        m.attributes.smoothing_labels = vec![Some("A".into()); 2];
        smoothing_groups::expand_by_group(&m, &[0])
    };
    assert_eq!(corner(true), [0, 1]);
    assert_eq!(corner(false), [0]);
}

/// SMG-50/51: the whole measured table, two quads bent by `bend` degrees.
#[test]
fn shading_follows_the_measured_table() {
    let smooth = |a: Option<&str>, b: Option<&str>, bend: f64, groups, crease_by_angle| {
        let r = bend.to_radians();
        let mut m = Mesh {
            vertices: vec![
                DVec3::new(-1., 0., 0.),
                DVec3::new(0., 0., 0.),
                DVec3::new(0., 0., 1.),
                DVec3::new(-1., 0., 1.),
                DVec3::new(r.cos(), r.sin(), 0.),
                DVec3::new(r.cos(), r.sin(), 1.),
            ],
            faces: vec![quad(vec![0, 1, 2, 3]), quad(vec![1, 4, 5, 2])].into(),
            ..Default::default()
        };
        if a.is_some() || b.is_some() {
            m.attributes.smoothing_labels = vec![a.map(str::to_owned), b.map(str::to_owned)];
        }
        let s = SmoothingSettings {
            groups,
            crease_by_angle,
            ..Default::default()
        };
        let n = mesh_corner_normals(&m, &s);
        n[0][1].distance(n[1][0]) < 1e-9
    };
    use SmoothingGroups::*;
    let (a, b, ab, none) = (Some("A"), Some("B"), Some("AB"), None);
    // groups, angle switch, then smooth? for A/B 30, A/A 60, A/B 60, none 60.
    for (groups, angle, want) in [
        (Off, true, [true, false, false, false]),
        (Off, false, [true, true, true, true]),
        (Crease, true, [false, false, false, false]),
        (Crease, false, [false, true, false, true]),
        (Force, true, [false, true, false, false]),
        (Force, false, [false, true, false, true]),
    ] {
        let s = |x, y, bend| smooth(x, y, bend, groups, angle);
        for (x, y) in [(a, b), (a, none), (none, a)] {
            assert_eq!(s(x, y, 30.), want[0], "{groups:?} {angle} {x:?}/{y:?} 30");
            assert_eq!(s(x, y, 60.), want[2], "{groups:?} {angle} {x:?}/{y:?} 60");
        }
        for (x, y) in [(a, a), (ab, b)] {
            assert_eq!(s(x, y, 60.), want[1], "{groups:?} {angle} {x:?}/{y:?} 60");
        }
        assert_eq!(s(none, none, 60.), want[3], "{groups:?} {angle} none 60");
        assert!(s(none, none, 30.) && s(a, a, 30.));
    }
}
