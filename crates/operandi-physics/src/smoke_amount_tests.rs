//! A puff of smoke keeps its amount as it rolls up into a ring
//! (smoke_advect.rs `corrected`): the MacCormack correction falls back to
//! the plain semi-Lagrangian value where it would leave the range the
//! forward step read, instead of being clamped to that range, which lifted
//! every undershoot at the puff's edge and made the smoke grow by itself.

use crate::smoke_advect::corrected;
use crate::smoke_tests::{run, scene, smoke};
use crate::*;

/// A puff blown up out of a 4 cm ball (1.25 cm voxels) for three frames, without heat,
/// weight, fading or gravity: nothing but the moving air changes its
/// amount.
fn puff() -> SimSetup {
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.04 },
        Pose::at([0.0, 0.1, 0.0]),
    );
    source.density = 30.0;
    source.temperature = 0.0;
    source.velocity = [0.0, 1.5, 0.0];
    source.end = 3;
    let mut desc = SmokeDesc::new(SmokeId(1), [-0.15, 0.0, -0.15], [0.15, 0.9, 0.15], 0.0125);
    desc.sources.push(source);
    desc.heat_lift = 0.0;
    desc.density_weight = 0.0;
    let mut setup = scene(desc, 30);
    setup.settings.gravity = [0.0; 3];
    setup
}

#[test]
fn a_puff_keeps_its_amount_as_it_rolls_into_a_ring() {
    let sim = run(puff(), 30);
    let after_source = smoke(&sim, 4).total(SmokeChannel::Density);
    let later = smoke(&sim, 30).total(SmokeChannel::Density);
    assert!(after_source > 0.0);
    // Semi-Lagrangian advection isn't conservative: the thin ring blurs a
    // little away (about 13 % here). But it must not grow: clamping grew
    // this puff by 10 %, and a finer one by over 20 %.
    let change = later / after_source - 1.0;
    assert!(
        (-0.2..0.01).contains(&change),
        "changed by {:+.1} %",
        100.0 * change
    );
}

#[test]
fn the_correction_falls_back_where_it_leaves_the_range() {
    // Inside the range: sharpened by half the round trip's error.
    assert_eq!(corrected(1.0, 2.0, 1.5, (0.5, 2.0)), 1.25);
    // Below or above it: the forward value, not the range's edge.
    assert_eq!(corrected(0.2, 0.0, 1.0, (0.0, 1.0)), 0.2);
    assert_eq!(corrected(0.9, 2.0, 0.0, (0.0, 1.0)), 0.9);
}
