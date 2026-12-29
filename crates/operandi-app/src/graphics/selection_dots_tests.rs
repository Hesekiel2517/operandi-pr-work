//! #2832: selected polygons show their own surface, a picture included,
//! between the dots of the selection fill (gpu/selection_dots.rs), as
//! SELECTED-FILL SFT-01 to SFT-05 measured them.
use crate::camera::View;
use crate::render::viewport_transparency_capture_tests::add_checker_cube;
use crate::view_display::{Overlay, Style};
use crate::*;
use operandi_core::Mode;

const SIZE: Vec2 = vec2(600., 400.);
/// The compared patch: this many pixels to each side of the middle, well
/// inside the cube's front face and over all four of its squares.
const HALF: u32 = 40;
/// A picture may come back a step off after blending.
const ROUNDING: u8 = 1;

/// The checker cube from the front in Polygons mode, or nothing where there
/// is no graphics device. Also its front polygon.
fn checker_cube() -> Option<(Operandi, Context, u32)> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    add_checker_cube(&mut a);
    a.display.settings.drawing.grid = false;
    a.display.settings.drawing.grid_axes = false;
    a.display.settings.drawing.work_plane = crate::view::view_display::WorkPlaneShow::Never;
    a.display.settings.active.overlay = Overlay::None;
    let id = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(id));
    a.run(Command::Mode(Mode::Polygon));
    a.camera.view = View::Front;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 5.;
    let mesh = &a.editor.scene.items[0].mesh;
    let front = (0..mesh.faces.len()).find(|&f| mesh.normal(f).z > 0.9)?;
    Some((a, ctx, front as u32))
}

/// The middle patch, each pixel with whether SFT-01 (or SFT-05) lights it.
fn patch(a: &mut Operandi, ctx: &Context) -> Vec<(bool, [u8; 3])> {
    for _ in 0..3 {
        crate::tests::draw(a, ctx, SIZE, vec![]);
    }
    let (_, [w, h], rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    if let Ok(dir) = std::env::var("OPERANDI_CAPTURE_DIR") {
        let style = a.display.settings.active.style;
        let name = format!(
            "dots-{style:?}-{}.png",
            a.editor.scene.selection.faces.len()
        );
        let file = std::path::Path::new(&dir).join(name);
        let _ = image::save_buffer(file, &rgba, w, h, image::ColorType::Rgba8);
    }
    let chess = a.display.settings.active.style == Style::Advanced;
    let (cx, cy) = (w / 2, h / 2);
    (cy - HALF..cy + HALF)
        .flat_map(|y| (cx - HALF..cx + HALF).map(move |x| (x, y)))
        .map(|(x, y)| {
            let lit = if chess {
                (x + y) % 2 == 0
            } else {
                (x + 2 * (y % 2)) % 4 == 0
            };
            let i = ((y * w + x) * 4) as usize;
            (lit, [rgba[i], rgba[i + 1], rgba[i + 2]])
        })
        .collect()
}

fn select(a: &mut Operandi, polygons: &[u32]) {
    a.editor.scene.selection.faces = polygons.to_vec().into();
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= ROUNDING)
}

/// Draws the patch with nothing and with `polygons` selected: the dots have
/// the fill colour at `strength`, every other pixel is as it was.
fn dots_over_the_surface(a: &mut Operandi, ctx: &Context, polygons: &[u32], strength: f32) {
    let style = a.display.settings.active.style;
    select(a, &[]);
    let plain = patch(a, ctx);
    select(a, polygons);
    let marked = patch(a, ctx);
    let fill = theme::viewport::selection_fill();
    let fill = [fill.r(), fill.g(), fill.b()];
    for (i, (&(lit, before), &(_, after))) in plain.iter().zip(&marked).enumerate() {
        let want = if lit {
            std::array::from_fn(|c| {
                let (from, to) = (f32::from(before[c]), f32::from(fill[c]));
                (from + (to - from) * strength).round() as u8
            })
        } else {
            before
        };
        assert!(
            near(after, want),
            "{style:?}, {polygons:?}, pixel {i} (dot: {lit}): {after:?} for {want:?}"
        );
    }
}

#[test]
fn the_picture_shows_between_the_dots_in_every_style() {
    let Some((mut a, ctx, front)) = checker_cube() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let all: Vec<u32> = (0..6).collect();
    for style in Style::ALL {
        a.display.settings.active.style = style;
        // One polygon, and every one: that goes to the card another way.
        dots_over_the_surface(&mut a, &ctx, &[front], 1.);
        dots_over_the_surface(&mut a, &ctx, &all, 1.);
    }
    // The comparison is of a picture, not of one plain colour.
    a.display.settings.active.style = Style::Texture;
    select(&mut a, &[front]);
    let seen: Vec<u8> = patch(&mut a, &ctx)
        .into_iter()
        .filter(|(lit, _)| !lit)
        .map(|(_, c)| c[0])
        .collect();
    assert!(seen.iter().any(|&v| v < 15) && seen.iter().any(|&v| v > 100));
}

#[test]
fn selection_fill_opacity_sets_how_strong_the_dots_are() {
    let Some((mut a, ctx, front)) = checker_cube() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    a.display.settings.active.style = Style::Texture;
    for (percent, strength) in [(50, 0.5), (0, 0.), (100, 1.)] {
        a.selection_preferences.selection_fill_opacity = percent;
        dots_over_the_surface(&mut a, &ctx, &[front], strength);
    }
    a.display.settings.drawing.selected_filling = false;
    dots_over_the_surface(&mut a, &ctx, &[front], 0.);
}

/// A subdivided mesh draws from patches on the graphics card.
#[test]
fn a_subdivided_mesh_shows_its_picture_too() {
    let Some((mut a, ctx, front)) = checker_cube() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    crate::subd_gpu::set_min_pieces(0);
    a.run(Command::ToggleSubdivision(
        operandi_core::subdivision::Toggle::Subdivision,
    ));
    // Rounded, it is smaller: closer up it fills the patch again.
    a.camera.distance = 2.5;
    for style in [Style::Texture, Style::Advanced] {
        a.display.settings.active.style = style;
        dots_over_the_surface(&mut a, &ctx, &[front], 1.);
        dots_over_the_surface(&mut a, &ctx, &[0, 1, 2, 3, 4, 5], 1.);
    }
    crate::subd_gpu::set_min_pieces(operandi_core::subdivision::PATCH_MIN_PIECES);
}

/// Item mode's Style highlight covers the whole item, as before.
#[test]
fn a_whole_selected_item_still_fills() {
    let Some((mut a, ctx, _)) = checker_cube() else {
        eprintln!("skipped: no graphics device");
        return;
    };
    a.selection_preferences.item_highlight =
        crate::settings::selection_preferences::ItemHighlight::Style;
    a.display.settings.active.style = Style::Texture;
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(id));
    let filled = patch(&mut a, &ctx);
    assert!(
        filled.iter().all(|&(_, c)| c == filled[0].1),
        "one even colour"
    );
}
