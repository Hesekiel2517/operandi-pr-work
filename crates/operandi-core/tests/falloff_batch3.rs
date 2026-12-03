//! Falloff batch 3 (falloff spec 2026-11-15): Cylinder (FO-42) and Use
//! World Transforms (FO-35). Original test data.
use glam::DVec3;
use operandi_core::*;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// A unit cube moved to x = 10, all its points selected (Vertex mode).
fn moved_cube() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap().into();
    e.scene.active_mut().unwrap().transform.translation = DVec3::new(10., 0., 0.);
    e.scene.selection.mode = Mode::Vertex;
    let n = e.scene.active().unwrap().mesh.vertices.len() as u32;
    e.scene.selection.vertices = (0..n).collect();
    let id = e.scene.active().unwrap().id;
    e.history.undo.clear();
    (e, id)
}

/// FO-42: measured defaults; the Axis component is ignored, the other two
/// fall off like Radial.
#[test]
fn cylinder_ignores_its_axis() {
    let c = CylinderFalloff::default();
    assert_eq!(
        (c.center, c.size, c.axis, c.shape, c.world),
        (DVec3::ZERO, DVec3::ONE, 1, FalloffShape::Linear, false)
    );
    assert!(close(c.weight(DVec3::new(0., 50., 0.)), 1.));
    assert!(close(c.weight(DVec3::new(0.5, -7., 0.)), 0.5));
    assert!(close(c.weight(DVec3::new(0.3, 0., 0.4)), 0.5));
    assert_eq!(c.weight(DVec3::new(1., 0., 0.)), 0.);
    let along_x = CylinderFalloff { axis: 0, ..c };
    assert!(close(along_x.weight(DVec3::new(9., 0.5, 0.)), 0.5));
    assert!(CylinderFalloff { axis: 3, ..c }.validate().is_err());
}

/// FO-35 with BF-02: off (factory), a moved mesh is still measured where
/// it sits (FAL-O-F2-08); its rotation and scale aren't applied. On,
/// positions are world positions.
#[test]
fn use_world_transforms_picks_the_space() {
    let (mut e, id) = moved_cube();
    let linear = |world, x: f64| LinearFalloff {
        start: DVec3::new(x - 0.5, 0., 0.),
        end: DVec3::new(x + 0.5, 0., 0.),
        world,
        ..Default::default()
    };
    let points = e.scene.active().unwrap().mesh.vertices.clone();
    for world in [false, true] {
        let at_origin = ActiveFalloff::new(linear(world, 0.).into())
            .weights(&e.scene, id)
            .unwrap();
        assert!(at_origin.iter().all(|&w| w == 0.), "{at_origin:?}");
        let at_item = ActiveFalloff::new(linear(world, 10.).into())
            .weights(&e.scene, id)
            .unwrap();
        for (w, p) in at_item.iter().zip(&points) {
            assert!(close(*w, 0.5 - p.x), "{w} at {p}");
        }
    }
    // Off, a turn of the item isn't measured: the weights stay as they
    // were along the mesh's own X.
    e.scene.active_mut().unwrap().transform.rotation =
        DVec3::new(0., 0., std::f64::consts::FRAC_PI_2);
    let turned = ActiveFalloff::new(linear(false, 10.).into())
        .weights(&e.scene, id)
        .unwrap();
    for (w, p) in turned.iter().zip(&points) {
        assert!(close(*w, 0.5 - p.x), "{w} at {p}");
    }
    e.scene.active_mut().unwrap().transform.rotation = DVec3::ZERO;
    // Auto Size fits where the mesh sits.
    let r = RadialFalloff::default().auto_size(&e.scene).unwrap();
    assert!(close(r.center.x, 10.), "{:?}", r.center);
    let r = RadialFalloff {
        world: true,
        ..Default::default()
    }
    .auto_size(&e.scene)
    .unwrap();
    assert!(close(r.center.x, 10.), "{:?}", r.center);
}

/// A Move under a Cylinder falloff moves each point by its weight, and
/// Cancel restores.
#[test]
fn cylinder_drives_a_move() {
    let (mut e, _) = moved_cube();
    let before = e.scene.active().unwrap().mesh.vertices.clone();
    let c = CylinderFalloff {
        size: DVec3::splat(2.),
        ..Default::default()
    };
    e.dispatch(Command::SpatialFalloff(Some(c.into()))).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let p = e.session.live.as_ref().unwrap().params.clone();
    e.dispatch(Command::Preview(Parameters {
        delta: DVec3::Y,
        ..p
    }))
    .unwrap();
    let after = e.scene.active().unwrap().mesh.vertices.clone();
    // Use World Transforms off: measured where the cube sits (BF-02), at
    // x = 10, well outside the cylinder round the Y axis.
    for (a, b) in after.iter().zip(&before) {
        assert!(
            close(a.y - b.y, c.weight(*b + DVec3::new(10., 0., 0.))),
            "{b}"
        );
    }
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices, before);
    // Centred on the cube, the cylinder moves it by each point's weight.
    let c = CylinderFalloff {
        center: DVec3::new(10., 0., 0.),
        ..c
    };
    e.dispatch(Command::SpatialFalloff(Some(c.into()))).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let p = e.session.live.as_ref().unwrap().params.clone();
    e.dispatch(Command::Preview(Parameters {
        delta: DVec3::Y,
        ..p
    }))
    .unwrap();
    let after = e.scene.active().unwrap().mesh.vertices.clone();
    for (a, b) in after.iter().zip(&before) {
        let w = c.weight(*b + DVec3::new(10., 0., 0.));
        assert!(w > 0.);
        assert!(close(a.y - b.y, w), "{b}");
    }
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices, before);
}
