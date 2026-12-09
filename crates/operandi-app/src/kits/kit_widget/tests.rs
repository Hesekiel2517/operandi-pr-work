//! Lane E's first proof uses the real kit palette and view draw entry points
//! with a nonblocking Loom fixture in place of the worker adapter.
use super::*;
use crate::Operandi;
use eframe::egui::{self, Event, Pos2, RawInput, Rect, Vec2};
use operandi_core::{
    Command,
    camera_light::LightKind,
    command_line,
    item_list::AddItemKind,
    kit_manifest::{PanelDecl, ViewDecl},
    kit_panel,
};
use operandi_kit_api::{
    fixture::Recording,
    identity::{Document, ItemId, Revision, Snapshot},
    interaction::{FormControl, Primitive, WheelUnit},
    value::{ChannelAddress, Value},
};
use std::{cell::RefCell, rc::Rc};

const LOOM: &str = include_str!("../../../../../examples/kits/loom/profile.json");
const LANE_A: &str = include_str!("../../../../../fixtures/kit-api/v1/exchanges.json");
const GENERATION: KitGeneration = KitGeneration(1);

#[derive(Default)]
struct Trace {
    requests: Vec<Request>,
    losses: Vec<(Target, Input)>,
    edits: Vec<ChannelEdit>,
    sequence: u64,
    revision: u64,
    blocked: bool,
}

#[derive(Clone, Copy)]
struct Profile {
    knot: [f64; 2],
    zoom: f64,
    committed_y: f64,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            knot: [100., 80.],
            zoom: 1.,
            committed_y: 80.,
        }
    }
}

struct Loom {
    trace: Rc<RefCell<Trace>>,
    replies: HashMap<Sequence, (Target, Response)>,
    profiles: HashMap<ViewInstance, Profile>,
    light: u64,
}

fn initial() -> Reply {
    serde_json::from_str(LOOM).unwrap()
}

impl Backend for Loom {
    fn snapshot(&mut self, _: &Editor) -> Option<SnapshotBasis> {
        let revision = self.trace.borrow().revision;
        Some(SnapshotBasis {
            document: Document(2),
            snapshot: Snapshot(revision + 1),
            revision: Revision(revision),
        })
    }

    fn sequence(&mut self) -> Result<Sequence, String> {
        let mut trace = self.trace.borrow_mut();
        trace.sequence += 1;
        Ok(Sequence(trace.sequence))
    }

    fn send(&mut self, request: Request) -> Result<(), String> {
        self.trace.borrow_mut().requests.push(request.clone());
        let Target::Widget { view, .. } = request.target else {
            return Err("Expected a widget".into());
        };
        let profile = self.profiles.entry(view).or_default();
        let body = profile_reply(profile, &request, self.light);
        self.replies.insert(
            request.stamp.sequence,
            (
                request.target,
                Response {
                    stamp: request.stamp,
                    body,
                },
            ),
        );
        Ok(())
    }

    fn poll(&mut self, stamp: RequestStamp) -> Result<Option<Response>, String> {
        Ok(if self.trace.borrow().blocked {
            None
        } else {
            self.replies.remove(&stamp.sequence).map(|(_, reply)| reply)
        })
    }

    fn cancel(&mut self, target: Target, reason: Input) {
        self.replies.retain(|_, (owner, _)| *owner != target);
        if let Target::Widget { view, .. } = target {
            match reason {
                Input::CaptureLost => {
                    self.profiles.remove(&view);
                }
                _ => {
                    if let Some(profile) = self.profiles.get_mut(&view) {
                        profile.knot[1] = profile.committed_y;
                    }
                }
            }
        }
        self.trace.borrow_mut().losses.push((target, reason));
    }

    fn commit(
        &mut self,
        editor: &mut Editor,
        target: &Target,
        edit: ChannelEdit,
    ) -> Result<(), String> {
        let Value::Number(value) = edit.value else {
            return Err("Expected a numeric light intensity".into());
        };
        assert_eq!(edit.channel.key, "intensity");
        assert_eq!(edit.basis.revision, Revision(self.trace.borrow().revision));
        // Exercise the ordinary document command and undo stack at C's seam.
        command_line::run_line(
            editor,
            &format!(
                "item.channel intensity {value} item:{}",
                edit.channel.item.0
            ),
        )
        .expect("registered item.channel command")?;
        if let Target::Widget { view, .. } = target {
            self.profiles.get_mut(view).unwrap().committed_y = value;
        }
        let mut trace = self.trace.borrow_mut();
        trace.edits.push(edit);
        trace.revision += 1;
        Ok(())
    }
}

fn profile_reply(profile: &mut Profile, request: &Request, light: u64) -> Reply {
    let final_edit = match &request.input {
        Input::Wheel { delta, unit, .. } => {
            let steps = match unit {
                WheelUnit::Point => delta[1] / 50.,
                WheelUnit::Line => delta[1],
                WheelUnit::Page => delta[1] * 10.,
            };
            profile.zoom = (profile.zoom + steps * 0.25).clamp(0.5, 2.);
            false
        }
        Input::Motion { point } | Input::Release { point, .. } => {
            profile.knot[1] = point[1].clamp(20., 140.);
            matches!(request.input, Input::Release { .. })
        }
        Input::Key { key, pressed: true } if key == Key::ArrowUp.name() => {
            profile.knot[1] = (profile.knot[1] - 4.).max(20.);
            true
        }
        _ => false,
    };
    let Reply::Widget {
        mut form, mut draw, ..
    } = initial()
    else {
        unreachable!()
    };
    let [x, y] = profile.knot;
    let knot = [x, y, 0.];
    if let FormControl::HitRegion { bounds, .. } = &mut form[0] {
        *bounds = [x - 8., y - 8., 16., 16.];
    }
    draw[0].primitive = Primitive::Line {
        start: [x - 84. * profile.zoom, 144., 0.],
        end: knot,
    };
    draw[1].primitive = Primitive::Line {
        start: knot,
        end: [x + 84. * profile.zoom, 144., 0.],
    };
    draw[2].primitive = Primitive::Point { position: knot };
    let edit = final_edit.then(|| ChannelEdit {
        basis: request.basis,
        channel: ChannelAddress {
            item: ItemId(light),
            key: "intensity".into(),
        },
        value: Value::Number(y),
    });
    Reply::Widget { form, draw, edit }
}

struct Proof {
    app: Operandi,
    ctx: egui::Context,
    dir: std::path::PathBuf,
    kit: String,
    id: String,
    origin: Pos2,
    trace: Rc<RefCell<Trace>>,
}

impl Proof {
    fn new(name: &str, panel: bool) -> Self {
        let kit = format!("loom_{name}");
        let dir = std::env::temp_dir().join(format!("operandi-{kit}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = Operandi::empty_at(dir.clone());
        app.editor
            .dispatch(Command::AddItem(AddItemKind::Light(LightKind::Point)))
            .unwrap();
        let light = app.editor.scene.selection.item.unwrap();
        let trace = Rc::new(RefCell::new(Trace::default()));
        let id = format!("{kit}.profile");
        if panel {
            let decl: PanelDecl =
                serde_json::from_value(serde_json::json!({"id":"profile", "label":"Loom Profile"}))
                    .unwrap();
            kit_panel::set_kit_panels(&kit, "Loom", &[decl]);
        } else {
            let decl: ViewDecl = serde_json::from_value(
                serde_json::json!({"id":"profile", "label":"Loom Profile", "image":"fixture.png"}),
            )
            .unwrap();
            kit_panel::set_kit_views(&kit, "Loom", &[decl]);
        }
        app.kit_ui
            .widgets
            .register(
                panel,
                id.clone(),
                GENERATION,
                Gestures {
                    pointer: vec![Button::Primary],
                    wheel: true,
                    keys: vec![Key::ArrowUp],
                    text: false,
                },
                initial(),
                Box::new(Loom {
                    trace: Rc::clone(&trace),
                    profiles: HashMap::new(),
                    replies: HashMap::new(),
                    light,
                }),
            )
            .unwrap();
        Self {
            app,
            ctx: egui::Context::default(),
            dir,
            kit,
            id,
            origin: Pos2::ZERO,
            trace,
        }
    }

    fn frame(&mut self, surfaces: &[Surface], events: Vec<Event>, focused: bool) -> String {
        let output = self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.))),
                events,
                focused,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for (i, surface) in surfaces.iter().enumerate() {
                        let left = ui.max_rect().left() + i as f32 * 320.;
                        let area = Rect::from_min_size(
                            egui::pos2(left, ui.max_rect().top()),
                            Vec2::new(300., 450.),
                        );
                        let mut child =
                            ui.new_child(egui::UiBuilder::new().id_salt(surface).max_rect(area));
                        if i == 0 {
                            self.origin = match surface {
                                Surface::Panel => child.available_rect_before_wrap().min,
                                Surface::View(_) => {
                                    area.min
                                        + egui::vec2(0., crate::viewport_buttons::HEADER_CLEARANCE)
                                }
                            };
                        }
                        match *surface {
                            Surface::Panel => self.app.kit_panel_ui(&mut child, &self.id),
                            Surface::View(key) => self.app.kit_view_pane(&mut child, key, &self.id),
                        }
                    }
                });
                self.app.finish_kit_widget_frame();
            },
        );
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn button(&self, pressed: bool, y: f32) -> Event {
        Event::PointerButton {
            pos: self.origin + egui::vec2(100., y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn profile_guide_start(&self, surface: Surface) -> f64 {
        let (_, instance) = self
            .app
            .kit_ui
            .widgets
            .instances
            .iter()
            .find(|(key, _)| key.1 == surface)
            .unwrap();
        match instance.content.primitives()[0].primitive {
            Primitive::Line { start, .. } => start[0],
            _ => panic!("expected profile line"),
        }
    }
}

impl Drop for Proof {
    fn drop(&mut self) {
        kit_panel::forget_kit(&self.kit);
        kit_panel::forget_kit_views(&self.kit);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn kit_widget_palette_drag_and_keyboard_each_make_one_undo() {
    let panel = [Surface::Panel];
    let mut proof = Proof::new("edits", true);
    let base = proof.app.editor.scene.clone();
    proof.frame(&panel, vec![], true);
    proof.frame(&panel, vec![proof.button(true, 80.)], true);
    let motion = Event::PointerMoved(proof.origin + egui::vec2(100., 120.));
    proof.frame(&panel, vec![motion], true);
    assert_eq!(proof.app.editor.scene, base);
    proof.frame(&panel, vec![proof.button(false, 120.)], true);
    proof.frame(&panel, vec![], true);
    assert_eq!(proof.trace.borrow().edits.len(), 1);
    let dragged = proof.app.editor.scene.clone();
    assert_ne!(dragged, base);
    proof.frame(
        &panel,
        vec![Event::Key {
            key: Key::ArrowUp,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        true,
    );
    proof.frame(&panel, vec![], true);
    assert_eq!(proof.trace.borrow().edits.len(), 2);
    let keyed = proof.app.editor.scene.clone();
    proof.app.editor.dispatch(Command::Undo).unwrap();
    assert_eq!(proof.app.editor.scene, dragged);
    proof.app.editor.dispatch(Command::Undo).unwrap();
    assert_eq!(proof.app.editor.scene, base);
    proof.app.editor.dispatch(Command::Redo).unwrap();
    proof.app.editor.dispatch(Command::Redo).unwrap();
    assert_eq!(proof.app.editor.scene, keyed);
}

#[test]
fn kit_widget_docked_wheel_is_local_and_disable_restores_placeholder() {
    let views = [Surface::View(70), Surface::View(71)];
    let mut proof = Proof::new("views", false);
    proof.frame(&views, vec![], true);
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: Vec2::Y,
        modifiers: egui::Modifiers::SHIFT,
    };
    proof.frame(
        &views,
        vec![
            Event::PointerMoved(proof.origin + egui::vec2(100., 80.)),
            wheel,
        ],
        true,
    );
    proof.frame(&views, vec![], true);
    assert_eq!(proof.profile_guide_start(views[0]), -5.);
    assert_eq!(proof.profile_guide_start(views[1]), 16.);
    let trace = proof.trace.borrow();
    assert!(trace.edits.is_empty());
    assert_eq!(trace.requests.len(), 1);
    assert!(trace.requests[0].modifiers.shift);
    assert!(matches!(
        trace.requests[0].input,
        Input::Wheel {
            unit: WheelUnit::Line,
            delta: [0., 1.],
            ..
        }
    ));
    drop(trace);
    proof.app.kit_ui.widgets.revoke(&proof.kit, GENERATION);
    kit_panel::forget_kit_views(&proof.kit);
    let picture = proof.frame(&views, vec![], true);
    assert!(picture.contains("its kit is off"));
    assert!(proof.app.kit_ui.widgets.instances.is_empty());
}

#[test]
fn kit_widget_focus_and_close_discard_pending_edits() {
    let panel = [Surface::Panel];
    let mut proof = Proof::new("cancel", true);
    proof.frame(&panel, vec![], true);
    proof.frame(&panel, vec![proof.button(true, 80.)], true);
    proof.frame(&panel, vec![], true);
    proof.trace.borrow_mut().blocked = true;
    proof.frame(&panel, vec![proof.button(false, 110.)], true);
    proof.frame(&panel, vec![Event::WindowFocused(false)], false);
    assert_eq!(
        proof.trace.borrow().losses.last().unwrap().1,
        Input::FocusLost
    );
    proof.trace.borrow_mut().blocked = false;
    proof.frame(&panel, vec![], true);
    assert!(proof.trace.borrow().edits.is_empty());

    proof.frame(&panel, vec![proof.button(true, 80.)], true);
    proof.frame(&[], vec![], true);
    assert_eq!(
        proof.trace.borrow().losses.last().unwrap().1,
        Input::CaptureLost
    );
    assert!(proof.app.kit_ui.widgets.instances.is_empty());
}

#[test]
fn kit_widget_accepts_lane_a_fixture_and_rejects_invalid_content_as_a_unit() {
    let recording: Recording = serde_json::from_str(LANE_A).unwrap();
    let widget = &recording.exchanges[2];
    assert!(matches!(widget.request.target, Target::Widget { .. }));
    assert!(content::Content::validate(widget.reply.body.clone()).is_ok());

    let mut malformed = initial();
    if let Reply::Widget { ref mut form, .. } = malformed {
        form.push(form[0].clone());
    }
    assert!(content::Content::validate(malformed).is_err());
    let mut malformed = initial();
    if let Reply::Widget { ref mut draw, .. } = malformed {
        draw[0].primitive = Primitive::Point {
            position: [f64::NAN, 0., 0.],
        };
    }
    assert!(content::Content::validate(malformed).is_err());
}

#[test]
fn kit_widget_rejects_a_stale_release_and_expires_a_stalled_callback() {
    let panel = [Surface::Panel];
    let mut proof = Proof::new("stale", true);
    proof.frame(&panel, vec![], true);
    proof.frame(&panel, vec![proof.button(true, 80.)], true);
    proof.frame(&panel, vec![], true);
    proof.trace.borrow_mut().blocked = true;
    proof.frame(&panel, vec![proof.button(false, 110.)], true);
    assert!(matches!(
        proof.trace.borrow().requests.last().unwrap().input,
        Input::Release { .. }
    ));
    proof.trace.borrow_mut().revision += 1;
    proof.trace.borrow_mut().blocked = false;
    proof.frame(&panel, vec![], true);
    assert_eq!(proof.trace.borrow().losses.last().unwrap().1, Input::Cancel);
    assert!(proof.trace.borrow().edits.is_empty());

    proof.frame(&panel, vec![proof.button(true, 80.)], true);
    let instance = proof
        .app
        .kit_ui
        .widgets
        .instances
        .values_mut()
        .next()
        .unwrap();
    let (_, sent) = instance.pending.as_mut().unwrap();
    *sent = Instant::now() - REPLY_DEADLINE;
    proof.frame(&panel, vec![], true);
    assert_eq!(proof.app.status, "Kit widget did not reply in time");
    assert!(proof.trace.borrow().edits.is_empty());
}
