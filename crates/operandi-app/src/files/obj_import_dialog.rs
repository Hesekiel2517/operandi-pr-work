//! The OBJ import options dialog (spec obj-import-options-2026-12-04,
//! OI-01..13). Opening or importing a .obj file (File > Open, File >
//! Import, a drop on the window) asks these first; OK imports with them,
//! Cancel imports nothing and is not an error (OI-04). Scripts and the MCP
//! bridge (`operandi.obj.import`, `scene.importReference`, `scene_import`)
//! never open it: they follow Preferences > File I/O > Wavefront OBJ
//! (OI-12), as do interactive imports with Suppress Import Options Dialog
//! on (OI-11).
//!
//! Built with the shared form dialog like the USD one
//! (usd_import_dialog.rs): title is the command without "…" (UIC-81),
//! short Title Case labels (UIC-86), every row has a tooltip (UIC-82,
//! UIC-119), values come back as last OK'd, starting from the defaults
//! rather than the preferences (UIC-95, OI-05, OI-13), and rows that can't
//! work yet stay in place greyed with their reason (UIC-92, UIC-117,
//! OI-06, OI-07). OK runs the import once as its command line (UIC-96,
//! UIC-220).
use crate::files::kit_import_ui::Destination;
use crate::*;
use operandi_core::interchange::{self, FileUnit, IoOptions};
use std::path::Path;

pub(crate) struct ObjImportDialog {
    pub(crate) path: PathBuf,
    pub(crate) to: Destination,
    pub(crate) form: form::Dialog,
}

/// The dialog's title (UIC-81).
pub(crate) const TITLE: &str = "Import OBJ";

/// The command the dialog's OK runs (a placeholder name, like
/// `operandi.usd.import`).
pub(crate) const COMMAND: &str = "operandi.obj.import";
const HELP: &str = "Help: operandi.obj.import [filename:<file.obj>] [units:m|cm|mm|in] [groups:true|false] [normals:true|false] [static:true|false] [ignoreAmbient:true|false] [into:new|current] imports an OBJ file with those options and never asks; units, groups, normals, static and ignoreAmbient left out follow Preferences > File I/O > Wavefront OBJ. normals:false skips the file's vn normals. static:true makes Static Mesh items (groups then don't split). ignoreAmbient:true skips the .mtl's ambient (Ka) colors. into:new (default) opens it as a new unsaved scene, into:current adds it to this one. Without a filename it opens the file panel.";
/// `units:` values, in `FileUnit::ALL` order (the dialog's choice order).
const UNIT_ARGS: [&str; 4] = ["m", "cm", "mm", "in"];
const INTO_ARGS: [&str; 2] = ["new", "current"];

/// Whether `path` is an OBJ file (by its extension).
pub(crate) fn is_obj(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("obj"))
}

/// OI-02: the rows, in order.
pub(crate) fn rows() -> Vec<form::Row> {
    use form::Row;
    let units: Vec<&str> = FileUnit::ALL.iter().map(|u| u.label()).collect();
    vec![
        // OI-07, OI-09, MTL-16.
        Row::check("ignoreAmbient", "Ignore Ambient Color", false).tip(
            "On: a .mtl material's ambient (Ka) color is skipped. Off: it becomes \
             the material's Luminous Color at intensity 1, so the material glows",
        ),
        // OI-06, HS-15.
        Row::check("staticMesh", "Import as Static Mesh", false).tip(
            "The file comes in as Static Mesh items: triangles that can be placed \
             but not edited, for very dense models, plus one empty mesh. \
             Groups then don't split",
        ),
        Row::check("groups", "Import Groups as Separate Meshes", false).tip(
            "On: every o object and every g group becomes its own mesh item. \
             Off: one mesh item per o object; g groups stay in it. \
             Ignored with Import as Static Mesh on",
        ),
        // Operandi's own row (Jason 2026-12-06, an approved departure from
        // the reference's dialog and OI-02/OI-14: a lever for testing
        // shading and memory problems). On keeps today's behaviour.
        Row::check("normals", "Import Normals", true).tip(
            "On: the file's own vertex normals (vn) come in as the Surface Normal \
             map. Off: they're skipped and the polygons shade as if the file had \
             none, which saves memory on very big files",
        ),
        Row::choice("units", "Import Units", &units, 0).tip(
            "The unit the file's numbers are in; points are scaled to meters \
             as they're read",
        ),
    ]
}

/// The options a command line names; `None` leaves one to the
/// preferences (OI-12).
#[derive(Clone, Copy, Default)]
struct Asked {
    units: Option<FileUnit>,
    groups: Option<bool>,
    normals: Option<bool>,
    static_mesh: Option<bool>,
    ignore_ambient: Option<bool>,
}

/// The command line for importing `path` `to` a scene with the `asked`
/// options.
fn line(path: &Path, to: Destination, asked: Asked) -> String {
    let Asked {
        units,
        groups,
        normals,
        static_mesh,
        ignore_ambient,
    } = asked;
    let mut line = format!(
        "{COMMAND} filename:{}",
        operandi_core::command_record::quote(&path.to_string_lossy())
    );
    if let Some(unit) = units {
        let i = FileUnit::ALL.iter().position(|u| *u == unit).unwrap_or(0);
        line.push_str(&format!(" units:{}", UNIT_ARGS[i]));
    }
    if let Some(groups) = groups {
        line.push_str(&format!(" groups:{groups}"));
    }
    if let Some(normals) = normals {
        line.push_str(&format!(" normals:{normals}"));
    }
    if let Some(static_mesh) = static_mesh {
        line.push_str(&format!(" static:{static_mesh}"));
    }
    if let Some(ignore) = ignore_ambient {
        line.push_str(&format!(" ignoreAmbient:{ignore}"));
    }
    if matches!(to, Destination::Current { .. }) {
        line.push_str(" into:current");
    }
    line
}

/// The command line for importing `path` `to` a scene with the dialog's
/// `values`.
pub(crate) fn command_line(path: &Path, to: Destination, values: &form::Values) -> String {
    let unit = FileUnit::ALL
        .get(values.choice("units"))
        .copied()
        .unwrap_or_default();
    let asked = Asked {
        units: Some(unit),
        groups: Some(values.bool("groups")),
        normals: Some(values.bool("normals")),
        static_mesh: Some(values.bool("staticMesh")),
        ignore_ambient: Some(values.bool("ignoreAmbient")),
    };
    line(path, to, asked)
}

/// What a bound argument picks from `names` (`None` when left out).
fn pick(value: Option<&str>, names: &[&str]) -> std::result::Result<Option<usize>, String> {
    value
        .map(|v| {
            names
                .iter()
                .position(|n| n.eq_ignore_ascii_case(v))
                .ok_or_else(|| format!("{COMMAND}: {v} isn't one of {}", names.join(", ")))
        })
        .transpose()
}

impl Operandi {
    /// Ask the import options for OBJ file `path`, whose import goes `to`
    /// the new or the current scene (OI-01). With Suppress Import Options
    /// Dialog on it imports at once with the preferences (OI-11). Callers
    /// have already passed unsaved-work protection (Open/Import).
    pub(crate) fn ask_obj_import(&mut self, path: PathBuf, to: Destination) {
        if self.file_io_preferences.obj_suppress_dialog {
            self.execute(&line(&path, to, Asked::default()));
            return;
        }
        if self.has_modal() {
            self.status = "Close the open dialog before importing OBJ".into();
            return;
        }
        self.obj_import = Some(ObjImportDialog {
            path,
            to,
            form: self.form_dialog(TITLE, rows()),
        });
    }

    /// Opens `path` without asking import options (benchmarks): an OBJ
    /// with the preferences, anything else as File > Open does.
    pub(crate) fn open_without_asking(&mut self, path: PathBuf) {
        if is_obj(&path) {
            self.execute(&line(&path, Destination::NewScene, Asked::default()));
        } else {
            self.open(path);
        }
    }

    /// Imports OBJ file `path` `to` a scene with File I/O options `io`
    /// for this import only: the preferences stay as they are (OI-13). A
    /// big file reads behind the progress window (background_import.rs).
    fn import_obj(&mut self, path: PathBuf, to: Destination, io: IoOptions) {
        if crate::files::background_import::reads_in_background(&path) {
            self.start_file_import_with(&path, to, io);
            return;
        }
        let before = interchange::io_options();
        interchange::set_io_options(io);
        match to {
            Destination::NewScene => self.import_interchange(path),
            Destination::Current { kinds, rest_at } => {
                self.import_into_current(&path, kinds, rest_at);
            }
        }
        interchange::set_io_options(before);
    }

    /// `operandi.obj.import` (placeholder name): import an OBJ file with
    /// the options given, the preferences' for those left out; without a
    /// filename, the file panel (whose OBJ files ask the dialog).
    pub(crate) fn obj_canonical(&mut self, args: &[String]) -> bool {
        let Some(first) = args.first().map(|a| a.to_ascii_lowercase()) else {
            return false;
        };
        if first == "help" && args.len() == 2 && args[1].eq_ignore_ascii_case(COMMAND) {
            self.status = HELP.into();
            return true;
        }
        if first != COMMAND {
            return false;
        }
        if let Err(e) = self.run_obj_import(&args[1..]) {
            self.status = e;
        }
        true
    }

    /// [`Self::obj_canonical`]'s work, once the command is known.
    fn run_obj_import(&mut self, args: &[String]) -> std::result::Result<(), String> {
        let bound = operandi_core::command_args::bind(
            COMMAND,
            args,
            &[
                "filename",
                "units",
                "groups",
                "into",
                "static",
                "normals",
                "ignoreAmbient",
            ],
        )?;
        let current = pick(bound[3], &INTO_ARGS)? == Some(1);
        let Some(path) = bound[0].map(PathBuf::from) else {
            self.request_file(if current {
                FileAction::Import
            } else {
                FileAction::Open
            });
            return Ok(());
        };
        let prefs = interchange::io_options();
        let units =
            pick(bound[1], &UNIT_ARGS)?.map_or(prefs.obj_import_units, |i| FileUnit::ALL[i]);
        let groups = match bound[2] {
            Some(v) => operandi_core::command_args::boolean("groups", v)?,
            None => prefs.obj_groups_as_meshes,
        };
        let static_mesh = match bound[4] {
            Some(v) => operandi_core::command_args::boolean("static", v)?,
            None => prefs.obj_static_mesh,
        };
        let normals = match bound[5] {
            Some(v) => operandi_core::command_args::boolean("normals", v)?,
            None => prefs.obj_import_normals,
        };
        let ignore_ambient = match bound[6] {
            Some(v) => operandi_core::command_args::boolean("ignoreAmbient", v)?,
            None => prefs.obj_ignore_ambient,
        };
        if !is_obj(&path) {
            return Err(format!("{COMMAND} reads .obj files"));
        }
        if !self.confirm_fields() {
            return Ok(());
        }
        let to = if current {
            Destination::Current {
                kinds: Default::default(),
                rest_at: None,
            }
        } else {
            Destination::NewScene
        };
        let io = IoOptions {
            obj_import_units: units,
            obj_groups_as_meshes: groups,
            obj_static_mesh: static_mesh,
            obj_import_normals: normals,
            obj_ignore_ambient: ignore_ambient,
            ..prefs
        };
        self.import_obj(path, to, io);
        Ok(())
    }

    /// One frame of the open OBJ import dialog.
    pub(crate) fn obj_import_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.obj_import.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog.form) {
            // OI-04: Cancel is not an error.
            form::Outcome::Cancel => self.status = "Import canceled; nothing changed".into(),
            form::Outcome::Ok => {
                // UIC-95: values come back next time; the preferences
                // don't change (OI-13).
                self.remember_form(&dialog.form);
                self.execute(&command_line(&dialog.path, dialog.to, &dialog.form.values));
                ctx.request_repaint();
            }
            _ => self.obj_import = Some(dialog),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Key, RawInput};

    /// `text` as `name` in a folder of its own for this test run.
    fn file(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("operandi-obj-dialog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    /// OI's acceptance file: groups A and B, no objects, one triangle each,
    /// with a point at (3, 2, 3).
    const GROUPS: &str = "v 0 0 0\nv 3 2 3\nv 0 1 0\nv 1 0 0\ng A\nf 1 2 3\ng B\nf 1 3 4\n";

    fn app() -> Operandi {
        let mut a = Operandi::empty();
        a.initialize_new_document();
        a
    }

    /// Two frames of the open dialog, `key` pressed in the second.
    fn press(a: &mut Operandi, key: Key) {
        let ctx = egui::Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| a.obj_import_dialog(ctx));
        let input = RawInput {
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| a.obj_import_dialog(ctx));
    }

    /// The mesh items' names and polygon counts.
    fn meshes(a: &Operandi) -> Vec<(String, usize)> {
        a.editor
            .scene
            .items
            .iter()
            .filter(|i| !i.mesh.faces.is_empty())
            .map(|i| (i.name.clone(), i.mesh.faces.len()))
            .collect()
    }

    /// OI-02, OI-06, OI-07: the rows in order (Import Normals is ours), all
    /// working now that .mtl files are read (MTL-16), every row with a tooltip.
    #[test]
    fn oi_02_rows_in_order_with_tooltips() {
        let rows = rows();
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Ignore Ambient Color",
                "Import as Static Mesh",
                "Import Groups as Separate Meshes",
                "Import Normals",
                "Import Units",
            ]
        );
        assert_eq!(rows[0].when, form::When::Always);
        assert!(rows[0].tooltip.contains("ambient (Ka) color"));
        assert_eq!(rows[1].when, form::When::Always);
        assert!(rows[1].tooltip.contains("Static Mesh items"));
        assert!(rows.iter().all(|r| !r.tooltip.is_empty()));
        // OI-05: first use is off / off / off / Meters.
        let values = form::Dialog::with_defaults(TITLE, rows).values;
        assert!(!values.bool("ignoreAmbient") && !values.bool("staticMesh"));
        assert!(!values.bool("groups"));
        // Import Normals (Operandi's own) starts on, as imports were
        // before it.
        assert!(values.bool("normals"));
        assert_eq!(values.choice("units"), 0);
    }

    /// OI-01, OI-03, OI-10: File > Open of an OBJ asks first; OK with the
    /// defaults gives one mesh for a file of groups, and nothing changes
    /// before OK.
    #[test]
    fn opening_an_obj_asks_then_imports_groups_as_one_mesh() {
        let mut a = app();
        let before = a.editor.scene.clone();
        let path = file("groups.obj", GROUPS);
        a.open(path.clone());
        let dialog = a.obj_import.as_ref().expect("the dialog opens first");
        assert!(matches!(dialog.to, Destination::NewScene));
        assert_eq!(a.editor.scene, before, "nothing changes before OK");
        press(&mut a, Key::Enter);
        assert!(a.obj_import.is_none());
        assert!(a.status.starts_with("Imported groups.obj"), "{}", a.status);
        assert_eq!(meshes(&a), [("groups".to_string(), 2)]);
    }

    /// OI-06, HS-15: Import as Static Mesh on gives one empty mesh and a
    /// static item of triangles; the groups choice is ignored. The command
    /// and the preference do the same without asking, and `item.setType`
    /// changes a static item back.
    #[test]
    fn hs_15_static_mesh_from_the_dialog_the_command_and_the_preference() {
        let statics = |a: &Operandi| -> Vec<(String, bool, usize)> {
            let items = a.editor.scene.items.iter().filter(|i| i.is_mesh());
            items
                .map(|i| (i.name.clone(), i.is_static_mesh(), i.mesh.faces.len()))
                .collect()
        };
        let expected = |a: &Operandi| {
            let items = statics(a);
            assert_eq!(items.len(), 2, "{items:?}");
            assert!(!items[0].1 && items[0].2 == 0, "one empty mesh: {items:?}");
            assert_eq!(items[1], ("static".to_string(), true, 2));
        };
        let path = file("static.obj", GROUPS);
        let mut a = app();
        a.open(path.clone());
        let dialog = a.obj_import.as_mut().unwrap();
        dialog
            .form
            .values
            .set("staticMesh", form::Value::Bool(true));
        dialog.form.values.set("groups", form::Value::Bool(true));
        press(&mut a, Key::Enter);
        expected(&a);
        // The command, never asking.
        let mut a = app();
        let quoted = operandi_core::command_record::quote(&path.to_string_lossy());
        a.execute(&format!("{COMMAND} filename:{quoted} static:true"));
        assert!(a.obj_import.is_none());
        expected(&a);
        // The preference, with the dialog suppressed (OI-11, OI-12).
        let mut a = app();
        a.file_io_preferences.obj_static_mesh = true;
        a.file_io_preferences.obj_suppress_dialog = true;
        a.file_io_preferences.apply();
        a.open(path);
        expected(&a);
        interchange::set_io_options(IoOptions::default());
        // item.setType: back to an editable mesh, and to static again.
        let id = a.editor.scene.items[1].id;
        a.run(Command::SelectItem(Some(id)));
        a.execute("item.setType mesh");
        assert!(!a.editor.scene.items[1].is_static_mesh(), "{}", a.status);
        a.execute("item.setType staticMesh");
        assert!(a.editor.scene.items[1].is_static_mesh(), "{}", a.status);
    }

    /// OI-04: Cancel imports nothing and isn't an error.
    #[test]
    fn oi_04_cancel_changes_nothing_and_is_not_an_error() {
        let mut a = app();
        let before = a.editor.scene.clone();
        a.open(file("cancel.obj", GROUPS));
        press(&mut a, Key::Escape);
        assert!(a.obj_import.is_none());
        assert_eq!(a.editor.scene, before);
        assert!(a.import_message.is_none() && a.file_error.is_none());
        assert_eq!(a.status, "Import canceled; nothing changed");
    }

    /// OI-08, OI-10, OI-13, UIC-95: the dialog's values import the file
    /// and come back next time; the preferences don't change.
    #[test]
    fn dialog_values_import_and_come_back_without_touching_preferences() {
        let mut a = app();
        let prefs = a.file_io_preferences.clone();
        let path = file("units.obj", GROUPS);
        a.open(path.clone());
        let dialog = a.obj_import.as_mut().unwrap();
        dialog.form.values.set("groups", form::Value::Bool(true));
        dialog.form.values.set("units", form::Value::Choice(1));
        press(&mut a, Key::Enter);
        assert_eq!(
            meshes(&a),
            [("A".to_string(), 1), ("B".to_string(), 1)],
            "groups on"
        );
        // Centimeters: (3, 2, 3) arrives at (0.03, 0.02, 0.03), the item
        // at identity.
        let a_item = a.editor.scene.items.iter().find(|i| i.name == "A").unwrap();
        assert!(
            a_item
                .mesh
                .vertices
                .iter()
                .any(|p| (*p - glam::DVec3::new(0.03, 0.02, 0.03)).length() < 1e-12),
            "{:?}",
            a_item.mesh.vertices
        );
        assert_eq!(a.file_io_preferences, prefs, "OK leaves the preferences");
        assert_eq!(interchange::io_options().obj_import_units, FileUnit::Meters);
        // Next time the dialog opens with the values last OK'd.
        a.open(path);
        let values = &a.obj_import.as_ref().unwrap().form.values;
        assert!(values.bool("groups"));
        assert_eq!(values.choice("units"), 1);
    }

    /// OI-08: each unit scales (3, 2, 3) by its size in meters.
    #[test]
    fn oi_08_units_scale_points() {
        for (arg, want) in [
            ("m", [3., 2., 3.]),
            ("cm", [0.03, 0.02, 0.03]),
            ("mm", [0.003, 0.002, 0.003]),
            ("in", [0.0762, 0.0508, 0.0762]),
        ] {
            let mut a = app();
            let path = file(&format!("unit-{arg}.obj"), GROUPS);
            a.execute(&format!(
                "{COMMAND} filename:{} units:{arg}",
                operandi_core::command_record::quote(&path.to_string_lossy())
            ));
            let want = glam::DVec3::from_array(want);
            assert!(
                a.editor
                    .scene
                    .items
                    .iter()
                    .flat_map(|i| &i.mesh.vertices)
                    .any(|p| (*p - want).length() < 1e-12),
                "{arg}: {}",
                a.status
            );
        }
    }

    /// OI-11, OI-12: with Suppress Import Options Dialog on, an
    /// interactive import doesn't ask and follows the preferences.
    #[test]
    fn oi_11_suppressed_imports_follow_the_preferences() {
        let mut a = app();
        a.file_io_preferences.obj_suppress_dialog = true;
        a.file_io_preferences.obj_groups_as_meshes = true;
        a.file_io_preferences.apply();
        a.open(file("suppressed.obj", GROUPS));
        assert!(a.obj_import.is_none(), "no dialog");
        assert_eq!(meshes(&a), [("A".to_string(), 1), ("B".to_string(), 1)]);
        interchange::set_io_options(Default::default());
    }

    /// OI-01: File > Import asks too, and OK adds the file to the current
    /// scene as one undo step.
    #[test]
    fn file_import_asks_then_adds_to_the_current_scene() {
        let mut a = app();
        a.run(Command::NewMesh);
        let items = a.editor.scene.items.len();
        a.import_from_menu(&file("into.obj", GROUPS), Default::default(), None);
        let dialog = a.obj_import.as_ref().expect("the dialog opens first");
        assert!(matches!(dialog.to, Destination::Current { .. }));
        assert_eq!(a.editor.scene.items.len(), items);
        press(&mut a, Key::Enter);
        assert_eq!(a.editor.scene.items.len(), items + 1, "{}", a.status);
        assert!(a.status.starts_with("Imported into.obj into this scene"));
    }

    /// Import Normals (Operandi's own row, Jason 2026-12-06): on by
    /// default, the file's `vn` normals make the Surface Normal map; the
    /// dialog's row, the command's `normals:false` and the preference
    /// (dialog suppressed) skip them.
    #[test]
    fn import_normals_off_skips_the_files_normals() {
        const NORMALS: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n";
        let has_normals = |a: &Operandi| {
            let mesh = a
                .editor
                .scene
                .items
                .iter()
                .find(|i| !i.mesh.faces.is_empty());
            let mesh = &mesh.expect("a mesh").mesh;
            !mesh.attributes.corner_normals.is_empty()
        };
        let path = file("normals.obj", NORMALS);
        let quoted = operandi_core::command_record::quote(&path.to_string_lossy());
        // The dialog: on by default, off when the row is cleared.
        let mut a = app();
        a.open(path.clone());
        press(&mut a, Key::Enter);
        assert!(has_normals(&a), "{}", a.status);
        let mut a = app();
        a.open(path.clone());
        let dialog = a.obj_import.as_mut().unwrap();
        dialog.form.values.set("normals", form::Value::Bool(false));
        press(&mut a, Key::Enter);
        assert!(!has_normals(&a), "{}", a.status);
        // The command: the preference (on) when left out.
        let mut a = app();
        a.execute(&format!("{COMMAND} filename:{quoted}"));
        assert!(has_normals(&a), "{}", a.status);
        let mut a = app();
        a.execute(&format!("{COMMAND} filename:{quoted} normals:false"));
        assert!(!has_normals(&a), "{}", a.status);
        // The preference, with the dialog suppressed (OI-11, OI-12).
        let mut a = app();
        a.file_io_preferences.obj_import_normals = false;
        a.file_io_preferences.obj_suppress_dialog = true;
        a.file_io_preferences.apply();
        a.open(path);
        interchange::set_io_options(IoOptions::default());
        assert!(!has_normals(&a), "{}", a.status);
    }

    /// Scripts never open the dialog; the command checks its arguments.
    #[test]
    fn the_command_never_asks_and_checks_its_arguments() {
        let mut a = app();
        let path = file("script.obj", GROUPS);
        let quoted = operandi_core::command_record::quote(&path.to_string_lossy());
        a.execute(&format!("{COMMAND} filename:{quoted} groups:true"));
        assert!(a.obj_import.is_none());
        assert_eq!(meshes(&a), [("A".to_string(), 1), ("B".to_string(), 1)]);
        a.execute(&format!("{COMMAND} filename:/x/a.stl"));
        assert_eq!(a.status, "operandi.obj.import reads .obj files");
        a.execute(&format!("{COMMAND} filename:{quoted} units:parsec"));
        assert!(a.status.contains("parsec isn't one of"), "{}", a.status);
        a.execute(&format!("help {COMMAND}"));
        assert!(a.status.starts_with("Help: operandi.obj.import"));
    }
}
