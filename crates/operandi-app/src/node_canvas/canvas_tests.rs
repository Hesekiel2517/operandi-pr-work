//! The shared node canvas inside egui: real pointer events through
//! `canvas::show`, and drawing models that have odd or missing parts.
use super::canvas::{CanvasInput, CanvasOutput, show};
use super::events::{CancelReason, CanvasEvent, MoveEnd, WireDrop};
use super::gesture::CanvasState;
use super::gesture_tests::{A_OUT, B_IN, EMPTY, accepts, editable};
use super::model::{BoxId, BoxLook, CanvasModel, Interaction, PortRef, Side, Stub};
use super::nav::SimpleNav;
use super::style::{CanvasStyle, KeyFocus, StubStyle, WireWidth};
use super::view::CanvasView;
use crate::tests::pointer;
use eframe::egui::{
    self, CentralPanel, Color32, Context, Event, Frame, Modifiers, Pos2, Rect, pos2, vec2,
};

const SIZE: egui::Vec2 = egui::vec2(800., 600.);

/// A level that keeps one canvas and every event it reported.
struct Level {
    model: CanvasModel,
    style: CanvasStyle,
    state: CanvasState,
    view: CanvasView,
    events: Vec<CanvasEvent>,
    /// When false the frame shows something else instead of the canvas.
    shown: bool,
}

impl Level {
    fn new(model: CanvasModel) -> Self {
        Self {
            model,
            style: CanvasStyle::default(),
            state: CanvasState::default(),
            view: CanvasView::default(),
            events: vec![],
            shown: true,
        }
    }

    /// One frame with `input`; the canvas's output when it was shown.
    fn frame(&mut self, ctx: &Context, input: Vec<Event>) -> Option<CanvasOutput> {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: input,
            ..Default::default()
        };
        let mut out = None;
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                if !self.shown {
                    ui.label("another view");
                    return;
                }
                let input = CanvasInput {
                    model: &self.model,
                    style: &self.style,
                    nav: &SimpleNav,
                    accepts: &accepts,
                };
                out = Some(show(ui, &mut self.state, &mut self.view, &input));
            });
        });
        if let Some(o) = &out {
            self.events.extend(o.events.iter().cloned());
        }
        out
    }

    fn press(&mut self, ctx: &Context, at: Pos2) {
        self.frame(ctx, vec![Event::PointerMoved(at)]);
        self.frame(ctx, vec![pointer(at, true, Modifiers::NONE)]);
    }

    fn move_to(&mut self, ctx: &Context, at: Pos2) -> Option<CanvasOutput> {
        self.frame(ctx, vec![Event::PointerMoved(at)])
    }

    fn drag(&mut self, ctx: &Context, from: Pos2, to: Pos2) {
        self.press(ctx, from);
        for k in 1..=4 {
            self.move_to(ctx, from + (to - from) * (k as f32 / 4.));
        }
        self.frame(ctx, vec![pointer(to, false, Modifiers::NONE)]);
        self.frame(ctx, vec![]);
    }
}

#[test]
fn a_press_and_release_in_place_is_a_click_not_a_move() {
    let ctx = Context::default();
    let mut level = Level::new(editable());
    level.press(&ctx, pos2(50., 40.));
    level.frame(&ctx, vec![pointer(pos2(51., 40.), false, Modifiers::NONE)]);
    let [CanvasEvent::Clicked(hits)] = level.events.as_slice() else {
        panic!("{:?}", level.events);
    };
    assert_eq!(hits.node, Some(BoxId::new("a")));
}

#[test]
fn dragging_a_box_through_egui_moves_it_from_start_to_finish() {
    let ctx = Context::default();
    let mut level = Level::new(editable());
    level.drag(&ctx, pos2(50., 40.), pos2(130., 80.));
    let a = BoxId::new("a");
    assert_eq!(
        level.events.first(),
        Some(&CanvasEvent::MoveStarted {
            id: a.clone(),
            from: [0., 0.],
        })
    );
    assert_eq!(
        level.events.last(),
        Some(&CanvasEvent::MoveEnded {
            id: a,
            from: [0., 0.],
            to: [80., 40.],
            end: MoveEnd::Finished,
        })
    );
    assert!(level.state.is_idle());
}

#[test]
fn drawing_a_wire_through_egui_reports_the_drop_and_shows_the_loose_end() {
    let ctx = Context::default();
    let mut level = Level::new(editable());
    level.press(&ctx, A_OUT);
    level.move_to(&ctx, A_OUT + vec2(40., 20.));
    let out = level.move_to(&ctx, B_IN).unwrap();
    // The pointer is over the target port; nothing is dropped yet.
    assert_eq!(out.hover.port, Some(PortRef::new("b", "in", Side::Input)));
    assert!(level.events.is_empty());
    level.frame(&ctx, vec![pointer(B_IN, false, Modifiers::NONE)]);
    assert_eq!(
        level.events,
        [CanvasEvent::WireDropped {
            from: PortRef::new("a", "out", Side::Output),
            lifted: None,
            drop: WireDrop::Compatible {
                to: PortRef::new("b", "in", Side::Input),
            },
        }]
    );
}

#[test]
fn a_drag_survives_frames_without_the_canvas() {
    let ctx = Context::default();
    let mut level = Level::new(editable());
    level.press(&ctx, pos2(50., 40.));
    level.move_to(&ctx, pos2(70., 40.));
    level.shown = false;
    level.move_to(&ctx, pos2(80., 40.));
    level.shown = true;
    level.move_to(&ctx, pos2(90., 40.));
    assert!(!level.state.is_idle());
    assert!(matches!(
        level.events.last(),
        Some(CanvasEvent::BoxMoved { to: [40., 0.], .. })
    ));
}

#[test]
fn a_drag_released_while_the_canvas_was_not_drawn_is_cancelled() {
    let ctx = Context::default();
    let mut level = Level::new(editable());
    level.press(&ctx, pos2(50., 40.));
    level.move_to(&ctx, pos2(70., 40.));
    level.move_to(&ctx, pos2(90., 40.));
    level.shown = false;
    level.frame(&ctx, vec![pointer(pos2(95., 40.), false, Modifiers::NONE)]);
    level.frame(&ctx, vec![]);
    level.shown = true;
    level.move_to(&ctx, pos2(100., 40.));
    assert_eq!(
        level.events.last(),
        Some(&CanvasEvent::MoveEnded {
            id: BoxId::new("a"),
            from: [0., 0.],
            to: [40., 0.],
            end: MoveEnd::Cancelled(CancelReason::LostCapture),
        })
    );
    assert!(level.state.is_idle());
}

#[test]
fn eguis_escape_ends_a_drag_as_a_drop_unless_the_style_cancels() {
    for cancels in [false, true] {
        let ctx = Context::default();
        let mut level = Level::new(editable());
        level.style.escape_cancels = cancels;
        level.press(&ctx, A_OUT);
        level.move_to(&ctx, A_OUT + vec2(30., 0.));
        level.move_to(&ctx, EMPTY);
        level.frame(&ctx, vec![key(egui::Key::Escape)]);
        let want = if cancels {
            WireDrop::Cancelled(CancelReason::Escape)
        } else {
            WireDrop::Empty
        };
        assert_eq!(
            level.events,
            [CanvasEvent::WireDropped {
                from: PortRef::new("a", "out", Side::Output),
                lifted: None,
                drop: want,
            }]
        );
        assert!(level.state.is_idle());
    }
}

#[test]
fn a_canvas_whose_keys_follow_focus_takes_it_when_clicked() {
    for (keys, reaches) in [
        (KeyFocus::HoveredOrFocused, true),
        (KeyFocus::Hovered, false),
    ] {
        let ctx = Context::default();
        let mut level = Level::new(editable());
        level.style.keys = keys;
        level.press(&ctx, EMPTY);
        level.frame(&ctx, vec![pointer(EMPTY, false, Modifiers::NONE)]);
        level.events.clear();
        // The pointer leaves the window; Delete still reaches a focused canvas.
        level.frame(&ctx, vec![Event::PointerGone]);
        level.frame(&ctx, vec![key(egui::Key::Delete)]);
        let want = if reaches {
            vec![CanvasEvent::DeleteKey { backspace: false }]
        } else {
            vec![]
        };
        assert_eq!(level.events, want, "{keys:?}");
    }
}

fn key(key: egui::Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn the_output_reports_the_transform_after_the_view_changed() {
    let ctx = Context::default();
    let mut level = Level::new(editable());
    level.drag(&ctx, EMPTY, EMPTY + vec2(30., 10.));
    let out = level.frame(&ctx, vec![]).unwrap();
    assert_eq!(out.transform.pan, level.view.pan);
    assert_eq!(level.view.pan, vec2(30., 10.));
    assert!(out.response.rect.contains(EMPTY));
    assert_eq!(out.hover, Default::default());
}

/// Boxes, ports, wires and stubs with missing or odd parts.
fn odd_model() -> CanvasModel {
    let mut m = editable();
    m.boxes[0].look = BoxLook {
        header: Some(Color32::DARK_BLUE),
        locked: true,
        ..BoxLook::default()
    };
    m.boxes[0].title = "a".into();
    m.boxes[0].header_h = 20.;
    m.boxes[0].selected = true;
    m.boxes[0].ports[0].label = Some("out".into());
    m.boxes[1].ports[0].label = Some("in".into());
    m.boxes[1].rect = [300., 100., 0., 0.];
    m.boxes[2].hidden = true;
    m.wires[0].selected = true;
    m.wires.push(super::geometry_tests::wire(
        "gone",
        ("a", "out"),
        ("nowhere", "in"),
    ));
    m.stubs = vec![
        Stub {
            id: "to c".into(),
            at: PortRef::new("a", "out", Side::Output),
        },
        Stub {
            id: "on hidden".into(),
            at: PortRef::new("c", "in", Side::Input),
        },
        Stub {
            id: "no box".into(),
            at: PortRef::new("nowhere", "in", Side::Input),
        },
    ];
    m
}

#[test]
fn drawing_odd_models_and_every_overlay_does_not_panic() {
    let styles = [CanvasStyle::default(), {
        let mut s = CanvasStyle {
            stub: StubStyle::Tail { length: 20. },
            preview_move: true,
            ..CanvasStyle::default()
        };
        s.paint.background = None;
        s.paint.drag_curve = false;
        s.paint.wire_width = WireWidth::Scaled { base: 2., min: 1. };
        s
    }];
    for model in [CanvasModel::default(), odd_model()] {
        for style in styles {
            for zoom in [0.1, 1., 3.] {
                let ctx = Context::default();
                let mut level = Level::new(model.clone());
                level.style = style;
                level.view.zoom = zoom;
                level.frame(&ctx, vec![]);
                // A box move, a wire drawn back to its port, a pan.
                level.drag(&ctx, pos2(50., 40.) * zoom, pos2(90., 60.) * zoom);
                level.drag(&ctx, A_OUT * zoom, A_OUT * zoom + vec2(30., 0.));
                level.drag(&ctx, EMPTY, EMPTY + vec2(-20., 5.));
            }
        }
    }
    let mut ro = odd_model();
    ro.interaction = Interaction::ReadOnly;
    let ctx = Context::default();
    let mut level = Level::new(ro);
    level.drag(&ctx, pos2(50., 40.), pos2(90., 60.));
    assert!(level.events.is_empty(), "{:?}", level.events);
}
