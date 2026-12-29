//! #2889: zoomed far into empty space, the grid looks as it does further
//! out: no part of it is clipped away and its lines keep their width.
use crate::*;

/// How much a channel (0-255) may differ before a pixel counts as changed:
/// float rounding moves an antialiased line's edge a little.
const PIXEL_STEP: u8 = 12;
/// The share of changed pixels allowed.
const CHANGED_LIMIT: f64 = 0.01;

/// A Perspective view of an empty scene, its orbit centre at the origin and
/// `distance` away. `None` without a graphics device.
fn empty_view(distance: f64) -> Option<image::RgbaImage> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.camera.view = crate::camera::View::Perspective;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = distance;
    for _ in 0..3 {
        let _ = crate::tests::draw(&mut a, &ctx, vec2(600., 400.), vec![]);
    }
    let (_, [w, h], rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    let picture = image::RgbaImage::from_raw(w, h, rgba).unwrap();
    if let Some(dir) = std::env::var_os("OPERANDI_CLOSE_ZOOM_DIR") {
        let file = std::path::Path::new(&dir).join(format!("close-grid-{distance}.png"));
        picture.save(file).unwrap();
    }
    Some(picture)
}

/// The dynamic grid repeats every power of ten, so the closest zoom shows
/// the same picture as one 100,000 times further out.
#[test]
fn the_grid_looks_the_same_at_the_closest_zoom() {
    let (Some(far), Some(close)) = (empty_view(1.), empty_view(camera::MIN_DISTANCE)) else {
        println!("no graphics device; skipped");
        return;
    };
    let background = far.get_pixel(0, 0);
    assert!(far.pixels().any(|p| p != background), "no grid drawn");
    let changed = far
        .pixels()
        .zip(close.pixels())
        .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > PIXEL_STEP))
        .count();
    let share = changed as f64 / far.pixels().len() as f64;
    assert!(
        share < CHANGED_LIMIT,
        "{:.1}% of the picture changed",
        share * 100.
    );
}
