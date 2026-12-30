//! The Deformers tab's commands (DEFORMERS.md, DFT-01..14).
use crate::mesh_stack_tools::{cube, ok, with_base};
use glam::DVec3;
use operandi_core::meshop_effector::effector_of;
use operandi_core::*;

fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("a command")
        .map(|_| ())
}

/// The steps of mesh `item`: type and name.
fn steps(e: &Editor, item: u64) -> Vec<(String, Option<String>)> {
    let stack = e.scene.item(item).unwrap().mesh_stack.as_ref();
    stack.map_or_else(Vec::new, |s| {
        s.ops
            .iter()
            .map(|o| (o.kind.type_id().to_owned(), o.name.clone()))
            .collect()
    })
}

fn last_effector(e: &Editor, item: u64) -> Option<u64> {
    let stack = e.scene.item(item)?.mesh_stack.as_ref()?;
    effector_of(&stack.ops.last()?.kind)
}

fn lift(e: &mut Editor, item: u64, by: DVec3) {
    e.scene.item_mut(item).unwrap().transform.translation += by;
}

/// DFT-01/04: each button's step goes on top; its effector is selected and
/// the step picked; one undo step takes it all back.
#[test]
fn every_deformer_goes_on_top_with_its_effector_selected() {
    let (mut e, id) = with_base(cube());
    let mut kinds = Vec::new();
    for (line, kind) in [
        ("weightMap.addDeformer", "deform.transform.item"),
        ("item.addDeformer rotation", "deform.rotate.item"),
        ("item.addDeformer deform.bend", "deform.bend.item"),
        ("item.addDeformer type:deform.vortex", "deform.twist.item"),
        ("item.addDeformer deform.magnet", "deform.magnet.item"),
    ] {
        e.scene.select_item(Some(id));
        // A picked row lower down doesn't pull the new one to it.
        e.meshop_row = Some(operandi_core::mesh_stack_editor::OpRow { item: id, op: None });
        run(&mut e, line).unwrap();
        kinds.push((kind.to_owned(), None));
        assert_eq!(steps(&e, id), kinds, "{line}");
        let effector = last_effector(&e, id).unwrap();
        assert_eq!(e.scene.selection.item, Some(effector), "{line}");
        assert_eq!(e.meshop_row.unwrap().item, id);
    }
    // With the effector still selected, the next one goes on its mesh.
    run(&mut e, "item.addDeformer deform.bend").unwrap();
    assert_eq!(steps(&e, id).len(), 6);
    let items = e.scene.items.len();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(steps(&e, id), kinds);
    assert_eq!(e.scene.items.len(), items - 1, "its effector goes too");
}

/// DFT-03: two meshes share one effector, and both follow it.
#[test]
fn two_meshes_follow_one_effector() {
    let (mut e, a) = with_base(cube());
    e.scene.new_mesh().unwrap();
    let b = e.scene.selection.item.unwrap();
    e.scene.item_mut(b).unwrap().mesh = cube().into();
    e.scene.selection.also = vec![a].into();
    run(&mut e, "weightMap.addDeformer").unwrap();
    let effector = last_effector(&e, a).unwrap();
    assert_eq!(last_effector(&e, b), Some(effector));
    lift(&mut e, effector, DVec3::Y);
    for id in [a, b] {
        let moved = ok(&e, id);
        for (p, q) in moved.vertices.iter().zip(&cube().vertices) {
            assert!((*p - *q - DVec3::Y).length() < 1e-9);
        }
    }
}

/// DFT-02: a selected weight map limits it, selected polygons don't.
#[test]
fn a_selected_weight_map_limits_it() {
    let mut mesh = cube();
    mesh.attributes
        .point_weights
        .insert("W1".into(), [(0, 1.)].into());
    let (mut e, id) = with_base(mesh.clone());
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.dispatch(Command::Select {
        item: id,
        hit: Component::Polygon(0),
        replace: true,
        remove: false,
    })
    .unwrap();
    for (map, moved) in [(None, mesh.vertices.len()), (Some("W1"), 1)] {
        e.dispatch(Command::SelectWeightMap(map.map(str::to_owned)))
            .unwrap();
        e.scene.select_item(Some(id));
        run(&mut e, "weightMap.addDeformer").unwrap();
        let effector = last_effector(&e, id).unwrap();
        lift(&mut e, effector, DVec3::Y);
        let out = ok(&e, id);
        let count = out
            .vertices
            .iter()
            .zip(&mesh.vertices)
            .filter(|(p, q)| p.distance(**q) > 0.5)
            .count();
        assert_eq!(count, moved, "{map:?}");
        lift(&mut e, effector, -DVec3::Y);
    }
}

/// The Morph button: one step named after the picked map; none picked, or
/// not on this mesh, says so.
#[test]
fn morph_takes_the_picked_map() {
    let mut mesh = cube();
    mesh.attributes
        .relative_morphs
        .insert("Smile".into(), [(0, DVec3::Y)].into());
    let (mut e, id) = with_base(mesh);
    let line = "item.addDeformer morphDeform";
    assert!(run(&mut e, line).unwrap_err().contains("morph map"));
    e.picked_morphs = vec!["Frown".into()];
    assert!(run(&mut e, line).unwrap_err().contains("Frown"));
    e.picked_morphs = vec!["Smile".into()];
    run(&mut e, line).unwrap();
    assert_eq!(
        steps(&e, id),
        [("deform.morphInfluence.item".into(), Some("Smile".into()))]
    );
    assert_eq!(e.scene.selection.item, Some(id), "it has no effector");
}

/// DFT-14: the lattice is exactly the mesh's box, under the mesh, with
/// parts + 1 control points an axis; it changes nothing until it's moved.
#[test]
fn a_lattice_fits_the_mesh() {
    let mut mesh = cube();
    let size = DVec3::new(2., 1., 0.5);
    let middle = DVec3::new(0.3, 0.4, 0.);
    let ends = |f: fn(DVec3, DVec3) -> DVec3| mesh.vertices.iter().copied().reduce(f).unwrap();
    let (low, high) = (ends(DVec3::min), ends(DVec3::max));
    let points: Vec<DVec3> = mesh
        .vertices
        .iter()
        .map(|p| (*p - (low + high) / 2.) / (high - low) * size + middle)
        .collect();
    mesh.vertices = points.clone().into();
    let (mut e, id) = with_base(mesh);
    lift(&mut e, id, DVec3::X * 5.);
    run(&mut e, "deform.lattice.create").unwrap();
    let effector = last_effector(&e, id).unwrap();
    let item = e.scene.item(effector).unwrap();
    assert_eq!(item.parent, Some(id));
    assert!((item.transform.translation - middle).length() < 1e-9);
    assert!((item.transform.scale - size).length() < 1e-9);
    let under = |e: &Editor| {
        let under = |i: &&Item| i.parent == Some(effector);
        e.scene.items.iter().filter(under).count()
    };
    assert_eq!(under(&e), 45);
    let still = |e: &Editor| {
        let out = ok(e, id);
        out.vertices
            .iter()
            .zip(&points)
            .all(|(p, q)| p.distance(*q) < 1e-9)
    };
    assert!(still(&e));
    // Moving the mesh carries its lattice along.
    lift(&mut e, id, DVec3::Y * 3.);
    assert!(still(&e));
    lift(&mut e, effector, DVec3::Y);
    assert!(!still(&e));
}

/// DFT-14: without Auto Fitting it is the unit box at the mesh's origin,
/// and "none" leaves it without a parent, in the same place.
#[test]
fn a_lattice_can_skip_the_fit_and_the_parent() {
    let (mut e, id) = with_base(cube());
    lift(&mut e, id, DVec3::X * 5.);
    run(
        &mut e,
        "deform.lattice.create 1 1 1 autoFit:false parent:none",
    )
    .unwrap();
    let effector = last_effector(&e, id).unwrap();
    let item = e.scene.item(effector).unwrap();
    assert_eq!(item.parent, None);
    assert!((item.transform.translation - DVec3::X * 5.).length() < 1e-9);
    assert_eq!(item.transform.scale, DVec3::ONE);
    // A flat mesh gets one too.
    let (mut e, id) = with_base(crate::mesh_stack_tools::quad());
    run(&mut e, "deform.lattice.create").unwrap();
    assert!(last_effector(&e, id).is_some());
}

/// DFT-07 and the refusals: each says why and changes nothing.
#[test]
fn refusals_say_why() {
    let (mut e, id) = with_base(cube());
    for (line, why) in [
        ("item.addDeformer deform.lattice", "deform.lattice.create"),
        ("item.addDeformer deform.spline", "isn't a deformer"),
        ("deform.lattice.create 0 4 2", "1 to 15"),
        ("deform.lattice.create parent:9999", ""),
        ("deform.lattice.create mesh:Other", "Select the mesh"),
    ] {
        let e2 = run(&mut e, line).unwrap_err();
        assert!(e2.contains(why), "{line}: {e2}");
        assert!(steps(&e, id).is_empty(), "{line}");
        assert_eq!(e.scene.selection.item, Some(id), "{line}");
    }
    e.scene.select_item(None);
    for line in [
        "weightMap.addDeformer",
        "item.addDeformer deform.bend",
        "deform.lattice.create",
    ] {
        assert_eq!(run(&mut e, line).unwrap_err(), "Select a mesh to deform");
    }
}
