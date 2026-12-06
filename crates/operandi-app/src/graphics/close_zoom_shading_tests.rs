//! Tester report 2026-12-05 (Knut, macOS M2 Ultra): wheel-zooming right in
//! to a cube's corner turned its flat faces into grainy speckle. The fill
//! shader took each face's normal from the slope of the pixel's world
//! position, and that close up one pixel spans less than a float step of
//! a world position, so the slope was rounding noise. The slope now comes
//! from the position relative to the eye (gpu.rs `FillOut.rel`).
use crate::*;

/// Wheel-zoom steps toward the corner: each halves the distance to it, so
/// 20 steps run from the framed view down to the closest zoom
/// (`camera::MIN_SURFACE_DEPTH`).
const ZOOM_STEPS: usize = 20;
/// A pixel counts as speckle when it differs from both its right and lower
/// neighbours by more than this (0-255 per channel); a flat face's shading
/// doesn't change from pixel to pixel at all.
const SPECKLE_STEP: u8 = 6;
/// The share of speckled pixels allowed: the corner's three edges and its
/// point are a few thin lines (0.6% of the picture). Before the fix the
/// cube 50 m out was 4.4% speckle on a software GPU.
const SPECKLE_LIMIT: f64 = 0.01;

/// The share of speckled pixels in the picture of a cube's corner at the
/// closest wheel zoom, the cube `offset` from the origin (further out, a
/// world position's float steps are coarser). `None` without a graphics
/// device.
fn corner_speckle(offset: DVec3) -> Option<f64> {
    let state = crate::performance_tests::headless_gpu()?;
    let size = vec2(600., 400.);
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::cube_geometry(offset, DVec3::ONE)
        .unwrap()
        .into();
    a.run(Command::Mode(Mode::Vertex));
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    // Aim at a point on the corner's faces, a little off the corner, as a
    // wheel zoom under the pointer would.
    let corner = offset + DVec3::splat(0.5);
    a.camera.target = corner;
    let (eye, ..) = a.camera.basis();
    let hit = corner + (eye - corner).normalize() * 1e-7;
    for _ in 0..ZOOM_STEPS {
        a.camera.dolly_toward(hit, 0.5);
    }
    let (eye, ..) = a.camera.basis();
    assert!(
        (hit - eye).length() < 1e-3,
        "zoomed right in: {}",
        (hit - eye).length()
    );
    for _ in 0..3 {
        let _ = crate::tests::draw(&mut a, &ctx, size, vec![]);
    }
    let (_, [w, h], rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    if let Some(dir) = std::env::var_os("OPERANDI_CLOSE_ZOOM_DIR") {
        let file = std::path::Path::new(&dir).join(format!("close-zoom-{}.png", offset.x));
        image::RgbaImage::from_raw(w, h, rgba.clone())
            .unwrap()
            .save(file)
            .unwrap();
    }
    let (w, h) = (w as usize, h as usize);
    let px = |x: usize, y: usize| &rgba[(y * w + x) * 4..(y * w + x) * 4 + 3];
    let differs = |p: &[u8], q: &[u8]| p.iter().zip(q).any(|(a, b)| a.abs_diff(*b) > SPECKLE_STEP);
    let mut speckled = 0;
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let p = px(x, y);
            if differs(p, px(x + 1, y)) && differs(p, px(x, y + 1)) {
                speckled += 1;
            }
        }
    }
    Some(speckled as f64 / ((w - 1) * (h - 1)) as f64)
}

/// Knut's case: the default cube at the origin, zoomed right in to a
/// corner, shades its faces flat, not as speckle. Skips without a graphics
/// device.
#[test]
fn faces_shade_flat_zoomed_right_in_to_a_corner() {
    for offset in [DVec3::ZERO, DVec3::new(30., 20., -40.)] {
        let Some(share) = corner_speckle(offset) else {
            println!("no graphics device; skipped");
            return;
        };
        println!("cube at {offset}: {:.2}% speckled", share * 100.);
        assert!(
            share < SPECKLE_LIMIT,
            "cube at {offset}: {:.1}% of the picture is speckle",
            share * 100.
        );
    }
}
