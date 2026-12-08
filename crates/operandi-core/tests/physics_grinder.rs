//! The grinder test scene (physics stage 8c): two toothed rollers turn
//! towards each other and pull a shattered block (three levels of pieces,
//! with crumbs) down between them. The rollers crack the block's bonds,
//! pieces come out below the rollers, and crumbs fly where it cracks.
//! `grinder_scene` builds it; the ignored `write_grinder_fixture` saves
//! it as development/physics-grinder.opscene (git-ignored) to open in the
//! app. The tests build the scene in code, so no scene file is kept in
//! git (review of #862).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::animation::ChannelKey;
use operandi_core::evaluate::Purpose;
use operandi_core::physics_items::PhysicsData;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// Frames the scene runs.
const FRAMES: i64 = 120;
/// Tooth tips and roots, metres; rollers 1.2 m long along X.
const TIP: f64 = 0.36;
const ROOT: f64 = 0.28;
const TEETH: usize = 12;
const LENGTH: f64 = 1.2;
/// The rollers' axes, metres apart, and their height.
const SPACING: f64 = 0.76;
const AXLE_Y: f64 = 1.0;
/// Turns over the scene: about 1.5 turns a second at 24 fps.
const TURNS: f64 = 7.5;
/// The block's Break Force, newtons.
const GRIND_FORCE: f64 = 2000.0;

/// A toothed roller: a star prism along X with fan caps.
fn roller_mesh() -> Mesh {
    let n = 2 * TEETH;
    let mut vertices = Vec::new();
    for x in [-LENGTH / 2.0, LENGTH / 2.0] {
        for k in 0..n {
            let r = if k % 2 == 0 { TIP } else { ROOT };
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            vertices.push(dvec3(x, r * a.cos(), r * a.sin()));
        }
    }
    let (lo_mid, hi_mid) = (vertices.len() as u32, vertices.len() as u32 + 1);
    vertices.push(dvec3(-LENGTH / 2.0, 0., 0.));
    vertices.push(dvec3(LENGTH / 2.0, 0., 0.));
    let face = |v: Vec<u32>| Face {
        vertices: v,
        uv: None,
        material: "Roller".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let n = n as u32;
    let mut faces = Vec::new();
    for k in 0..n {
        let j = (k + 1) % n;
        faces.push(face(vec![lo_mid, j, k]));
        faces.push(face(vec![hi_mid, n + k, n + j]));
        faces.push(face(vec![k, j, n + j, n + k]));
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// The enclosed volume of a closed mesh, positive when its faces face out.
fn volume(m: &Mesh) -> f64 {
    let mut v = 0.0;
    for f in m.faces.iter() {
        let p: Vec<DVec3> = f.vertices.iter().map(|&k| m.vertices[k as usize]).collect();
        for w in 1..p.len() - 1 {
            v += p[0].dot(p[w].cross(p[w + 1])) / 6.0;
        }
    }
    v
}

fn add_mesh(e: &mut Editor, name: &str, mesh: Mesh, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = mesh.into();
    item.transform.translation = at;
    item.id
}

/// A kinematic roller at `z` turning `TURNS` times about X, `sign` the
/// way round (+1: its top moves towards +Z).
fn add_roller(e: &mut Editor, name: &str, z: f64, turns: f64) -> u64 {
    let id = add_mesh(e, name, roller_mesh(), dvec3(0., AXLE_Y, z));
    ok(e, &format!("operandi.physics.makeKinematic item:{id}"));
    ok(
        e,
        &format!("operandi.physics.set item:{id} attr:shape value:mesh"),
    );
    // A key on every frame: an even turn the solver reads frame by frame.
    let channel = ChannelKey::new(id, "rot.X");
    for f in 0..=FRAMES {
        let turn = std::f64::consts::TAU * turns * f as f64 / FRAMES as f64;
        let t = e.scene.time.rate.tick_of(f);
        e.add_key_at(&channel, t, Some(turn)).unwrap();
    }
    id
}

/// The grinder: two rollers, a floor, and a shattered block above the gap.
pub fn grinder_scene(turns: f64, break_force: f64) -> Editor {
    let mut e = Editor::default();
    let floor = add_mesh(
        &mut e,
        "Floor",
        cube_geometry(DVec3::ZERO, dvec3(6., 0.2, 6.)).unwrap(),
        dvec3(0., -0.1, 0.),
    );
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    add_roller(&mut e, "Roller Left", -SPACING / 2.0, turns);
    add_roller(&mut e, "Roller Right", SPACING / 2.0, -turns);
    let block = add_mesh(
        &mut e,
        "Block",
        cube_geometry(DVec3::ZERO, dvec3(0.6, 0.5, 0.5)).unwrap(),
        dvec3(0., AXLE_Y + 0.75, 0.),
    );
    ok(
        &mut e,
        &format!(
            "operandi.physics.shatter item:{block} pieces:8 levels:3 subPieces:3 breakForce:{break_force} crumbs:4 seed:3"
        ),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:{FRAMES}"),
    );
    e
}

#[test]
fn the_roller_is_a_closed_outward_facing_mesh() {
    let m = roller_mesh();
    assert!(m.validate().is_ok());
    assert!(volume(&m) > 0.0, "faces face out: {}", volume(&m));
}

/// After the run: the share of bonds broken, pieces below the rollers,
/// all pieces, and crumbs.
fn outcome(turns: f64, break_force: f64) -> (f64, usize, usize, usize) {
    let mut e = grinder_scene(turns, break_force);
    let bonds: Vec<u64> = e
        .scene
        .items
        .iter()
        .filter(|i| {
            matches!(
                i.common.physics.as_deref(),
                Some(PhysicsData::Constraint(_))
            )
        })
        .map(|i| i.id)
        .collect();
    let pieces: Vec<u64> = e
        .scene
        .items
        .iter()
        .filter(|i| {
            i.physics_body()
                .is_some_and(|b| b.role == physics_items::BodyRole::Dynamic)
        })
        .map(|i| i.id)
        .collect();
    ok(&mut e, "operandi.physics.simulate");
    let t = e.scene.time.rate.tick_of(FRAMES);
    e.set_current_time(t, false).unwrap();
    let broken = e.physics_broken_constraints();
    let share = broken.iter().filter(|b| bonds.contains(b)).count() as f64 / bonds.len() as f64;
    let shown = e.evaluated(Purpose::Final);
    let below = pieces
        .iter()
        .filter(|&&p| shown.world_matrix(p).unwrap().w_axis.y < AXLE_Y - TIP)
        .count();
    let crumbs = shown
        .items
        .iter()
        .find(|i| i.is_particles())
        .map_or(0, |i| i.mesh.vertices.len());
    (share, below, pieces.len(), crumbs)
}

#[test]
fn the_rollers_crush_the_block_and_crumbs_fly() {
    let (share, below, _, _) = outcome(0.0, GRIND_FORCE);
    assert!(share < 0.1, "still rollers hold the block: {share}");
    assert_eq!(below, 0, "and nothing gets through");
    let (share, below, pieces, crumbs) = outcome(TURNS, GRIND_FORCE);
    assert!(share > 0.5, "turning rollers crack most bonds: {share}");
    assert!(
        below * 2 > pieces,
        "pieces come out below: {below} of {pieces}"
    );
    assert!(crumbs > 0, "crumbs fly where it cracks");
}

/// Saves the scene for the app: `cargo test --locked --workspace
/// --features operandi-app/physics -- write_grinder_fixture --ignored`.
#[test]
#[ignore = "writes development/physics-grinder.opscene"]
fn write_grinder_fixture() {
    let e = grinder_scene(TURNS, GRIND_FORCE);
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../development");
    std::fs::create_dir_all(&folder).unwrap();
    persistence::save(&folder.join("physics-grinder.opscene"), &e.scene).unwrap();
}

/// The fastest any piece moves (m/s) while it is still above the floor.
fn fastest_on_the_floor(e: &mut Editor) -> f64 {
    let pieces: Vec<u64> = e
        .scene
        .items
        .iter()
        .filter(|i| {
            i.physics_body()
                .is_some_and(|b| b.role == physics_items::BodyRole::Dynamic)
        })
        .map(|i| i.id)
        .collect();
    ok(e, "operandi.physics.simulate");
    let rate = e.scene.time.rate;
    let dt = rate.den as f64 / rate.num as f64;
    let mut last: Vec<DVec3> = Vec::new();
    let mut fastest = 0.0f64;
    for f in 0..=FRAMES {
        e.set_current_time(rate.tick_of(f), false).unwrap();
        let now: Vec<DVec3> = pieces
            .iter()
            .map(|&p| e.scene.world_matrix(p).unwrap().w_axis.truncate())
            .collect();
        for (a, b) in now.iter().zip(&last) {
            if a.y > 0.0 {
                fastest = fastest.max(a.distance(*b) / dt);
            }
        }
        last = now;
    }
    fastest
}

/// #866: the turning rollers flung pieces at tens of m/s, because a
/// kinematic body's next turn sometimes came on the far sign of its
/// quaternion, which Rapier read as nearly a whole turn in one substep.
/// Nothing may now move much faster than the teeth (about 3.4 m/s at the
/// tips) plus its own fall.
#[test]
fn the_rollers_dont_fling_pieces() {
    let rim = TIP * std::f64::consts::TAU * TURNS / (FRAMES as f64 / 24.0);
    let mut e = grinder_scene(TURNS, GRIND_FORCE);
    let fastest = fastest_on_the_floor(&mut e);
    assert!(fastest < 3.0 * rim, "{fastest} m/s, the rim turns at {rim}");
}
