//! F9 and Render Range through a renderer that runs its kit's command
//! (render_by_command.rs), with the example kit `dot_render` and its real
//! Python: the picture, a scene edited meanwhile, and the ways it fails.
use crate::kits::kit_tutorial_tests::{
    KitApp, app_with_kit, kit_table_and_python_turns, run_python, temp,
};
use crate::render_ui::RenderOverrides;
use crate::*;
use operandi_core::animation::AnimRequest;
use operandi_core::kits::kit_render_job;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(60);
const SIDE: u32 = 64;

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kits/dot_render")
}

/// The app with a box in front of the view, set to render with the kit in
/// `kit`.
fn app(tag: &str, kit: &Path) -> KitApp {
    let mut a = app_with_kit("dot_render", tag, kit);
    a.render.set_renderer(
        |_, _, _, _| Err("Cycles must not run for a kit renderer".into()),
        temp(&format!("{tag}-renders")),
    );
    add_box(&mut a);
    a.camera.view = crate::camera::View::Perspective;
    a.execute("operandi.render.renderer name:dot_render.dots");
    a
}

fn add_box(a: &mut Operandi) {
    a.execute("mesh.new");
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0)
            .unwrap()
            .into();
}

/// The app's frames until the render ends.
fn finish(a: &mut Operandi) {
    let ctx = Context::default();
    let end = Instant::now() + WAIT;
    while a.render.busy() {
        assert!(Instant::now() < end, "the render never finished");
        a.python_frame(&ctx);
        a.poll_render(&ctx);
        std::thread::yield_now();
    }
    run_python(a);
}

fn start(a: &mut Operandi) {
    a.render.overrides = Some(RenderOverrides {
        size: Some([SIDE, SIDE]),
        ..Default::default()
    });
    a.begin_render(1.0, false);
}

/// How many pixels of the picture are drawn.
fn drawn(a: &Operandi) -> usize {
    let p = a.render.picture.as_ref().expect("a picture");
    assert_eq!((p.width, p.height), (SIDE, SIDE));
    p.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0.)
        .count()
}

/// The example kit with its Python replaced by `code`.
fn kit_with(tag: &str, code: &str) -> PathBuf {
    let kit = temp(&format!("{tag}-kit"));
    std::fs::create_dir_all(kit.join("python/dot_render")).unwrap();
    std::fs::copy(example().join("kit.toml"), kit.join("kit.toml")).unwrap();
    std::fs::write(kit.join("python/dot_render/__init__.py"), code).unwrap();
    kit
}

#[test]
fn f9_draws_with_the_example_kit() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("bycmd-ok", &example());
    a.execute("operandi.render.rendererSetting key:size value:1");
    start(&mut a);
    assert!(a.status.contains("Rendering with Dots"), "{}", a.status);
    finish(&mut a);
    assert!(a.status.contains("Drew 8 dots"), "{}", a.status);
    // Eight corners, some behind each other at most.
    let small = drawn(&a);
    assert!((4..=8).contains(&small), "{small}");
    // It ignores the Render item's samples, so Statistics counts none.
    let slot = a.render.picture.as_ref().and_then(|p| p.slot).unwrap();
    assert_eq!(a.render.history.get(slot).unwrap().stats.samples_total, 0);
    a.execute("operandi.render.rendererSetting key:size value:3");
    start(&mut a);
    finish(&mut a);
    assert!(drawn(&a) > small * 4, "the setting reaches the kit");
}

#[test]
fn edits_made_while_it_renders_stay_out_of_the_picture() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("bycmd-frozen", &example());
    start(&mut a);
    // Before the kit has had a turn to read anything.
    add_box(&mut a);
    finish(&mut a);
    assert!(a.status.contains("Drew 8 dots"), "{}", a.status);
    start(&mut a);
    finish(&mut a);
    assert!(a.status.contains("Drew 16 dots"), "{}", a.status);
}

#[test]
fn render_range_asks_the_kit_for_every_frame() {
    let _turns = kit_table_and_python_turns();
    // Each frame leaves its number in a file of the range's folder.
    let log = temp("bycmd-range").join("frames.txt");
    let code = std::fs::read_to_string(example().join("python/dot_render/__init__.py")).unwrap();
    let code = code.replace(
        "    scene = job.scene_snapshot(geometry=\"all\")\n",
        &format!(
            "    scene = job.scene_snapshot(geometry=\"all\")\n    with open({:?}, \"a\") as f:\n        f.write(\"{{}} {{:.3f}}\\n\".format(job.frame, scene[\"time\"][\"current\"]))\n",
            log.to_str().unwrap()
        ),
    );
    let mut a = app("bycmd-range", &kit_with("bycmd-range", &code));
    let out = temp("bycmd-range-out");
    a.editor.anim.requests.push(AnimRequest::RenderRange {
        start: 1,
        end: 3,
        folder: Some(out.to_str().unwrap().into()),
        name: "dots".into(),
        samples: None,
        size: Some([SIDE, SIDE]),
        camera: None,
    });
    let ctx = Context::default();
    let end = Instant::now() + WAIT;
    loop {
        a.anim_frame(&ctx);
        a.python_frame(&ctx);
        a.poll_render(&ctx);
        if a.anim_ui.job.is_none() && !a.render.busy() {
            break;
        }
        assert!(Instant::now() < end, "{}", a.status);
        std::thread::yield_now();
    }
    let frames = std::fs::read_to_string(&log).unwrap_or_else(|_| panic!("{}", a.status));
    let rows: Vec<_> = frames
        .lines()
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    assert_eq!(rows, ["1", "2", "3"], "{frames}");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);
}

#[test]
fn an_error_in_the_kit_ends_the_render_with_its_words() {
    let _turns = kit_table_and_python_turns();
    let code = "import operandi\ndef renderFrame(job):\n    raise operandi.CommandError('no licence today')\n";
    let mut a = app("bycmd-error", &kit_with("bycmd-error", code));
    start(&mut a);
    finish(&mut a);
    let said = &a.status;
    assert!(said.contains("Dots: no licence today"), "{said}");
}

#[test]
fn only_a_watched_render_asks_the_kit_for_pictures_so_far() {
    let _turns = kit_table_and_python_turns();
    let code = "import operandi\ndef renderFrame(job):\n    raise operandi.CommandError('previews ' + str(operandi.render_job(job).previews))\n";
    let mut a = app("bycmd-previews", &kit_with("bycmd-previews", code));
    // F9, then a render with overrides as Render Range, passes and MCP make.
    a.viewport_rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(SIDE as f32));
    a.begin_render(1.0, false);
    finish(&mut a);
    assert!(a.status.contains("previews True"), "{}", a.status);
    start(&mut a);
    finish(&mut a);
    assert!(a.status.contains("previews False"), "{}", a.status);
}

#[test]
fn turning_the_kit_off_ends_the_render() {
    let _turns = kit_table_and_python_turns();
    // A kit that starts frames and never says another word.
    let asked = temp("bycmd-off").join("asked");
    let code = format!(
        "def renderFrame(job):\n    open({:?}, 'w').close()\n",
        asked.to_str().unwrap()
    );
    let mut a = app("bycmd-off-app", &kit_with("bycmd-off", &code));
    start(&mut a);
    let ctx = Context::default();
    let end = Instant::now() + WAIT;
    while !asked.exists() {
        assert!(Instant::now() < end, "the command never ran");
        a.python_frame(&ctx);
        std::thread::yield_now();
    }
    run_python(&mut a);
    assert!(a.render.busy());
    a.execute("operandi.kit.disable id:dot_render");
    finish(&mut a);
    let said = &a.status;
    assert!(said.contains("turned off"), "{said}");
}

#[test]
fn a_kit_that_isnt_running_refuses_the_frame() {
    let _turns = kit_table_and_python_turns();
    let a = app("bycmd-gone", &example());
    let folder = temp("bycmd-gone-job");
    let why = a
        .run_kit_render(
            "nobody",
            "renderFrame",
            folder.to_str().unwrap(),
            operandi_python::kit_jobs::render_job,
        )
        .unwrap_err();
    assert!(why.contains("isn't running"), "{why}");
    kit_render_job::fail(&folder, &why);
    let said = std::fs::read_to_string(folder.join(kit_render_job::REPORT_FILE)).unwrap();
    assert!(said.starts_with("failed: kit nobody"), "{said}");
}

/// What Dot Color offers.
fn colors() -> Vec<String> {
    let dots = operandi_core::kit_render::renderer("dot_render.dots").unwrap();
    let choices = &dots.setting("color").unwrap().choices;
    choices.iter().map(|c| c.label.clone()).collect()
}

#[test]
fn the_example_kit_lists_the_colors_of_the_palette_someone_picks() {
    let _turns = kit_table_and_python_turns();
    let mut a = app("bycmd-palette", &example());
    let ctx = Context::default();
    let settle = |a: &mut Operandi| {
        // One frame tells the kit, the next runs what it asked for.
        for _ in 0..3 {
            a.python_frame(&ctx);
            run_python(a);
        }
    };
    settle(&mut a);
    assert_eq!(colors(), ["White"]);
    let file = temp("bycmd-palette-file").join("palette.txt");
    std::fs::write(&file, "Deep Sea 0 0.25 1\nRust 0.5 0.125 0\n").unwrap();
    a.renderer_setting_file_chosen("dot_render.dots", "palette", &file);
    settle(&mut a);
    assert_eq!(colors(), ["White", "Deep Sea", "Rust"], "{}", a.status);
    a.execute("operandi.render.rendererSetting key:color value:{Deep Sea}");
    start(&mut a);
    finish(&mut a);
    let picture = a.render.picture.as_ref().expect("a picture");
    let dot = picture.rgba.as_chunks::<4>().0.iter().find(|p| p[3] > 0.);
    assert_eq!(dot, Some(&[0., 0.25, 1., 1.]));
    // The file changes on disk, and the button reads it again.
    std::fs::write(&file, "Moss 0 1 0\n").unwrap();
    a.execute("dot_render.readPalette");
    settle(&mut a);
    assert_eq!(colors(), ["White", "Moss"]);
    // The scene keeps its color, and one undo brings everything back.
    let kept = a.editor.scene.render.renderer_settings.clone();
    assert_eq!(kept["dot_render.dots"].len(), 2);
    a.execute("dot_render.defaults");
    settle(&mut a);
    assert!(
        a.editor.scene.render.renderer_settings.is_empty(),
        "{}",
        a.status
    );
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.render.renderer_settings, kept);
}
