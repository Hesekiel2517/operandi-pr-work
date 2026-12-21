//! Physics test scenes (Leo, 2026-12-20): small original setups that use
//! values, rules and smoke from a simulation together. Each test builds
//! its scene with commands, simulates part of it and checks what should
//! happen. With `OPERANDI_WRITE_PHYSICS_SCENES=<folder>` each scene is
//! also written to `<folder>/<name>.opscene`, to open in the app and
//! simulate there. The scenes are Leo's and stay out of the repository.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn collider(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    let id = add_box(e, name, at, size);
    ok(e, &format!("operandi.physics.makeCollider item:{id}"));
    id
}

fn emitter_set(e: &mut Editor, m: u64, sets: &[&str]) {
    for set in sets {
        ok(
            e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// World-space points item `id` shows now.
fn points(e: &Editor, id: u64) -> Vec<DVec3> {
    let shown = e.evaluated(Purpose::Final);
    let world = shown.world_matrix(id).unwrap();
    (shown.item(id).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

fn position(e: &Editor, id: u64) -> DVec3 {
    let shown = e.evaluated(Purpose::Final);
    shown.world_matrix(id).unwrap().w_axis.truncate()
}

/// Writes the scene at frame 1 into the folder
/// `OPERANDI_WRITE_PHYSICS_SCENES` names, when it names one.
fn keep(e: &mut Editor, name: &str) {
    let Some(dir) = std::env::var_os("OPERANDI_WRITE_PHYSICS_SCENES") else {
        return;
    };
    let t = e.scene.time.rate.tick_of(1);
    e.set_current_time(t, false).unwrap();
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    std::fs::write(dir.join(format!("{name}.opscene")), bytes).unwrap();
}

fn time_range(e: &mut Editor, last: i64) {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:{last}"),
    );
}

/// Sprinkles of three shapes rain onto a slice of toast and stick where
/// they land; the ones that miss roll off onto the plate.
#[test]
fn sprinkles_stick_to_toast() {
    let mut e = Editor::default();
    collider(&mut e, "Plate", dvec3(0., -0.01, 0.), dvec3(1.2, 0.02, 1.2));
    let toast = collider(&mut e, "Toast", dvec3(0., 0.04, 0.), dvec3(0.5, 0.08, 0.4));
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.particles.add type:box position:[0,0.6,0]",
    );
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    emitter_set(
        &mut e,
        m,
        &[
            "size value:[0.3,0,0.25]",
            "rate value:300",
            "end value:24",
            "lifetime value:0",
            "speed value:0",
            "value name:stick value:1",
        ],
    );
    for set in ["radius value:0.008", "bounce value:0.2"] {
        ok(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:{set}"),
        );
    }
    // Three sprinkle shapes: a rod, a ball and a flat chip.
    let shapes = [
        add_box(&mut e, "Rod", dvec3(2., 0., 0.), dvec3(0.024, 0.006, 0.006)),
        add_box(&mut e, "Ball", dvec3(2., 0., 0.2), DVec3::splat(0.01)),
        add_box(
            &mut e,
            "Chip",
            dvec3(2., 0., 0.4),
            dvec3(0.014, 0.003, 0.014),
        ),
    ];
    e.scene.select_item(Some(s));
    for id in shapes {
        e.scene.toggle_item(id);
    }
    ok(
        &mut e,
        &format!("operandi.physics.particles.replicate item:{s}"),
    );
    time_range(&mut e, 72);
    keep(&mut e, "sprinkles-on-toast");
    go_to(&mut e, 60);
    let early = points(&e, s);
    go_to(&mut e, 72);
    let late = points(&e, s);
    assert!(late.len() > 100, "{}", late.len());
    let top = 0.08;
    let on_toast: Vec<usize> = (0..early.len())
        .filter(|&i| early[i].x.abs() < 0.24 && early[i].z.abs() < 0.19 && early[i].y > top)
        .collect();
    assert!(on_toast.len() > early.len() / 2, "most land on the toast");
    for &i in &on_toast {
        assert!(
            (late[i] - early[i]).length() < 1e-4,
            "{:?} stays stuck",
            early[i]
        );
        assert!(late[i].y < top + 0.02, "{:?} lies on the toast", late[i]);
    }
    let _ = toast;
}

/// Ice cubes dropped into a glass of water sink in, bob up and float at
/// the surface.
#[test]
#[ignore = "slow: a minute or more in release, run with --ignored"]
fn ice_cubes_float_in_a_glass_of_water() {
    let mut e = Editor::default();
    collider(&mut e, "Table", dvec3(0., -0.05, 0.), dvec3(2., 0.1, 2.));
    // A square glass, 0.3 m inside, with a 2 cm floor and walls.
    collider(
        &mut e,
        "Glass Bottom",
        dvec3(0., 0.01, 0.),
        dvec3(0.34, 0.02, 0.34),
    );
    for (k, (x, z, w, d)) in [
        (0.16, 0., 0.02, 0.34),
        (-0.16, 0., 0.02, 0.34),
        (0., 0.16, 0.34, 0.02),
        (0., -0.16, 0.34, 0.02),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("Glass Wall {}", k + 1);
        collider(&mut e, &name, dvec3(x, 0.24, z), dvec3(w, 0.44, d));
    }
    // Water up to 0.17 m; the liquid's domain is the inside of the glass.
    let water = add_box(&mut e, "Water", dvec3(0., 0.095, 0.), dvec3(0.3, 0.15, 0.3));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{water} type:liquid"),
    );
    for set in [
        "resolution value:0.01",
        "domain value:[-0.2,0.0,-0.2,0.2,0.48,0.2]",
        "cfl value:1",
        "maxSubsteps value:16",
        "narrowBand value:0",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{water} attr:{set}"),
        );
    }
    let cubes: Vec<u64> = (0..3)
        .map(|k| {
            let id = add_box(
                &mut e,
                &format!("Ice {}", k + 1),
                dvec3(
                    -0.07 + 0.07 * k as f64,
                    0.27 + 0.04 * k as f64,
                    0.03 * (k as f64 - 1.),
                ),
                DVec3::splat(0.06),
            );
            ok(&mut e, &format!("operandi.physics.makeDynamic item:{id}"));
            ok(
                &mut e,
                &format!("operandi.physics.set item:{id} attr:density value:800"),
            );
            id
        })
        .collect();
    time_range(&mut e, 96);
    keep(&mut e, "ice-in-a-glass");
    go_to(&mut e, 96);
    let w = points(&e, water);
    let top = w.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    let out = (w.iter())
        .filter(|p| p.x.abs() > 0.15 || p.z.abs() > 0.15)
        .count();
    assert_eq!(out, 0, "no water leaves the glass");
    assert!(
        (0.16..0.26).contains(&top),
        "the water holds its level: {top}"
    );
    for id in cubes {
        let y = position(&e, id).y;
        // Afloat, a cube 0.06 m high at 0.8 of water's density has its
        // middle about 0.018 m under the surface (about 0.17 m up).
        assert!((0.13..0.22).contains(&y), "Ice {id} floats: {y}");
    }
}

/// An explosion inside a shattered torus throws its pieces out; dust
/// particles come from where the glue breaks and trail smoke.
#[test]
#[ignore = "slow: a minute or more in release, run with --ignored"]
fn an_explosion_breaks_a_torus_into_smoking_pieces() {
    let mut e = Editor::default();
    collider(&mut e, "Ground", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    e.dispatch(Command::NewMesh).unwrap();
    let torus = e.scene.active().unwrap().id;
    {
        let item = e.scene.active_mut().unwrap();
        item.name = "Torus".into();
        item.mesh = torus_geometry(&TorusParameters {
            ring_radius: 0.6,
            cross_section: 0.2,
            ..TorusParameters::default()
        })
        .unwrap()
        .into();
        item.transform.translation = dvec3(0., 0.25, 0.);
    }
    ok(
        &mut e,
        &format!("operandi.physics.shatter item:{torus} pieces:24 seed:3"),
    );
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.force.add type:radial position:[0,0.2,0]",
    );
    let blast = e
        .scene
        .items
        .iter()
        .find(|i| i.physics_force().is_some())
        .unwrap()
        .id;
    for (frame, strength) in [(9, 0), (10, 4000), (12, 0)] {
        ok(
            &mut e,
            &format!(
                "operandi.key.add channel:{blast}:forceStrength frame:{frame} value:{strength}"
            ),
        );
    }
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.particles.add type:breaks position:[0,0.25,0]",
    );
    let dust = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    emitter_set(
        &mut e,
        m,
        &[
            "rate value:20",
            "speed value:3",
            "spread value:90",
            "lifetime value:2",
        ],
    );
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    let domain = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.1", "size value:[6,3,6]"] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{domain} attr:{set}"),
        );
    }
    let source = add_box(&mut e, "Dust Smoke", dvec3(0., 0.25, 0.), DVec3::splat(0.1));
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{source}"),
    );
    for set in [
        format!("emitFrom value:{dust}"),
        "radius value:0.08".into(),
        "inherit value:0.5".into(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.sourceSet item:{source} attr:{set}"),
        );
    }
    time_range(&mut e, 48);
    keep(&mut e, "torus-explosion");
    go_to(&mut e, 30);
    let pieces: Vec<u64> = (e.scene.items.iter())
        .filter(|i| i.physics_body().is_some() && i.name.starts_with("Torus"))
        .map(|i| i.id)
        .collect();
    assert!(pieces.len() >= 20, "{}", pieces.len());
    let spread = pieces
        .iter()
        .map(|&p| position(&e, p).length())
        .sum::<f64>()
        / pieces.len() as f64;
    assert!(spread > 1.2, "the pieces fly out: {spread}");
    assert!(!points(&e, dust).is_empty(), "dust where the glue broke");
}

/// A cigarette of sleeping grains burns down from its tip: a rule wakes
/// the grains the glowing tip reaches and they fall as ash, while smoke
/// rises from the tip.
#[test]
#[ignore = "slow: a minute or more in release, run with --ignored"]
fn a_cigarette_burns_down_to_ash() {
    let mut e = Editor::default();
    collider(
        &mut e,
        "Ashtray",
        dvec3(0., -0.01, 0.),
        dvec3(0.6, 0.02, 0.6),
    );
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.particles.add type:box position:[0,0.12,0]",
    );
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    emitter_set(
        &mut e,
        m,
        &[
            "size value:[0.1,0.006,0.006]",
            "rate value:0",
            "burst value:600",
            "start value:2",
            "end value:2",
            "lifetime value:0",
            "speed value:0",
            "value name:sleep value:1",
        ],
    );
    for set in ["radius value:0.003", "bounce value:0", "friction value:0.9"] {
        ok(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:{set}"),
        );
    }
    // The glowing tip runs from the right end to near the left end.
    let tip = add_box(&mut e, "Tip", dvec3(0.1, 0.12, 0.), DVec3::splat(0.012));
    for (frame, x) in [(1, 0.1), (120, -0.07)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{tip}:pos.X frame:{frame} value:{x}"),
        );
    }
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        &mut e,
        &format!(
            "operandi.physics.rule.add item:{solver} target:{s} when:\"near(Tip) < 0.012\" set:sleep to:0"
        ),
    );
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    let domain = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.01", "size value:[0.4,0.6,0.2]"] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{domain} attr:{set}"),
        );
    }
    let smoke = add_box(
        &mut e,
        "Tip Smoke",
        dvec3(0.1, 0.12, 0.),
        DVec3::splat(0.01),
    );
    for (frame, x) in [(1, 0.1), (120, -0.07)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{smoke}:pos.X frame:{frame} value:{x}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{smoke}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{smoke} attr:radius value:0.008"),
    );
    time_range(&mut e, 120);
    keep(&mut e, "cigarette");
    go_to(&mut e, 60);
    let pts = points(&e, s);
    assert!(pts.len() > 500);
    let tip_x = position(&e, tip).x;
    let fallen = pts.iter().filter(|p| p.y < 0.1).collect::<Vec<_>>();
    assert!(!fallen.is_empty(), "ash fell");
    assert!(
        fallen.iter().all(|p| p.x > tip_x - 0.03),
        "only burnt grains fell"
    );
    let unburnt = pts
        .iter()
        .filter(|p| p.x < tip_x - 0.03)
        .collect::<Vec<_>>();
    assert!(!unburnt.is_empty());
    assert!(
        unburnt.iter().all(|p| (p.y - 0.12).abs() < 0.01),
        "the rest stays whole"
    );
}
