//! Bridge follows the falloff (FET-10): rings crowd towards the outline with
//! the lower weight, live while Bridge is open, in Bridge's one undo step.
use glam::DVec3;
use operandi_core::*;

const AWAY: f64 = 4.;

/// Two unit squares at X 0 and X 4, facing each other, both selected.
fn editor() -> Editor {
    let mut mesh = Mesh::default();
    for (x, order) in [(0., [0, 1, 2, 3]), (AWAY, [3, 2, 1, 0])] {
        let first = mesh.vertices.len() as u32;
        for (y, z) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
            mesh.vertices.push(DVec3::new(x, y, z));
        }
        mesh.faces.push(Face {
            vertices: order.iter().map(|k| first + k).collect(),
            uv: None,
            material: Default::default(),
            part: None,
            material_label: None,
            smooth: false,
        });
    }
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0, 1].into();
    e.history.undo.clear();
    e
}

/// A Linear falloff along X with weight `a` at X 0 and `b` at X 4.
fn along(a: f64, b: f64) -> Falloff {
    let per_metre = (b - a) / AWAY;
    LinearFalloff {
        start: DVec3::X * ((1. - a) / per_metre),
        end: DVec3::X * (-a / per_metre),
        ..Default::default()
    }
    .into()
}

fn mesh(e: &Editor) -> Mesh {
    (*e.scene.active().unwrap().mesh).clone()
}

/// The X of each ring between the outlines.
fn rings(e: &Editor) -> Vec<f64> {
    let mut at: Vec<f64> = mesh(e).vertices.iter().map(|v| v.x).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    at.retain(|x| *x > 1e-6 && *x < AWAY - 1e-6);
    at
}

fn bridge(e: &mut Editor, segments: u32, mode: BridgeMode) {
    e.dispatch(Command::ArmBridge).unwrap();
    let p = BridgeParameters {
        segments,
        mode,
        ..Default::default()
    };
    e.dispatch(Command::ConfigureBridge(p)).unwrap();
    e.dispatch(Command::Apply).unwrap();
}

fn close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?} {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-3, "{got:?} {want:?}");
    }
}

/// The measured places (FET-10), in every Mode.
#[test]
fn the_rings_sit_where_the_reference_puts_them() {
    let cases: [((f64, f64), u32, &[f64]); 4] = [
        ((1., 0.5), 4, &[1.6, 2.667, 3.429]),
        ((0.75, 0.25), 2, &[3.]),
        ((0.75, 0.25), 3, &[2.4, 3.429]),
        ((0.75, 0.25), 4, &[2., 3., 3.6]),
    ];
    for mode in [BridgeMode::Linear, BridgeMode::Curve, BridgeMode::Smooth] {
        for ((a, b), segments, want) in cases {
            let mut e = editor();
            e.dispatch(Command::SpatialFalloff(Some(along(a, b))))
                .unwrap();
            bridge(&mut e, segments, mode);
            close(&rings(&e), want);
            assert_eq!(mesh(&e).faces.len(), segments as usize * 4);
        }
    }
}

/// A side that weighs 0 leaves the plain one-row bridge, with no polygon
/// without area and no stray points (ours).
#[test]
fn a_side_of_weight_zero_leaves_one_row() {
    for (a, b) in [(1., 0.), (0., 1.)] {
        let mut e = editor();
        e.dispatch(Command::SpatialFalloff(Some(along(a, b))))
            .unwrap();
        bridge(&mut e, 4, BridgeMode::Curve);
        let m = mesh(&e);
        assert_eq!((m.vertices.len(), m.faces.len()), (8, 4), "{a} {b}");
        assert!(m.faces.iter().all(|f| f.vertices.len() == 4));
    }
}

/// Picking, changing and clearing a falloff reshapes the open bridge. One
/// Undo takes back the bridge and the falloff, and Redo brings both back.
#[test]
fn a_falloff_reshapes_the_open_bridge_in_one_undo_step() {
    let mut e = editor();
    let plain = mesh(&e);
    bridge(&mut e, 4, BridgeMode::Curve);
    close(&rings(&e), &[1., 2., 3.]);
    e.dispatch(Command::SpatialFalloff(Some(along(1., 0.5))))
        .unwrap();
    close(&rings(&e), &[1.6, 2.667, 3.429]);
    e.dispatch(Command::SpatialFalloff(Some(along(0.75, 0.25))))
        .unwrap();
    let shaped = mesh(&e);
    close(&rings(&e), &[2., 3., 3.6]);
    assert_eq!(e.history.undo.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(mesh(&e) == plain);
    assert_eq!(e.spatial_falloff, None);
    e.dispatch(Command::Redo).unwrap();
    assert!(mesh(&e) == shaped);
    assert_eq!(e.spatial_falloff, Some(along(0.75, 0.25)));
}

/// Cancel takes the bridge back and leaves the falloff picked before it.
#[test]
fn cancel_takes_the_bridge_back() {
    let mut e = editor();
    let plain = mesh(&e);
    e.dispatch(Command::SpatialFalloff(Some(along(1., 0.5))))
        .unwrap();
    bridge(&mut e, 4, BridgeMode::Curve);
    e.dispatch(Command::Cancel).unwrap();
    assert!(mesh(&e) == plain);
    assert_eq!(e.spatial_falloff, Some(along(1., 0.5)));
}

/// A wall of two columns by two rows on each side of a gap, X 0 to 4, with
/// the gap's border edges picked.
fn edge_editor() -> Editor {
    let mut e = editor();
    let mut m = Mesh::default();
    for (x, out) in [(0., -1.), (AWAY, 1.)] {
        let first = m.vertices.len() as u32;
        for y in 0..3 {
            m.vertices.push(DVec3::new(x + out, f64::from(y), 0.));
            m.vertices.push(DVec3::new(x, f64::from(y), 0.));
        }
        for y in 0..2 {
            let a = first + y * 2;
            let mut vertices = vec![a, a + 1, a + 3, a + 2];
            if out > 0. {
                vertices.reverse();
            }
            m.faces.push(Face {
                vertices,
                uv: None,
                material: Default::default(),
                part: None,
                material_label: None,
                smooth: false,
            });
        }
    }
    e.scene.active_mut().unwrap().mesh = m.into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.faces = Default::default();
    e.scene.selection.edges = vec![(1, 3), (3, 5), (7, 9), (9, 11)].into();
    e
}

/// FET-42: border edge runs follow the same rule; a zero end leaves one row.
#[test]
fn edge_runs_follow_it_too() {
    for ((a, b), want, faces) in [
        ((0.75, 0.25), vec![2., 3., 3.6], 8),
        ((1., 0.), vec![], 2),
        ((0., 1.), vec![], 2),
    ] {
        let mut e = edge_editor();
        let before = mesh(&e).faces.len();
        e.dispatch(Command::SpatialFalloff(Some(along(a, b))))
            .unwrap();
        bridge(&mut e, 4, BridgeMode::Linear);
        close(&rings(&e), &want);
        assert_eq!(mesh(&e).faces.len() - before, faces, "{a} {b}");
    }
}

/// The new points of a bridge made with `p` under `falloff`, in order.
fn new_points(e: &Editor, falloff: Option<Falloff>, p: BridgeParameters) -> Vec<DVec3> {
    let mut e = e.clone();
    let old = mesh(&e).vertices.len();
    e.dispatch(Command::SpatialFalloff(falloff)).unwrap();
    e.dispatch(Command::ArmBridge).unwrap();
    e.dispatch(Command::ConfigureBridge(p)).unwrap();
    e.dispatch(Command::Apply).unwrap();
    mesh(&e).vertices[old..].to_vec()
}

/// FET-40, 41, 44: a slanted falloff and Twist. Every new point slides along
/// its own line, by the weights of the two points that line joins.
#[test]
fn each_line_uses_its_own_two_weights_after_twisting() {
    let slanted: Falloff = LinearFalloff {
        start: DVec3::new(-1., -1., -1.),
        end: DVec3::new(6., 3., 2.),
        ..Default::default()
    }
    .into();
    let e = editor();
    let mut weighed = e.clone();
    weighed
        .dispatch(Command::SpatialFalloff(Some(slanted)))
        .unwrap();
    let id = weighed.scene.active().unwrap().id;
    let weights = weighed
        .active_falloff()
        .unwrap()
        .weights(&weighed.scene, id)
        .unwrap();
    let old = mesh(&e).vertices;
    for twist in [0, 1, -1] {
        let p = BridgeParameters {
            segments: 4,
            twist,
            mode: BridgeMode::Linear,
            ..Default::default()
        };
        let (plain, moved) = (new_points(&e, None, p), new_points(&e, Some(slanted), p));
        assert_eq!((plain.len(), moved.len()), (12, 12));
        for column in 0..4 {
            // The line's ends, from its plain first and last ring.
            let step = plain[column + 4] - plain[column];
            let (a, b) = (plain[column] - step, plain[column + 8] + step);
            let at = |p: DVec3| {
                let v = old.iter().position(|q| q.distance(p) < 1e-9).unwrap();
                weights[v]
            };
            for ring in 0..3 {
                let t = (ring + 1) as f64 / 4.;
                let (x, y) = (t * at(a), (1. - t) * at(b));
                let want = a.lerp(b, x / (x + y));
                let got = moved[column + 4 * ring];
                assert!(got.distance(want) < 1e-9, "{twist} {got} {want}");
            }
        }
    }
}

/// FET-43, 45, 46: a square to an eight-sided outline to a square, with no
/// weight at one of them. No polygon without area, none twice, no stray
/// points, and the old points stay.
#[test]
fn a_zero_outline_in_an_uneven_chain_leaves_clean_polygons() {
    let mut m = Mesh::default();
    for (x, sides) in [(0., 4), (4., 8), (8., 4)] {
        let first = m.vertices.len() as u32;
        for k in 0..sides {
            let turn = f64::from(k) / f64::from(sides) * std::f64::consts::TAU;
            m.vertices.push(DVec3::new(x, turn.cos(), turn.sin()));
        }
        m.faces.push(Face {
            vertices: (first..first + sides).collect(),
            uv: None,
            material: Default::default(),
            part: None,
            material_label: None,
            smooth: false,
        });
    }
    let mut e = editor();
    e.scene.active_mut().unwrap().mesh = m.clone().into();
    e.synchronize_identities().unwrap();
    e.scene.selection.faces = vec![0, 1, 2].into();
    // Nothing up to the first outline, then up to the middle one.
    for zero_until in [0., 4.] {
        let falloff = LinearFalloff {
            start: DVec3::X * 12.,
            end: DVec3::X * zero_until,
            ..Default::default()
        };
        for mode in [BridgeMode::Linear, BridgeMode::Curve, BridgeMode::Smooth] {
            let mut e = e.clone();
            e.dispatch(Command::SpatialFalloff(Some(falloff.into())))
                .unwrap();
            bridge(&mut e, 4, mode);
            let made = mesh(&e);
            assert_eq!(made.vertices[..m.vertices.len()], m.vertices[..]);
            assert!(made.used_points().iter().all(|used| *used), "stray point");
            let mut seen = std::collections::BTreeSet::new();
            for f in &made.faces {
                let mut corners = f.vertices.clone();
                corners.sort_unstable();
                corners.dedup();
                assert_eq!(corners.len(), f.vertices.len());
                assert!(corners.len() >= 3);
                assert!(seen.insert(corners), "the same polygon twice");
            }
        }
    }
}
