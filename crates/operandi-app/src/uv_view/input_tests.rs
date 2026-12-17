//! Gesture expectations established against the original UV input handler.
use super::*;
use crate::tests::{PLATFORM_CMD, pointer};

struct UvInput {
    app: Operandi,
    ctx: Context,
    uv: UvView,
}

impl UvInput {
    fn new() -> Self {
        let mut app = Operandi::empty();
        app.run(Command::NewMesh);
        let mut mesh = speed_tests::big_uv_grid(2);
        for (face, row) in mesh
            .faces
            .iter()
            .zip(mesh.uv_maps.get_mut("Texture").unwrap())
        {
            for (&vertex, corner) in face.vertices.iter().zip(row) {
                *corner = Some(DVec2::new((vertex % 3) as f64, (vertex / 3) as f64) / 4.);
            }
        }
        app.editor.scene.active_mut().unwrap().mesh = mesh.into();
        app.run(Command::Mode(Mode::Polygon));
        app.input_preferences.options.smooth_navigation = false;
        app.snapping.enabled = false;
        let mut input = Self {
            app,
            ctx: Context::default(),
            uv: UvView::default(),
        };
        input.frame(Modifiers::NONE, vec![]);
        input
    }

    fn frame(&mut self, modifiers: Modifiers, events: Vec<Event>) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
            events,
            modifiers,
            ..Default::default()
        };
        let _ = self.ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
                self.uv.rect = rect;
                self.app.uv_view_input(ui, &response, rect, &mut self.uv);
            });
        });
    }

    fn screen(&self, u: f64, v: f64) -> Pos2 {
        self.uv.to_screen(self.uv.rect, DVec2::new(u, v))
    }

    fn faces(&self) -> &[u32] {
        &self.app.editor.scene.selection.faces
    }

    fn corner(&self, face: usize, corner: usize) -> DVec2 {
        self.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"][face][corner].unwrap()
    }

    fn press(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.frame(modifiers, vec![Event::PointerMoved(at)]);
        self.frame(modifiers, vec![button_event(at, button, true, modifiers)]);
    }

    fn release(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.frame(modifiers, vec![button_event(at, button, false, modifiers)]);
    }
}

fn button_event(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    }
}

fn assert_uv(actual: DVec2, expected: DVec2) {
    assert!(
        (actual - expected).length() < 1e-9,
        "{actual} != {expected}"
    );
}

#[test]
fn uv_input_selects_on_click_and_rectangle_release() {
    let mut input = UvInput::new();
    let at = input.screen(0.375, 0.125);
    input.press(at, PointerButton::Primary, Modifiers::NONE);
    assert!(input.faces().is_empty());
    input.release(at, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(input.faces(), &[1]);

    input.app.lasso_style = lasso::Style::Rectangle;
    let from = input.screen(-0.05, -0.05);
    let to = input.screen(0.27, 0.27);
    input.press(from, PointerButton::Secondary, Modifiers::NONE);
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(to)]);
    assert!(matches!(&input.uv.drag, Some(Drag::Lasso { path }) if path == &[from, to]));
    assert_eq!(input.faces(), &[1]);
    input.release(to, PointerButton::Secondary, Modifiers::NONE);
    assert_eq!(input.faces(), &[0]);
    assert!(input.uv.drag.is_none());
}

#[test]
fn uv_input_pans_and_zooms_about_the_wheel_pointer() {
    let mut input = UvInput::new();
    let start = input.screen(0.5, 0.5);
    let middle = start + vec2(30., 15.);
    let end = start + vec2(60., 30.);
    input.press(start, PointerButton::Primary, Modifiers::ALT);
    input.frame(Modifiers::ALT, vec![Event::PointerMoved(middle)]);
    assert!(matches!(input.uv.drag, Some(Drag::Pan { last }) if last == middle));
    assert_uv(input.uv.center, DVec2::new(0.4, 0.55));
    input.frame(
        Modifiers::ALT,
        vec![
            Event::PointerMoved(end),
            pointer(end, false, Modifiers::ALT),
        ],
    );
    assert_uv(input.uv.center, DVec2::new(0.3, 0.6));
    assert!(input.uv.drag.is_none());
    assert_eq!(input.uv.zoom, 300.);

    let at = input.screen(0.2, 0.4);
    let anchor = input.uv.to_uv(input.uv.rect, at);
    input.frame(
        Modifiers::NONE,
        vec![
            Event::PointerMoved(at),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., 40.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(input.uv.zoom, 300. * 0.2_f64.exp());
    assert_uv(input.uv.to_uv(input.uv.rect, at), anchor);
    assert!(input.faces().is_empty());
}

#[test]
fn maya_uv_zoom_and_tumble_leave_selection_alone() {
    let mut input = UvInput::new();
    input.app.input_preferences.navigation = NavigationPreset::Maya;
    let start = input.screen(0.125, 0.125);
    let end = start + vec2(60., 20.);
    let anchor = input.uv.to_uv(input.uv.rect, start);
    let center = input.uv.center;
    let zoom = input.uv.zoom;
    input.press(start, PointerButton::Primary, Modifiers::ALT);
    input.frame(Modifiers::ALT, vec![Event::PointerMoved(end)]);
    assert!(matches!(input.uv.drag, Some(Drag::Nothing)));
    input.release(end, PointerButton::Primary, Modifiers::ALT);
    assert_eq!(input.uv.center, center);
    assert_eq!(input.uv.zoom, zoom);

    input.press(start, PointerButton::Secondary, Modifiers::ALT);
    input.frame(Modifiers::ALT, vec![Event::PointerMoved(end)]);
    assert!(matches!(input.uv.drag, Some(Drag::Zoom { .. })));
    input.release(end, PointerButton::Secondary, Modifiers::ALT);
    assert!(input.uv.zoom > zoom);
    assert_uv(input.uv.to_uv(input.uv.rect, start), anchor);
    assert!(input.faces().is_empty());
    assert!(!egui::Popup::is_any_open(&input.ctx));
}

#[test]
fn custom_uv_pan_uses_the_edited_chord() {
    use crate::settings::mouse_map::{ACTIONS, Button, MouseChord, MouseMap};

    let mut input = UvInput::new();
    let mut map = MouseMap::default();
    let pan = ACTIONS
        .iter()
        .position(|(kind, _)| *kind == NavigationKind::Pan)
        .unwrap();
    map.0[pan] = Some(MouseChord {
        button: Button::Left,
        shift: true,
        ctrl: false,
        alt: false,
    });
    input.app.input_preferences.navigation = NavigationPreset::Custom(map);
    let start = input.screen(0.125, 0.125);
    let end = start + vec2(60., 30.);
    input.press(start, PointerButton::Primary, Modifiers::SHIFT);
    input.release(start, PointerButton::Primary, Modifiers::SHIFT);
    assert!(input.faces().is_empty());

    input.press(start, PointerButton::Primary, Modifiers::SHIFT);
    input.frame(Modifiers::SHIFT, vec![Event::PointerMoved(end)]);
    assert!(matches!(input.uv.drag, Some(Drag::Pan { .. })));
    input.release(end, PointerButton::Primary, Modifiers::SHIFT);
    assert_uv(input.uv.center, DVec2::new(0.3, 0.6));
    assert!(input.faces().is_empty());

    let start = input.screen(0.125, 0.125);
    input.press(start, PointerButton::Primary, Modifiers::NONE);
    input.release(start, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(input.faces(), &[0]);
}

#[test]
fn uv_input_commits_move_and_box_transform_drags() {
    for tool in [Tool::Move, Tool::UvBoxTransform] {
        let mut input = UvInput::new();
        input.app.editor.scene.selection.faces = vec![0].into();
        input.app.run(Command::Activate(tool));
        let start = input.screen(0.075, 0.075);
        let middle = start + vec2(30., 15.);
        let end = start + vec2(60., 30.);
        let far_corner = input.corner(3, 2);
        input.press(start, PointerButton::Primary, PLATFORM_CMD);
        input.frame(PLATFORM_CMD, vec![Event::PointerMoved(middle)]);
        match tool {
            Tool::Move => assert!(matches!(input.uv.drag, Some(Drag::Tool { .. }))),
            _ => assert!(matches!(input.uv.drag, Some(Drag::Boxed { .. }))),
        }
        assert_uv(input.corner(0, 0), DVec2::new(0.1, 0.));
        assert!(input.app.pointer_held);
        input.frame(
            PLATFORM_CMD,
            vec![Event::PointerMoved(end), pointer(end, false, PLATFORM_CMD)],
        );
        assert!(input.uv.drag.is_none());
        assert!(!input.app.pointer_held);
        assert!(!input.app.editor.session.tweak_held);
        assert_uv(input.corner(0, 0), DVec2::new(0.2, 0.));
        assert_uv(input.corner(3, 2), far_corner);
        assert_eq!(input.faces(), &[0]);
        let live = input.app.editor.session.live.as_ref().unwrap();
        assert_eq!(live.base, input.app.editor.scene);
    }
}

#[test]
fn uv_input_drags_a_clicked_element_move_handle() {
    let mut input = UvInput::new();
    input.app.run(Command::Mode(Mode::Vertex));
    input.app.run(Command::Activate(Tool::Tweak));
    let start = input.screen(0., 0.);
    let end = start + vec2(30., -15.);
    input.press(start, PointerButton::Primary, Modifiers::NONE);
    input.release(start, PointerButton::Primary, Modifiers::NONE);
    let grab = input.uv.tweak_clicked.expect("clicked UV point");
    assert!(matches!(
        grab.element,
        operandi_core::TweakElement::Vertex(_)
    ));

    input.press(start, PointerButton::Primary, Modifiers::NONE);
    input.frame(Modifiers::NONE, vec![Event::PointerMoved(end)]);
    assert!(matches!(&input.uv.drag, Some(Drag::Tweak { grab: held, .. }) if *held == grab));
    assert!(input.app.pointer_held);
    assert_uv(input.corner(0, 0), DVec2::new(0.1, 0.05));
    input.release(end, PointerButton::Primary, Modifiers::NONE);
    assert!(input.uv.drag.is_none());
    assert!(!input.app.pointer_held);
    assert_eq!(input.uv.tweak_clicked, Some(grab));
    assert_uv(input.corner(0, 0), DVec2::new(0.1, 0.05));
}

/// UVS-1 §4 Navigation: Alt+drag pans and Ctrl/Cmd+Alt+drag zooms with a
/// tool on too; the tool leaves the UVs alone (Greg, 2026-12-17: the view
/// couldn't move while a tool was on).
#[test]
fn uv_alt_drag_navigates_with_a_tool_on() {
    for tool in [
        Tool::Move,
        Tool::Rotate,
        Tool::EdgeSlide,
        Tool::Bend,
        Tool::Smooth,
    ] {
        let mut input = UvInput::new();
        input.app.editor.scene.selection.faces = vec![0].into();
        input.app.run(Command::Activate(tool));
        // Smooth previews as it starts; compare against that.
        input.frame(Modifiers::NONE, vec![]);
        let uvs = input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"].clone();
        let start = input.screen(0.3, 0.3);
        let end = start + vec2(60., 30.);
        input.press(start, PointerButton::Primary, Modifiers::ALT);
        input.frame(Modifiers::ALT, vec![Event::PointerMoved(end)]);
        assert!(
            matches!(input.uv.drag, Some(Drag::Pan { .. })),
            "{tool:?}: {:?}",
            input.uv.drag.as_ref().map(std::mem::discriminant)
        );
        input.release(end, PointerButton::Primary, Modifiers::ALT);
        assert_uv(input.uv.center, DVec2::new(0.3, 0.6));

        let zoom = input.uv.zoom;
        let zoom_mods = Modifiers::ALT | PLATFORM_CMD;
        input.press(start, PointerButton::Primary, zoom_mods);
        input.frame(zoom_mods, vec![Event::PointerMoved(end)]);
        input.release(end, PointerButton::Primary, zoom_mods);
        assert!(input.uv.zoom > zoom, "{tool:?}");

        let mesh = &input.app.editor.scene.active().unwrap().mesh;
        assert_eq!(mesh.uv_maps["Texture"], uvs, "{tool:?}");
        assert_eq!(
            input.app.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool)
        );
    }
}

/// UIC-307: the UV toolbox's Delete Map and Rectangle run beside an open
/// tool, the Unwrap tool included (Greg, 2026-12-17: both "did nothing";
/// the refusal only showed in the status line).
#[test]
fn uv_seam_delete_and_rectangle_run_with_a_tool_on() {
    let seams = |input: &UvInput| {
        input
            .app
            .editor
            .scene
            .active()
            .unwrap()
            .mesh
            .attributes
            .edge_sets
            .len()
    };
    for tool in [Tool::UvUnwrap, Tool::Move] {
        let mut input = UvInput::new();
        input.app.run(Command::Mode(Mode::Edge));
        input.app.editor.scene.selection.edges = vec![(0, 1)].into();
        input.app.execute("operandi.uv.seam action:add");
        assert_eq!(seams(&input), 1, "{tool:?}");
        input.app.run(Command::Activate(tool));
        input.frame(Modifiers::NONE, vec![]);
        input.app.execute("operandi.uv.seam action:delete");
        assert_eq!(seams(&input), 0, "{tool:?}: {}", input.app.status);
        assert_eq!(
            input.app.editor.session.live.as_ref().map(|l| l.tool),
            Some(tool)
        );

        let mut input = UvInput::new();
        input.app.run(Command::Mode(Mode::Polygon));
        input.app.editor.scene.selection.faces = vec![0].into();
        {
            let mesh = &mut input.app.editor.scene.active_mut().unwrap().mesh;
            let rows = mesh.uv_maps.get_mut("Texture").unwrap();
            for p in rows.iter_mut().flatten().flatten() {
                p.x += p.y * 0.3;
            }
        }
        let before = input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"].clone();
        input.app.run(Command::Activate(tool));
        input.frame(Modifiers::NONE, vec![]);
        input.app.execute("operandi.uv.rectangle");
        let after = &input.app.editor.scene.active().unwrap().mesh.uv_maps["Texture"];
        assert_ne!(after, &before, "{tool:?}: {}", input.app.status);
    }
}
