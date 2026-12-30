//! Boolean on cuts that used to be refused although they are sound: sides
//! that touch or nearly touch, long rows of cuts, mirrored items, and maps
//! on the cut points (BOOL-11, BOOL-13, BTY-50 to 53).
use glam::{DMat4, DQuat, DVec3, DVec4};
use operandi_core::geometry::normal_rows::{normal_rows_from_options, normal_rows_to_options};
use operandi_core::mesh_stack_items::BOOLEAN_OP;
use operandi_core::*;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;

fn cube(centre: DVec3, size: DVec3) -> Mesh {
    Mesh::box_mesh(centre, size, 0).unwrap()
}

/// Points and polygons as a mesh whose polygons face out.
fn solid(points: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let template = cube(DVec3::ZERO, DVec3::ONE).faces[0].clone();
    let faces = polygons.into_iter().map(|vertices| Face {
        vertices,
        ..template.clone()
    });
    let mut mesh = Mesh {
        vertices: points,
        faces: faces.collect::<Vec<_>>().into(),
        ..Mesh::default()
    };
    if volume(&mesh) < 0. {
        for f in mesh.faces.iter_mut() {
            f.vertices.reverse();
        }
    }
    mesh
}

fn cylinder(sides: u32, radius: f64, height: f64) -> Mesh {
    let ring = |y: f64| {
        (0..sides).map(move |j| {
            let (sin, cos) = (TAU * f64::from(j) / f64::from(sides)).sin_cos();
            DVec3::new(radius * cos, y, radius * sin)
        })
    };
    let points = ring(-height / 2.).chain(ring(height / 2.)).collect();
    let next = |j| (j + 1) % sides;
    let mut polygons: Vec<Vec<u32>> = (0..sides)
        .map(|j| vec![j, sides + j, sides + next(j), next(j)])
        .collect();
    polygons.push((0..sides).collect());
    polygons.push((sides..2 * sides).rev().collect());
    solid(points, polygons)
}

fn ball(sides: u32, rows: u32, radius: f64) -> Mesh {
    let mut points = vec![DVec3::Y * radius];
    for i in 1..rows {
        let (up, out) = (TAU / 2. * f64::from(i) / f64::from(rows)).sin_cos();
        for j in 0..sides {
            let (sin, cos) = (TAU * f64::from(j) / f64::from(sides)).sin_cos();
            points.push(DVec3::new(up * cos, out, up * sin) * radius);
        }
    }
    points.push(-DVec3::Y * radius);
    let last = points.len() as u32 - 1;
    let at = |i: u32, j: u32| 1 + (i - 1) * sides + j % sides;
    let mut polygons = Vec::new();
    for j in 0..sides {
        polygons.push(vec![0, at(1, j + 1), at(1, j)]);
        for i in 1..rows - 1 {
            polygons.push(vec![at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]);
        }
        polygons.push(vec![at(rows - 1, j), at(rows - 1, j + 1), last]);
    }
    solid(points, polygons)
}

fn placed(mut mesh: Mesh, m: DMat4) -> Mesh {
    for v in &mut mesh.vertices {
        *v = m.transform_point3(*v);
    }
    mesh
}

fn volume(m: &Mesh) -> f64 {
    let fan = |f: &Face| {
        let at = |i: usize| m.vertices[f.vertices[i] as usize];
        (1..f.vertices.len() - 1)
            .map(|i| at(0).dot(at(i).cross(at(i + 1))))
            .sum::<f64>()
    };
    m.faces.iter().map(fan).sum::<f64>() / 6.
}

/// Every edge has one polygon on each side.
fn closed(m: &Mesh) -> bool {
    let mut uses: HashMap<(u32, u32), i32> = HashMap::new();
    for f in m.faces.iter() {
        for (i, &a) in f.vertices.iter().enumerate() {
            let b = f.vertices[(i + 1) % f.vertices.len()];
            *uses.entry((a, b)).or_default() += 1;
        }
    }
    (uses.iter()).all(|(&(a, b), &n)| n == 1 && uses.get(&(b, a)) == Some(&1))
}

/// An editor with the two meshes as items; the first is the target.
fn scene(target: Mesh, driver: Mesh) -> (Editor, [u64; 2]) {
    let mut e = Editor::default();
    let ids = [target, driver].map(|mesh| {
        e.scene.new_mesh().unwrap();
        let item = e.scene.items.last_mut().unwrap();
        item.mesh = mesh.into();
        item.id
    });
    e.scene.select_item(Some(ids[0]));
    (e, ids)
}

fn cut(e: &mut Editor, op: BooleanOp, driver: u64) -> Result<()> {
    e.dispatch(Command::Boolean(BooleanOptions {
        op,
        drive: DriveMesh::Item,
        item: Some(driver),
        children: false,
        close_holes: false,
    }))
}

fn mesh(e: &Editor, id: u64) -> &Mesh {
    &e.scene.item(id).unwrap().mesh
}

/// Union, Intersect and Subtract all work, close, and their volumes add up.
fn all_three_work(what: &str, a: &Mesh, b: &Mesh) {
    let run = |op| {
        let (mut e, [target, driver]) = scene(a.clone(), b.clone());
        cut(&mut e, op, driver).unwrap_or_else(|e| panic!("{what}: {e}"));
        let m = mesh(&e, target);
        assert!(closed(m), "{what} {op:?} is open");
        volume(m)
    };
    let [union, both, rest] =
        [BooleanOp::Union, BooleanOp::Intersect, BooleanOp::Subtract].map(run);
    let (va, vb) = (volume(a), volume(b));
    let slack = 1e-6 * (va + vb);
    assert!((union + both - va - vb).abs() < slack, "{what}: Union");
    assert!((rest + both - va).abs() < slack, "{what}: Subtract");
}

/// The same numbers in every run.
struct Random(u64);
impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn between(&mut self, lo: f64, hi: f64) -> DVec3 {
        let mut one = || lo + (hi - lo) * self.next();
        DVec3::new(one(), one(), one())
    }
    fn turn(&mut self) -> DQuat {
        let v = self.between(0., TAU);
        DQuat::from_euler(glam::EulerRot::XYZ, v.x, v.y, v.z)
    }
}

#[test]
fn sides_a_hair_apart_still_cut() {
    let mut random = Random(88_172_645_463_325_252);
    for exponent in 8..14 {
        for sign in [-1., 1.] {
            let gap = sign * 10f64.powi(-exponent);
            let turn = DMat4::from_quat(random.turn());
            let a = placed(cube(DVec3::ZERO, DVec3::splat(2.)), turn);
            for (centre, size) in [
                (DVec3::X * (2. + gap), 2.),
                (DVec3::X * (1. + gap), 1.),
                (DVec3::splat(gap), 2.),
                (DVec3::Y * (0.5 + gap), 1.),
            ] {
                let b = placed(cube(centre, DVec3::splat(size)), turn);
                all_three_work(&format!("{gap:e}, size {size}"), &a, &b);
            }
        }
    }
}

#[test]
fn a_cylinder_touching_the_wall_from_inside_cuts() {
    let b = placed(
        cylinder(32, 0.5, 2.),
        DMat4::from_translation(DVec3::X * 0.5),
    );
    all_three_work("touching", &cylinder(32, 1., 2.), &b);
}

#[test]
fn a_copy_turned_or_moved_by_a_hair_cuts() {
    let mut random = Random(5_463_325_252);
    let a = ball(16, 10, 1.);
    for exponent in 3..14 {
        let little = 10f64.powi(-exponent);
        let axis = random.between(-1., 1.).normalize();
        let turned = DMat4::from_quat(DQuat::from_axis_angle(axis, little));
        let moved = DMat4::from_translation(axis * little);
        all_three_work(
            &format!("turned {little:e}"),
            &a,
            &placed(a.clone(), turned),
        );
        all_three_work(&format!("moved {little:e}"), &a, &placed(a.clone(), moved));
    }
}

/// Cells of a twentieth of a metre, for the true volume of snapped blocks.
struct Cells(Vec<bool>);
impl Cells {
    const SIDE: usize = 80;
    const PER_METRE: f64 = 20.;
    fn fill(&mut self, centre: DVec3, size: DVec3, solid: bool) {
        let at = |p: DVec3| ((p + 2.) * Self::PER_METRE).round().as_usizevec3();
        let (lo, hi) = (at(centre - size / 2.), at(centre + size / 2.));
        for x in lo.x..hi.x {
            for y in lo.y..hi.y {
                let row = (x * Self::SIDE + y) * Self::SIDE;
                self.0[row + lo.z..row + hi.z].fill(solid);
            }
        }
    }
    fn volume(&self) -> f64 {
        self.0.iter().filter(|&&c| c).count() as f64 / Self::PER_METRE.powi(3)
    }
}

/// Snapped to the grid, sides keep lying on each other. This row reached a
/// mesh that Manifold 3.5.5 changed while loading it.
#[test]
fn a_hundred_snapped_cuts_in_a_row() {
    let mut random = Random(1_234_568);
    let mut cells = Cells(vec![false; Cells::SIDE.pow(3)]);
    cells.fill(DVec3::ZERO, DVec3::splat(2.), true);
    let block = cube(DVec3::ZERO, DVec3::splat(2.));
    let (mut e, [target, driver]) = scene(block.clone(), block);
    for i in 0..100 {
        let centre = (random.between(-1., 1.) * 10.).round() / 10.;
        let size = random.between(1., 5.).round() / 10.;
        let op = [BooleanOp::Subtract, BooleanOp::Subtract, BooleanOp::Union][i % 3];
        e.scene.item_mut(driver).unwrap().mesh = cube(centre, size).into();
        cut(&mut e, op, driver).unwrap_or_else(|e| panic!("cut {i}: {e}"));
        cells.fill(centre, size, op == BooleanOp::Union);
        let m = mesh(&e, target);
        assert!(closed(m), "cut {i}");
        assert!((volume(m) - cells.volume()).abs() < 1e-6, "cut {i}");
    }
}

/// Leaves polygons with corners that nearly touch.
#[test]
fn sixty_crossing_cylinders_in_a_row() {
    let mut random = Random(1_234_571);
    let block = cube(DVec3::ZERO, DVec3::splat(2.));
    let (mut e, [target, driver]) = scene(block.clone(), block);
    for i in 0..60 {
        let place = DMat4::from_rotation_translation(random.turn(), random.between(-1., 1.));
        e.scene.item_mut(driver).unwrap().mesh = placed(cylinder(16, 0.2, 0.5), place).into();
        let op = [BooleanOp::Subtract, BooleanOp::Subtract, BooleanOp::Union][i % 3];
        cut(&mut e, op, driver).unwrap_or_else(|e| panic!("cut {i}: {e}"));
        assert!(closed(mesh(&e, target)), "cut {i}");
    }
}

#[test]
fn mirrored_items_cut_like_plain_ones() {
    // Same on both sides of x = 0, so a mirrored item has the same shape.
    let a = cube(DVec3::ZERO, DVec3::splat(2.));
    let b = cube(DVec3::ONE, DVec3::splat(2.));
    let volumes = |mirror: Option<usize>, stack: bool| {
        [BooleanOp::Union, BooleanOp::Intersect, BooleanOp::Subtract].map(|op| {
            let (mut e, ids) = scene(a.clone(), b.clone());
            if let Some(i) = mirror {
                e.scene.item_mut(ids[i]).unwrap().transform.scale.x = -1.;
            }
            let result = if stack {
                add_step(&mut e, ids[0], op, ids[1]);
                (*e.mesh_stack
                    .current(&e.scene, e.scene.item(ids[0]).unwrap())
                    .unwrap()
                    .mesh)
                    .clone()
            } else {
                cut(&mut e, op, ids[1]).unwrap();
                mesh(&e, ids[0]).clone()
            };
            assert!(closed(&result), "{mirror:?} {op:?}");
            (volume(&result) * 1e6).round() / 1e6
        })
    };
    for stack in [false, true] {
        assert_eq!(volumes(None, stack), [15., 1., 7.]);
        assert_eq!(volumes(Some(0), stack), [15., 1., 7.], "target, {stack}");
        assert_eq!(volumes(Some(1), stack), [15., 1., 7.], "driver, {stack}");
    }
}

/// A Boolean step on `item`'s Mesh Stack.
fn add_step(e: &mut Editor, item: u64, op: BooleanOp, driver: u64) {
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate(BOOLEAN_OP.into()))
        .unwrap();
    let stack = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap();
    let op_ref = mesh_stack_editor::OpRef {
        item,
        op: stack.ops.last().unwrap().id,
    };
    let mode = BooleanOp::ALL.iter().position(|&o| o == op).unwrap();
    let values = json!({"mode": mode, "driver": driver});
    let values = values.as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op: op_ref, values })
        .unwrap();
}

/// Straight across the mesh, so every place between points has a known one.
fn ramp(p: DVec3) -> f64 {
    0.5 + 0.1 * p.x + 0.05 * p.y - 0.02 * p.z
}

/// `m` with a value at every point: weights, colours and both morphs.
fn with_point_maps(mut m: Mesh, plus: f64) -> Mesh {
    let points = m.vertices.clone();
    let all = |value: &dyn Fn(DVec3) -> f64| -> BTreeMap<u32, f64> {
        (0u32..)
            .zip(points.iter().map(|&p| value(p) + plus))
            .collect()
    };
    let weights = all(&ramp);
    let colours = weights
        .iter()
        .map(|(&i, &w)| (i, DVec4::new(w, 1. - w, w, 1.)));
    let lifts = weights.iter().map(|(&i, &w)| (i, DVec3::Y * w));
    let a = &mut *m.attributes;
    a.point_colors.insert("Colour".into(), colours.collect());
    a.relative_morphs.insert("Lift".into(), lifts.collect());
    a.point_weights.insert("Weight".into(), weights);
    m
}

#[test]
fn cut_points_get_the_value_of_their_place() {
    let a = with_point_maps(cube(DVec3::ZERO, DVec3::splat(2.)), 0.);
    let plain = cube(DVec3::ONE, DVec3::splat(2.));
    let mapped = with_point_maps(plain.clone(), 3.);
    for (driver, plus) in [(plain, None), (mapped, Some(3.))] {
        let (mut e, [target, id]) = scene(a.clone(), driver);
        cut(&mut e, BooleanOp::Subtract, id).unwrap();
        let m = mesh(&e, target);
        let maps = &m.attributes;
        let corner = |f: usize, c: usize| {
            let own = maps
                .corner_weights
                .get("Weight")
                .and_then(|rows| rows[f][c]);
            own.or_else(|| {
                maps.point_weights["Weight"]
                    .get(&m.faces[f].vertices[c])
                    .copied()
            })
        };
        let inner = |p: DVec3| p.min_element() >= -1e-9 && p.max_element() < 1. - 1e-9;
        let mut on_the_cut = 0;
        for (f, face) in m.faces.iter().enumerate() {
            let points = face.vertices.iter().map(|&v| m.vertices[v as usize]);
            // The walls the driver left lie in the planes through 0.
            let wall = (0..3).any(|k| points.clone().all(|p| p[k].abs() < 1e-9));
            for (c, p) in points.enumerate() {
                let expected = match (wall, plus) {
                    (true, Some(plus)) => Some(ramp(p) + plus),
                    // Only the driver knew this corner, and it has no map.
                    (true, None) if inner(p) => None,
                    _ => Some(ramp(p)),
                };
                let found = corner(f, c);
                let near = match (found, expected) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                    (a, b) => a == b,
                };
                assert!(near, "wall {wall} at {p}: {found:?}, not {expected:?}");
            }
        }
        for (i, &p) in m.vertices.iter().enumerate() {
            let i = i as u32;
            if inner(p) {
                continue;
            }
            on_the_cut += usize::from(p.abs().min_element() < 1e-9);
            let w = ramp(p);
            assert!(
                (maps.point_colors["Colour"][&i] - DVec4::new(w, 1. - w, w, 1.)).length() < 1e-9
            );
            assert!((maps.relative_morphs["Lift"][&i] - DVec3::Y * w).length() < 1e-9);
        }
        assert_eq!(on_the_cut, 6);
        m.validate().unwrap();
    }
}

/// Imported meshes come with vertex normals; these used to refuse the cut.
#[test]
fn vertex_normals_and_corner_values_come_along() {
    let mut a = cube(DVec3::ZERO, DVec3::splat(2.));
    let flat: Vec<Vec<Option<DVec3>>> = (0..a.faces.len())
        .map(|f| vec![Some(a.normal(f)); a.faces[f].vertices.len()])
        .collect();
    let slope: Vec<Vec<Option<f64>>> = (a.faces.iter())
        .map(|f| {
            f.vertices
                .iter()
                .map(|&v| Some(ramp(a.vertices[v as usize])))
                .collect()
        })
        .collect();
    a.attributes
        .corner_normals
        .insert("Normal".into(), normal_rows_from_options(flat));
    a.attributes.corner_weights.insert("Own".into(), slope);
    let (mut e, [target, driver]) = scene(a, cube(DVec3::ONE, DVec3::splat(2.)));
    cut(&mut e, BooleanOp::Subtract, driver).unwrap();
    let m = mesh(&e, target);
    let normals = normal_rows_to_options(&m.attributes.corner_normals["Normal"]);
    let mut kept = 0;
    for (f, face) in m.faces.iter().enumerate() {
        for (c, &v) in face.vertices.iter().enumerate() {
            let Some(n) = normals[f][c] else { continue };
            kept += 1;
            assert!((n - m.normal(f)).length() < 1e-9);
            let w = m.attributes.corner_weights["Own"][f][c].unwrap();
            assert!((w - ramp(m.vertices[v as usize])).abs() < 1e-9);
        }
    }
    // Three whole sides and three with a corner cut out.
    assert_eq!(kept, 3 * 4 + 3 * 6);
}

/// A bevel can leave a hair-thin strip whose long sides cross as seen from
/// its front, while the solid round it is sound (seen on a die's engraving).
#[test]
fn a_twisted_strip_in_a_sound_solid_cuts() {
    let at = DVec3::new;
    let points = vec![
        at(0., 0., 0.),
        at(1., 0., 0.),
        at(1., 0., 6.),
        at(0., 0., 6.),
        at(0., 1., 0.),
        at(0., 1., 6.),
        // The strip, from the top to the side; its far end overhangs.
        at(0.99, 1., 0.),
        at(1.002, 1., 6.),
        at(1., 0.999, 6.),
        at(1., 0.99, 0.),
    ];
    let strip: Vec<DVec3> = points[6..].to_vec();
    assert!(polygon_triple::triangulate_polygon(&strip, |_, _| false).is_err());
    let polygons = vec![
        vec![0, 1, 2, 3],
        vec![0, 3, 5, 4],
        vec![1, 9, 8, 2],
        vec![4, 5, 7, 6],
        vec![6, 7, 8, 9],
        vec![0, 4, 6, 9, 1],
        vec![3, 2, 8, 7, 5],
    ];
    let block = solid(points, polygons);
    assert!(closed(&block));
    for z in [3., 6.] {
        let driver = cube(at(1., 1., z), DVec3::splat(0.5));
        all_three_work(&format!("at {z}"), &block, &driver);
    }
}
