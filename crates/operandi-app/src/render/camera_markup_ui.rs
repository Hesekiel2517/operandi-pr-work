//! Camera Markup (Camera Properties > Images > Markup): draw notes over
//! the view through a camera, frame by frame, and save each frame's
//! drawing as a picture. Modo 17.1's camera Markup paints into an Image
//! Sequence; Operandi keeps vector strokes on the camera
//! (`operandi_core::camera_markup`) and writes PNGs on Save, so drawings
//! stay editable, undoable and readable by agents (`markup_get`).
//!
//! Drawing works while Draw Markup is on and a view looks through a
//! camera that has Markup: a drag inside the camera frame adds a stroke;
//! with Eraser a click removes the stroke under it and Shift+click clears
//! the frame (Erase Image). Navigation chords keep navigating.
use crate::window_layout::option_row;
use eframe::egui::{self, Color32, Event, Modifiers, PointerButton, Pos2, Rect, Stroke, Ui, pos2};
use operandi_core::camera_light::CameraEdit;
use operandi_core::camera_markup::{self, Markup, MarkupEdit};
use operandi_core::editor::Command;
use std::cell::RefCell;

/// Brush sizes offered, pixels of the Markup's resolution.
const SIZES: [f64; 4] = [2.0, 4.0, 8.0, 16.0];
/// Colour presets (linear RGB).
const PRESETS: [[f64; 3]; 6] = [
    [1.0, 0.0, 0.0],
    [1.0, 0.75, 0.0],
    [0.0, 0.8, 0.1],
    [0.0, 0.35, 1.0],
    [1.0, 1.0, 1.0],
    [0.0, 0.0, 0.0],
];
/// Width of the colour picker button, the size of two swatches.
const PICKER_WIDTH: f32 = 28.0;
/// A text's size (pixels to the em) is the brush size times this, so the
/// four brush sizes give 16, 32, 64 and 128 px lettering.
const TEXT_SCALE: f64 = 8.0;
/// Width of the box a text is typed in, view pixels.
const TEXT_BOX_WIDTH: f32 = 220.0;
/// How near a click must be to a stroke to erase it, in view pixels.
const ERASE_REACH_PX: f32 = 6.0;

/// The Markup tool's settings and the stroke being drawn. Session
/// state, not saved.
struct Tool {
    armed: bool,
    eraser: bool,
    color: [f64; 3],
    size: f64,
    /// Text: a click places a text instead of starting a line.
    text: bool,
    /// The camera and frame-space points of the stroke in progress.
    drawing: Option<(u64, Vec<[f64; 2]>)>,
    /// The text being typed: its camera, start point and characters.
    typing: Option<(u64, [f64; 2], String)>,
}

thread_local! {
    static TOOL: RefCell<Tool> = const {
        RefCell::new(Tool { armed: false, eraser: false, text: false, color: [1.0, 0.0, 0.0], size: 4.0, drawing: None, typing: None })
    };
}

fn with<R>(f: impl FnOnce(&mut Tool) -> R) -> R {
    TOOL.with(|t| f(&mut t.borrow_mut()))
}

/// Linear 0..1 to an sRGB colour for the view.
fn shown(c: [f64; 3], alpha: u8) -> Color32 {
    let to = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round() as u8
    };
    Color32::from_rgba_unmultiplied(to(c[0]), to(c[1]), to(c[2]), alpha)
}

fn frame_of(scene: &operandi_core::Scene) -> i32 {
    scene
        .time
        .current_frame()
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl crate::Operandi {
    fn markup_edit(&mut self, id: u64, edit: MarkupEdit) {
        self.run(Command::EditCamera {
            item: id,
            edit: CameraEdit::Markup(edit),
        });
    }

    /// Where Assign Markup saves by default: beside the scene file, else
    /// in the data folder, as `<scene>_<camera>_####.png`.
    fn markup_default_path(&self, camera: &str) -> String {
        let clean = |s: &str| {
            s.chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect::<String>()
        };
        let (dir, stem) = match &self.path {
            Some(p) => (
                p.parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_default(),
                p.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            None => (
                self.environment.paths().data_root().to_path_buf(),
                "untitled".to_owned(),
            ),
        };
        dir.join("markup")
            .join(format!("{}_{}_####.png", clean(&stem), clean(camera)))
            .to_string_lossy()
            .into_owned()
    }

    /// The Markup rows under Camera Properties > Images.
    pub(crate) fn camera_markup_rows(
        &mut self,
        ui: &mut Ui,
        id: u64,
        name: &str,
        markup: Option<&Markup>,
        size: [u32; 2],
    ) {
        ui.add_space(4.);
        let Some(m) = markup else {
            if option_row::button(ui, "Assign Markup")
                .on_hover_text(
                    "Draw notes over this camera's view, frame by frame, and save them as pictures",
                )
                .clicked()
            {
                let resolution = [
                    size[0].clamp(1, camera_markup::MAX_RESOLUTION),
                    size[1].clamp(1, camera_markup::MAX_RESOLUTION),
                ];
                let path = self.markup_default_path(name);
                self.markup_edit(id, MarkupEdit::Assign { resolution, path });
            }
            return;
        };
        let frame = frame_of(&self.editor.scene);
        option_row::value(
            ui,
            "Markup",
            &format!("{} × {} px", m.resolution[0], m.resolution[1]),
        );
        option_row::value(ui, "Save To", &m.path).on_hover_text(m.path.as_str());
        Self::markup_tool_rows(ui);
        let shown_frame = m.shown_frame(frame);
        let here = m.frames.get(&frame).map_or(0, Vec::len);
        option_row::value(
            ui,
            "This Frame",
            &match shown_frame {
                Some(f) if f == frame => format!("{here} strokes"),
                Some(f) => format!("held from frame {f}"),
                None => "no drawing".to_owned(),
            },
        );
        let previous = m.neighbour(frame, false);
        let next = m.neighbour(frame, true);
        // Wrapped, so the buttons stack in a narrow panel instead of
        // running under the tab strip.
        option_row::row(ui, "", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(previous.is_some(), egui::Button::new("◀ Previous Image"))
                    .clicked()
                {
                    self.markup_go_to(previous);
                }
                if ui
                    .add_enabled(next.is_some(), egui::Button::new("Next Image ▶"))
                    .clicked()
                {
                    self.markup_go_to(next);
                }
            });
        });
        let mut hold = m.frame_hold;
        if option_row::check(ui, "Frame Hold", &mut hold)
            .on_hover_text("A drawing shows on every later frame until the next drawing")
            .changed()
        {
            self.markup_edit(id, MarkupEdit::FrameHold(hold));
        }
        if !m.frame_hold {
            let mut h = m.hold;
            option_row::row(ui, "Hold", |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut h)
                            .range(1..=100_000)
                            .suffix(" frames"),
                    )
                    .on_hover_text("How many frames a drawing shows")
                    .changed()
                {
                    self.markup_edit(id, MarkupEdit::Hold(h.max(1)));
                }
            });
        }
        option_row::row(ui, "", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(here > 0, egui::Button::new("Erase Image"))
                    .on_hover_text("Clear this frame's drawing")
                    .clicked()
                {
                    self.markup_edit(id, MarkupEdit::Clear(frame));
                }
                if ui
                    .add_enabled(!m.frames.is_empty(), egui::Button::new("Save"))
                    .on_hover_text("Write one picture per drawn frame")
                    .clicked()
                {
                    match m.save() {
                        Ok(files) => {
                            self.status =
                                format!("Markup: saved {} picture(s) to {}", files.len(), m.path)
                        }
                        Err(e) => self.status = format!("Markup: could not save: {e}"),
                    }
                }
                if ui
                    .button("Remove Markup")
                    .on_hover_text("Remove the Markup and its drawings from this camera")
                    .clicked()
                {
                    with(|t| t.armed = false);
                    self.markup_edit(id, MarkupEdit::Remove);
                }
            });
        });
    }

    /// Draw Markup, Eraser, brush size and colour: the tool's own
    /// settings, kept for the session.
    fn markup_tool_rows(ui: &mut Ui) {
        let (mut armed, mut eraser, mut text, mut color, size_now) =
            with(|t| (t.armed, t.eraser, t.text, t.color, t.size));
        option_row::row(ui, "", |ui| {
            if ui
                .toggle_value(&mut armed, "Draw Markup")
                .on_hover_text("Drag in the camera frame of a view looking through this camera")
                .changed()
            {
                with(|t| t.armed = armed);
            }
            if ui
                .toggle_value(&mut eraser, "Eraser")
                .on_hover_text("Click a stroke to erase it; Shift+click erases the whole frame")
                .changed()
            {
                with(|t| {
                    t.eraser = eraser;
                    t.text &= !eraser;
                });
            }
            if ui
                .toggle_value(&mut text, "Text")
                .on_hover_text("Click in the camera frame and type; Enter places the text, Escape drops it. Its size follows the brush (brush × 8 px)")
                .changed()
            {
                with(|t| {
                    t.text = text;
                    t.eraser &= !text;
                });
            }
        });
        option_row::row(ui, "Brush", |ui| {
            for s in SIZES {
                if ui.selectable_label(size_now == s, format!("{s}")).clicked() {
                    with(|t| t.size = s);
                }
            }
        });
        option_row::row(ui, "Colour", |ui| {
            for p in PRESETS {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(16., 16.), egui::Sense::click());
                ui.painter().rect_filled(rect, 2., shown(p, 255));
                if p == color {
                    ui.painter().rect_stroke(
                        rect,
                        2.,
                        Stroke::new(2.0_f32, ui.visuals().strong_text_color()),
                        egui::StrokeKind::Outside,
                    );
                }
                if resp.clicked() {
                    with(|t| t.color = p);
                }
            }
            // A swatch-sized picker: in the row's fill layout it would
            // stretch across the panel.
            let mut rgb = color.map(|v| v as f32);
            let picked = ui
                .allocate_ui_with_layout(
                    egui::vec2(PICKER_WIDTH, 16.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().interact_size = egui::vec2(PICKER_WIDTH, 16.);
                        ui.color_edit_button_rgb(&mut rgb).changed()
                    },
                )
                .inner;
            if picked {
                color = rgb.map(f64::from);
                with(|t| t.color = color);
            }
        });
    }

    fn markup_go_to(&mut self, frame: Option<i32>) {
        if let Some(f) = frame {
            let rate = self.editor.scene.time.rate;
            let t = operandi_core::animation::at_frames(rate, f64::from(f));
            if let Err(e) = self.editor.set_current_time(t, false) {
                self.status = e.to_string();
            }
        }
    }

    /// The camera a view looking through it shows, with its Markup and
    /// the camera frame's rectangle in the view `r`.
    fn markup_view(&self, r: Rect) -> Option<(u64, &Markup, Rect)> {
        if !self.camera.through {
            return None;
        }
        let scene = &self.editor.scene;
        let id = crate::camera_light_ui::view_camera(scene)?;
        let c = scene.item(id)?.camera.as_ref()?;
        let m = c.markup.as_ref()?;
        let [w, h] = c.render_size(scene.render.frame);
        Some((
            id,
            m,
            crate::camera_props_ui::frame_rect_for(r, w as f32 / h.max(1) as f32),
        ))
    }

    /// Draw Markup takes presses in the camera frame, and the moves and
    /// release of a stroke it started, before the view's tools see them.
    pub(crate) fn markup_take_events(&mut self, ui: &Ui, r: Rect, events: &mut Vec<Event>) {
        if !with(|t| t.armed) {
            with(|t| {
                t.drawing = None;
                t.typing = None;
            });
            return;
        }
        let Some((id, _, frame_rect)) = self.markup_view(r) else {
            return;
        };
        self.markup_text_entry(ui, frame_rect);
        // A stroke whose release this view never saw still ends.
        if with(|t| t.drawing.is_some()) && !ui.input(|i| i.pointer.any_down()) {
            self.markup_finish();
        }
        let to_frame = |p: Pos2| {
            [
                f64::from((p.x - frame_rect.left()) / frame_rect.width()),
                f64::from((p.y - frame_rect.top()) / frame_rect.height()),
            ]
        };
        let mut taken = Vec::new();
        for (k, event) in events.iter().enumerate() {
            match *event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                } if frame_rect.contains(pos) && crate::input::navigation(modifiers).is_none() => {
                    self.markup_press(id, to_frame(pos), modifiers, frame_rect);
                    taken.push(k);
                }
                Event::PointerMoved(pos) if with(|t| t.drawing.is_some()) => {
                    let p = to_frame(pos);
                    with(|t| {
                        if let Some((_, points)) = &mut t.drawing
                            && points.last() != Some(&p)
                            && points.len() < camera_markup::MAX_POINTS
                        {
                            points.push(p);
                        }
                    });
                    ui.ctx().request_repaint();
                    taken.push(k);
                }
                Event::PointerButton {
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } if with(|t| t.drawing.is_some()) => {
                    self.markup_finish();
                    taken.push(k);
                }
                _ => {}
            }
        }
        for k in taken.into_iter().rev() {
            events.remove(k);
        }
    }

    fn markup_press(&mut self, id: u64, at: [f64; 2], modifiers: Modifiers, frame_rect: Rect) {
        let frame = frame_of(&self.editor.scene);
        if with(|t| t.text) {
            // A click elsewhere places the text being typed first.
            self.markup_place_text();
            with(|t| t.typing = Some((id, at, String::new())));
            return;
        }
        if with(|t| t.eraser) {
            if modifiers.shift {
                self.markup_edit(id, MarkupEdit::Clear(frame));
                return;
            }
            let Some(m) = self
                .editor
                .scene
                .item(id)
                .and_then(|i| i.camera.as_ref())
                .and_then(|c| c.markup.as_ref())
            else {
                return;
            };
            let reach = f64::from(ERASE_REACH_PX / frame_rect.width().max(1.0));
            if let Some(index) = m.stroke_at(frame, at, reach) {
                self.markup_edit(id, MarkupEdit::Erase { frame, index });
            }
            return;
        }
        with(|t| t.drawing = Some((id, vec![at])));
    }

    /// The box the text is typed in, at its start point in the view;
    /// Enter places it, Escape drops it.
    fn markup_text_entry(&mut self, ui: &Ui, frame_rect: Rect) {
        let Some((_, at, mut text)) = with(|t| t.typing.clone()) else {
            return;
        };
        let pos = pos2(
            frame_rect.left() + at[0] as f32 * frame_rect.width(),
            frame_rect.top() + at[1] as f32 * frame_rect.height(),
        );
        let color = with(|t| t.color);
        let mut done = None;
        egui::Area::new(egui::Id::new("camera-markup-text"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .hint_text("Type, then Enter")
                        .text_color(shown(color, 255))
                        .desired_width(TEXT_BOX_WIDTH),
                );
                edit.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(false);
                } else if edit.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
            });
        with(|t| {
            if let Some((_, _, typed)) = &mut t.typing {
                *typed = text;
            }
        });
        match done {
            Some(true) => self.markup_place_text(),
            Some(false) => with(|t| t.typing = None),
            None => {}
        }
    }

    /// The typed text becomes one undo step on the current frame
    /// (nothing when it is blank).
    fn markup_place_text(&mut self) {
        let Some((id, at, text)) = with(|t| t.typing.take()) else {
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        let (color, size) = with(|t| (t.color, t.size * TEXT_SCALE));
        let frame = frame_of(&self.editor.scene);
        let stroke = camera_markup::Stroke {
            color,
            size,
            points: vec![at],
            text: Some(text),
        };
        self.markup_edit(id, MarkupEdit::Stroke { frame, stroke });
    }

    /// The stroke in progress becomes one undo step on the current frame.
    fn markup_finish(&mut self) {
        let Some((id, points, color, size)) =
            with(|t| t.drawing.take().map(|(id, p)| (id, p, t.color, t.size)))
        else {
            return;
        };
        let frame = frame_of(&self.editor.scene);
        let stroke = camera_markup::Stroke {
            color,
            size,
            points,
            text: None,
        };
        self.markup_edit(id, MarkupEdit::Stroke { frame, stroke });
    }

    /// The Markup showing at the current frame, and the stroke being
    /// drawn, over a view looking through the camera.
    pub(crate) fn draw_camera_markup(&self, painter: &egui::Painter, r: Rect) {
        let Some((id, m, f)) = self.markup_view(r) else {
            return;
        };
        let painter = painter.with_clip_rect(f);
        let scale = f.width() / m.resolution[0].max(1) as f32;
        let at = |p: [f64; 2]| {
            pos2(
                f.left() + p[0] as f32 * f.width(),
                f.top() + p[1] as f32 * f.height(),
            )
        };
        let line = |points: &[[f64; 2]], color: [f64; 3], size: f64| {
            let stroke = Stroke::new((size as f32 * scale).max(1.0), shown(color, 255));
            if let [p] = points {
                painter.circle_filled(at(*p), stroke.width / 2., stroke.color);
            } else {
                painter.add(egui::Shape::line(
                    points.iter().map(|&p| at(p)).collect(),
                    stroke,
                ));
            }
        };
        for s in m.shown(frame_of(&self.editor.scene)) {
            match (&s.text, s.points.first()) {
                // The view's font is the one Save letters with.
                (Some(text), Some(&p)) => {
                    painter.text(
                        at(p),
                        egui::Align2::LEFT_TOP,
                        text,
                        egui::FontId::proportional((s.size as f32 * scale).max(4.0)),
                        shown(s.color, 255),
                    );
                }
                _ => line(&s.points, s.color, s.size),
            }
        }
        with(|t| {
            if let Some((camera, points)) = &t.drawing
                && *camera == id
            {
                line(points, t.color, t.size);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::box_app;
    use eframe::egui::{Context, RawInput, vec2};

    const VIEW: Rect = Rect::from_min_max(Pos2::new(0., 0.), Pos2::new(800., 600.));

    /// A box app with a camera that has Markup, a view looking through
    /// it, and Draw Markup on.
    fn markup_app() -> (crate::Operandi, u64) {
        let mut a = box_app();
        a.add_item(operandi_core::item_list::AddItemKind::Camera);
        let id = a.editor.scene.selection.item.unwrap();
        a.markup_edit(
            id,
            MarkupEdit::Assign {
                resolution: [640, 360],
                path: "/tmp/m_####.png".into(),
            },
        );
        a.camera.through = true;
        with(|t| {
            *t = Tool {
                armed: true,
                eraser: false,
                color: [0.0, 0.0, 1.0],
                size: 8.0,
                text: false,
                drawing: None,
                typing: None,
            };
        });
        (a, id)
    }

    fn markup(a: &crate::Operandi, id: u64) -> Markup {
        a.editor
            .scene
            .item(id)
            .unwrap()
            .camera
            .as_ref()
            .unwrap()
            .markup
            .clone()
            .unwrap()
    }

    /// Feed `events` to the Markup tool as the view would, returning what
    /// it left for the view's other tools.
    fn feed(a: &mut crate::Operandi, mut events: Vec<Event>) -> Vec<Event> {
        let ctx = Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .show(ctx, |ui| a.markup_take_events(ui, VIEW, &mut events));
        });
        events
    }

    fn press(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        }
    }

    #[test]
    fn a_drag_in_the_camera_frame_draws_one_undoable_stroke() {
        let (mut a, id) = markup_app();
        let f = a.markup_view(VIEW).unwrap().2;
        let at = |x: f32, y: f32| f.min + vec2(x * f.width(), y * f.height());
        let left = feed(
            &mut a,
            vec![
                press(at(0.25, 0.5), true, Modifiers::NONE),
                Event::PointerMoved(at(0.5, 0.5)),
                Event::PointerMoved(at(0.75, 0.25)),
            ],
        );
        assert!(left.is_empty(), "the tool takes its own drag: {left:?}");
        assert!(
            markup(&a, id).frames.is_empty(),
            "nothing lands before the release"
        );
        feed(&mut a, vec![press(at(0.75, 0.25), false, Modifiers::NONE)]);
        let m = markup(&a, id);
        let strokes = &m.frames[&frame_of(&a.editor.scene)];
        assert_eq!(strokes.len(), 1);
        let s = &strokes[0];
        assert_eq!((s.color, s.size), ([0.0, 0.0, 1.0], 8.0));
        assert_eq!(s.points.len(), 3);
        assert!(
            (s.points[0][0] - 0.25).abs() < 1e-4 && (s.points[2][1] - 0.25).abs() < 1e-4,
            "{:?}",
            s.points
        );
        a.run(Command::Undo);
        assert!(
            markup(&a, id).frames.is_empty(),
            "one stroke is one undo step"
        );
    }

    #[test]
    fn presses_outside_the_frame_or_with_the_tool_off_go_to_the_view() {
        let (mut a, _) = markup_app();
        let f = a.markup_view(VIEW).unwrap().2;
        let outside = Pos2::new(f.left() - 5., f.center().y);
        let outside = if VIEW.contains(outside) {
            outside
        } else {
            Pos2::new(f.center().x, f.top() - 5.)
        };
        assert_eq!(
            feed(&mut a, vec![press(outside, true, Modifiers::NONE)]).len(),
            1
        );
        with(|t| t.armed = false);
        assert_eq!(
            feed(&mut a, vec![press(f.center(), true, Modifiers::NONE)]).len(),
            1
        );
        with(|t| t.armed = true);
        a.camera.through = false;
        assert_eq!(
            feed(&mut a, vec![press(f.center(), true, Modifiers::NONE)]).len(),
            1
        );
    }

    #[test]
    fn the_eraser_removes_the_stroke_under_it_and_shift_clears_the_frame() {
        let (mut a, id) = markup_app();
        let frame = frame_of(&a.editor.scene);
        for y in [0.25, 0.75] {
            let stroke = camera_markup::Stroke {
                color: [1.0, 0.0, 0.0],
                size: 4.0,
                points: vec![[0.1, y], [0.9, y]],
                text: None,
            };
            a.markup_edit(id, MarkupEdit::Stroke { frame, stroke });
        }
        let f = a.markup_view(VIEW).unwrap().2;
        with(|t| t.eraser = true);
        feed(
            &mut a,
            vec![press(
                f.min + vec2(0.5 * f.width(), 0.75 * f.height()),
                true,
                Modifiers::NONE,
            )],
        );
        let m = markup(&a, id);
        assert_eq!(m.frames[&frame].len(), 1);
        assert_eq!(
            m.frames[&frame][0].points[0][1], 0.25,
            "the lower stroke went"
        );
        // A miss erases nothing.
        feed(
            &mut a,
            vec![press(
                f.min + vec2(0.5 * f.width(), 0.5 * f.height()),
                true,
                Modifiers::NONE,
            )],
        );
        assert_eq!(markup(&a, id).frames[&frame].len(), 1);
        feed(&mut a, vec![press(f.center(), true, Modifiers::SHIFT)]);
        assert!(markup(&a, id).frames.get(&frame).is_none_or(Vec::is_empty));
    }

    #[test]
    fn a_click_with_text_places_typed_text_as_one_undo_step() {
        let (mut a, id) = markup_app();
        with(|t| t.text = true);
        let f = a.markup_view(VIEW).unwrap().2;
        let at = f.min + vec2(0.2 * f.width(), 0.3 * f.height());
        assert!(feed(&mut a, vec![press(at, true, Modifiers::NONE)]).is_empty());
        with(|t| t.typing.as_mut().unwrap().2 = "Lamp higher".into());
        // A second click places the first text and starts the next one.
        feed(&mut a, vec![press(f.center(), true, Modifiers::NONE)]);
        let m = markup(&a, id);
        let strokes = &m.frames[&frame_of(&a.editor.scene)];
        assert_eq!(strokes.len(), 1);
        assert_eq!(strokes[0].text.as_deref(), Some("Lamp higher"));
        assert_eq!(strokes[0].size, 8.0 * TEXT_SCALE);
        assert!((strokes[0].points[0][0] - 0.2).abs() < 1e-4);
        // A blank text places nothing.
        a.markup_place_text();
        assert_eq!(markup(&a, id).frames[&frame_of(&a.editor.scene)].len(), 1);
        // The Eraser takes a text by its box.
        with(|t| {
            t.text = false;
            t.eraser = true;
        });
        let inside = f.min + vec2(0.25 * f.width(), 0.33 * f.height());
        feed(&mut a, vec![press(inside, true, Modifiers::NONE)]);
        assert!(markup(&a, id).frames.is_empty());
        a.run(Command::Undo);
        a.run(Command::Undo);
        assert!(
            markup(&a, id).frames.is_empty(),
            "text and erase are an undo step each"
        );
    }
}
