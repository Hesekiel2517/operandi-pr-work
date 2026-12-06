//! Polygon Loop (L) from any number of selected polygons: strips, crosses,
//! L and T shapes, separate strips, solid blocks and lone polygons
//! (selection_polygon_loop.rs).
//!
//! Acceptance criteria:
//! 1. A strip of selected quads gives its whole loop, in any pick order.
//! 2. One polygon and two adjacent polygons behave as before.
//! 3. Crosses, L and T shapes and separate strips give every run's loop.
//! 4. A solid block keeps one direction: the first adjacent pair of picks,
//!    else the longer runs. A strip sticking out of a block keeps its loop.
//! 5. Polygons with no selected neighbour each give their own loop.
//! 6. The picks stay first, in pick order.
//! 7. On a sphere, the equator strip gives the band; a meridian strip stops
//!    at the pole triangles.
//! 8. Undo restores the picks.
use glam::{DVec3, dvec3};
use operandi_core::*;
use std::collections::BTreeSet;

/// An 8 x 8 x 8 cube of unit cells: 32 polygons round each loop.
fn cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = segmented_cube(DVec3::ZERO, dvec3(8., 8., 8.), [8, 8, 8])
        .unwrap()
        .into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn centre(m: &Mesh, f: usize) -> DVec3 {
    let v = &m.faces[f].vertices;
    v.iter().map(|&i| m.vertices[i as usize]).sum::<DVec3>() / v.len() as f64
}

/// The front (+Z) cell at column `x`, row `y` (0..8).
fn cell(e: &Editor, x: i32, y: i32) -> u32 {
    let m = mesh(e);
    let p = dvec3(x as f64 - 3.5, y as f64 - 3.5, 4.);
    (0..m.faces.len())
        .find(|&f| centre(m, f).distance(p) < 1e-9)
        .unwrap_or_else(|| panic!("no cell {x},{y}")) as u32
}

fn faces_where(e: &Editor, keep: impl Fn(DVec3) -> bool) -> BTreeSet<u32> {
    let m = mesh(e);
    (0..m.faces.len())
        .filter(|&f| keep(centre(m, f)))
        .map(|f| f as u32)
        .collect()
}

/// The loop round the cube through front row `y`.
fn row(e: &Editor, y: i32) -> BTreeSet<u32> {
    let r = faces_where(e, |c| (c.y - (y as f64 - 3.5)).abs() < 1e-9);
    assert_eq!(r.len(), 32);
    r
}

/// The loop round the cube through front column `x`.
fn column(e: &Editor, x: i32) -> BTreeSet<u32> {
    let c = faces_where(e, |c| (c.x - (x as f64 - 3.5)).abs() < 1e-9);
    assert_eq!(c.len(), 32);
    c
}

fn union(sets: &[BTreeSet<u32>]) -> BTreeSet<u32> {
    sets.iter().flatten().copied().collect()
}

/// Select `cells` in this order, run Loop, return the selection.
fn looped(e: &mut Editor, cells: &[(i32, i32)]) -> Vec<u32> {
    e.scene.selection.faces = cells.iter().map(|&(x, y)| cell(e, x, y)).collect();
    e.dispatch(Command::Selection(SelectionOperation::Loop))
        .unwrap();
    e.scene.selection.faces.to_vec()
}

fn set(faces: &[u32]) -> BTreeSet<u32> {
    let s: BTreeSet<u32> = faces.iter().copied().collect();
    assert_eq!(s.len(), faces.len(), "no polygon twice");
    s
}

/// A few fixed reorderings of `cells`.
fn orders(cells: &[(i32, i32)]) -> Vec<Vec<(i32, i32)>> {
    let mut out = vec![cells.to_vec()];
    out.push(cells.iter().rev().copied().collect());
    let mut interleaved: Vec<_> = cells.iter().step_by(2).copied().collect();
    interleaved.extend(cells.iter().skip(1).step_by(2).copied());
    out.push(interleaved);
    let mut rotated = cells.to_vec();
    rotated.rotate_left(cells.len() / 2);
    out.push(rotated);
    out
}

#[test]
fn a_strip_gives_its_whole_loop_in_any_pick_order() {
    let mut e = cube();
    let strip: Vec<_> = (1..=5).map(|x| (x, 4)).collect();
    let expected = row(&e, 4);
    for order in orders(&strip) {
        let got = looped(&mut e, &order);
        assert_eq!(set(&got), expected, "{order:?}");
        // The picks stay first, in pick order.
        let picks: Vec<u32> = order.iter().map(|&(x, y)| cell(&e, x, y)).collect();
        assert_eq!(got[..picks.len()], picks[..]);
    }
}

#[test]
fn one_and_two_polygons_behave_as_before() {
    let mut e = cube();
    let two = looped(&mut e, &[(3, 3), (4, 3)]);
    assert_eq!(set(&two), row(&e, 3));
    let one = looped(&mut e, &[(3, 3)]);
    // SEL-LP-01: across its first and third edges, which on this cube's
    // front face is the column.
    assert_eq!(set(&one), column(&e, 3));
}

#[test]
fn a_cross_gives_every_run_loop() {
    let mut e = cube();
    let mut cells: Vec<_> = (1..=6).map(|x| (x, 4)).collect();
    cells.extend([(2, 1), (2, 2), (2, 3), (2, 5), (2, 6), (5, 3), (5, 5)]);
    let expected = union(&[row(&e, 4), column(&e, 2), column(&e, 5)]);
    assert_eq!(expected.len(), 92);
    for order in orders(&cells) {
        assert_eq!(set(&looped(&mut e, &order)), expected, "{order:?}");
    }
}

#[test]
fn separate_strips_each_loop_all_the_way_round() {
    let mut e = cube();
    let got = looped(&mut e, &[(1, 1), (2, 1), (5, 5), (5, 6)]);
    let expected = union(&[row(&e, 1), column(&e, 5)]);
    assert_eq!(expected.len(), 62);
    assert_eq!(set(&got), expected);
}

#[test]
fn l_and_t_shapes_loop_both_arms() {
    let mut e = cube();
    let l = [(1, 1), (2, 1), (3, 1), (3, 2), (3, 3)];
    let expected = union(&[row(&e, 1), column(&e, 3)]);
    assert_eq!(expected.len(), 62);
    for order in orders(&l) {
        assert_eq!(set(&looped(&mut e, &order)), expected, "L {order:?}");
    }
    let t = [(1, 4), (2, 4), (3, 4), (2, 3), (2, 2)];
    let expected = union(&[row(&e, 4), column(&e, 2)]);
    assert_eq!(expected.len(), 62);
    for order in orders(&t) {
        assert_eq!(set(&looped(&mut e, &order)), expected, "T {order:?}");
    }
}

#[test]
fn a_block_follows_its_first_adjacent_pair_of_picks() {
    let mut e = cube();
    let rows = looped(&mut e, &[(3, 3), (4, 3), (3, 4), (4, 4)]);
    assert_eq!(set(&rows), union(&[row(&e, 3), row(&e, 4)]));
    assert_eq!(rows.len(), 64);
    let columns = looped(&mut e, &[(3, 3), (3, 4), (4, 3), (4, 4)]);
    assert_eq!(set(&columns), union(&[column(&e, 3), column(&e, 4)]));

    // Two wide, three tall.
    let column_first = [(3, 2), (3, 3), (3, 4), (4, 2), (4, 3), (4, 4)];
    let got = looped(&mut e, &column_first);
    assert_eq!(set(&got), union(&[column(&e, 3), column(&e, 4)]));
    assert_eq!(got.len(), 64);
    let row_first = [(3, 2), (4, 2), (3, 3), (4, 3), (3, 4), (4, 4)];
    let got = looped(&mut e, &row_first);
    assert_eq!(set(&got), union(&[row(&e, 2), row(&e, 3), row(&e, 4)]));
    assert_eq!(got.len(), 96);
}

#[test]
fn a_block_picked_without_adjacent_pairs_follows_its_longer_runs() {
    let mut e = cube();
    // Every consecutive pair is diagonal: the three-tall columns win.
    let got = looped(&mut e, &[(3, 2), (4, 3), (3, 4), (4, 2), (3, 3), (4, 4)]);
    assert_eq!(set(&got), union(&[column(&e, 3), column(&e, 4)]));
}

#[test]
fn a_strip_through_a_block_keeps_its_loop() {
    let mut e = cube();
    // A two-row band picked row-first, crossed by column 2 sticking out
    // above and below it.
    let mut cells: Vec<_> = (1..=6).flat_map(|x| [(x, 3), (x, 4)]).collect();
    cells.sort_by_key(|&(x, y)| (y, x));
    cells.extend([(2, 1), (2, 2), (2, 5), (2, 6)]);
    let got = looped(&mut e, &cells);
    assert_eq!(set(&got), union(&[row(&e, 3), row(&e, 4), column(&e, 2)]));
}

#[test]
fn polygons_apart_each_give_their_own_loop() {
    let mut e = cube();
    let a = set(&looped(&mut e, &[(1, 4)]));
    let b = set(&looped(&mut e, &[(3, 4)]));
    let both = looped(&mut e, &[(1, 4), (3, 4)]);
    assert_eq!(set(&both), union(&[a, b]));
    assert_eq!(set(&both), union(&[column(&e, 1), column(&e, 3)]));
    assert_eq!(both.len(), 64, "two parallel columns");
}

#[test]
fn loop_from_many_polygons_undoes_to_the_picks() {
    let mut e = cube();
    let picks: Vec<u32> = [(1, 4), (2, 4), (3, 4)]
        .iter()
        .map(|&(x, y)| cell(&e, x, y))
        .collect();
    for &f in &picks {
        let item = e.scene.active().unwrap().id;
        e.dispatch(Command::Select {
            item,
            hit: Component::Polygon(f),
            replace: false,
            remove: false,
        })
        .unwrap();
    }
    e.dispatch(Command::Selection(SelectionOperation::Loop))
        .unwrap();
    assert_eq!(e.scene.selection.faces.len(), 32);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.selection.faces, picks);
}

/// The default Globe sphere: 24 sides, 12 segments, triangle fans at the
/// poles (as in selection_mixed_topology.rs).
fn sphere() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::Activate(Tool::Sphere)).unwrap();
    let p = e.session.live.as_ref().unwrap().params.clone();
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Apply).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e
}

fn angle(c: DVec3) -> f64 {
    c.z.atan2(c.x).to_degrees().rem_euclid(360.)
}

#[test]
fn sphere_equator_strip_and_meridian_cross() {
    let mut e = sphere();
    let m = mesh(&e);
    // The quads just above the equator, by angle round the Y axis.
    let mut band: Vec<(f64, u32)> = (0..m.faces.len())
        .filter(|&f| m.faces[f].vertices.len() == 4 && m.center(f).y > 0. && m.center(f).y < 0.1)
        .map(|f| (angle(m.center(f)), f as u32))
        .collect();
    band.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(band.len(), 24);
    let strip: Vec<u32> = band[3..8].iter().map(|&(_, f)| f).collect();
    let equator: BTreeSet<u32> = band.iter().map(|&(_, f)| f).collect();

    e.scene.selection.faces = strip.clone().into();
    e.dispatch(Command::Selection(SelectionOperation::Loop))
        .unwrap();
    assert_eq!(set(&e.scene.selection.faces), equator);

    // The meridian through the strip's middle quad: 10 quads and the pole
    // triangle at each end, where its loop stops.
    let middle = band[5];
    let m = mesh(&e);
    let meridian: BTreeSet<u32> = (0..m.faces.len())
        .filter(|&f| (angle(m.center(f)) - middle.0).abs() < 1e-6)
        .map(|f| f as u32)
        .collect();
    assert_eq!(meridian.len(), 12);
    // Two meridian quads above and two below the middle one.
    let by_height = |f: &u32| (m.center(*f as usize).y * 1e6) as i64;
    let mut column: Vec<u32> = meridian
        .iter()
        .copied()
        .filter(|&f| m.faces[f as usize].vertices.len() == 4)
        .collect();
    column.sort_by_key(by_height);
    let at = column.iter().position(|&f| f == middle.1).unwrap();
    let mut picks = strip;
    picks.extend([
        column[at - 2],
        column[at - 1],
        column[at + 1],
        column[at + 2],
    ]);
    e.scene.selection.faces = picks.into();
    e.dispatch(Command::Selection(SelectionOperation::Loop))
        .unwrap();
    let expected = union(&[equator, meridian]);
    assert_eq!(expected.len(), 35);
    assert_eq!(set(&e.scene.selection.faces), expected);
}
