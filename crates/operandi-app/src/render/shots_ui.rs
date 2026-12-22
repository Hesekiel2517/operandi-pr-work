//! The Shots panel (PanelKind::Shots): the shot list with its Look columns,
//! and below it the selected shot's note, takes and clip stack. Every edit
//! is a typed `operandi.shot.*` / `take.*` / `strip.*` command, so buttons,
//! the command line and scripts share one path (UIC-225). Shot logic lives
//! in operandi-core `shots/`; this file only draws and sends lines.

use crate::Operandi;
use crate::unavailable::Gate;
use eframe::egui::{self, RichText, Ui};
use operandi_core::scene::Scene;
use operandi_core::shots::shot_activate;
use operandi_core::shots::shot_list::{BlendMode, Shot, Strip};
use std::path::{Path, PathBuf};

/// Width of the narrow text columns (code, frames, status).
const NARROW: f32 = 64.0;
/// Width of the name column.
const WIDE: f32 = 120.0;
/// Height of the note field, in rows.
const NOTE_ROWS: usize = 3;

/// The panel's own state; everything else lives in the scene.
#[derive(Default)]
pub(crate) struct ShotsUi {
    /// A CSV import waiting for OK: the file and its dry-run report.
    pub csv_preview: Option<(PathBuf, Result<String, String>)>,
}

/// `{text}` when the command line needs grouping marks.
fn arg(text: &str) -> String {
    if text.is_empty() || text.contains([' ', '{', '}', '"', '\t', ',', ':']) {
        format!("{{{}}}", text.replace(['{', '}'], ""))
    } else {
        text.to_owned()
    }
}

/// One shot row as drawn: copied out so the scene can change while drawing.
struct Row {
    id: u64,
    code: String,
    name: String,
    frames: String,
    status: String,
    render: bool,
    takes: Vec<(u64, String)>,
    active_take: u64,
    /// Per Look column: the picked option names ("" inherits).
    looks: Vec<String>,
    /// Pictures a render of this shot makes (matrix combinations).
    pictures: usize,
}

fn frames_text(f: Option<(i64, i64)>) -> String {
    match f {
        None => String::new(),
        Some((a, b)) if a == b => a.to_string(),
        Some((a, b)) => format!("{a}-{b}"),
    }
}

fn row_of(scene: &Scene, sh: &Shot) -> Row {
    let looks = scene
        .shots
        .looks
        .iter()
        .map(|gid| {
            let names: Vec<String> = sh
                .looks
                .get(gid)
                .into_iter()
                .flatten()
                .filter_map(|pid| {
                    let g = scene.pass_group(*gid)?;
                    g.passes
                        .iter()
                        .find(|p| p.id == *pid)
                        .map(|p| p.name.clone())
                })
                .collect();
            names.join(", ")
        })
        .collect();
    Row {
        id: sh.id,
        code: sh.code.clone(),
        name: sh.name.clone(),
        frames: frames_text(sh.frames),
        status: sh.status.clone(),
        render: sh.render,
        takes: sh.takes.iter().map(|t| (t.id, t.name.clone())).collect(),
        active_take: sh.active_take,
        looks,
        pictures: operandi_core::shots::shot_render::combinations(scene, sh)
            .len()
            .max(1),
    }
}

impl Operandi {
    /// The Shots panel (PanelKind::Shots).
    pub(crate) fn shots_panel(&mut self, ui: &mut Ui, _area: egui::Rect) {
        let mut lines: Vec<String> = Vec::new();
        self.shots_toolbar(ui, &mut lines);
        ui.separator();
        self.shot_csv_preview(ui, &mut lines);
        egui::ScrollArea::vertical()
            .id_salt("shots-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.shot_table(ui, &mut lines);
                if let Some(id) = self.editor.scene.shots.current {
                    ui.separator();
                    self.shot_details(ui, id, &mut lines);
                }
            });
        for line in lines {
            self.execute(&line);
        }
    }

    fn shots_toolbar(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let marked = scene
            .shots
            .sequences
            .iter()
            .flat_map(|s| &s.shots)
            .filter(|s| s.render)
            .count();
        let busy = self.passes_ui.job.is_some();
        let looks: Vec<(u64, String)> = scene
            .render_passes
            .groups
            .iter()
            .filter(|g| !scene.shots.looks.contains(&g.id))
            .map(|g| (g.id, g.name.clone()))
            .collect();
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Add Shot")
                .on_hover_text("A new shot after the selected one, coded SH010, SH020 ...")
                .clicked()
            {
                lines.push("operandi.shot.add".into());
            }
            if ui
                .button("Add Sequence")
                .on_hover_text("A folder of shots that share a camera and Look defaults")
                .clicked()
            {
                lines.push("operandi.sequence.add".into());
            }
            crate::controls::dropdown::ComboBox::from_id_salt("shots-add-look")
                .selected_text("Add Look")
                .show_ui(ui, |ui| {
                    if looks.is_empty() {
                        ui.label("Every pass group is a Look already");
                    }
                    for (id, name) in &looks {
                        if ui.selectable_label(false, name).clicked() {
                            lines.push(format!("operandi.look.add look:{id}"));
                        }
                    }
                })
                .response
                .on_hover_text("Show a pass group as a column: each shot picks its options");
            ui.separator();
            let render = ui
                .gated(
                    crate::unavailable::unless(
                        marked > 0 && !busy,
                        if busy {
                            "A pass render is running"
                        } else {
                            "Tick shots to render first"
                        },
                    ),
                    egui::Button::new(format!("Render Marked ({marked})")),
                )
                .on_hover_text(
                    "Each ticked shot over its frames; matrix shots once per combination",
                );
            if render.clicked() {
                lines.push("operandi.shot.render".into());
            }
            if busy && ui.button("Stop").clicked() {
                lines.push("operandi.shot.render cancel:true".into());
            }
            ui.separator();
            ui.menu_button("CSV", |ui| {
                if ui.button("Export CSV…").clicked() {
                    self.ask_shot_csv(true, false);
                    ui.close();
                }
                if ui
                    .button("Export CSV for German Spreadsheet…")
                    .on_hover_text("Fields separated with ;")
                    .clicked()
                {
                    self.ask_shot_csv(true, true);
                    ui.close();
                }
                if ui
                    .button("Import CSV…")
                    .on_hover_text("Rows are matched by code; shows what changes before it does")
                    .clicked()
                {
                    self.ask_shot_csv(false, false);
                    ui.close();
                }
            });
            self.shot_template_field(ui, lines);
        });
    }

    /// The output name template, committed when the field loses focus.
    fn shot_template_field(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let current = self.editor.scene.shots.template.clone();
        ui.label("Names");
        let hint = operandi_core::shots::shot_render::DEFAULT_TEMPLATE;
        if let Some(t) = self.shot_text(ui, "shots-template", &current, 160.0, hint) {
            lines.push(format!("operandi.shot.template template:{}", arg(&t)));
        }
    }

    /// A text field showing `value`; the typed text once the user commits.
    fn shot_text(
        &mut self,
        ui: &mut Ui,
        salt: impl std::hash::Hash,
        value: &str,
        width: f32,
        hint: &str,
    ) -> Option<String> {
        let key = ui.id().with(salt);
        let mut text = ui.data_mut(|d| d.get_temp(key).unwrap_or_else(|| value.to_owned()));
        let r = ui.add(
            crate::controls::field_edit::singleline(&mut text)
                .desired_width(width)
                .hint_text(hint),
        );
        self.text_editors.insert(r.id);
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if crate::numeric_tab::accepted(&r) && text.trim() != value {
                return Some(text.trim().to_owned());
            }
        }
        None
    }

    /// Sequences with their shot rows.
    fn shot_table(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        if scene.shots.sequences.is_empty() {
            ui.weak("No shots yet. Add Shot makes the first, or import a CSV.");
            return;
        }
        let look_names: Vec<String> = scene
            .shots
            .looks
            .iter()
            .map(|g| scene.pass_group(*g).map_or("?".into(), |g| g.name.clone()))
            .collect();
        let sequences: Vec<(u64, String, bool, Vec<Row>)> = scene
            .shots
            .sequences
            .iter()
            .map(|s| {
                let rows = s.shots.iter().map(|sh| row_of(scene, sh)).collect();
                (s.id, s.name.clone(), s.folded, rows)
            })
            .collect();
        let current = scene.shots.current;
        let active = scene.shots.active.as_ref().map(|a| a.shot);
        for (sid, name, folded, rows) in sequences {
            ui.horizontal(|ui| {
                let arrow = if folded { "▸" } else { "▾" };
                if ui.small_button(arrow).clicked() {
                    lines.push(format!(
                        "operandi.sequence.set sequence:{sid} folded:{}",
                        !folded
                    ));
                }
                if let Some(n) = self.shot_text(ui, ("seq", sid), &name, WIDE, "Sequence") {
                    lines.push(format!(
                        "operandi.sequence.rename sequence:{sid} name:{}",
                        arg(&n)
                    ));
                }
                ui.weak(format!("{} shots", rows.len()));
            });
            if folded {
                continue;
            }
            egui::Grid::new(("shots-grid", sid))
                .striped(true)
                .spacing([6.0, 2.0])
                .show(ui, |ui| {
                    self.shot_header(ui, &look_names);
                    for row in &rows {
                        self.shot_row(
                            ui,
                            row,
                            current == Some(row.id),
                            active == Some(row.id),
                            lines,
                        );
                    }
                });
        }
    }

    fn shot_header(&mut self, ui: &mut Ui, looks: &[String]) {
        for h in ["", "", "Code", "Name", "Frames", "Take"] {
            ui.label(RichText::new(h).strong());
        }
        for l in looks {
            ui.label(RichText::new(l).strong())
                .on_hover_text("A Look: this pass group's option for the shot");
        }
        ui.label(RichText::new("Status").strong());
        ui.label(RichText::new("Pictures").strong());
        ui.end_row();
    }

    fn shot_row(
        &mut self,
        ui: &mut Ui,
        row: &Row,
        current: bool,
        active: bool,
        lines: &mut Vec<String>,
    ) {
        let id = row.id;
        let mut render = row.render;
        if ui
            .checkbox(&mut render, "")
            .on_hover_text("Ticked shots render with Render Marked")
            .changed()
        {
            lines.push(format!("operandi.shot.set shot:{id} render:{render}"));
        }
        let (glyph, tip) = if active {
            ("●", "Leave this shot")
        } else {
            (
                "▶",
                "Enter this shot: its Looks, camera, frames and clips take over the scene",
            )
        };
        if ui
            .selectable_label(active, glyph)
            .on_hover_text(tip)
            .clicked()
        {
            lines.push(if active {
                "operandi.shot.leave".into()
            } else {
                format!("operandi.shot.enter shot:{id}")
            });
        }
        let code = RichText::new(&row.code).monospace();
        if ui.selectable_label(current, code).clicked() {
            lines.push(format!("operandi.shot.current shot:{id}"));
        }
        if let Some(n) = self.shot_text(ui, ("name", id), &row.name, WIDE, "") {
            lines.push(format!("operandi.shot.set shot:{id} name:{}", arg(&n)));
        }
        if let Some(f) = self.shot_text(ui, ("frames", id), &row.frames, NARROW, "strips") {
            lines.push(format!("operandi.shot.set shot:{id} frames:{}", arg(&f)));
        }
        self.take_pick(ui, row, lines);
        for (i, text) in row.looks.iter().enumerate() {
            self.look_pick_cell(ui, id, i, text, lines);
        }
        if let Some(s) = self.shot_text(ui, ("status", id), &row.status, NARROW, "") {
            lines.push(format!("operandi.shot.set shot:{id} status:{}", arg(&s)));
        }
        ui.label(row.pictures.to_string())
            .on_hover_text("Pictures a render makes: one per matrix combination");
        ui.end_row();
    }

    fn take_pick(&mut self, ui: &mut Ui, row: &Row, lines: &mut Vec<String>) {
        let name = row
            .takes
            .iter()
            .find(|t| t.0 == row.active_take)
            .map_or("?", |t| t.1.as_str());
        crate::controls::dropdown::ComboBox::from_id_salt(("shot-take", row.id))
            .selected_text(name)
            .show_ui(ui, |ui| {
                for (tid, tname) in &row.takes {
                    if ui
                        .selectable_label(*tid == row.active_take, tname)
                        .clicked()
                    {
                        lines.push(format!("operandi.take.activate shot:{} take:{tid}", row.id));
                    }
                }
            });
    }

    /// Look column `i` of shot `id`: tick options (several make a matrix).
    fn look_pick_cell(
        &mut self,
        ui: &mut Ui,
        id: u64,
        i: usize,
        text: &str,
        lines: &mut Vec<String>,
    ) {
        let scene = &self.editor.scene;
        let Some(gid) = scene.shots.looks.get(i).copied() else {
            return;
        };
        let Some(sh) = shot_activate::shot(scene, id) else {
            return;
        };
        let picked: Vec<u64> = sh.looks.get(&gid).cloned().unwrap_or_default();
        let options: Vec<(u64, String)> = scene
            .pass_group(gid)
            .map(|g| g.passes.iter().map(|p| (p.id, p.name.clone())).collect())
            .unwrap_or_default();
        let shown = if text.is_empty() { "(inherit)" } else { text };
        crate::controls::dropdown::ComboBox::from_id_salt(("shot-look", id, gid))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.weak("Tick several to render each");
                for (pid, name) in &options {
                    let mut on = picked.contains(pid);
                    if ui.checkbox(&mut on, name).changed() {
                        let mut next: Vec<u64> = picked.clone();
                        if on {
                            next.push(*pid);
                        } else {
                            next.retain(|p| p != pid);
                        }
                        let list: Vec<String> = next.iter().map(u64::to_string).collect();
                        lines.push(format!(
                            "operandi.shot.set shot:{id} look:{gid} options:{}",
                            arg(&list.join(","))
                        ));
                    }
                }
            });
    }

    /// The selected shot: note, takes, and the active take's clip stack.
    fn shot_details(&mut self, ui: &mut Ui, id: u64, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let Some(sh) = shot_activate::shot(scene, id) else {
            return;
        };
        let (code, note, take) = (sh.code.clone(), sh.note.clone(), sh.active_take);
        let take_note = sh.take(take).map(|t| t.note.clone()).unwrap_or_default();
        ui.label(RichText::new(format!("Shot {code}")).strong());
        ui.horizontal(|ui| {
            if ui.button("Duplicate").clicked() {
                lines.push(format!("operandi.shot.duplicate shot:{id}"));
            }
            if ui.button("Delete").clicked() {
                lines.push(format!("operandi.shot.delete shot:{id}"));
            }
            if ui
                .button("New Take")
                .on_hover_text("A copy of the active take to try a variant")
                .clicked()
            {
                lines.push(format!("operandi.take.add shot:{id}"));
            }
            let takes = sh.takes.len();
            if ui
                .gated(
                    crate::unavailable::unless(takes > 1, "A shot keeps at least one take"),
                    egui::Button::new("Delete Take"),
                )
                .clicked()
            {
                lines.push(format!("operandi.take.delete shot:{id} take:{take}"));
            }
        });
        if let Some(n) = self.shot_note(ui, ("note", id), &note, "Shot note") {
            lines.push(format!("operandi.shot.set shot:{id} note:{}", arg(&n)));
        }
        if let Some(n) = self.shot_note(ui, ("take-note", id, take), &take_note, "Take note") {
            lines.push(format!(
                "operandi.take.set shot:{id} take:{take} note:{}",
                arg(&n)
            ));
        }
        ui.separator();
        self.strip_list(ui, id, take, lines);
    }

    fn shot_note(
        &mut self,
        ui: &mut Ui,
        salt: impl std::hash::Hash,
        value: &str,
        hint: &str,
    ) -> Option<String> {
        let key = ui.id().with(salt);
        let mut text = ui.data_mut(|d| d.get_temp(key).unwrap_or_else(|| value.to_owned()));
        let r = ui.add(
            crate::controls::field_edit::multiline(&mut text)
                .desired_rows(NOTE_ROWS)
                .desired_width(ui.available_width())
                .hint_text(hint),
        );
        self.text_editors.insert(r.id);
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if text != value {
                return Some(text);
            }
        }
        None
    }

    /// The active take's strips, top track first, with Add Clip and Capture.
    fn strip_list(&mut self, ui: &mut Ui, id: u64, take: u64, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let Some(t) = shot_activate::shot(scene, id).and_then(|s| s.take(take)) else {
            return;
        };
        let mut strips: Vec<Strip> = t.strips.clone();
        strips.sort_by(|a, b| b.track.cmp(&a.track).then(a.start.total_cmp(&b.start)));
        let clips: Vec<(u64, String)> = scene
            .shots
            .clips
            .iter()
            .map(|c| (c.id, c.name.clone()))
            .collect();
        let tweak = scene.shots.active.as_ref().and_then(|a| a.tweak);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Clips").strong());
            if ui
                .button("Capture")
                .on_hover_text(
                    "Move the selected items' keys (or every animated item's) into a new clip \
                     that this take plays",
                )
                .clicked()
            {
                lines.push("operandi.clip.capture".into());
            }
            crate::controls::dropdown::ComboBox::from_id_salt(("strip-add", id))
                .selected_text("Add Clip")
                .show_ui(ui, |ui| {
                    if clips.is_empty() {
                        ui.label("No clips yet: Capture makes one");
                    }
                    for (cid, name) in &clips {
                        if ui.selectable_label(false, name).clicked() {
                            lines.push(format!(
                                "operandi.strip.add shot:{id} take:{take} clip:{cid}"
                            ));
                        }
                    }
                })
                .response
                .on_hover_text(
                    "Play a clip in this take, on a new top track, from the current frame",
                );
            if tweak.is_some() && ui.button("Done Tweaking").clicked() {
                lines.push("operandi.shot.tweakDone".into());
            }
        });
        if strips.is_empty() {
            ui.weak("This take plays no clips: the scene's own animation plays.");
            return;
        }
        egui::Grid::new(("strips", id, take))
            .striped(true)
            .spacing([6.0, 2.0])
            .show(ui, |ui| {
                for h in [
                    "Track", "Clip", "Start", "In", "Out", "Speed", "Mode", "Weight", "",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for s in &strips {
                    let name = clips
                        .iter()
                        .find(|c| c.0 == s.clip)
                        .map_or("?", |c| c.1.as_str());
                    self.strip_row(ui, s, name, tweak == Some(s.id), lines);
                }
            });
    }

    fn strip_row(
        &mut self,
        ui: &mut Ui,
        s: &Strip,
        clip: &str,
        tweaking: bool,
        lines: &mut Vec<String>,
    ) {
        let sid = s.id;
        let mut on = !s.mute;
        if ui
            .checkbox(&mut on, s.track.to_string())
            .on_hover_text("Off mutes the strip")
            .changed()
        {
            lines.push(format!("operandi.strip.set strip:{sid} mute:{}", !on));
        }
        ui.label(clip);
        for (key, value) in [
            ("start", s.start),
            ("in", s.src_in),
            ("out", s.src_out),
            ("speed", s.speed),
        ] {
            let shown = trim_number(value);
            if let Some(v) = self.shot_text(ui, ("strip", sid, key), &shown, 44.0, "")
                && v.parse::<f64>().is_ok()
            {
                lines.push(format!("operandi.strip.set strip:{sid} {key}:{v}"));
            }
        }
        crate::controls::dropdown::ComboBox::from_id_salt(("strip-mode", sid))
            .selected_text(s.mode.name())
            .show_ui(ui, |ui| {
                for m in BlendMode::ALL {
                    if ui.selectable_label(s.mode == m, m.name()).clicked() {
                        lines.push(format!("operandi.strip.set strip:{sid} mode:{}", m.name()));
                    }
                }
            });
        let mut w = s.weight;
        let r = ui.add(egui::DragValue::new(&mut w).range(0.0..=1.0).speed(0.01));
        // One step per drag, not one per frame of it.
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            lines.push(format!("operandi.strip.set strip:{sid} weight:{w}"));
        }
        ui.horizontal(|ui| {
            let (label, line) = if tweaking {
                ("Done", "operandi.shot.tweakDone".to_owned())
            } else {
                ("Tweak", format!("operandi.shot.tweak strip:{sid}"))
            };
            if ui
                .selectable_label(tweaking, label)
                .on_hover_text("Play only this strip so its clip's keys can be edited")
                .clicked()
            {
                lines.push(line);
            }
            if ui
                .small_button("Split")
                .on_hover_text("Split at the current frame")
                .clicked()
            {
                lines.push(format!("operandi.strip.split strip:{sid}"));
            }
            if ui
                .small_button("✕")
                .on_hover_text("Remove from the take")
                .clicked()
            {
                lines.push(format!("operandi.strip.delete strip:{sid}"));
            }
        });
        ui.end_row();
    }

    // ------------------------------------------------------------ CSV

    /// Opens the file panel: where to export the shot list, or which CSV
    /// to import.
    pub(crate) fn ask_shot_csv(&mut self, export: bool, semicolon: bool) {
        use crate::file_chooser::{Choose, Purpose};
        let (folder, _) = crate::file_chooser::split(&self.save_dialog_default());
        let title = if export {
            "Export Shot List as CSV"
        } else {
            "Import Shot List from CSV"
        };
        let request = Choose::PassCsv {
            folder,
            title,
            name: export.then(|| "Shots.csv".to_owned()),
        };
        if !self.choose(request, Purpose::ShotCsv { export, semicolon }) {
            self.status = format!(
                "{title}: no file panel here; type operandi.shot.{} path:<file>",
                if export { "exportCsv" } else { "importCsv" }
            );
        }
    }

    /// The file panel's answer: export now, or dry-run the import and wait
    /// for OK.
    pub(crate) fn shot_csv_chosen(&mut self, export: bool, semicolon: bool, path: &Path) {
        let file = arg(&path.display().to_string());
        if export {
            let semi = if semicolon { " semicolon:true" } else { "" };
            self.execute(&format!("operandi.shot.exportCsv path:{file}{semi}"));
            return;
        }
        if self.refuse_empty_file("Import CSV", path) {
            return;
        }
        let line = format!("operandi.shot.importCsv path:{file} create:true dryRun:true");
        let report = match self.execute_reporting(self.history.ui_source, &line) {
            Ok(()) => Ok(self
                .editor
                .anim
                .note
                .take()
                .unwrap_or_else(|| "Nothing changes".into())),
            Err(e) => Err(e),
        };
        self.shots_ui.csv_preview = Some((path.to_path_buf(), report));
    }

    fn shot_csv_preview(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let Some((path, report)) = self.shots_ui.csv_preview.clone() else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(format!("Import {file} into the shot list")).strong());
            match &report {
                Ok(r) => {
                    ui.label(r.trim_start_matches("Dry run: "));
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().warn_fg_color, e);
                }
            }
            ui.horizontal(|ui| {
                if ui
                    .gated(
                        crate::unavailable::unless(report.is_ok(), "The file can't be imported"),
                        egui::Button::new("Import"),
                    )
                    .on_hover_text("One undo step")
                    .clicked()
                {
                    lines.push(format!(
                        "operandi.shot.importCsv path:{} create:true",
                        arg(&path.display().to_string())
                    ));
                    self.shots_ui.csv_preview = None;
                }
                if ui.button("Cancel").clicked() {
                    self.shots_ui.csv_preview = None;
                }
            });
        });
    }
}

/// `12` for 12.0, `12.5` otherwise.
fn trim_number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}
