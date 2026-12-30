//! An error thrown inside Cycles, on its own threads, ends the render with
//! a message. It used to close the app (std::terminate).
use super::live::LiveSession;
use super::*;
use operandi_core::mesh::Mesh;
use std::sync::atomic::AtomicU32;
use std::time::{Duration, Instant};

const MESSAGE: &str = "Cycles: a test asked for this error";

fn box_meshes() -> Vec<RenderMesh> {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.items.last_mut().unwrap().mesh =
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    scene_meshes(&scene).unwrap()
}

fn settings() -> Settings {
    let view = View::perspective(
        DVec3::new(0.0, 0.0, 4.0),
        DVec3::X,
        DVec3::Y,
        -DVec3::Z,
        0.9,
    );
    let mut s = Settings::studio(48, 32, view);
    s.samples = 64;
    s.gpu = false;
    s.denoise = false;
    s.threads = 2;
    s
}

#[test]
fn an_error_inside_cycles_ends_the_render_with_a_message() {
    let meshes = box_meshes();
    let s = settings();
    let mut session = Session::new();
    for command in [TEST_THROW_PREPARING, TEST_THROW_SAMPLING] {
        let control = RenderControl::default();
        control.set_command(command);
        let error = session.render(&meshes, &s, None, &control).err();
        assert_eq!(error.as_deref(), Some(MESSAGE), "command {command}");
        // The same renderer works again straight away.
        let next = session.render(&meshes, &s, None, &RenderControl::default());
        assert_eq!(next.unwrap().samples, 64);
    }
}

#[test]
fn an_error_inside_the_live_view_reaches_the_view() {
    static COMMAND: AtomicU32 = AtomicU32::new(TEST_THROW_SAMPLING);
    let meshes = PreparedMeshes::new(box_meshes()).unwrap();
    let mut live = LiveSession::new();
    let feed = live.feed();
    live.start_with_test_command(&COMMAND);
    live.update(&meshes, &settings(), false).unwrap();
    let wait = |ready: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !ready() {
            assert!(start.elapsed() < Duration::from_secs(120), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait(&|| feed.progress().error.is_some());
    assert_eq!(feed.progress().error.as_deref(), Some(MESSAGE));
    // The failed session is let go at the next update; the one after works.
    assert!(live.update(&meshes, &settings(), false).is_err());
    live.update(&meshes, &settings(), false).unwrap();
    let generation = live.generation();
    wait(&|| feed.progress().generation == generation && feed.progress().done);
    assert_eq!(feed.progress().error, None);
}
