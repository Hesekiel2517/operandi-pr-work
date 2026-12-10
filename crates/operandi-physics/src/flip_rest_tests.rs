//! Rest layers on the FLIP liquid: turning is no distortion, a layer is
//! re-anchored at the limit and the layers stay apart, liquid that only
//! moves keeps its rest positions, a dam break re-anchors where it
//! stretches with the blend never empty, and rest runs resume exactly and
//! save (with format 2 files still read).

use std::sync::atomic::AtomicBool;

use crate::flip_tests::{busy, bytes, dam, liquid, run, scene, tank};
use crate::opsim::{FLIPS_FORMAT_NO_INTERIOR, FLIPS_FORMAT_NO_REST, flip_frames};
use crate::opsim_tests::scratch;
use crate::rest::{advance, strain_rate};
use crate::*;

fn layers() -> RestLayers {
    RestLayers {
        layers: 3,
        max_distortion: 0.6,
    }
}

#[test]
fn turning_is_no_distortion_and_stretching_is() {
    let spin = [0.0, -2.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(strain_rate(&spin), 0.0);
    let stretch = [3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert!((strain_rate(&stretch) - 3.0).abs() < 1.0e-6);
}

#[test]
fn a_layer_is_anchored_again_at_the_limit_and_the_layers_stay_apart() {
    let s = layers();
    let mut rest = vec![[0.0; 3]; 3];
    let mut distortion: Vec<f32> = (0..3).map(|k| s.start_distortion(k)).collect();
    let stretch = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    // 0.25 of distortion: the layer that started at 0.4 passes 0.6.
    advance(
        &s,
        &mut rest,
        &mut distortion,
        [5.0, 0.0, 0.0],
        &stretch,
        0.25,
    );
    assert_eq!(rest, vec![[0.0; 3], [0.0; 3], [5.0, 0.0, 0.0]]);
    let want = [0.25, 0.45, 0.05];
    for (d, w) in distortion.iter().zip(want) {
        assert!((d - w).abs() < 1.0e-5, "{distortion:?}");
    }
    // Three layers spread over the limit always weigh something together.
    let total: f32 = distortion.iter().map(|&d| rest_weight(d, &s)).sum();
    assert!(total > 0.5, "{total}");
    assert_eq!(rest_weight(0.3, &RestLayers { layers: 1, ..s }), 1.0);
}

#[test]
fn liquid_that_only_moves_keeps_its_rest_positions() {
    let mut desc = tank();
    desc.domain_max = [2.0, 0.5, 0.25];
    desc.closed_walls = [false; 6];
    desc.collide = false;
    desc.rest = Some(layers());
    desc.fills.push(FlipFill {
        shape: FlipShape::Box {
            half_extents: [0.1; 3],
        },
        frame: Pose::at([0.4, 0.25, 0.125]),
        velocity: [1.0, 0.0, 0.0],
    });
    let mut setup = scene(desc, 6);
    setup.settings.gravity = [0.0; 3];
    let sim = run(setup, 6);
    let start = liquid(&sim, 2);
    let end = liquid(&sim, 6);
    assert_eq!(end.rest_layers(), 3);
    assert_eq!(end.rest, start.rest, "nothing was re-anchored");
    let moved = end.positions[0][0] - end.rest[0][0];
    assert!(moved > 0.1, "the liquid moved away from its rest: {moved}");
}

#[test]
fn a_dam_break_re_anchors_where_it_stretches_and_the_blend_never_empties() {
    let mut desc = dam();
    desc.rest = Some(layers());
    let sim = run(scene(desc, 18), 18);
    let end = liquid(&sim, 18);
    assert!(end.is_consistent());
    assert_eq!(end.rest_layers(), 3);
    let s = layers();
    let mut anchored = 0;
    for i in 0..end.len() {
        let span = 3 * i..3 * i + 3;
        let d = &end.rest_distortion[span.clone()];
        assert!(
            d.iter().all(|&x| (0.0..s.max_distortion).contains(&x)),
            "{d:?}"
        );
        let total: f32 = d.iter().map(|&x| rest_weight(x, &s)).sum();
        assert!(total > 0.5, "particle {i}: {d:?}");
        let first = liquid(&sim, 1);
        if end.rest[span.clone()] != first.rest[span] {
            anchored += 1;
        }
    }
    assert!(
        anchored > end.len() / 4,
        "the flow re-anchored layers: {anchored}"
    );
}

#[test]
fn rest_runs_resume_bit_for_bit_and_stay_out_of_the_setup_unset() {
    let json = serde_json::to_string(&dam()).unwrap();
    assert!(!json.contains("rest"));
    let with_rest = || {
        let mut setup = busy();
        setup.flips[0].rest = Some(layers());
        setup
    };
    let straight = run(with_rest(), 12);
    assert!(!liquid(&straight, 12).rest.is_empty());
    let dir = scratch("flip-rest-resume");
    let path = dir.join("rest.opsim");
    run(with_rest(), 7).save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, with_rest()).unwrap();
    loaded
        .advance_to(12, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=12), bytes(&straight, 1..=12));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn format_2_liquid_chunks_still_read() {
    let frame = FlipFrame {
        flip: FlipId(3),
        ids: vec![0],
        positions: vec![[1.0, 2.0, 3.0]],
        velocities: vec![[0.5; 3]],
        affine: vec![[0.25; 9]],
        rest: Vec::new(),
        rest_distortion: Vec::new(),
        next_id: 1,
        particle_volume: 0.25,
        voxel_size: 0.5,
        ..FlipFrame::default()
    };
    // Format 2's layout: the same fields, without the rest layers.
    let old = (
        frame.flip,
        frame.ids.clone(),
        frame.positions.clone(),
        frame.velocities.clone(),
        frame.affine.clone(),
        frame.next_id,
        frame.particle_volume,
        frame.voxel_size,
    );
    let body = postcard::to_stdvec(&vec![(2i32, vec![old])]).unwrap();
    let read = flip_frames(FLIPS_FORMAT_NO_REST, &body).unwrap().unwrap();
    assert_eq!(read, vec![(2, vec![frame])]);
}

#[test]
fn format_3_liquid_chunks_still_read() {
    let frame = FlipFrame {
        flip: FlipId(3),
        ids: vec![0],
        positions: vec![[1.0, 2.0, 3.0]],
        velocities: vec![[0.5; 3]],
        affine: vec![[0.25; 9]],
        rest: vec![[1.0, 2.0, 3.0]],
        rest_distortion: vec![0.5],
        next_id: 1,
        particle_volume: 0.25,
        voxel_size: 0.5,
        ..FlipFrame::default()
    };
    // Format 3's layout: the same fields, without the narrow band's.
    let old = (
        frame.flip,
        frame.ids.clone(),
        frame.positions.clone(),
        frame.velocities.clone(),
        frame.affine.clone(),
        frame.rest.clone(),
        frame.rest_distortion.clone(),
        frame.next_id,
        frame.particle_volume,
        frame.voxel_size,
    );
    let body = postcard::to_stdvec(&vec![(2i32, vec![old])]).unwrap();
    let read = flip_frames(FLIPS_FORMAT_NO_INTERIOR, &body)
        .unwrap()
        .unwrap();
    assert_eq!(read, vec![(2, vec![frame])]);
}
