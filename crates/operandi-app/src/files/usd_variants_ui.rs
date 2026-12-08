//! USD variant pickers (USD roadmap step 6, #230;
//! operandi_usd::read_rs_variants, core usd_variant_switch.rs): an item
//! from USD shows the variant sets of its prim and the prims above it in
//! Properties, and picking another variant swaps in what the file
//! composes with it, one undo step. `usd.setVariant` does the same.
use crate::*;
use operandi_core::command_args;
use operandi_core::preset::usd_variant_switch::{SWITCH_VARIANT, VariantSwitch};
use operandi_usd::read_rs_variants::{self, VariantSet};
use std::collections::HashMap;
use std::path::Path;

/// The commands `usd_variants_canonical` reads.
pub(crate) const COMMANDS: [&str; 1] = ["usd.setVariant"];

type Sets = std::result::Result<Vec<VariantSet>, String>;

thread_local! {
    /// The variant sets above each prim, read once per file and prim
    /// (Properties draws every frame).
    static SETS: std::cell::RefCell<HashMap<(String, String), Sets>> = Default::default();
}

/// The variant sets of `prim` and the prims above it in `file`.
fn sets_of(file: &str, prim: &str) -> Sets {
    SETS.with(|s| {
        s.borrow_mut()
            .entry((file.to_string(), prim.to_string()))
            .or_insert_with(|| read_rs_variants::variant_sets(Path::new(file), prim))
            .clone()
    })
}

impl Operandi {
    /// `usd.setVariant set:<name> variant:<name> prim:<path>`.
    pub(crate) fn usd_variants_canonical(&mut self, text: &str) -> bool {
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        if !args
            .first()
            .is_some_and(|first| COMMANDS[0].eq_ignore_ascii_case(first))
        {
            return false;
        }
        let result = command_args::bind(COMMANDS[0], &args[1..], &["set", "variant", "prim"])
            .and_then(|bound| match (bound[0], bound[1]) {
                (Some(set), Some(variant)) => self.set_usd_variant(set, variant, bound[2]),
                _ => Err(format!("{}: give set: and variant:", COMMANDS[0])),
            });
        if let Err(e) = result {
            self.status = e;
        }
        true
    }

    /// Picks `variant` in variant set `set` of the selected item's prim or
    /// the nearest prim above it that has one (or of `prim`).
    pub(crate) fn set_usd_variant(
        &mut self,
        set: &str,
        variant: &str,
        prim: Option<&str>,
    ) -> std::result::Result<(), String> {
        let origin = self
            .editor
            .scene
            .active()
            .and_then(|i| i.usd_origin.as_deref().cloned())
            .ok_or("Select an item imported from USD")?;
        let sets = sets_of(&origin.file, prim.unwrap_or(&origin.prim))?;
        let found = sets
            .iter()
            .rev()
            .find(|s| s.set == set && prim.is_none_or(|p| s.prim == p))
            .ok_or_else(|| format!("No variant set {set} above {}", origin.prim))?;
        if !found.choices.iter().any(|c| c == variant) {
            return Err(format!(
                "{set} has no variant {variant} (it has {})",
                found.choices.join(", ")
            ));
        }
        let mut selections = origin.selections.clone();
        selections
            .entry(found.prim.clone())
            .or_default()
            .insert(set.to_string(), variant.to_string());
        // Payloads stay as they are.
        let unload =
            crate::files::usd_payloads_ui::unloaded_prims(&self.editor.scene, &origin.file);
        let how = read_rs_variants::Composed {
            selections: Some(&selections),
            unload: &unload,
            load_none: false,
        };
        let imported =
            read_rs_variants::import_with(Path::new(&origin.file), &how, &Default::default())?
                .scene;
        if self.run_ok(Command::UsdVariant(Box::new(VariantSwitch {
            file: origin.file.clone(),
            prims: vec![found.prim.clone()],
            selections,
            imported,
            label: SWITCH_VARIANT.into(),
            bounds: Default::default(),
        }))) {
            self.status = format!("{set} = {variant}");
        }
        Ok(())
    }

    /// Properties rows for item `id` from USD: a dropdown per variant set
    /// on its prim and the prims above it (UIC-88), labelled with the set's
    /// name.
    pub(crate) fn usd_variant_rows(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(origin) = self
            .editor
            .scene
            .item(id)
            .and_then(|i| i.usd_origin.as_deref().cloned())
        else {
            return;
        };
        let Ok(sets) = sets_of(&origin.file, &origin.prim) else {
            return;
        };
        let mut picked = None;
        for set in &sets {
            let shown = origin
                .selections
                .get(&set.prim)
                .and_then(|s| s.get(&set.set))
                .unwrap_or(&set.selection)
                .clone();
            let key = format!("usd-variant-{}-{}", set.prim, set.set);
            let pick = option_row::dropdown(ui, &key, &set.set, &shown, |ui| {
                let mut pick = None;
                for choice in &set.choices {
                    if ui.selectable_label(*choice == shown, choice).clicked() && *choice != shown {
                        pick = Some(choice.clone());
                    }
                }
                pick
            })
            .inner;
            if let Some(choice) = pick {
                picked = Some((set.set.clone(), choice, set.prim.clone()));
            }
        }
        if let Some((set, choice, prim)) = picked
            && let Err(e) = self.set_usd_variant(&set, &choice, Some(&prim))
        {
            self.status = e;
        }
    }
}

#[cfg(test)]
mod tests {
    /// The command switches the fixture's shelf to its short box and back.
    #[test]
    fn the_command_switches_a_variant() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/usd/variants/variants.usda");
        let mut a = crate::tests::box_app();
        a.editor.scene = operandi_usd::import(&file, &Default::default())
            .unwrap()
            .scene;
        a.editor.next_item_id = a.editor.scene.next_id;
        let boxed = a
            .editor
            .scene
            .items
            .iter()
            .find(|i| i.name == "Box")
            .unwrap()
            .id;
        a.editor.scene.select_item(Some(boxed));
        let tallest = |a: &crate::Operandi| {
            a.editor
                .scene
                .items
                .iter()
                .flat_map(|i| i.mesh.vertices.iter().map(|v| v.y))
                .fold(f64::MIN, f64::max)
        };
        a.execute("usd.setVariant set:size variant:short");
        assert_eq!(a.status, "size = short");
        assert!((tallest(&a) - 1.0).abs() < 1e-6);
        a.execute("usd.setVariant set:size variant:huge");
        assert!(a.status.contains("no variant huge"), "{}", a.status);
        a.execute("app.undo");
        assert!((tallest(&a) - 3.0).abs() < 1e-6, "{}", a.status);
    }
}
