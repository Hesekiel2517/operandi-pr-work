//! Polygon Bevel with Auto Weld, several Segments and Inset Range together
//! (wiring sweep 2026-12-01). It crashed whenever the selection had an
//! interior point and the bevel moved inward. Inner rings only place the region's border
//! points, so the weld bookkeeping must not look up the interior ones.
use glam::DVec3;
use operandi_core::*;

/// Points per side of the test grid (a 3 x 3 grid of quads).
const GRID_POINTS_PER_SIDE: u32 = 4;
/// The four middle-left quads of the grid share one interior point.
const SELECTED_QUADS: [u32; 4] = [0, 1, 3, 4];
const SEGMENTS: u32 = 2;
const INSET_RANGE: f64 = 1.;
const SHIFT: f64 = 0.1;
const INSET: f64 = 0.1;

fn grid() -> Mesh {
    let n = GRID_POINTS_PER_SIDE;
    let vertices = (0..n)
        .flat_map(|y| (0..n).map(move |x| DVec3::new(x as f64, y as f64, 0.)))
        .collect();
    let faces = (0..n - 1)
        .flat_map(|y| (0..n - 1).map(move |x| (x, y)))
        .map(|(x, y)| {
            let at = |dx, dy| (y + dy) * n + x + dx;
            Face {
                vertices: vec![at(0, 0), at(1, 0), at(1, 1), at(0, 1)],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect();
    Mesh {
        vertices,
        faces,
        ..Default::default()
    }
}

fn options() -> BevelOptions {
    BevelOptions {
        auto_weld: true,
        segments: SEGMENTS,
        inset_range: INSET_RANGE,
        ..Default::default()
    }
}

#[test]
fn auto_weld_with_segments_and_inset_range_does_not_panic() {
    let source = grid();
    source.validate().unwrap();
    let result = std::panic::catch_unwind(|| {
        bevel_geometry(
            &source,
            &SELECTED_QUADS,
            SHIFT,
            INSET,
            true,
            &options(),
            None,
        )
    });
    let outcome = result.expect("Polygon Bevel panicked");
    // A refusal is allowed (the weld may judge the ring invalid); a panic is not.
    if let Ok(beveled) = outcome {
        beveled.mesh.validate().unwrap();
    }
}

#[test]
fn auto_weld_with_segments_and_no_inset_range_does_not_panic() {
    let source = grid();
    let options = BevelOptions {
        inset_range: 0.,
        ..options()
    };
    let beveled =
        bevel_geometry(&source, &SELECTED_QUADS, SHIFT, INSET, true, &options, None).unwrap();
    beveled.mesh.validate().unwrap();
    // Every source polygon stays, plus the side bands.
    assert!(beveled.mesh.faces.len() > source.faces.len());
}
