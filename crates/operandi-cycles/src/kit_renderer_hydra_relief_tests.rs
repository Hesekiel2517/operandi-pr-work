//! Bump and displacement in Storm: how much the light on a bumped face
//! changes, and how far a displaced one reaches. Skipped where the Hydra
//! helper isn't built (kit_renderer_hydra_tests.rs).
use super::kit_renderer_hydra_tests::{built_kit, lit_cube, storm, temp, view};
use super::*;
use std::sync::Arc;

const SIZE: [u32; 2] = [160, 120];

/// The lit cube, all matt, drawn by Storm with `relief` set on its
/// surface.
fn cube(tag: &str, relief: impl Fn(&mut Principled)) -> Option<Image> {
    let kits = built_kit()?;
    let dir = temp(tag);
    let e = lit_cube();
    let mut meshes = scene_meshes(&e.scene).unwrap();
    for m in &mut meshes {
        let p = m.principled.get_or_insert_with(|| Arc::new(matt()));
        *p = Arc::new(matt());
        relief(Arc::make_mut(p));
    }
    let settings = final_settings(&e.scene, SIZE[0], SIZE[1], view(), &[]);
    let names = vec!["combined".to_owned()];
    let control = RenderControl::default();
    let image = kit_renderer::render(
        &storm(&kits, &dir.join("caches")),
        snapshot::prepare(&e.scene, &meshes, &settings, &names),
        &meshes,
        &settings,
        None,
        &control,
    )
    .unwrap();
    let notes = control.notes();
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("bump") || n.contains("isplace")),
        "{notes:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    Some(image)
}

fn matt() -> Principled {
    let tree = operandi_core::shader_tree::ShaderTree::default();
    let ctx = operandi_core::shader_eval::Context {
        item: 0,
        ancestors: &[],
        material: operandi_core::material::DEFAULT_MATERIAL,
        part: None,
        sets: &[],
        locators: &[],
    };
    let mut p = tree.evaluate(&ctx).principled();
    p.inputs = vec![
        (Input::BaseColor, Expr::Const([0.6; 3])),
        (Input::SpecularIorLevel, Expr::scalar(0.)),
    ];
    p
}

/// The brightness in the middle of the cube's front face.
fn middle(image: &Image) -> f32 {
    let [w, h] = SIZE.map(|s| s as usize);
    let mut sum = 0.;
    for y in h / 2 - 5..h / 2 + 5 {
        for x in w / 2 - 5..w / 2 + 5 {
            sum += image.rgba[(y * w + x) * 4];
        }
    }
    sum / 100.
}

#[test]
fn storm_tilts_a_bumped_face_by_its_slope_in_metres() {
    let Some(flat) = cube("bump-flat", |_| {}) else {
        return;
    };
    // A height that climbs `slope` metres a metre along X: how far it is
    // to a point well to the left. The cube has no UVs.
    let climbing = |slope: f64| {
        move |p: &mut Principled| {
            let along = Expr::DistanceTo([-40., 0., 0.]);
            p.bump = Some(Expr::times(along, Expr::scalar(slope)));
        }
    };
    // lit_cube's light, seen from the face.
    let turn = glam::DQuat::from_euler(
        glam::EulerRot::ZYX,
        0.,
        30f64.to_radians(),
        -50f64.to_radians(),
    );
    let light = turn * DVec3::Z;
    for slope in [0.3, -0.3, 0.8] {
        let bumped = cube("bump", climbing(slope)).unwrap();
        let normal = DVec3::new(-slope, 0., 1.).normalize();
        let want = (normal.dot(light) / light.z) as f32;
        let got = middle(&bumped) / middle(&flat);
        assert!((got - want).abs() < 0.03 * want, "{slope}: {got} {want}");
    }
}

#[test]
fn storm_draws_a_displaced_cube_where_its_surface_went() {
    let Some(flat) = cube("displaced-not", |_| {}) else {
        return;
    };
    let moved = cube("displaced", |p| {
        p.displacement = Some(Expr::scalar(0.25));
    })
    .unwrap();
    // How far the lit cube (black around it) reaches to the right of the
    // picture's middle and above it, in pixels.
    let reach = |i: &Image| {
        let [w, h] = SIZE.map(|s| s as usize);
        let lit = |x: usize, y: usize| i.rgba[(y * w + x) * 4] > 0.01;
        [
            (w / 2..w).filter(|&x| lit(x, h / 2)).count() as f64,
            (0..h / 2).filter(|&y| lit(w / 2, y)).count() as f64,
        ]
    };
    // Its right and top sides: 0.5 m out, then 0.75 m, 3.5 m away.
    let pixels = |out: f64| out / 3.5 * f64::from(SIZE[1]) / 2. / view().half_height_tan;
    for (image, out) in [(&flat, 0.5), (&moved, 0.75)] {
        for got in reach(image) {
            assert!((got - pixels(out)).abs() < 1.5, "{got} {}", pixels(out));
        }
    }
}
