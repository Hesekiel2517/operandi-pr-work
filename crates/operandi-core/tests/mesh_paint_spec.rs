//! Mesh Paint and Mesh Paint Instance against specifications/missing-tools-g6
//! (G6-MESH-PAINT v1): setup (MP-01/02), placement (MP-09..13), the two
//! copiers (MP-14/15), one undo step per stroke (MP-16), symmetry (MP-17)
//! and the seeded random choices (MP-04).
use glam::DVec3;
use operandi_core::duplicate_items::ParentMode;
use operandi_core::mesh_paint::*;
use operandi_core::*;

/// A unit cube as the background (a new item), then a Plane Item as the
/// target, selected. The plane goes just before the cube in the list.
fn editor() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::InsertUnit {
        tool: Tool::Box,
        destination: UnitDestination::NewMesh,
    })
    .unwrap();
    e.dispatch(Command::InsertShapeUnit(
        UnitShape::Plane,
        UnitDestination::NewMesh,
    ))
    .unwrap();
    e
}

fn stroke(settings: MeshPaintSettings, points: Vec<PaintPoint>) -> Command {
    Command::MeshPaint(Box::new(MeshPaintStroke {
        settings,
        points,
        seed: 7,
        view_up: DVec3::Y,
        brush_world: 0.5,
    }))
}

fn target(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn bounds(points: &[DVec3]) -> (DVec3, DVec3) {
    points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), v| (lo.min(*v), hi.max(*v)),
    )
}

#[test]
fn mp_01_without_a_background_mesh_it_refuses() {
    let mut e = Editor::default();
    e.dispatch(Command::InsertShapeUnit(
        UnitShape::Plane,
        UnitDestination::NewMesh,
    ))
    .unwrap();
    let err = e
        .dispatch(stroke(
            Default::default(),
            vec![PaintPoint::at(DVec3::ZERO, DVec3::Y)],
        ))
        .unwrap_err();
    assert_eq!(err, NO_SOURCE);
}

#[test]
fn mp_14_a_click_adds_the_source_as_geometry_at_the_point_one_undo_step() {
    let mut e = editor();
    let before = target(&e).clone();
    let steps = e.history.undo.len();
    e.dispatch(stroke(
        Default::default(),
        vec![PaintPoint::at(DVec3::new(0.2, 0., 0.1), DVec3::Y)],
    ))
    .unwrap();
    let m = target(&e);
    assert_eq!(m.faces.len(), 1 + 6, "the plane and the cube");
    // MP-13: the source's origin on the point (Locked, 100 %: the source's
    // own size, a 1 m cube about its origin).
    let (lo, hi) = bounds(&m.vertices[4..]);
    assert!(((lo + hi) / 2. - DVec3::new(0.2, 0., 0.1)).length() < 1e-9);
    assert!((hi - lo - DVec3::ONE).length() < 1e-9);
    assert_eq!(e.history.undo.len(), steps + 1, "MP-16");
    assert_eq!(e.history.undo.last().unwrap().label, "Mesh Paint");
    e.dispatch(Command::Undo).unwrap();
    assert!(target(&e) == &before);
    // The background is untouched.
    assert_eq!(e.scene.items[1].mesh.faces.len(), 6);
}

#[test]
fn mp_09_10_surface_align_turns_up_onto_the_normal_and_offset_lifts() {
    let mut e = editor();
    let settings = MeshPaintSettings {
        size: DVec3::new(100., 300., 100.),
        offset: 0.5,
        ..Default::default()
    };
    e.dispatch(stroke(
        settings,
        vec![PaintPoint::at(DVec3::ZERO, DVec3::X)],
    ))
    .unwrap();
    let (lo, hi) = bounds(&target(&e).vertices[4..]);
    // The cube stretched 3× along its +Y, which now points along +X.
    assert!((hi.x - lo.x - 3.).abs() < 1e-9, "{lo} {hi}");
    assert!((hi.y - lo.y - 1.).abs() < 1e-9);
    // Centred 0.5 m along the normal.
    assert!(((lo + hi) / 2. - DVec3::new(0.5, 0., 0.)).length() < 1e-9);
    // Uniform keeps the source's own orientation.
    let mut e = editor();
    let settings = MeshPaintSettings {
        size: DVec3::new(100., 300., 100.),
        rotation_mode: RotationMode::Uniform,
        ..Default::default()
    };
    e.dispatch(stroke(
        settings,
        vec![PaintPoint::at(DVec3::ZERO, DVec3::X)],
    ))
    .unwrap();
    let (lo, hi) = bounds(&target(&e).vertices[4..]);
    assert!((hi.y - lo.y - 3.).abs() < 1e-9);
}

#[test]
fn mp_04_the_same_seed_makes_the_same_random_copies() {
    let settings = MeshPaintSettings {
        rotation_mode: RotationMode::Random,
        rotation: DVec3::splat(90.),
        size_mode: SizeMode::Random,
        size: DVec3::splat(50.),
        ..Default::default()
    };
    let run = |seed: u64| {
        let mut e = editor();
        e.dispatch(Command::MeshPaint(Box::new(MeshPaintStroke {
            settings,
            points: (0..5)
                .map(|i| PaintPoint::at(DVec3::new(f64::from(i), 0., 0.), DVec3::Y))
                .collect(),
            seed,
            view_up: DVec3::Y,
            brush_world: 0.5,
        })))
        .unwrap();
        target(&e).vertices.clone()
    };
    assert_eq!(run(3), run(3));
    assert_ne!(run(3), run(4));
}

#[test]
fn mp_12_falloff_density_drops_points_at_the_brush_edge() {
    let mut e = editor();
    let mut edge = PaintPoint::at(DVec3::ZERO, DVec3::Y);
    edge.falloff = 0.;
    e.dispatch(stroke(Default::default(), vec![edge])).unwrap();
    assert_eq!(target(&e).faces.len(), 1, "density 0: nothing placed");
}

/// #46 point 5: with a tool falloff, the Falloff parameter reads its
/// weight too, so Falloff → Size tapers the copies along it.
#[test]
fn mp_12_the_tool_falloff_feeds_the_falloff_parameter() {
    let settings = MeshPaintSettings {
        parameter1: (PaintParameter::Falloff, PaintEffect::Size),
        parameter2: (PaintParameter::Pressure, PaintEffect::None),
        ..Default::default()
    };
    let points = || {
        [0.1, 0.5, 0.9]
            .map(|x| PaintPoint::at(DVec3::new(x - 0.5, 0., 0.), DVec3::Y))
            .to_vec()
    };
    let sizes = |e: &Editor| -> Vec<f64> {
        let m = target(e);
        (0..3)
            .map(|k| {
                let (lo, hi) = bounds(&m.vertices[4 + 8 * k..4 + 8 * (k + 1)]);
                (hi - lo).x
            })
            .collect()
    };
    // No falloff: every copy keeps the source's size.
    let mut plain = editor();
    plain.dispatch(stroke(settings, points())).unwrap();
    for size in sizes(&plain) {
        assert!((size - 1.).abs() < 1e-9, "{size}");
    }
    // A Linear falloff across the plane: the copies follow its weight.
    let mut e = editor();
    let falloff = LinearFalloff {
        start: DVec3::new(-0.5, 0., 0.),
        end: DVec3::new(0.5, 0., 0.),
        world: true,
        ..Default::default()
    };
    e.spatial_falloff = Some(Falloff::Linear(falloff));
    let weigh = e.primitive_weights().unwrap();
    let weigh = weigh.weigher(glam::DMat4::IDENTITY);
    e.dispatch(stroke(settings, points())).unwrap();
    let got = sizes(&e);
    for (k, pt) in points().iter().enumerate() {
        let want = weigh(pt.position).clamp(0., 1.);
        assert!(
            (got[k] - want).abs() < 1e-9,
            "copy {k}: {} vs {want}",
            got[k]
        );
    }
    assert!(
        (got[0] - got[2]).abs() > 0.5,
        "the falloff tapers the copies: {got:?}"
    );
}

#[test]
fn mp_14_random_and_all_background_layers() {
    let mut e = editor();
    // A second background: a sphere.
    e.dispatch(Command::InsertUnit {
        tool: Tool::Sphere,
        destination: UnitDestination::NewMesh,
    })
    .unwrap();
    let sphere_faces = e.scene.active().unwrap().mesh.faces.len();
    let plane = e.scene.items[1].id;
    e.dispatch(Command::SelectItem(Some(plane))).unwrap();
    let points: Vec<PaintPoint> = (0..20)
        .map(|i| PaintPoint::at(DVec3::new(f64::from(i), 0., 0.), DVec3::Y))
        .collect();
    e.dispatch(stroke(Default::default(), points)).unwrap();
    let faces = target(&e).faces.len() - 1;
    // Random BG: a mix of cubes and spheres.
    assert!(faces > 20 * 6 && faces < 20 * sphere_faces, "{faces}");
    assert_eq!(
        (faces - 20 * 6) % (sphere_faces - 6),
        0,
        "whole cubes and spheres"
    );
    // All BG: both in every copy.
    let mut e2 = e.clone();
    e2.dispatch(Command::Undo).unwrap();
    let settings = MeshPaintSettings {
        source: GeometrySource::AllLayers,
        ..Default::default()
    };
    e2.dispatch(stroke(
        settings,
        vec![PaintPoint::at(DVec3::ZERO, DVec3::Y)],
    ))
    .unwrap();
    assert_eq!(target(&e2).faces.len(), 1 + 6 + sphere_faces);
}

#[test]
fn mp_15_instances_are_new_items_placed_and_parented() {
    for (parent, expect_parent) in [(ParentMode::Off, false), (ParentMode::Root, true)] {
        let mut e = editor();
        let cube = e.scene.items[1].id;
        let settings = MeshPaintSettings {
            instances: true,
            parent,
            ..Default::default()
        };
        e.dispatch(stroke(
            settings,
            vec![PaintPoint::at(DVec3::new(1., 2., 3.), DVec3::Y)],
        ))
        .unwrap();
        assert_eq!(e.history.undo.last().unwrap().label, "Mesh Paint Instance");
        let copies: Vec<&Item> = e
            .scene
            .items
            .iter()
            .filter(|i| i.instance_of == Some(cube))
            .collect();
        assert_eq!(copies.len(), 1);
        let world = e.scene.world_matrix(copies[0].id).unwrap();
        assert!(
            world
                .transform_point3(DVec3::ZERO)
                .abs_diff_eq(DVec3::new(1., 2., 3.), 1e-9)
        );
        assert_eq!(copies[0].parent == Some(cube), expect_parent, "{parent:?}");
        // The target stays selected and unchanged.
        assert_eq!(target(&e).faces.len(), 1);
    }
}

#[test]
fn mp_17_symmetry_mirrors_each_copy() {
    let mut e = editor();
    e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
    e.dispatch(stroke(
        Default::default(),
        vec![PaintPoint::at(DVec3::new(2., 0., 0.), DVec3::Y)],
    ))
    .unwrap();
    let m = target(&e);
    assert_eq!(m.faces.len(), 1 + 12);
    let (lo, hi) = bounds(&m.vertices[4..]);
    assert!(
        (lo.x + 2.5).abs() < 1e-9 && (hi.x - 2.5).abs() < 1e-9,
        "{lo} {hi}"
    );
}

#[test]
fn a_painted_scene_saves_and_reopens() {
    let mut e = editor();
    e.dispatch(stroke(
        Default::default(),
        vec![PaintPoint::at(DVec3::ZERO, DVec3::Y)],
    ))
    .unwrap();
    let path = std::env::temp_dir().join(format!("mesh-paint-{}.opscene", std::process::id()));
    persistence::save(&path, &e.scene).unwrap();
    let back = persistence::load(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert!(*back.active().unwrap().mesh == *target(&e));
}

#[test]
fn surface_hit_finds_the_target_plane() {
    let e = editor();
    let plane = e.scene.active().unwrap().id;
    let (at, n) = e
        .scene
        .surface_hit(plane, DVec3::new(0.1, 5., 0.2), -DVec3::Y)
        .unwrap();
    assert!(at.abs_diff_eq(DVec3::new(0.1, 0., 0.2), 1e-12));
    assert!(n.abs_diff_eq(DVec3::Y, 1e-12));
    assert!(
        e.scene
            .surface_hit(plane, DVec3::new(3., 5., 0.), -DVec3::Y)
            .is_none()
    );
}

/// `editor()` with a sphere beside the cube: the cube, the sphere, and how
/// many polygons the sphere has.
fn cube_and_sphere() -> (Editor, u64, u64, usize) {
    let mut e = editor();
    let cube = e.scene.items[1].id;
    let plane = e.scene.selection.item;
    e.dispatch(Command::InsertUnit {
        tool: Tool::Sphere,
        destination: UnitDestination::NewMesh,
    })
    .unwrap();
    let sphere = e.scene.selection.item.unwrap();
    let faces = target(&e).faces.len();
    e.scene.select_item(plane);
    (e, cube, sphere, faces)
}

fn twenty_points() -> Vec<PaintPoint> {
    (0..20)
        .map(|i| PaintPoint::at(DVec3::new(f64::from(i), 0., 0.), DVec3::Y))
        .collect()
}

#[test]
fn a_specific_mesh_is_the_only_one_copied() {
    let (mut e, _, sphere, sphere_faces) = cube_and_sphere();
    let settings = MeshPaintSettings {
        source: GeometrySource::SpecificMesh,
        source_mesh: Some(sphere),
        ..Default::default()
    };
    let before = e.scene.clone();
    e.dispatch(stroke(settings, twenty_points())).unwrap();
    assert_eq!(target(&e).faces.len(), 1 + 20 * sphere_faces);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.items == before.items, "one step to undo");
}

#[test]
fn a_specific_mesh_is_what_instances_and_instancers_copy() {
    let (e, cube, sphere, _) = cube_and_sphere();
    let settings = MeshPaintSettings {
        source: GeometrySource::SpecificMesh,
        source_mesh: Some(sphere),
        ..Default::default()
    };
    let mut instances = e.clone();
    let on = MeshPaintSettings {
        instances: true,
        ..settings
    };
    instances.dispatch(stroke(on, twenty_points())).unwrap();
    let of = |id| {
        let items = instances.scene.items.iter();
        items.filter(|i| i.instance_of == Some(id)).count()
    };
    assert_eq!((of(cube), of(sphere)), (0, 20));
    let mut instancer = e;
    let on = MeshPaintSettings {
        replicas: true,
        ..settings
    };
    instancer.dispatch(stroke(on, twenty_points())).unwrap();
    let mut made = instancer
        .scene
        .items
        .iter()
        .filter_map(|i| i.replicator.as_deref());
    assert_eq!(made.next().unwrap().prototype, sphere);
    assert!(made.next().is_none());
}

#[test]
fn a_specific_mesh_that_is_not_there_is_refused_and_changes_nothing() {
    let (mut e, _, sphere, _) = cube_and_sphere();
    let mut settings = MeshPaintSettings {
        source: GeometrySource::SpecificMesh,
        ..Default::default()
    };
    let before = e.scene.clone();
    let err = e.dispatch(stroke(settings, twenty_points())).unwrap_err();
    assert_eq!(err, NO_PICKED_SOURCE);
    assert!(e.scene.items == before.items);
    settings.source_mesh = Some(sphere);
    e.scene.items.retain(|i| i.id != sphere);
    let err = e.dispatch(stroke(settings, twenty_points())).unwrap_err();
    assert_eq!(err, NO_PICKED_SOURCE);
}

/// #53: a group's meshes are picked at random per copy, hidden ones too,
/// and never the mesh being painted on. The cube isn't in the group.
#[test]
fn a_group_gives_a_random_mesh_of_its_own_per_copy() {
    let (mut e, cube, sphere, sphere_faces) = cube_and_sphere();
    e.scene.select_item(Some(cube));
    e.dispatch(Command::InsertUnit {
        tool: Tool::Cylinder,
        destination: UnitDestination::NewMesh,
    })
    .unwrap();
    let cylinder = e.scene.selection.item.unwrap();
    let cylinder_faces = target(&e).faces.len();
    let plane = e.scene.items.iter().find(|i| i.mesh.faces.len() == 1);
    let plane = plane.unwrap().id;
    for id in [sphere, cylinder] {
        e.scene.item_mut(id).unwrap().visible = false;
    }
    let group = 1_000;
    e.scene.groups.push(item_groups::ItemGroup {
        id: group,
        name: "Rocks".into(),
        members: vec![plane, sphere, cylinder],
    });
    e.scene.select_item(Some(plane));
    let settings = MeshPaintSettings {
        source: GeometrySource::Group,
        source_group: Some(group),
        ..Default::default()
    };
    e.dispatch(stroke(settings, twenty_points())).unwrap();
    let added = target(&e).faces.len() - 1;
    let spheres = (1..20).find(|n| n * sphere_faces + (20 - n) * cylinder_faces == added);
    assert!(spheres.is_some(), "a mix of both, nothing else: {added}");

    e.scene.groups[0].members = vec![plane];
    let err = e.dispatch(stroke(settings, twenty_points())).unwrap_err();
    assert_eq!(err, NO_GROUP_SOURCE);
}

fn specific(id: u64) -> MeshPaintSettings {
    MeshPaintSettings {
        source: GeometrySource::SpecificMesh,
        source_mesh: Some(id),
        ..Default::default()
    }
}

fn one_point() -> Vec<PaintPoint> {
    vec![PaintPoint::at(DVec3::new(1., 2., 3.), DVec3::Y)]
}

/// MPS-11: what the pick offers in each variant.
#[test]
fn mps_11_each_variant_offers_its_own_items() {
    let (mut e, cube, sphere, _) = cube_and_sphere();
    let plane = e.scene.selection.item.unwrap();
    e.scene.item_mut(sphere).unwrap().visible = false;
    e.scene.add_default_camera_and_light().unwrap();
    let of = |e: &Editor, wanted: fn(&Item) -> bool| {
        let found = e.scene.items.iter().find(|i| wanted(i));
        found.unwrap().id
    };
    let camera = of(&e, |i| i.camera.is_some());
    let light = of(&e, |i| i.light.is_some());
    e.synchronize_identities().unwrap();
    e.scene.select_item(Some(plane));
    let on = MeshPaintSettings {
        instances: true,
        ..specific(cube)
    };
    e.dispatch(stroke(on, one_point())).unwrap();
    let instance = e.scene.items.iter().find(|i| i.instance_of == Some(cube));
    let instance = instance.unwrap().id;
    let offered = |instances, replicas| -> std::collections::BTreeSet<u64> {
        let s = MeshPaintSettings {
            instances,
            replicas,
            ..Default::default()
        };
        let choices = e.scene.mesh_paint_choices(&s);
        choices.into_iter().map(|(id, _)| id).collect()
    };
    assert_eq!(offered(false, false), [plane, cube, sphere].into());
    assert_eq!(
        offered(true, false),
        [plane, cube, sphere, instance, camera, light].into()
    );
    assert_eq!(offered(false, true), [plane, cube, sphere, instance].into());
}

/// MPS-21: a hidden mesh gives visible copies, a hidden instance, and a
/// shown Instancer.
#[test]
fn mps_21_a_hidden_mesh_can_be_painted_with() {
    let (mut e, _, sphere, sphere_faces) = cube_and_sphere();
    e.scene.item_mut(sphere).unwrap().visible = false;
    let mut geometry = e.clone();
    geometry
        .dispatch(stroke(specific(sphere), one_point()))
        .unwrap();
    assert_eq!(target(&geometry).faces.len(), 1 + sphere_faces);
    let mut instances = e.clone();
    let on = MeshPaintSettings {
        instances: true,
        ..specific(sphere)
    };
    instances.dispatch(stroke(on, one_point())).unwrap();
    let made = (instances.scene.items.iter()).find(|i| i.instance_of == Some(sphere));
    assert!(!made.unwrap().visible);
    let on = MeshPaintSettings {
        replicas: true,
        ..specific(sphere)
    };
    e.dispatch(stroke(on, one_point())).unwrap();
    let made = e.scene.items.iter().find(|i| i.replicator.is_some());
    assert!(made.unwrap().visible);
}

/// MPS-22: the picked mesh selected as well gets a copy of its own, at the
/// same place; instances don't touch it.
#[test]
fn mps_22_a_picked_mesh_that_is_selected_is_painted_too() {
    let (mut e, cube, _, _) = cube_and_sphere();
    e.scene.selection.also.push(cube);
    e.scene.item_mut(cube).unwrap().transform.translation = DVec3::X * 4.;
    let mut instances = e.clone();
    e.dispatch(stroke(specific(cube), one_point())).unwrap();
    assert_eq!(target(&e).faces.len(), 1 + 6);
    let painted = e.scene.item(cube).unwrap();
    assert_eq!(painted.mesh.faces.len(), 6 + 6);
    let (lo, hi) = bounds(&painted.mesh.vertices[8..]);
    let middle = (lo + hi) / 2. + DVec3::X * 4.;
    assert!(middle.abs_diff_eq(DVec3::new(1., 2., 3.), 1e-9), "{middle}");
    let on = MeshPaintSettings {
        instances: true,
        ..specific(cube)
    };
    instances.dispatch(stroke(on, one_point())).unwrap();
    assert_eq!(instances.scene.item(cube).unwrap().mesh.faces.len(), 6);
}

/// MPS-23: the painted mesh can be its own source, with what was painted on
/// it so far.
#[test]
fn mps_23_the_painted_mesh_can_copy_itself() {
    let (mut e, _, _, _) = cube_and_sphere();
    let plane = e.scene.selection.item.unwrap();
    for faces in [2, 4] {
        e.dispatch(stroke(specific(plane), one_point())).unwrap();
        assert_eq!(target(&e).faces.len(), faces);
    }
    for (instances, replicas) in [(true, false), (false, true)] {
        let mut e = e.clone();
        let on = MeshPaintSettings {
            instances,
            replicas,
            ..specific(plane)
        };
        e.dispatch(stroke(on, one_point())).unwrap();
        let of_plane = |i: &&Item| {
            i.instance_of == Some(plane)
                || (i.replicator.as_ref()).is_some_and(|r| r.prototype == plane)
        };
        assert_eq!(e.scene.items.iter().filter(of_plane).count(), 1);
    }
}

/// MPS-24: an empty mesh gives nothing, an empty instance or an Instancer.
#[test]
fn mps_24_an_empty_mesh_is_no_error() {
    let (mut e, _, _, _) = cube_and_sphere();
    let plane = e.scene.selection.item;
    e.scene.new_mesh().unwrap();
    e.synchronize_identities().unwrap();
    let empty = e.scene.selection.item.unwrap();
    e.scene.select_item(plane);
    let (items, steps) = (e.scene.items.len(), e.history.undo.len());
    e.dispatch(stroke(specific(empty), one_point())).unwrap();
    assert_eq!(target(&e).faces.len(), 1);
    assert_eq!(e.history.undo.len(), steps, "no step to undo");
    for (instances, replicas) in [(true, false), (false, true)] {
        let mut e = e.clone();
        let on = MeshPaintSettings {
            instances,
            replicas,
            ..specific(empty)
        };
        e.dispatch(stroke(on, one_point())).unwrap();
        assert!(e.scene.items.len() > items);
    }
}

/// MPS-25: an instance gives an instance of the original, a camera a second
/// camera; an Instancer copies the instance itself.
#[test]
fn mps_25_instances_and_cameras_as_the_source() {
    let (mut e, cube, _, _) = cube_and_sphere();
    let plane = e.scene.selection.item;
    e.scene.add_default_camera_and_light().unwrap();
    e.synchronize_identities().unwrap();
    e.scene.select_item(plane);
    let instances = |id| MeshPaintSettings {
        instances: true,
        ..specific(id)
    };
    e.dispatch(stroke(instances(cube), one_point())).unwrap();
    let of_cube = |e: &Editor| -> Vec<u64> {
        let items = e.scene.items.iter();
        items
            .filter(|i| i.instance_of == Some(cube))
            .map(|i| i.id)
            .collect()
    };
    let first = of_cube(&e)[0];
    e.dispatch(stroke(instances(first), one_point())).unwrap();
    assert_eq!(of_cube(&e).len(), 2);

    let on = MeshPaintSettings {
        replicas: true,
        ..specific(first)
    };
    e.dispatch(stroke(on, one_point())).unwrap();
    let made = e.scene.items.iter().find_map(|i| i.replicator.as_deref());
    assert_eq!(made.unwrap().prototype, first);

    let cameras = |e: &Editor| -> Vec<u64> {
        let items = e.scene.items.iter();
        items.filter(|i| i.camera.is_some()).map(|i| i.id).collect()
    };
    let camera = cameras(&e)[0];
    e.dispatch(stroke(instances(camera), one_point())).unwrap();
    let both = cameras(&e);
    assert_eq!(both.len(), 2);
    let new = both.into_iter().find(|id| *id != camera).unwrap();
    assert_eq!(e.scene.item(new).unwrap().instance_of, None);
    let world = e.scene.world_matrix(new).unwrap();
    assert!(
        world
            .transform_point3(DVec3::ZERO)
            .abs_diff_eq(DVec3::new(1., 2., 3.), 1e-9)
    );
}

fn from(source: GeometrySource) -> MeshPaintSettings {
    MeshPaintSettings {
        source,
        ..Default::default()
    }
}

fn instances_of(e: &Editor, id: u64) -> Vec<&Item> {
    let items = e.scene.items.iter();
    items.filter(|i| i.instance_of == Some(id)).collect()
}

/// MPS-40: All BG gives an instance of every background mesh per point, all
/// on the same spot; a hidden one is left out.
#[test]
fn mps_40_all_background_meshes_as_instances() {
    let (mut e, cube, sphere, _) = cube_and_sphere();
    e.scene.item_mut(sphere).unwrap().transform.translation = DVec3::X * 0.3;
    let on = MeshPaintSettings {
        instances: true,
        ..from(GeometrySource::AllLayers)
    };
    let mut hidden = e.clone();
    e.dispatch(stroke(on, twenty_points())).unwrap();
    for id in [cube, sphere] {
        let made = instances_of(&e, id);
        assert_eq!(made.len(), 20);
        for x in 0..20 {
            let at = DVec3::new(f64::from(x), 0., 0.);
            let stands = |i: &&Item| {
                let world = e.scene.world_matrix(i.id).unwrap();
                world.transform_point3(DVec3::ZERO).abs_diff_eq(at, 1e-9)
            };
            assert!(made.iter().any(stands), "{at}");
        }
    }
    hidden.scene.item_mut(cube).unwrap().visible = false;
    hidden.dispatch(stroke(on, twenty_points())).unwrap();
    assert_eq!(instances_of(&hidden, cube).len(), 0);
    assert_eq!(instances_of(&hidden, sphere).len(), 20);
}

/// MPS-43: Active with only the painted mesh selected copies it itself.
#[test]
fn mps_43_active_copies_the_painted_mesh() {
    let (mut e, _, _, _) = cube_and_sphere();
    let plane = e.scene.selection.item.unwrap();
    let on = |instances, replicas| MeshPaintSettings {
        instances,
        replicas,
        ..from(GeometrySource::Active)
    };
    let mut instances = e.clone();
    instances
        .dispatch(stroke(on(true, false), one_point()))
        .unwrap();
    assert_eq!(instances_of(&instances, plane).len(), 1);
    let mut instancer = e.clone();
    instancer
        .dispatch(stroke(on(false, true), one_point()))
        .unwrap();
    let mut made = (instancer.scene.items.iter()).filter_map(|i| i.replicator.as_deref());
    assert_eq!(made.next().unwrap().prototype, plane);
    e.dispatch(stroke(on(false, false), one_point())).unwrap();
    assert_eq!(target(&e).faces.len(), 2);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(target(&e).faces.len(), 1);
}

/// MPS-44, MPS-45: with two selected each gets a copy of itself, on the
/// clicked spot though the second isn't at the origin; instances are one of
/// each. Nothing selected paints nothing.
#[test]
fn mps_44_active_with_two_selected() {
    let (mut e, cube, _, _) = cube_and_sphere();
    let plane = e.scene.selection.item.unwrap();
    e.scene.selection.also.push(cube);
    e.scene.item_mut(cube).unwrap().transform.translation = DVec3::X * 4.;
    let on = MeshPaintSettings {
        instances: true,
        ..from(GeometrySource::Active)
    };
    let mut instances = e.clone();
    instances.dispatch(stroke(on, one_point())).unwrap();
    assert_eq!(instances_of(&instances, plane).len(), 1);
    assert_eq!(instances_of(&instances, cube).len(), 1);

    e.dispatch(stroke(from(GeometrySource::Active), one_point()))
        .unwrap();
    assert_eq!(target(&e).faces.len(), 2);
    let painted = e.scene.item(cube).unwrap();
    assert_eq!(painted.mesh.faces.len(), 6 + 6);
    let (lo, hi) = bounds(&painted.mesh.vertices[8..]);
    let middle = (lo + hi) / 2. + DVec3::X * 4.;
    assert!(middle.abs_diff_eq(DVec3::new(1., 2., 3.), 1e-9), "{middle}");

    // What a press asks first.
    e.scene.select_item(None);
    let none = e.scene.mesh_paint_sources(&from(GeometrySource::Active));
    assert_eq!(none.unwrap_err(), NO_TARGET);
}

/// MPS-47, MPS-48: an Instancer of every background mesh shows one of them
/// per point, a mix of all, sized like the first; painting more leaves the
/// earlier points as they were.
#[test]
fn mps_47_an_instancer_of_all_background_meshes_mixes_them() {
    let (mut e, cube, sphere, _) = cube_and_sphere();
    let on = MeshPaintSettings {
        replicas: true,
        size_mode: SizeMode::Adaptive,
        // Full size would be exactly 1, which a cloud leaves out.
        size: DVec3::splat(50.),
        ..from(GeometrySource::AllLayers)
    };
    e.dispatch(stroke(on, twenty_points())).unwrap();
    let cloud = |e: &Editor| {
        let made = e.scene.items.iter().find_map(|i| i.replicator.as_deref());
        let rep = made.unwrap();
        let sources: std::collections::BTreeSet<u64> = rep.members.iter().copied().collect();
        assert_eq!(sources, [cube, sphere].into());
        e.scene.item(rep.point_source).unwrap().mesh.clone()
    };
    let shown = |mesh: &Mesh| -> Vec<f64> {
        let map = &mesh.attributes.typed_maps[replicator::MEMBER_MAP];
        map.points.values().map(|v| v[0]).collect()
    };
    let first = shown(&cloud(&e));
    let mesh = cloud(&e);
    let sizes = &mesh.attributes.typed_maps[replicator::SCALE_MAP].points;
    assert_eq!(sizes.len(), 20);
    assert!(sizes.values().all(|s| s == &sizes[&0]), "{sizes:?}");
    assert_eq!(first.len(), 20, "one per point");
    assert!(first.contains(&0.) && first.contains(&1.), "{first:?}");
    e.dispatch(stroke(on, twenty_points())).unwrap();
    let both = shown(&cloud(&e));
    assert_eq!(both.len(), 40);
    assert_eq!(both[..20], first);
}
