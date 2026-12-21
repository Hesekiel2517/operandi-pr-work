//! The Form Editor's middle column (UIC-213, the maintainer's redesign of
//! 2026-12-20): the selected form drawn the way it shows, and edited on
//! the drawing. A menu is a menu box, a horizontal form a row of buttons,
//! any other form a toolbox column, a pie its ring (form_editor_pie.rs).
//! Click a control to select it (its settings show on the right), drag it
//! to move it, double-click a sub-form to open it; a click on the empty
//! space around the form selects the form itself. Above it, the form's
//! path (a sub-menu shows the menus it sits in), whether it shipped or is
//! the user's own, Undo Edit and Revert; below it, the Add row. Every edit
//! is an `operandi.form.*` line, the same commands as before.
use super::*;

/// The menu box's width.
const MENU_WIDTH: f32 = 300.;
/// A toolbox column's width (about the tool bar's).
const COLUMN_WIDTH: f32 = 240.;
/// One drawn control's height.
const ROW_HEIGHT: f32 = 24.;
/// Space around the drawn form.
const MARGIN: f32 = 24.;
/// The drag's insertion line.
const DROP_LINE: f32 = 2.;

/// How the canvas lays a form's controls out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Menu,
    Row,
    Column,
}

fn shape_of(form: &Form) -> Shape {
    match form.style {
        Style::Menu => Shape::Menu,
        Style::Horizontal => Shape::Row,
        _ => Shape::Column,
    }
}

/// What the canvas calls a form of this style ("menu", "tool bar"...).
pub(super) fn kind_word(form: &Form) -> &'static str {
    match form.style {
        Style::Menu => "menu",
        Style::Horizontal => "tool bar",
        Style::Pie => "pie",
        _ if form.id.starts_with("toolbox.") => "toolbox tab",
        _ => "form",
    }
}

/// The text on a drawn control's right: its shortcut, a sub-form's arrow,
/// or what fills a live list.
fn right_text(c: &Control) -> String {
    if c.form.is_some() {
        return "▸".into();
    }
    if c.list.is_some() {
        return "live list".into();
    }
    c.shortcut.clone().unwrap_or_default()
}

impl Operandi {
    /// The middle column: header, the drawn form, the Add row.
    pub(super) fn form_editor_canvas(&mut self, ui: &mut Ui) {
        let Some((id, _)) = self.form_editor.selected.clone() else {
            ui.add_space(MARGIN);
            ui.vertical_centered(|ui| {
                ui.weak("Pick a form on the left, or make one with + New.");
            });
            return;
        };
        let Some(form) = self.forms.get(&id).cloned() else {
            self.form_editor.selected = None;
            return;
        };
        self.form_canvas_header(ui, &form);
        ui.separator();
        let add_height = 34.;
        let body = vec2(
            ui.available_width(),
            (ui.available_height() - add_height).max(80.),
        );
        ui.allocate_ui(body, |ui| {
            egui::ScrollArea::both()
                .id_salt(("form-editor-canvas", &id))
                .auto_shrink([false, false])
                .show(ui, |ui| self.form_canvas_body(ui, &form));
        });
        ui.separator();
        if form.style != Style::Pie {
            self.form_add_row(ui, &form);
        } else {
            ui.weak("Click a slot to edit it; drag one onto another to swap them.");
        }
    }

    /// The form's path, its kind, Undo Edit and Revert.
    fn form_canvas_header(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let shipped = self.forms.shipped(&id).is_some();
        let changed = self.forms.is_changed(&id);
        ui.horizontal(|ui| {
            let path = self.form_path(&id);
            let last = path.len().saturating_sub(1);
            for (n, (fid, label)) in path.into_iter().enumerate() {
                if n == last {
                    ui.label(RichText::new(label).strong().size(15.));
                } else {
                    if ui.link(label).clicked() {
                        self.form_editor.selected = Some((fid, None));
                    }
                    ui.weak("›");
                }
            }
            let badge = match (shipped, changed) {
                (true, true) => "Shipped · edited",
                (true, false) => "Shipped",
                (false, _) => "Your form",
            };
            ui.weak(badge);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let revert = if shipped {
                    "Revert to Shipped"
                } else {
                    "Delete Form"
                };
                let why = if shipped && !changed {
                    Some("This form has no changes")
                } else {
                    None
                };
                if ui.gated(why, Button::new(revert)).clicked() {
                    self.execute(&format!("operandi.form.revert {id}"));
                    if !shipped {
                        self.form_editor.selected = None;
                    }
                }
                let undo = self.workbench_state("operandi.workbench.undo", &format!("form:{id}"));
                if ui
                    .gated(undo.unavailable.as_deref(), Button::new("Undo Edit"))
                    .clicked()
                {
                    self.execute(&format!("operandi.workbench.undo form:{id}"));
                }
                if form.style != Style::Pie {
                    let trying = self.form_editor.preview;
                    if ui
                        .add(Button::new("Try It").selected(trying))
                        .on_hover_text("Shows the form working under the drawing: its buttons run")
                        .clicked()
                    {
                        self.execute(&format!("operandi.form.preview form:{id}"));
                    }
                }
            });
        });
    }

    /// The forms `id` sits in, outermost first, then `id`: (id, label).
    pub(super) fn form_path(&self, id: &str) -> Vec<(String, String)> {
        let mut path = Vec::new();
        let mut at = Some(id.to_owned());
        while let Some(f) = at.take() {
            if path.iter().any(|(p, _): &(String, String)| *p == f) {
                break; // a form placed in itself further up
            }
            let label = self
                .forms
                .get(&f)
                .map(form_title)
                .unwrap_or_else(|| f.clone());
            at = self.form_parent(&f);
            path.push((f, label));
        }
        path.reverse();
        path
    }

    /// The first form (in id order) that places `id` as a sub-form.
    pub(super) fn form_parent(&self, id: &str) -> Option<String> {
        self.forms
            .ids()
            .into_iter()
            .find(|p| {
                self.forms.get(p).is_some_and(|f| {
                    f.controls
                        .iter()
                        .any(|c| matches!(&c.form, Some(FormRef::Id(s)) if s == id))
                })
            })
            .map(str::to_owned)
    }

    /// The drawn form, centred, with room around it; a click on the room
    /// selects the form itself.
    fn form_canvas_body(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let room = ui.available_rect_before_wrap();
        let background = ui.interact(
            room,
            ui.id().with(("form-canvas-room", &id)),
            Sense::click(),
        );
        if background.clicked() {
            self.form_editor.selected = Some((id.clone(), None));
        }
        ui.add_space(MARGIN);
        if form.style == Style::Pie {
            let selected = match &self.form_editor.selected {
                Some((f, Some(i))) if *f == id => Some(*i),
                _ => None,
            };
            self.pie_ring(ui, form, selected);
            return;
        }
        if form.controls.is_empty() {
            ui.vertical_centered(|ui| {
                ui.weak(format!(
                    "This {} is empty. Use the Add row below.",
                    kind_word(form)
                ));
            });
            return;
        }
        let shape = shape_of(form);
        let width = match shape {
            Shape::Menu => MENU_WIDTH,
            Shape::Column => COLUMN_WIDTH,
            Shape::Row => (ui.available_width() - 2. * MARGIN).max(COLUMN_WIDTH),
        };
        let mut drop = None;
        ui.vertical_centered(|ui| {
            ui.allocate_ui(vec2(width, 10.), |ui| {
                ui.set_width(width);
                egui::Frame::new()
                    .fill(theme::popup_fill())
                    .stroke(Stroke::new(1.0f32, theme::border()))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(6.)
                    .show(ui, |ui| match shape {
                        Shape::Row => {
                            ui.horizontal_wrapped(|ui| {
                                self.form_canvas_cells(ui, form, shape, &mut drop)
                            });
                        }
                        _ => self.form_canvas_cells(ui, form, shape, &mut drop),
                    });
            });
        });
        self.form_canvas_finish_drag(&id, drop);
        if self.form_editor.preview {
            ui.add_space(MARGIN);
            ui.vertical_centered(|ui| {
                ui.weak("Try It: the form working, as the app draws it");
                ui.allocate_ui(vec2(COLUMN_WIDTH + 20., 10.), |ui| {
                    ui.set_width(COLUMN_WIDTH + 20.);
                    egui::Frame::new()
                        .fill(theme::chrome::background())
                        .inner_margin(4.)
                        .show(ui, |ui| {
                            ui.push_id(("form-preview", &id), |ui| self.draw_form(ui, &id));
                        });
                });
            });
        }
    }

    /// Every control of `form`, each a selectable, draggable cell.
    fn form_canvas_cells(
        &mut self,
        ui: &mut Ui,
        form: &Form,
        shape: Shape,
        drop: &mut Option<(usize, usize)>,
    ) {
        for (i, c) in form.controls.iter().enumerate() {
            let size = match shape {
                Shape::Row => {
                    let font = TextStyle::Button.resolve(ui.style());
                    let w = ui.fonts_mut(|f| {
                        f.layout_no_wrap(control_name(c), font, theme::text())
                            .size()
                            .x
                    });
                    if c.divider.is_some() {
                        vec2(9., ROW_HEIGHT)
                    } else {
                        vec2(w + 24., ROW_HEIGHT)
                    }
                }
                _ if c.divider.is_some() && c.divider.as_deref() != Some("") => {
                    vec2(ui.available_width(), ROW_HEIGHT)
                }
                _ if c.divider.is_some() || c.space.is_some() => vec2(ui.available_width(), 9.),
                _ => vec2(ui.available_width(), ROW_HEIGHT),
            };
            self.form_canvas_cell(ui, form, i, c, shape, size, drop);
        }
    }

    /// One control drawn on the canvas: its look, the selection, the drag.
    #[allow(clippy::too_many_arguments)]
    fn form_canvas_cell(
        &mut self,
        ui: &mut Ui,
        form: &Form,
        i: usize,
        c: &Control,
        shape: Shape,
        size: Vec2,
        drop: &mut Option<(usize, usize)>,
    ) {
        let id = &form.id;
        let (rect, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.form_editor.rects.insert(format!("{id}#{i}"), rect);
        let on = self.form_editor.selected.as_ref() == Some(&(id.clone(), Some(i)));
        let painter = ui.painter_at(rect.expand(2.));
        if on {
            painter.rect(
                rect,
                4.,
                theme::pressed(),
                Stroke::new(2.0f32, theme::orange()),
                StrokeKind::Inside,
            );
        } else if r.hovered() {
            painter.rect_filled(rect, 4., theme::pressed());
        }
        self.form_canvas_paint(&painter, rect, c, shape);
        if r.clicked() {
            self.form_editor.selected = Some((id.clone(), Some(i)));
        }
        if r.double_clicked()
            && let Some(FormRef::Id(sub)) = &c.form
            && self.forms.get(sub).is_some()
        {
            self.form_editor.selected = Some((sub.clone(), None));
        }
        if r.drag_started() {
            self.form_editor.drag = Some((id.clone(), i));
            self.form_editor.selected = Some((id.clone(), Some(i)));
        }
        let tip = match (&c.command, &c.form) {
            (Some(line), _) => line.clone(),
            (_, Some(FormRef::Id(sub))) => format!("Opens {sub} (double-click to edit it)"),
            _ => control_name(c),
        };
        r.on_hover_text(tip);
        // Where a dragged control would land: the line before or after.
        if let Some((f, from)) = &self.form_editor.drag
            && f == id
            && *from != i
            && ui.input(|inp| inp.pointer.interact_pos().is_some_and(|p| rect.contains(p)))
        {
            let after = *from < i;
            let line_stroke = Stroke::new(DROP_LINE, theme::orange());
            let p = ui.painter();
            if shape == Shape::Row {
                let x = if after {
                    rect.right() + 1.
                } else {
                    rect.left() - 1.
                };
                p.vline(x, rect.y_range(), line_stroke);
            } else {
                let y = if after { rect.bottom() } else { rect.top() };
                p.hline(rect.x_range(), y, line_stroke);
            }
            if ui.input(|inp| inp.pointer.any_released()) {
                *drop = Some((*from, i));
            }
        }
    }

    /// A control's look on the canvas: a menu row, a button, a section
    /// title or a divider line.
    fn form_canvas_paint(&self, painter: &egui::Painter, rect: Rect, c: &Control, shape: Shape) {
        let font = TextStyle::Body.resolve(&egui::Style::default());
        let text_color = if c.level == crate::form::Proficiency::Advanced {
            theme::weak_text()
        } else {
            theme::text()
        };
        if let Some(label) = &c.divider {
            let stroke = Stroke::new(1.0f32, theme::border());
            if shape == Shape::Row {
                painter.vline(rect.center().x, rect.shrink(3.).y_range(), stroke);
            } else if label.is_empty() {
                painter.hline(rect.shrink(6.).x_range(), rect.center().y, stroke);
            } else {
                let title = format!("▾ {label}");
                painter.text(
                    pos2(rect.left() + 6., rect.center().y),
                    Align2::LEFT_CENTER,
                    title,
                    font,
                    theme::weak_text(),
                );
            }
            return;
        }
        if c.space.is_some() {
            return;
        }
        if let Some(h) = &c.heading {
            painter.text(
                pos2(rect.left() + 6., rect.center().y),
                Align2::LEFT_CENTER,
                h,
                font,
                theme::weak_text(),
            );
            return;
        }
        let name = control_name(c);
        match shape {
            Shape::Row => {
                painter.rect_stroke(
                    rect,
                    4.,
                    Stroke::new(1.0f32, theme::border()),
                    StrokeKind::Inside,
                );
                painter.text(rect.center(), Align2::CENTER_CENTER, name, font, text_color);
            }
            _ => {
                if shape == Shape::Column {
                    painter.rect_stroke(
                        rect.shrink(1.),
                        3.,
                        Stroke::new(1.0f32, theme::border()),
                        StrokeKind::Inside,
                    );
                }
                painter.text(
                    pos2(rect.left() + 8., rect.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    text_color,
                );
                let right = right_text(c);
                if !right.is_empty() {
                    painter.text(
                        pos2(rect.right() - 8., rect.center().y),
                        Align2::RIGHT_CENTER,
                        right,
                        font,
                        theme::weak_text(),
                    );
                }
            }
        }
    }

    /// Where an added control goes: after the selected one, else at the end.
    fn form_add_index(&self, form: &Form) -> usize {
        match &self.form_editor.selected {
            Some((f, Some(i))) if *f == form.id => (*i + 1).min(form.controls.len()),
            _ => form.controls.len(),
        }
    }

    /// The Add row under the drawing: a command (typed or from the Command
    /// History, UIC-160), a sub-form (a new one or an existing form) and a
    /// divider, each placed after the selected control.
    fn form_add_row(&mut self, ui: &mut Ui, form: &Form) {
        let id = form.id.clone();
        let at = self.form_add_index(form);
        ui.horizontal(|ui| {
            ui.weak(format!("Add to this {}:", kind_word(form)));
            egui::containers::menu::MenuButton::new("Command…")
                .config(popover())
                .ui(ui, |ui| self.form_add_command_menu(ui, &id, at));
            let sub_word = if form.style == Style::Menu {
                "Sub-menu…"
            } else {
                "Sub-form…"
            };
            egui::containers::menu::MenuButton::new(sub_word)
                .config(popover())
                .ui(ui, |ui| self.form_add_sub_menu(ui, form, at));
            let section = shape_of(form) == Shape::Column;
            let divider = if section { "Section" } else { "Divider" };
            if ui
                .button(divider)
                .on_hover_text(if section {
                    "A titled divider: the controls after it fold under its title"
                } else {
                    "A line between controls"
                })
                .clicked()
            {
                let label = if section { " label:{New Section}" } else { "" };
                self.execute(&format!(
                    "operandi.form.addDivider{label} index:{at} form:{id}"
                ));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.weak("Click to select · drag to move · double-click a sub-form to open it");
            });
        });
    }

    /// Add Command's pop-up: a command line, typed or picked from the
    /// Command History, and Add.
    fn form_add_command_menu(&mut self, ui: &mut Ui, id: &str, at: usize) {
        ui.set_min_width(320.);
        let edit = ui.add(
            crate::controls::field_edit::singleline(&mut self.form_editor.add_line)
                .hint_text("Command line, e.g. tool.set poly.bevel")
                .desired_width(300.),
        );
        crate::numeric_tab::register(ui, &edit, None);
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let line = self.form_editor.add_line.trim().to_owned();
        let why = line
            .is_empty()
            .then_some("Type a command line or pick one below");
        if (ui.gated(why, Button::new("Add")).clicked() || enter) && !line.is_empty() {
            self.form_editor.add_line.clear();
            self.execute(&format!(
                "operandi.form.add line:{} index:{at} form:{id}",
                word(&line)
            ));
            ui.close();
        }
        ui.separator();
        ui.weak("Recent commands");
        let recent = self.recent_lines();
        if recent.is_empty() {
            ui.weak("No commands run yet");
        }
        for line in recent {
            if ui.button(&line).clicked() {
                self.execute(&format!(
                    "operandi.form.add line:{} index:{at} form:{id}",
                    word(&line)
                ));
                ui.close();
            }
        }
    }

    /// Add Sub-menu's pop-up: a new, empty sub-form by name, or an
    /// existing form placed here.
    fn form_add_sub_menu(&mut self, ui: &mut Ui, form: &Form, at: usize) {
        ui.set_min_width(280.);
        let id = form.id.clone();
        ui.horizontal(|ui| {
            let edit = ui.add(
                crate::controls::field_edit::singleline(&mut self.form_editor.add_sub)
                    .hint_text("Name")
                    .desired_width(180.),
            );
            crate::numeric_tab::register(ui, &edit, None);
            let name = self.form_editor.add_sub.trim().to_owned();
            if ui
                .gated(
                    name.is_empty().then_some("Give it a name"),
                    Button::new("Add New"),
                )
                .clicked()
            {
                self.form_editor.add_sub.clear();
                let style = if form.style == Style::Menu {
                    "menu"
                } else {
                    "vertical"
                };
                let sub = self.unused_form_id(&format!("{id}.{}", slug(&name)));
                let group = self.form_group(&id);
                self.execute(&format!(
                    "operandi.form.new id:{sub} label:{} style:{style} group:{}",
                    word(&name),
                    word(&group)
                ));
                self.execute(&format!(
                    "operandi.form.addForm sub:{sub} index:{at} form:{id}"
                ));
                ui.close();
            }
        });
        ui.separator();
        ui.weak("Or place a form you have");
        let others: Vec<(String, String)> = self
            .forms
            .ids()
            .into_iter()
            .filter(|f| *f != id && self.forms.get(f).is_some_and(|x| x.style != Style::Pie))
            .map(|f| {
                (
                    f.to_owned(),
                    self.forms.get(f).map(form_title).unwrap_or_default(),
                )
            })
            .collect();
        egui::ScrollArea::vertical()
            .max_height(260.)
            .show(ui, |ui| {
                for (f, title) in others {
                    if ui.button(format!("{title}  ·  {f}")).clicked() {
                        self.execute(&format!(
                            "operandi.form.addForm sub:{f} index:{at} form:{id}"
                        ));
                        ui.close();
                    }
                }
            });
    }

    /// `base`, or `base2`, `base3`... whichever no form has yet.
    pub(super) fn unused_form_id(&self, base: &str) -> String {
        let mut id = base.to_owned();
        let mut n = 2;
        while self.forms.get(&id).is_some() {
            id = format!("{base}{n}");
            n += 1;
        }
        id
    }

    /// A drop on another control moves the dragged one there; letting go
    /// anywhere ends the drag.
    fn form_canvas_finish_drag(&mut self, id: &str, drop: Option<(usize, usize)>) {
        if let Some((from, to)) = drop
            && from != to
        {
            self.execute(&format!("operandi.form.move from:{from} to:{to} form:{id}"));
        }
    }
}

/// A form's name for people: its label, else its id.
pub(super) fn form_title(form: &Form) -> String {
    if form.label.trim().is_empty() {
        form.id.clone()
    } else {
        form.label.clone()
    }
}

/// Pop-ups that stay open while typing in them (egui's default closes on
/// any click inside).
pub(super) fn popover() -> egui::containers::menu::MenuConfig {
    egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// A name as an id word: lower case, letters and digits, runs of anything
/// else one dash ("My Tools!" -> "my-tools").
pub(super) fn slug(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() { "form".into() } else { out }
}
