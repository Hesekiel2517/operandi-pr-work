//! A slim fill's lean outputs (gpu.rs `vs_fill_lean`) draw what its full
//! outputs (`vs_fill_slim`) drew.

use crate::*;

/// The first view's picture of a dense wavy grid (slim: nothing but
/// positions, normals and colours) after `setup`, with the lean outputs or
/// the full ones.
fn picture(setup: &dyn Fn(&mut Operandi), full: bool) -> Option<Vec<u8>> {
    let state = crate::performance_tests::headless_gpu()?;
    gpu::FULL_FILL_TRIAL.store(full, std::sync::atomic::Ordering::Relaxed);
    let made = gpu::ViewportGpu::new(state);
    gpu::FULL_FILL_TRIAL.store(false, std::sync::atomic::Ordering::Relaxed);
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(made);
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        crate::graphics::drawing_equivalence_tests::wavy(60).into();
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    setup(&mut a);
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, vec2(900., 600.), vec![]);
    }
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views.into_iter().next().map(|(_, _, rgba)| rgba)
}

/// What readies a scene for its picture.
type Setup = Box<dyn Fn(&mut Operandi)>;

/// Every shading style, the item selected and its polygons selected: the
/// same picture either way.
#[test]
fn lean_outputs_draw_the_same_pictures() {
    use crate::view_display::Style;
    let styles = [
        Style::Solid,
        Style::Shaded,
        Style::Gooch,
        Style::Cel,
        Style::Advanced,
    ];
    let mut scenes: Vec<(String, Setup)> = Vec::new();
    for style in styles {
        scenes.push((
            format!("{style:?}, item mode"),
            Box::new(move |a| {
                a.display.settings.active.style = style;
                a.run(Command::Mode(Mode::Item));
            }),
        ));
        scenes.push((
            format!("{style:?}, polygon mode, all selected"),
            Box::new(move |a| {
                a.display.settings.active.style = style;
                a.run(Command::Mode(Mode::Polygon));
                a.execute("select.all");
            }),
        ));
    }
    for (name, setup) in &scenes {
        let (Some(lean), Some(full)) = (
            picture(setup.as_ref(), false),
            picture(setup.as_ref(), true),
        ) else {
            println!("no graphics device");
            return;
        };
        let most = lean.iter().zip(&full).map(|(p, q)| p.abs_diff(*q)).max();
        // Advanced lights from the world position, which the lean outputs
        // rebuild from the eye-relative one: a float step apart, so a
        // pixel may round one step of 255 the other way.
        let allowed = u8::from(name.starts_with("Advanced"));
        assert!(
            most <= Some(allowed),
            "{name}: pictures differ by {most:?}/255"
        );
        assert!(full.chunks(4).any(|p| p[3] > 0), "{name}: nothing drawn");
    }
}
