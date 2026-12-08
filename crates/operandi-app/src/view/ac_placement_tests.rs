//! Action Center rewrite, step 7: the placement press through the real
//! pointer path, left button and right (UIC-320). RBQ-1: a view without
//! perspective keeps the selection's depth. RBQ-2: a Perspective view
//! gives Automatic its main axis. RBQ-3: Automatic and None store the
//! centre on a 5 mm step unless a snap put it somewhere; Screen is exact.
use crate::tests::draw;
use crate::*;
use operandi_core::PLACED_CENTRE_STEP;

const SIZE: Vec2 = vec2(1440., 900.);

/// A 4 m quad in z = 0 (its middle at (2, 2, 0)), with a second quad 2 m
/// nearer a Front view's eye, off to the right, to snap onto. The second
/// quad's first point sits off the 5 mm step on purpose.
fn mesh() -> operandi_core::Mesh {
    let quad = |v: [u32; 4]| operandi_core::Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    operandi_core::Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(4., 0., 0.),
            DVec3::new(4., 4., 0.),
            DVec3::new(0., 4., 0.),
            OFF_STEP_POINT,
            DVec3::new(20., 0., 2.),
            DVec3::new(20., 4., 2.),
            DVec3::new(16., 4., 2.),
        ],
        faces: vec![quad([0, 1, 2, 3]), quad([4, 5, 6, 7])].into(),
        ..Default::default()
    }
}
/// A point of the unselected quad that is on no 5 mm step.
const OFF_STEP_POINT: DVec3 = DVec3::new(16.0012, 0.0031, 2.0004);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Button {
    Left,
    Right,
}
const BUTTONS: [Button; 2] = [Button::Left, Button::Right];

struct Rig {
    a: Operandi,
    ctx: Context,
}
impl Rig {
    /// The Front view over the mesh, the first quad selected.
    fn new(center: CenterMode, axis: AxisOrientation, tool: Tool) -> Self {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh = mesh().into();
        a.camera.view = View::Front;
        a.camera.target = DVec3::new(10., 2., 0.);
        a.camera.distance = 40.;
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = vec![0].into();
        assert!(a.run_ok(Command::ActionContext(ActionContext { center, axis })));
        a.editor.history.undo.clear();
        let mut rig = Self { a, ctx };
        rig.frame(vec![]);
        rig.a.activate(tool);
        rig.frame(vec![]);
        rig
    }
    fn screen_mode(tool: Tool) -> Self {
        let mut rig = Self::new(CenterMode::None, AxisOrientation::World, tool);
        rig.a.choose_screen_center();
        rig.frame(vec![]);
        rig
    }
    fn perspective(&mut self) {
        self.a.camera.view = View::Perspective;
        self.a.camera.yaw = 0.5;
        self.a.camera.pitch = 1.1;
        self.frame(vec![]);
    }
    fn frame(&mut self, events: Vec<Event>) {
        draw(&mut self.a, &self.ctx, SIZE, events);
    }
    fn screen(&self, p: DVec3) -> Pos2 {
        self.a.camera.project(p, self.a.viewport_rect).unwrap().0
    }
    /// A press and release of `button` at screen point `at`, which must be
    /// off the tool's handles.
    fn press(&mut self, button: Button, at: Pos2) {
        assert_eq!(self.a.handle_hit(at, self.a.viewport_rect), None);
        let event = |pressed| Event::PointerButton {
            pos: at,
            pressed,
            modifiers: Modifiers::NONE,
            button: match button {
                Button::Left => PointerButton::Primary,
                Button::Right => PointerButton::Secondary,
            },
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
        self.frame(vec![]);
    }
    fn center(&self) -> DVec3 {
        let live = self.a.editor.session.live.as_ref().unwrap();
        live.action_frame.unwrap().center
    }
}

/// Whether every coordinate of `p` is a whole number of 5 mm steps.
fn on_step(p: DVec3) -> bool {
    p.to_array().iter().all(|c| {
        let steps = c / PLACED_CENTRE_STEP;
        (steps - steps.round()).abs() < 1e-6
    })
}

/// RBQ-1: in the Front view a centre snapped 2 m nearer the eye comes
/// back to the selection's depth (z = 0) on the next press, under
/// Automatic and None, by either button. Before step 7 it kept z = 2.
#[test]
fn an_orthographic_press_returns_to_the_selections_depth() {
    for center in [CenterMode::Automatic, CenterMode::None] {
        for button in BUTTONS {
            let mut rig = Rig::new(center, AxisOrientation::World, Tool::Rotate);
            rig.a.snapping.enabled = true;
            let at = rig.screen(DVec3::new(20., 0., 2.)) + vec2(5., -4.);
            rig.press(button, at);
            assert_eq!(rig.center(), DVec3::new(20., 0., 2.), "snapped in depth");
            rig.a.snapping.enabled = false;
            let at = rig.screen(DVec3::new(-5., 9., 0.));
            rig.press(button, at);
            let placed = rig.center();
            assert!(
                placed.abs_diff_eq(DVec3::new(-5., 9., 0.), 1e-4),
                "{center:?} {button:?}: {placed}"
            );
            assert_eq!(placed.z, 0., "the selection's depth, exactly");
        }
    }
}

/// RBQ-1 under Screen: the same depth rule, and the centre stays exact.
#[test]
fn a_screen_press_in_an_orthographic_view_keeps_the_selections_depth() {
    for button in BUTTONS {
        let mut rig = Rig::screen_mode(Tool::Rotate);
        // Put Screen's centre off in depth, as a press in another view
        // would have left it.
        let off = rig.a.screen_context(DVec3::new(3., 3., 7.));
        assert!(rig.a.run_ok(Command::ActionContext(off)));
        rig.frame(vec![]);
        assert_eq!(rig.center().z, 7.);
        let at = rig.screen(DVec3::new(-5., 9., 0.)) + vec2(0.3, 0.2);
        rig.press(button, at);
        let placed = rig.center();
        assert!(placed.z.abs() < 1e-9, "{button:?}: {placed}");
        assert!(placed.distance(DVec3::new(-5., 9., 0.)) < 0.1);
        assert!(!on_step(placed), "Screen stays exact: {placed}");
    }
}

/// RBQ-1 leaves a Perspective view alone, and RBQ-3 puts the result on
/// the 5 mm step: the ground hit's X and Z and the centre's own height.
#[test]
fn a_perspective_press_keeps_the_centres_height_on_the_step() {
    for button in BUTTONS {
        let mut rig = Rig::new(CenterMode::Automatic, AxisOrientation::World, Tool::Rotate);
        rig.perspective();
        let height = rig.center().y;
        assert_eq!(rig.a.actual_plane(), 0, "the ground plane");
        let r = rig.a.viewport_rect;
        let at = r.center() + vec2(-200., 150.);
        let (origin, direction) = rig.a.camera.ray(at, r);
        let ground = origin + direction * (-origin.y / direction.y);
        rig.press(button, at);
        let placed = rig.center();
        assert!(on_step(placed), "{button:?}: {placed}");
        assert_eq!(placed.y, height, "the centre's own height");
        let off = (placed - DVec3::new(ground.x, height, ground.z)).abs();
        assert!(
            off.max_element() <= PLACED_CENTRE_STEP / 2. + 1e-9,
            "the nearest step to the ground hit: {off}"
        );
    }
}

/// RBQ-2: a press in a Perspective view gives Automatic its main axis,
/// the handle axis that points most along the view; the status line names
/// it. The handle's frame is not turned.
#[test]
fn a_perspective_press_sets_automatics_main_axis() {
    // Looking mostly down (pitch 1.1), then mostly along the ground.
    for (pitch, button) in [(1.1, Button::Left), (0.2, Button::Right)] {
        let mut rig = Rig::new(CenterMode::Automatic, AxisOrientation::World, Tool::Rotate);
        rig.perspective();
        rig.a.camera.pitch = pitch;
        rig.frame(vec![]);
        assert_eq!(rig.a.editor.main_axis(), None, "before any press");
        let forward = rig.a.camera.basis().3.abs();
        let expected = (0..3)
            .max_by(|&a, &b| forward[a].total_cmp(&forward[b]))
            .unwrap();
        let r = rig.a.viewport_rect;
        rig.press(button, r.center() + vec2(-200., 150.));
        assert_eq!(rig.a.editor.main_axis(), Some(expected), "pitch {pitch}");
        let name = ["X", "Y", "Z"][expected];
        assert!(
            rig.a.status.ends_with(&format!("main axis {name}")),
            "{}",
            rig.a.status
        );
        let live = rig.a.editor.session.live.as_ref().unwrap();
        assert_eq!(live.action_frame.unwrap().basis, glam::DMat3::IDENTITY);
    }
}

/// RBQ-2 is Automatic's alone, and only in a Perspective view: None and
/// Screen get no main axis, nor does Automatic in the Front view.
#[test]
fn other_presses_set_no_main_axis() {
    for button in BUTTONS {
        let mut rig = Rig::new(CenterMode::None, AxisOrientation::World, Tool::Rotate);
        rig.perspective();
        let at = rig.a.viewport_rect.center() + vec2(-200., 150.);
        rig.press(button, at);
        assert_eq!(rig.a.editor.main_axis(), None, "None {button:?}");

        let mut rig = Rig::screen_mode(Tool::Rotate);
        rig.perspective();
        rig.press(button, at);
        assert_eq!(rig.a.editor.main_axis(), None, "Screen {button:?}");

        let mut rig = Rig::new(CenterMode::Automatic, AxisOrientation::World, Tool::Rotate);
        let at = rig.screen(DVec3::new(-5., 9., 0.));
        rig.press(button, at);
        assert_eq!(rig.a.editor.main_axis(), None, "Front view {button:?}");
    }
}

/// RBQ-3: with Snapping off, Automatic's and None's centre lands on the
/// 5 mm step wherever the pointer is; Screen's lands exactly under it.
#[test]
fn automatic_and_none_store_on_the_step_and_screen_exactly() {
    for button in BUTTONS {
        for center in [CenterMode::Automatic, CenterMode::None] {
            let mut rig = Rig::new(center, AxisOrientation::World, Tool::Rotate);
            // A screen position that is on no step (0.3 px of 40 m).
            let at = rig.screen(DVec3::new(-5., 9., 0.)) + vec2(7.3, -3.7);
            let raw = rig
                .a
                .center_press_point(rig.center(), at, rig.a.viewport_rect)
                .unwrap();
            assert!(!on_step(raw), "the press itself is off the step: {raw}");
            rig.press(button, at);
            let placed = rig.center();
            assert!(on_step(placed), "{center:?} {button:?}: {placed}");
            assert!((placed - raw).abs().max_element() <= PLACED_CENTRE_STEP / 2. + 1e-9);
        }
        let mut rig = Rig::screen_mode(Tool::Rotate);
        let at = rig.screen(DVec3::new(-5., 9., 0.)) + vec2(7.3, -3.7);
        let raw = rig
            .a
            .center_press_point(rig.center(), at, rig.a.viewport_rect)
            .unwrap();
        rig.press(button, at);
        assert!(rig.center().distance(raw) < 1e-8, "Screen {button:?}");
    }
}

/// RBQ-3 with Snapping on (ACR-Q47): a snap hit wins and is stored as it
/// is, off the step; with nothing to snap to in reach the centre goes on
/// the step.
#[test]
fn a_snap_hit_wins_over_the_step() {
    for button in BUTTONS {
        for center in [CenterMode::Automatic, CenterMode::None] {
            let mut rig = Rig::new(center, AxisOrientation::World, Tool::Rotate);
            rig.a.snapping.enabled = true;
            let at = rig.screen(OFF_STEP_POINT) + vec2(4., -3.);
            rig.press(button, at);
            assert_eq!(rig.center(), OFF_STEP_POINT, "{center:?} {button:?}");
        }
    }
}

/// RBQ-3 during Automatic's centre drag (#145): the dragged centre moves
/// on the step too, and still snaps onto a point exactly.
#[test]
fn a_dragged_automatic_centre_moves_on_the_step() {
    let mut rig = Rig::new(CenterMode::Automatic, AxisOrientation::World, Tool::Rotate);
    let from = rig.screen(DVec3::new(-5., 9., 0.));
    let to = from + vec2(33.3, 17.7);
    let r = rig.a.viewport_rect;
    assert_eq!(rig.a.handle_hit(from, r), None);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Primary,
    };
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![button(from, true)]);
    for step in 1..=4 {
        rig.frame(vec![Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.),
        )]);
        assert!(on_step(rig.center()), "step {step}: {}", rig.center());
    }
    rig.frame(vec![button(to, false)]);
    let raw = rig.a.center_press_point(rig.center(), to, r).unwrap();
    assert!(on_step(rig.center()));
    assert!((rig.center() - raw).abs().max_element() <= PLACED_CENTRE_STEP / 2. + 1e-9);
}
