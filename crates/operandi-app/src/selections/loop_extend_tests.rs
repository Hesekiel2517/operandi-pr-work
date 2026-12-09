//! #886: Shift+Right / Shift+Left grow a band of loops on their own side
//! of the first loop, and take back the other side's loops first
//! (KBD-126/128, SEL-Q-LOOP-02).
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A default sphere with one band of quads just above its equator
/// selected, as Loop leaves it.
fn sphere_band(ctx: &Context) -> (Operandi, Vec<u32>) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.activate(Tool::Sphere);
    let params = a.editor.session.live.as_ref().unwrap().params.clone();
    a.run(Command::Preview(params));
    a.run(Command::Apply);
    a.run(Command::Drop);
    draw(&mut a, ctx, SIZE, vec![]);
    let mesh = &a.editor.scene.active().unwrap().mesh;
    let quad = (0..mesh.faces.len())
        .find(|&f| {
            let c = mesh.center(f);
            mesh.faces[f].vertices.len() == 4 && c.y > 0. && c.y < 0.1
        })
        .unwrap() as u32;
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = vec![quad].into();
    a.execute("Loop");
    let band = a.editor.scene.selection.faces.to_vec();
    assert!(band.len() >= 12, "{band:?}");
    (a, band)
}

/// A Shift+`k` tap: pressed and let go, so the next tap is a new press.
fn tap(a: &mut Operandi, ctx: &Context, k: Key) {
    let event = |pressed| Event::Key {
        key: k,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    };
    draw(a, ctx, SIZE, vec![event(true), event(false)]);
}

#[test]
fn shift_arrows_grow_and_unstack_the_band() {
    let ctx = Context::default();
    let (mut a, band) = sphere_band(&ctx);
    // What plain Next and Previous Loop step to from the band.
    let mut probe = a.editor.clone();
    probe
        .dispatch(Command::Selection(SelectionOperation::NextLoop))
        .unwrap();
    let next = probe.scene.selection.faces.to_vec();
    let mut probe = a.editor.clone();
    probe
        .dispatch(Command::Selection(SelectionOperation::PreviousLoop))
        .unwrap();
    let previous = probe.scene.selection.faces.to_vec();

    tap(&mut a, &ctx, Key::ArrowRight);
    let faces = a.editor.scene.selection.faces.to_vec();
    assert_eq!(faces[..band.len()], band[..], "{}", a.status);
    assert_eq!(faces[band.len()..], next[..], "{}", a.status);
    // A second band out on the Next side, past the one already added.
    tap(&mut a, &ctx, Key::ArrowRight);
    let faces = a.editor.scene.selection.faces.to_vec();
    assert_eq!(faces.len(), 3 * band.len(), "{}", a.status);
    let outer = faces[2 * band.len()..].to_vec();
    assert!(
        outer.iter().all(|f| !band.contains(f) && !next.contains(f)),
        "{outer:?}"
    );
    // Shift+Left takes them back, outermost first, to the first band...
    tap(&mut a, &ctx, Key::ArrowLeft);
    assert_eq!(
        a.editor.scene.selection.faces.to_vec(),
        [band.clone(), next.clone()].concat(),
        "{}",
        a.status
    );
    tap(&mut a, &ctx, Key::ArrowLeft);
    assert_eq!(a.editor.scene.selection.faces.to_vec(), band);
    // ...then grows its own side.
    tap(&mut a, &ctx, Key::ArrowLeft);
    let faces = a.editor.scene.selection.faces.to_vec();
    assert_eq!(faces[band.len()..], previous[..], "{}", a.status);
}

#[test]
fn the_select_menu_runs_add_next_and_previous_loop() {
    let ctx = Context::default();
    let (mut a, band) = sphere_band(&ctx);
    for (line, count) in [("Add Next Loop", 2), ("Add Previous Loop", 1)] {
        a.execute(line);
        assert_eq!(
            a.editor.scene.selection.faces.len(),
            count * band.len(),
            "{line}: {}",
            a.status
        );
    }
    let menu = include_str!("../../assets/forms/menu.select.json");
    assert!(menu.contains("\"Add Next Loop\"") && menu.contains("\"Add Previous Loop\""));
}

#[test]
fn additive_select_loop_script_and_record_replay_the_same_band() {
    let ctx = Context::default();
    let (mut a, band) = sphere_band(&ctx);
    let mut probe = a.editor.clone();
    probe
        .dispatch(Command::Selection(SelectionOperation::AddNextLoop))
        .unwrap();
    let expected = probe.scene.selection.faces.clone();

    a.execute("select.loop additive:true direction:next");
    assert_eq!(a.editor.scene.selection.faces, expected, "{}", a.status);
    a.execute("select.loop \"prev\" 1");
    assert_eq!(a.editor.scene.selection.faces, band, "{}", a.status);

    assert_eq!(
        operandi_core::command_record::canonical_line("Add Next Loop"),
        "select.loop next additive:true"
    );
    a.execute("select.loop next additive:true");
    assert_eq!(a.editor.scene.selection.faces, expected, "{}", a.status);
}

#[test]
fn loop_band_state_matches_context_and_keeps_a_dragged_move() {
    let ctx = Context::default();
    let (mut a, band) = sphere_band(&ctx);
    for mode in [Mode::Item, Mode::Vertex] {
        a.run(Command::Mode(mode));
        for line in ["Add Next Loop", "Add Previous Loop"] {
            assert!(a.line_state(line).unwrap().unavailable.is_some());
            assert!(!crate::input::available(line, mode, false));
        }
    }

    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = band.clone().into();
    a.activate(Tool::Move);
    let mut params = a.editor.session.live.as_ref().unwrap().params.clone();
    params.delta = glam::DVec3::new(0., 0.5, 0.);
    a.run(Command::Preview(params));
    assert!(a.line_state("Add Next Loop").unwrap().unavailable.is_none());
    tap(&mut a, &ctx, Key::ArrowRight);
    assert_eq!(
        a.editor.scene.selection.faces.len(),
        2 * band.len(),
        "{}",
        a.status
    );
    assert_eq!(a.editor.session.live.as_ref().unwrap().tool, Tool::Move);
    assert_eq!(
        a.editor.session.live.as_ref().unwrap().params.delta,
        glam::DVec3::ZERO
    );
}
