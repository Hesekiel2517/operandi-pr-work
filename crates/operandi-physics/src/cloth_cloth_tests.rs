//! Two cloths meet (`cloth_cloth.rs`).

use crate::cloth_tests::{CLOTH, cloth, grid, run, scene};
use crate::*;

const FRAMES: i32 = 48;
const TOP: u64 = CLOTH + 1;

/// A 1 m square held all round, 1 m up, solved with VBD.
fn hammock() -> ClothDesc {
    let n = 15u32;
    let (points, triangles) = grid(n, 1.0, [0.0, 1.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.mass_per_area = 0.3;
    desc.thickness = 0.01;
    desc.solver = ClothSolver::VBD;
    desc.pinned = (0..n * n)
        .filter(|&p| p % n == 0 || p % n == n - 1 || p / n == 0 || p / n == n - 1)
        .collect();
    desc.push_bodies = true;
    desc
}

/// A 50 cm sheet `y` up, three times as heavy per area.
fn sheet(id: u64, y: f32) -> ClothDesc {
    let (points, triangles) = grid(9, 0.5, [0.0, y, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(id), points, triangles);
    desc.mass_per_area = 1.0;
    desc.thickness = 0.01;
    desc.solver = ClothSolver::VBD;
    desc.push_bodies = true;
    desc
}

fn two(lower: ClothDesc, upper: ClothDesc) -> SimSetup {
    let mut setup = scene(lower, FRAMES);
    setup.cloths.push(upper);
    setup
}

fn of(sim: &Simulation, f: i32, id: u64) -> ClothFrame {
    (sim.frame(f).unwrap().state.cloths.iter())
        .find(|c| c.cloth.0 == id)
        .unwrap()
        .clone()
}

fn mean_y(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32
}

fn lowest(c: &ClothFrame) -> f32 {
    c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min)
}

fn fastest(c: &ClothFrame) -> f32 {
    (c.velocities.iter())
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .fold(0.0, f32::max)
}

#[test]
fn a_sheet_dropped_on_a_hammock_lies_on_it() {
    let sim = run(two(hammock(), sheet(TOP, 1.2)), FRAMES);
    let alone = run(scene(hammock(), FRAMES), FRAMES);
    for f in [24, FRAMES] {
        let (low, top) = (of(&sim, f, CLOTH), of(&sim, f, TOP));
        println!(
            "frame {f}: hammock down to {:.3} (alone {:.3}), sheet's lowest {:.3}",
            lowest(&low),
            lowest(&cloth(&alone, f)),
            lowest(&top)
        );
        // The sheet lies on the hammock: no point of it below the
        // hammock's lowest.
        assert!(lowest(&top) > lowest(&low) - 0.005, "frame {f}: through");
    }
    // Its weight pulls the hammock down further.
    let (low, free) = (of(&sim, FRAMES, CLOTH), cloth(&alone, FRAMES));
    assert!(lowest(&low) < lowest(&free) - 0.005);
    // At rest by then.
    assert!(fastest(&of(&sim, FRAMES, TOP)) < 0.1);
    assert!(fastest(&low) < 0.1);
    // Without the coupling it falls through.
    let mut apart = two(hammock(), sheet(TOP, 1.2));
    apart.cloths[1].push_bodies = false;
    let through = run(apart, FRAMES);
    assert!(mean_y(&of(&through, FRAMES, TOP)) < 0.5);
}

#[test]
fn which_cloth_comes_first_changes_little() {
    // The hammock first, then the sheet first (ids set the order).
    let a = run(two(hammock(), sheet(TOP, 1.2)), FRAMES);
    let mut low = hammock();
    low.id = ClothId(CLOTH + 2);
    let mut first = sheet(TOP, 1.2);
    first.id = ClothId(CLOTH);
    let b = run(two(low, first), FRAMES);
    let sheet_a = mean_y(&of(&a, FRAMES, TOP));
    let sheet_b = mean_y(&of(&b, FRAMES, CLOTH));
    println!("sheet at {sheet_a:.4} and {sheet_b:.4}");
    assert!((sheet_a - sheet_b).abs() < 0.01);
}

#[test]
fn two_cloths_resume_the_same() {
    use std::sync::atomic::AtomicBool;
    let mut setup = two(hammock(), sheet(TOP, 1.05));
    setup.settings = crate::test_scenes::settings(24);
    let straight = run(setup.clone(), 24);
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = crate::opsim_tests::scratch("cloth-cloth-resume").join("c.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(24, &AtomicBool::new(false), |_| {})
        .unwrap();
    for f in [13, 24] {
        for id in [CLOTH, TOP] {
            assert_eq!(of(&straight, f, id), of(&loaded, f, id), "frame {f}");
        }
    }
}
