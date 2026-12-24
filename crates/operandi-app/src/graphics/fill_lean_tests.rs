//! A slim fill's lean outputs (gpu.rs `vs_fill_lean`) draw what its full
//! outputs (`vs_fill_slim`) drew.

use crate::*;

/// The first view's picture of a dense wavy grid (slim: nothing but
/// positions, normals and colours) after `setup`, with the lean outputs or
/// the full ones.
fn picture(setup: &dyn Fn(&mut Operandi), full: bool) -> Option<Vec<u8>> {
    let state = crate::performance_tests::headless_gpu()?;
    gpu::FULL_FILL_TRIAL.set(full);
    let made = gpu::ViewportGpu::new(state);
    gpu::FULL_FILL_TRIAL.set(false);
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

/// Every shading style, with the item selected, with nothing selected and
/// with its polygons selected: the same picture either way.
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
        // Nothing selected: the mesh draws in the inactive look.
        scenes.push((
            format!("{style:?}, nothing selected"),
            Box::new(move |a| {
                a.display.settings.active.style = style;
                a.display.settings.inactive.style = style;
                a.run(Command::Mode(Mode::Item));
                a.editor.scene.select_item(None);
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
        let apart = lean
            .chunks(4)
            .zip(full.chunks(4))
            .filter(|(p, q)| p != q)
            .count();
        println!("LEAN {name}: {apart} pixels differ, by at most {most:?}/255");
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

/// A big mesh and a Mesh Instance of it, nothing selected (the scene of
/// shared_geometry_tests.rs): the same picture either way.
#[test]
fn lean_outputs_draw_a_mesh_and_its_instance_the_same() {
    use crate::graphics::shared_geometry_tests as shared;
    let draw = |full: bool| {
        gpu::FULL_FILL_TRIAL.set(full);
        let made = shared::app(1).map(|(mut a, ctx, ..)| shared::picture(&mut a, &ctx));
        gpu::FULL_FILL_TRIAL.set(false);
        made
    };
    let (Some(lean), Some(full)) = (draw(false), draw(true)) else {
        println!("no graphics device");
        return;
    };
    let most = lean.iter().zip(&full).map(|(p, q)| p.abs_diff(*q)).max();
    let apart = lean
        .chunks(4)
        .zip(full.chunks(4))
        .filter(|(p, q)| p != q)
        .count();
    println!("LEAN mesh and instance: {apart} pixels differ, by at most {most:?}/255");
    assert_eq!(most, Some(0), "{apart} pixels differ");
    assert!(full.chunks(4).any(|p| p[3] > 0), "nothing drawn");
}
