//! Opt-in CPU timing of the viewport worker with original generated scenes.
//! Run the ignored test with --nocapture and no other rendering jobs.
use super::*;
use operandi_core::{Face, Mesh};

const SIZE: [u32; 2] = [960, 540];
const ORBIT_STEP: f64 = 0.025;
const ORBIT_FRAMES: u32 = 16;
const SAMPLES: u32 = 16;

fn wavy_grid(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let x = f64::from(i) / f64::from(n) - 0.5;
            let y = f64::from(j) / f64::from(n) - 0.5;
            mesh.vertices.push(glam::DVec3::new(
                x * 4.,
                0.3 * (x * 9.).sin() * (y * 7.).cos(),
                y * 4.,
            ));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                uv: None,
                material: String::new(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

fn wait_for_frame(
    app: &mut Operandi,
    ctx: &egui::Context,
    mut ready: impl FnMut(&CyclesView) -> bool,
) -> Duration {
    let start = Instant::now();
    loop {
        app.cycles_frame(ctx, app.active_view, SIZE);
        let cycles = app.storm_views.cycles.as_ref().unwrap();
        assert_eq!(cycles.preview.error, None);
        if ready(cycles) {
            return start.elapsed();
        }
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "render timed out"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn converged(cycles: &CyclesView) -> bool {
    !cycles.motion
        && cycles.preview.finished
        && cycles
            .picture
            .as_ref()
            .is_some_and(|picture| [picture.width, picture.height] == SIZE)
}

fn navigation_frame(app: &mut Operandi, ctx: &egui::Context, divider: u32) -> Duration {
    app.render_preferences.cycles_viewport.quality.navigation = match divider {
        2 => Navigation::Half,
        4 => Navigation::Quarter,
        8 => Navigation::Eighth,
        16 => Navigation::Sixteenth,
        _ => unreachable!(),
    };
    app.camera.yaw += ORBIT_STEP;
    wait_for_frame(app, ctx, |cycles| {
        cycles.picture_current
            && cycles.picture.as_ref().is_some_and(|picture| {
                [picture.width, picture.height] == SIZE.map(|n| n.div_ceil(divider))
            })
    })
}

#[test]
#[ignore = "opt-in timings with ~200k and ~5M generated triangles"]
fn cycles_view_navigation_timings() {
    use operandi_cycles::render_device::{DeviceChoice, set_device_choice};
    let ctx = egui::Context::default();
    for n in [316, 1581] {
        let mut app = super::tests::app();
        app.editor.scene.active_mut().unwrap().mesh = wavy_grid(n).into();
        app.editor.scene.add_environment().unwrap();
        app.camera.pitch = 0.55;
        app.camera.distance = 5.;
        app.preview.saved.samples = SAMPLES;
        app.preview.saved.threshold = 0.;
        app.preview.saved.denoise = true;
        set_device_choice(DeviceChoice::Cpu);
        super::tests::enable_test_view(&mut app);
        let warm = wait_for_frame(&mut app, &ctx, converged);
        let fast = app
            .storm_views
            .cycles
            .as_ref()
            .unwrap()
            .export_fast
            .load(Ordering::Relaxed);
        println!(
            "{} triangles, initial convergence {warm:?}, live mesh export {fast}",
            2 * n * n
        );

        for divider in [2, 4, 8, 16] {
            let first = navigation_frame(&mut app, &ctx, divider);
            let start = Instant::now();
            for _ in 0..ORBIT_FRAMES {
                navigation_frame(&mut app, &ctx, divider);
            }
            let fps = f64::from(ORBIT_FRAMES) / start.elapsed().as_secs_f64();
            let full = wait_for_frame(&mut app, &ctx, converged);
            println!("1/{divider}: first {first:?}, orbit {fps:.1} FPS, full {full:?}");
        }
    }
}
