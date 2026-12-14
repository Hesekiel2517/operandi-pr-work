//! Viewport colour management (Advanced viewport §6, gpu/view_colour.rs).
use super::*;
use crate::gpu::view_colour;

#[test]
fn colour_space_defaults_to_srgb_and_saves_only_when_chosen() {
    let options = Options::default();
    assert_eq!(options.color_space, ColorSpace::Srgb);
    let json = serde_json::to_string(&options).unwrap();
    assert!(
        !json.contains("color_space"),
        "older layouts stay as they were"
    );
    let linear = Options {
        color_space: ColorSpace::Linear,
        ..options
    };
    let json = serde_json::to_string(&linear).unwrap();
    let back: Options = serde_json::from_str(&json).unwrap();
    assert_eq!(back, linear);
    // A layout saved before the setting existed reads as sRGB.
    let old: Options = serde_json::from_str("{}").unwrap();
    assert_eq!(old.color_space, ColorSpace::Srgb);
}

#[test]
fn colour_space_is_per_view_and_quality_preset_chooses_ocio() {
    let mut app = Operandi::empty();
    app.start_layouts();
    app.display.settings.active.style = Style::Advanced;
    set(&mut app, "advancedColorSpace", "?");
    assert_eq!(app.status, "sRGB");
    set(&mut app, "advancedColorSpace", "Linear");
    set(&mut app, "advancedColorSpace", "?");
    assert_eq!(app.status, "Linear");
    app.split_view();
    set(&mut app, "advancedColorSpace", "OCIO");
    set(&mut app, "advancedPreset", "{Simplified Modelling}");
    assert_eq!(
        app.display.settings.drawing.advanced.color_space,
        ColorSpace::Srgb
    );
    set(&mut app, "advancedPreset", "Quality");
    assert_eq!(
        app.display.settings.drawing.advanced.color_space,
        ColorSpace::Ocio
    );
    set(&mut app, "advancedColorSpace", "Foo");
    assert!(app.status.contains("Unknown Color Space"), "{}", app.status);
}

#[test]
fn the_builtin_config_bakes_a_rising_display_table() {
    let table = view_colour::bake("ocio://default").unwrap();
    let n = view_colour::LUT_SIZE as usize;
    assert_eq!(table.rgba.len(), n * n * n * 4);
    assert!(table.label.contains(" / "), "{}", table.label);
    let grey = |i: usize| table.rgba[((i * n + i) * n + i) * 4];
    assert!(grey(0).abs() < 1e-3, "black stays black: {}", grey(0));
    for i in 1..n {
        assert!(grey(i) > grey(i - 1), "the grey ramp rises at {i}");
    }
    // A display transform, not the identity: the default view tone-maps
    // the brightest viewport value below white.
    assert!(grey(n - 1) < 0.99, "{}", grey(n - 1));
    assert!(view_colour::bake("/no/such/config.ocio").is_err());
}

fn mean_luminance(picture: &image::RgbaImage) -> f64 {
    let lit: Vec<f64> = picture
        .pixels()
        .filter(|p| p[3] == 255)
        .map(|p| f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]))
        .collect();
    lit.iter().sum::<f64>() / lit.len().max(1) as f64
}

#[test]
fn advanced_colour_space_changes_the_picture_and_yields_to_memory() {
    use crate::gpu_memory::Sample;
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Viewport colour management needs a graphics adapter");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    set(&mut app, "advancedDither", "Off");
    let lut_bytes = |app: &Operandi| app.viewport_gpu.as_ref().unwrap().colour_lut_bytes();
    let srgb = picture(&mut app, &ctx);
    assert_eq!(lut_bytes(&app), 0, "no table until a view asks for OCIO");

    set(&mut app, "advancedColorSpace", "Linear");
    let linear = picture(&mut app, &ctx);
    assert!(mean_luminance(&linear) < mean_luminance(&srgb));
    assert_eq!(lut_bytes(&app), 0);

    set(&mut app, "advancedColorSpace", "OCIO");
    let ocio = picture(&mut app, &ctx);
    assert_ne!(ocio, srgb);
    assert_ne!(ocio, linear);
    assert_eq!(lut_bytes(&app), view_colour::lut_bytes());
    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [("srgb", &srgb), ("linear", &linear), ("ocio", &ocio)] {
            let path = std::path::Path::new(&folder).join(format!("avp-colour-{label}.png"));
            pixels.save(path).unwrap();
        }
    }

    // Memory pressure drops the table: OCIO views draw as sRGB. The first
    // readings may shrink the shadow maps first.
    let budget = view_colour::lut_bytes() * 10;
    for _ in 0..3 {
        app.gpu_memory.set_test_card_reading(Sample {
            used: budget * 9 / 10,
            budget,
        });
        app.watch_gpu_memory();
    }
    assert_eq!(lut_bytes(&app), 0);
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 3 / 4,
        budget,
    });
    // Compared under the same pressure: the shadow maps may be smaller.
    let fallback = picture(&mut app, &ctx);
    assert_eq!(lut_bytes(&app), 0);
    set(&mut app, "advancedColorSpace", "sRGB");
    assert!(
        picture(&mut app, &ctx) == fallback,
        "no table draws as sRGB"
    );
    set(&mut app, "advancedColorSpace", "OCIO");
    app.gpu_memory.set_test_card_reading(Sample {
        used: view_colour::lut_bytes(),
        budget,
    });
    app.watch_gpu_memory();
    assert!(picture(&mut app, &ctx) != fallback, "the table comes back");
    assert_eq!(lut_bytes(&app), view_colour::lut_bytes());
}
