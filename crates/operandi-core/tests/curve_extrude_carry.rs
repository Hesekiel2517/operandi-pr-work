//! Extrude / clone along a curve, spec v1.2 (2026-12-05): the frame is
//! carried step by step on curves that leave a plane (EC-28), the live
//! ops' starting values (EC-29) and the live op's Invert, which doesn't
//! depend on the source's facing (EC-30b).
use glam::DVec3;
use operandi_core::curve_ops::{CurveCloneOp, CurveExtrudeOp, PenCloneOp};
use operandi_core::path_tools::{self, PathKind, PathTool};
use operandi_core::*;
use serde_json::json;

use crate::mesh_stack_tools::{add, ok, quad, with_base};

/// Degrees between two directions.
fn degrees(a: DVec3, b: DVec3) -> f64 {
    a.normalize().angle_between(b.normalize()).to_degrees()
}

/// A Curve path that runs +X, then turns to +Y, then to +Z, each run
/// 3 m long with short bends, so the far end heads up +Z.
fn bent() -> PathTool {
    let mut t = PathTool::default();
    t.curve.points = vec![
        DVec3::ZERO,
        DVec3::new(1., 0., 0.),
        DVec3::new(2., 0., 0.),
        DVec3::new(3., 0., 0.),
        DVec3::new(3., 1., 0.),
        DVec3::new(3., 2., 0.),
        DVec3::new(3., 3., 0.),
        DVec3::new(3., 3., 1.),
        DVec3::new(3., 3., 2.),
        DVec3::new(3., 3., 3.),
    ];
    t.curve.by_length = true;
    t.steps.number = 60;
    t.steps.start_at_source = true;
    t
}

/// A 0.2 m quad at the origin facing +X; one edge runs along +Y.
fn quad_facing_x() -> Mesh {
    let mut m = quad();
    for v in &mut m.vertices {
        *v = DVec3::new(v.y, v.x, v.z);
    }
    m
}

#[test]
fn ec28_the_frame_is_carried_step_by_step_round_bends_that_leave_a_plane() {
    for align_normal in [false, true] {
        let mut t = bent();
        t.steps.align_to_normal = align_normal;
        let copies = path_tools::clone_transforms(&quad_facing_x(), &[0], &t).unwrap();
        let last = copies.last().unwrap();
        // Facing +X at the start, it faces +Z at the end ...
        let facing = last.transform_vector3(DVec3::X);
        assert!(degrees(facing, DVec3::Z) < 3., "{align_normal}: {facing}");
        // ... and the edge that ran +Y points -X after the X-to-Y bend and
        // still -X after the Y-to-Z one. The smallest turn straight from
        // +X to +Z would leave it on +Y.
        let edge = last.transform_vector3(DVec3::Y);
        assert!(degrees(edge, -DVec3::X) < 3., "{align_normal}: {edge}");
        let middle = copies[copies.len() / 2].transform_vector3(DVec3::Y);
        assert!(degrees(middle, -DVec3::X) < 3., "{align_normal}: {middle}");
    }
}

#[test]
fn ec28_a_helix_gets_no_twist_about_the_curve() {
    // Two turns, radius 1, rising 1.5 m a turn.
    let mut t = PathTool::default();
    t.curve.points = (0..=32)
        .map(|k| {
            let a = k as f64 / 16. * std::f64::consts::TAU;
            DVec3::new(a.cos(), k as f64 * 1.5 / 16., a.sin())
        })
        .collect();
    t.curve.by_length = true;
    t.steps.number = 200;
    t.steps.start_at_source = true;
    t.steps.align_to_normal = true;
    let path = path_tools::sections(&t, false).unwrap();
    let copies = path_tools::clone_transforms(&quad(), &[0], &t).unwrap();
    // Rotation-minimising: between neighbours a direction square to the
    // path turns only as much as the path itself bends there.
    // The source is the first copy (CC-Q3): copy k sits on section k + 1.
    assert_eq!(copies.len() + 1, path.len());
    let across = |k: usize| copies[k].transform_vector3(DVec3::X).normalize();
    for k in 1..copies.len() {
        let bend = degrees(path[k].tangent, path[k + 1].tangent);
        let turn = degrees(across(k - 1), across(k));
        assert!(turn <= bend + 1e-6, "{k}: {turn} > {bend}");
    }
}

#[test]
fn ec29_new_live_ops_start_with_their_own_values() {
    for op in [
        CurveExtrudeOp::default().0,
        CurveCloneOp::default().0,
        PenCloneOp::default().0,
    ] {
        // Start at Source off, Cap Start on, Invert off, Align to Normal on.
        assert!(!op.local && op.cap0 && !op.flip && op.align_normal);
        assert!(op.align && op.cap1 && op.number == 24 && !op.auto);
    }
    // The direct tool keeps the buttons' values (set by its presets) and
    // Align to Normal off.
    let t = PathTool::default();
    assert!(!t.steps.align_to_normal && t.steps.align_to_path);
}

/// Whether every polygon of `m` faces away from the axis of a tube up +Y
/// from y 0 to 2 (caps judged from its middle).
fn faces_out(m: &Mesh) -> Vec<bool> {
    (0..m.faces.len())
        .filter(|&f| !m.is_polyline(f))
        .map(|f| {
            let n = m.faces[f].vertices.len() as f64;
            let c = m.faces[f]
                .vertices
                .iter()
                .map(|&v| m.vertices[v as usize])
                .sum::<DVec3>()
                / n;
            let from = if c.y.abs() < 1e-6 || (c.y - 2.).abs() < 1e-6 {
                c - DVec3::new(0., 1., 0.)
            } else {
                DVec3::new(c.x, 0., c.z)
            };
            m.normal(f).dot(from) > 0.
        })
        .collect()
}

/// A straight Curve path up +Y, 0 to 2 m, both caps.
fn up_y() -> PathTool {
    let mut t = PathTool::default();
    t.curve.kind = PathKind::Curve;
    t.curve.points = vec![DVec3::ZERO, DVec3::Y, DVec3::new(0., 2., 0.)];
    t.curve.by_length = true;
    t.steps.number = 4;
    t.steps.start_at_source = true;
    t.sweep.cap_start = true;
    t.sweep.cap_end = true;
    t
}

/// The quad facing +Y (with the path) or, reversed, -Y (against it).
fn quad_facing(along: bool) -> Mesh {
    let mut m = quad();
    if !along {
        m.faces[0].vertices.reverse();
    }
    m
}

#[test]
fn ec30b_the_live_ops_invert_ignores_which_way_the_source_faces() {
    for along in [true, false] {
        for align_normal in [false, true] {
            for invert in [false, true] {
                let mut t = up_y();
                t.sweep.facing_free = true;
                t.sweep.invert = invert;
                t.steps.align_to_normal = align_normal;
                let r = path_tools::sweep_geometry(&quad_facing(along), &[0], &t).unwrap();
                let out = faces_out(&r.mesh);
                assert_eq!(out.len(), 4 * 4 + 2);
                // Off: an inside-out tube; on: a normal solid.
                assert!(
                    out.iter().all(|&o| o == invert),
                    "along {along}, align {align_normal}, invert {invert}: {out:?}"
                );
            }
        }
    }
}

#[test]
fn the_buttons_invert_still_follows_the_sources_winding() {
    // CX-Q5: Invert on keeps the winding, so a source facing back along
    // the path makes an inside-out tube.
    let mut t = up_y();
    t.sweep.invert = true;
    let along = path_tools::sweep_geometry(&quad_facing(true), &[0], &t).unwrap();
    assert!(faces_out(&along.mesh).iter().all(|&o| o));
    let against = path_tools::sweep_geometry(&quad_facing(false), &[0], &t).unwrap();
    assert!(faces_out(&against.mesh).iter().all(|&o| !o));
}

#[test]
fn ec30b_a_new_live_op_sweeps_inside_out_until_invert_is_ticked() {
    for along in [true, false] {
        for invert in [None, Some(true)] {
            let (mut e, id) = with_base(quad_facing(along));
            let mut values = json!({ "points": [[0., 0., 0.], [0., 1., 0.], [0., 2., 0.]],
                                     "number": 4, "byLength": true });
            if let Some(on) = invert {
                values["flip"] = json!(on);
            }
            add(&mut e, id, "curve.extrude.item", values);
            let m = ok(&e, id);
            let out = faces_out(&m);
            assert_eq!(out.len(), 4 * 4 + 2, "{along} {invert:?}");
            let want = invert.unwrap_or(false);
            assert!(
                out.iter().all(|&o| o == want),
                "{along} {invert:?}: {out:?}"
            );
        }
    }
}
