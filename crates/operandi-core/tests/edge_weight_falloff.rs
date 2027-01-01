//! Edge Weight follows the falloff (FET-14, FET-50, FET-51): on edges, on
//! points and on a weight map, over old values and with Additive.
use glam::DVec3;
use operandi_core::*;

/// Points per row of the strip, at X 0 to 5.
const ROW: u32 = 6;

/// A strip of five unit quads along X.
fn strip(mode: Mode) -> Editor {
    let mut m = Mesh::default();
    for y in 0..2 {
        for x in 0..ROW {
            m.vertices.push(DVec3::new(f64::from(x), f64::from(y), 0.));
        }
    }
    for a in 0..ROW - 1 {
        m.faces.push(Face {
            vertices: vec![a, a + 1, a + 1 + ROW, a + ROW],
            uv: None,
            material: Default::default(),
            part: None,
            material_label: None,
            smooth: false,
        });
    }
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = m.into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(mode)).unwrap();
    e.scene.selection.edges = if mode == Mode::Edge {
        (0..ROW - 1).map(|x| (x, x + 1)).collect::<Vec<_>>().into()
    } else {
        Default::default()
    };
    e.scene.selection.vertices = if mode == Mode::Vertex {
        (0..ROW).collect::<Vec<_>>().into()
    } else {
        Default::default()
    };
    e
}

/// Weight 1 up to X `full`, falling to 0 at X `none`.
fn along(e: &mut Editor, full: f64, none: f64) {
    let falloff = LinearFalloff {
        start: DVec3::X * full,
        end: DVec3::X * none,
        ..Default::default()
    };
    e.dispatch(Command::SpatialFalloff(Some(falloff.into())))
        .unwrap();
}

fn weigh(e: &mut Editor, value: f64, additive: bool) {
    e.dispatch(Command::Activate(Tool::EdgeCrease)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.shift = value;
    p.edge_weight_additive = additive;
    e.dispatch(Command::Preview(p)).unwrap();
}

/// The weights of the bottom row's edges, `None` where there is none.
fn edges(e: &Editor) -> Vec<Option<f64>> {
    let creases = &e.scene.active().unwrap().mesh.attributes.creases;
    let of = |x| creases.iter().find(|c| (c.a, c.b) == (x, x + 1));
    (0..ROW - 1).map(|x| of(x).map(|c| c.weight)).collect()
}

fn points(e: &Editor) -> Vec<Option<f64>> {
    let weights = &e.scene.active().unwrap().mesh.attributes.vertex_weights;
    (0..ROW).map(|v| weights.get(&v).copied()).collect()
}

fn close(got: &[Option<f64>], want: &[Option<f64>]) {
    assert_eq!(got.len(), want.len());
    let same = |(g, w): (&Option<f64>, &Option<f64>)| match (g, w) {
        (Some(g), Some(w)) => (g - w).abs() < 1e-9,
        (g, w) => g.is_none() && w.is_none(),
    };
    assert!(got.iter().zip(want).all(same), "{got:?} {want:?}");
}

/// FET-14: the average of an edge's two ends, and nothing at zero.
#[test]
fn edges_get_their_share_and_none_at_zero() {
    let mut e = strip(Mode::Edge);
    along(&mut e, 0.5, 4.5);
    weigh(&mut e, 0.8, false);
    let share = |x: f64| ((4.5 - x) / 4.).clamp(0., 1.);
    let want: Vec<_> = (0..5)
        .map(|x| Some(0.8 * (share(f64::from(x)) + share(f64::from(x) + 1.)) / 2.))
        .collect();
    close(&edges(&e), &want);

    let mut e = strip(Mode::Edge);
    along(&mut e, 1., 3.);
    weigh(&mut e, 0.8, false);
    close(&edges(&e), &[Some(0.8), Some(0.6), Some(0.2), None, None]);
}

/// FET-14: over old values the new one blends in (the measured case).
#[test]
fn a_falloff_blends_over_old_values() {
    let old = 0.5;
    let mut e = strip(Mode::Edge);
    weigh(&mut e, old, false);
    e.dispatch(Command::Drop).unwrap();
    along(&mut e, 1., 3.);
    weigh(&mut e, 1., false);
    let want = [1., 0.875, 0.625, 0.5, 0.5].map(Some);
    close(&edges(&e), &want);

    let mut e = strip(Mode::Vertex);
    weigh(&mut e, old, false);
    e.dispatch(Command::Drop).unwrap();
    along(&mut e, 1., 3.);
    weigh(&mut e, 1., false);
    close(&points(&e), &[1., 1., 0.75, 0.5, 0.5, 0.5].map(Some));
    e.dispatch(Command::Undo).unwrap();
    close(&points(&e), &[Some(old); 6]);
}

/// FET-50, FET-51: Additive adds each one's share, edges like points.
#[test]
fn additive_adds_each_share() {
    for (value, half) in [(0.4, 0.7), (-0.4, 0.3)] {
        let mut e = strip(Mode::Vertex);
        weigh(&mut e, 0.5, false);
        e.dispatch(Command::Drop).unwrap();
        along(&mut e, 1., 3.);
        weigh(&mut e, value, true);
        let whole = 0.5 + value;
        close(&points(&e), &[whole, whole, half, 0.5, 0.5, 0.5].map(Some));
    }
    let mut e = strip(Mode::Vertex);
    along(&mut e, 1., 3.);
    weigh(&mut e, 0.4, true);
    close(
        &points(&e),
        &[Some(0.4), Some(0.4), Some(0.2), None, None, None],
    );
    let mut e = strip(Mode::Edge);
    weigh(&mut e, 0.5, false);
    e.dispatch(Command::Drop).unwrap();
    along(&mut e, 1., 3.);
    weigh(&mut e, 0.4, true);
    close(&edges(&e), &[0.9, 0.8, 0.6, 0.5, 0.5].map(Some));
}

/// A selected weight map takes the same shares, and points the falloff
/// doesn't reach get no value.
#[test]
fn a_weight_map_takes_the_same_shares() {
    let mut e = strip(Mode::Vertex);
    let mesh = &mut e.scene.active_mut().unwrap().mesh;
    mesh.attributes
        .point_weights
        .insert("Soft".into(), [(0, 0.5), (5, 0.5)].into());
    e.dispatch(Command::SelectWeightMap(Some("Soft".into())))
        .unwrap();
    along(&mut e, 1., 3.);
    weigh(&mut e, 1., false);
    let mesh = &e.scene.active().unwrap().mesh;
    let map = &mesh.attributes.point_weights["Soft"];
    let got: Vec<_> = (0..ROW).map(|v| map.get(&v).copied()).collect();
    close(
        &got,
        &[Some(1.), Some(1.), Some(0.5), None, None, Some(0.5)],
    );
    assert!(mesh.attributes.vertex_weights.is_empty());
}
