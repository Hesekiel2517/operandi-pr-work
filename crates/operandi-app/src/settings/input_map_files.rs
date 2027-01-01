//! Export Key Map, Import Key Map and the Key Maps folder in the Input Map
//! (input-map spec 2026-12-04, G9; IM-42), and their script commands
//! `operandi.key.exportMap` / `operandi.key.importMap` (IM-38). The file
//! format and the folder's load order are in `key_map_files.rs`.
//!
//! With the Input Map open, both work on what it is editing: an import
//! changes nothing until Save Input Map, and Cancel throws it away
//! (KF-43). With it closed, an import is saved at once, like
//! `operandi.key.bind`.
use crate::Operandi;
use crate::file_chooser::{Choose, Purpose};
use crate::input_devices::key_map_files::{self, EXTENSION};
use crate::input_devices::keymap_file::Keys;
use crate::input_devices::reference_keymap;
use crate::unavailable::Gate;
use eframe::egui;
use operandi_core::{command_args, command_line};
use std::path::{Path, PathBuf};

/// How tall the import report's list may grow before it scrolls (logical
/// px): about ten lines.
const REPORT_HEIGHT: f32 = 160.;

/// The name Export Key Map suggests.
const SUGGESTED_NAME: &str = "My Keys";

/// A file's name for messages.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// `path` with a leading `~/` read as the home folder.
pub(crate) fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

impl Operandi {
    /// The Key Maps folder (loads at every start).
    pub(crate) fn key_maps_folder(&self) -> PathBuf {
        key_map_files::folder_beside(&self.environment.paths().input_map())
    }

    /// The keys an export writes and an import lands on: the Input Map's
    /// drafts while it is open, otherwise the saved keys.
    fn key_map_working_keys(&self) -> Keys {
        if self.show_bindings {
            Keys {
                actions: self.input_map_ui.bindings_draft.clone(),
                extras: self.input_map_ui.extra_keys_draft.clone(),
                modifiers: self.input_map_ui.modifiers_draft.clone(),
            }
        } else {
            self.global_keys.clone()
        }
    }

    /// The Input Map's Export, Import and Key Maps Folder buttons (global
    /// keys only: a layout's keys travel with its layout).
    pub(crate) fn input_map_file_buttons(&mut self, ui: &mut egui::Ui) {
        let global = self.input_map_ui.scope == crate::settings::input_map_editor::Scope::Global;
        let why = crate::unavailable::unless(
            global,
            "Key map files hold the global keys; a layout's keys travel with the layout",
        );
        ui.horizontal(|ui| {
            if ui
                .gated(why, egui::Button::new("Export Key Map…"))
                .on_hover_text(
                    "Saves the keys you changed from the factory map to a file, to share or keep",
                )
                .clicked()
            {
                self.ask_key_map_file(true);
            }
            if ui
                .gated(why, egui::Button::new("Import Key Map…"))
                .on_hover_text(
                    "Lays a key map file's keys over these (an Operandi key map, or one from \
                     the app whose command names Operandi follows); where one clashes with \
                     yours, the file's wins. Nothing is saved until Save Input Map.",
                )
                .clicked()
            {
                self.ask_key_map_file(false);
            }
            if ui
                .button("Key Maps Folder")
                .on_hover_text(
                    "Key map files in this folder load at every start, on top of the factory keys",
                )
                .clicked()
            {
                self.open_key_maps_folder();
            }
        });
        self.input_map_import_report(ui);
    }

    /// Shows the file panel for an export (`save`) or an import.
    fn ask_key_map_file(&mut self, save: bool) {
        let folder = self.key_maps_folder();
        let _ = std::fs::create_dir_all(&folder);
        let request = Choose::KeyMapFile {
            folder,
            name: save.then(|| format!("{SUGGESTED_NAME}.{EXTENSION}")),
        };
        if !self.choose(request, Purpose::KeyMapFile(save)) {
            self.status = format!(
                "No file panel here; type operandi.key.{} filename:<file>",
                if save { "exportMap" } else { "importMap" }
            );
        }
    }

    /// The file panel's answer.
    pub(crate) fn key_map_file_chosen(&mut self, save: bool, path: &Path) {
        let result = if save {
            self.export_key_map(path)
        } else {
            self.import_key_map(path)
        };
        if let Err(e) = result {
            self.status = format!(
                "Can't {} {}: {e}",
                if save { "export to" } else { "import" },
                file_name(path)
            );
        }
    }

    /// Writes the keys being used or edited to `path`.
    pub(crate) fn export_key_map(&mut self, path: &Path) -> Result<(), String> {
        let bytes = key_map_files::export_bytes(&self.key_map_working_keys())?;
        std::fs::write(path, bytes).map_err(|e| e.to_string())?;
        self.status = format!("Key map exported to {}", file_name(path));
        Ok(())
    }

    /// Lays the key map at `path` over the keys being used or edited: an
    /// Operandi key map, or the reference app's (`reference_keymap.rs`).
    pub(crate) fn import_key_map(&mut self, path: &Path) -> Result<(), String> {
        let bytes = key_map_files::read_bytes(path)?;
        if reference_keymap::looks_like(&bytes) {
            return self.import_reference_key_map(path, &bytes);
        }
        let file = key_map_files::read_file(path)?;
        let count = key_map_files::change_count(&file);
        let keys = key_map_files::import(self.key_map_working_keys(), &file);
        let name = file_name(path);
        if self.show_bindings {
            self.input_map_ui.bindings_draft = keys.actions;
            self.input_map_ui.extra_keys_draft = keys.extras;
            self.input_map_ui.clash = None;
            self.input_map_ui.adding = None;
            self.status = format!(
                "Imported {count} key change{} from {name} (not saved yet; Cancel throws it away)",
                if count == 1 { "" } else { "s" }
            );
        } else {
            self.save_global_keys(keys)?;
            self.status = format!(
                "Imported {count} key change{} from {name}",
                if count == 1 { "" } else { "s" }
            );
        }
        Ok(())
    }

    /// The reference app's key map at `path` (`bytes`), laid over the
    /// keys being edited in the Input Map, which opens if need be: nothing
    /// is saved until Save Input Map (KF-43). The report shows there.
    fn import_reference_key_map(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "it isn't a key map file")?;
        let entries = reference_keymap::entries(text)?;
        let working = self.key_map_working_keys();
        let (keys, report) =
            reference_keymap::import(working, &entries, &Operandi::tool_label_for_id);
        if !self.show_bindings {
            self.open_input_map();
            self.input_map_ui.scope = crate::settings::input_map_editor::Scope::Global;
        }
        self.input_map_ui.bindings_draft = keys.actions;
        self.input_map_ui.extra_keys_draft = keys.extras;
        self.input_map_ui.clash = None;
        self.input_map_ui.adding = None;
        self.input_map_ui.import_report = Some(report.text());
        self.status = format!(
            "Imported {}: {} (not saved yet; Cancel throws it away)",
            file_name(path),
            report.summary()
        );
        Ok(())
    }

    /// The last import's report, folded, with a button that copies it.
    fn input_map_import_report(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.input_map_ui.import_report.clone() else {
            return;
        };
        let summary = report.lines().next().unwrap_or_default().to_owned();
        egui::CollapsingHeader::new(format!("Import report: {summary}"))
            .id_salt("input-map-import-report")
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(REPORT_HEIGHT)
                    .show(ui, |ui| ui.label(egui::RichText::new(&report).small()));
                if ui.button("Copy Report").clicked() {
                    ui.ctx().copy_text(report.clone());
                    self.status = "Import report copied".into();
                }
            });
    }

    /// Opens the Key Maps folder in the system's file browser, making it
    /// first if need be.
    fn open_key_maps_folder(&mut self) {
        let folder = self.key_maps_folder();
        let opened = std::fs::create_dir_all(&folder)
            .and_then(|()| crate::system_open::open(folder.as_os_str()));
        if let Err(e) = opened {
            self.status = format!("Can't open {}: {e}", folder.display());
        }
    }

    /// `operandi.key.exportMap` / `operandi.key.importMap`: with
    /// filename:, that file; without, the file panel.
    pub(crate) fn key_map_file_command(&mut self, name: &str, rest: &str) {
        let save = name == "operandi.key.exportMap";
        let result = command_line::tokens(rest)
            .map_err(str::to_owned)
            .and_then(|args| {
                let bound =
                    command_args::bind(name, &args, &["filename"]).map_err(|e| e.to_string())?;
                match bound[0].map(str::trim).filter(|p| !p.is_empty()) {
                    Some(path) if save => self.export_key_map(&expand_home(path)),
                    Some(path) => self.import_key_map(&expand_home(path)),
                    None => {
                        self.ask_key_map_file(save);
                        Ok(())
                    }
                }
            });
        if let Err(e) = result {
            self.status = format!("{name}: {e}");
        }
    }
}
