//! File > Export USD Overrides (USD roadmap step 5, #229;
//! operandi_usd::override_layer): only what changed since the scene's
//! items came from USD, as a .usda layer over the original files, and the
//! `usd.exportOverrides` command the menu runs.
use crate::*;
use operandi_core::command_args;
use operandi_core::interchange::ExportFormat;
use std::path::Path;

/// The commands `usd_overrides_canonical` reads.
pub(crate) const COMMANDS: [&str; 1] = ["usd.exportOverrides"];

impl Operandi {
    /// `usd.exportOverrides filename:<file> full:<bool>`.
    pub(crate) fn usd_overrides_canonical(&mut self, text: &str) -> bool {
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        if !args
            .first()
            .is_some_and(|first| COMMANDS[0].eq_ignore_ascii_case(first))
        {
            return false;
        }
        let run = || -> std::result::Result<(Option<String>, bool), String> {
            let bound = command_args::bind(COMMANDS[0], &args[1..], &["filename", "full"])?;
            let full = match bound[1] {
                None => false,
                Some(v) => command_args::boolean("full", v)?,
            };
            Ok((bound[0].map(str::to_string), full))
        };
        match run() {
            Ok((Some(path), full)) => self.export_overrides_to(Path::new(&path), full),
            Ok((None, full)) => self.request_override_export(full),
            Err(e) => self.status = e,
        }
        true
    }

    /// Opens the file panel for an override layer.
    pub(crate) fn request_override_export(&mut self, full: bool) {
        if self.has_modal() {
            return;
        }
        let default = self.export_dialog_default(ExportFormat::Usda);
        let default = default
            .strip_suffix(".usda")
            .map_or(default.clone(), |base| format!("{base}_overrides.usda"));
        let (folder, name) = file_chooser::split(&default);
        if !self.choose(
            file_chooser::Choose::Export {
                folder,
                name,
                format: ExportFormat::Usda,
            },
            file_chooser::Purpose::ExportOverrides { full },
        ) {
            self.status =
                "No file panel is available to choose where to write the overrides".into();
        }
    }

    /// Writes the override layer for the document's scene. It never
    /// changes the scene, so it isn't an undo step.
    pub(crate) fn export_overrides_to(&mut self, path: &Path, full: bool) {
        let options = operandi_usd::override_layer::OverrideOptions { full };
        self.status = match operandi_usd::override_layer::export_overrides(
            path,
            &self.editor.scene,
            &options,
        ) {
            Ok(report) => report.summary(),
            Err(e) => e,
        };
    }
}

#[cfg(test)]
mod tests {

    /// The command writes a layer for an imported scene and refuses one
    /// with nothing from USD.
    #[test]
    fn the_command_writes_an_override_layer() {
        let dir =
            std::env::temp_dir().join(format!("operandi-usd-overrides-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = crate::tests::box_app();
        let layer = dir.join("edits.usda");
        a.execute(&format!(
            "usd.exportOverrides filename:\"{}\"",
            layer.display()
        ));
        assert!(a.status.contains("Export USD"), "{}", a.status);
        assert!(!layer.exists());

        let set = dir.join("set.usda");
        std::fs::write(
            &set,
            "#usda 1.0\n(\n    upAxis = \"Y\"\n)\n\ndef Mesh \"Tri\"\n{\n    int[] faceVertexCounts = [3]\n    int[] faceVertexIndices = [0, 1, 2]\n    point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]\n}\n",
        )
        .unwrap();
        let imported = operandi_usd::import(&set, &Default::default()).unwrap();
        a.editor.scene = imported.scene;
        let tri = a
            .editor
            .scene
            .items
            .iter()
            .find(|i| i.name == "Tri")
            .unwrap()
            .id;
        a.editor
            .scene
            .item_mut(tri)
            .unwrap()
            .transform
            .translation
            .x = 2.0;
        a.execute(&format!(
            "usd.exportOverrides filename:\"{}\" full:true",
            layer.display()
        ));
        assert_eq!(a.status, "Wrote overrides: 1 moved");
        let text = std::fs::read_to_string(&layer).unwrap();
        assert!(
            text.contains("over \"Tri\"") && text.contains("@./set.usda@"),
            "{text}"
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
