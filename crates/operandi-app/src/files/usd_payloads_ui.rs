//! USD payloads (USD roadmap step 6, #230; operandi_usd::read_rs_variants,
//! core usd_variant_switch.rs): an item whose prim has payloads can leave
//! them out (Unload) and show a dashed box where they were, or bring them
//! back (Load). Each is one undo step. `usd.payload` does the same for the
//! selection or every payload in the scene.
use crate::*;
use glam::DVec3;
use operandi_core::Scene;
use operandi_core::command_args;
use operandi_core::preset::usd_variant_switch::{LOAD_PAYLOAD, UNLOAD_PAYLOAD, VariantSwitch};
use operandi_usd::read_rs_variants;
use std::collections::BTreeMap;
use std::path::Path;

/// The commands `usd_payloads_canonical` reads.
pub(crate) const COMMANDS: [&str; 1] = ["usd.payload"];

/// The prims of `file` whose payloads the scene leaves out.
pub(crate) fn unloaded_prims(scene: &Scene, file: &str) -> Vec<String> {
    scene
        .items
        .iter()
        .filter_map(|i| i.usd_origin.as_deref())
        .filter(|o| o.file == file && o.unloaded.is_some())
        .map(|o| o.prim.clone())
        .collect()
}

/// The box the items at and below `prim` fill, in the space of the item
/// standing for `prim` (`id`).
fn bounds_below(scene: &Scene, file: &str, prim: &str, id: u64) -> Option<[DVec3; 2]> {
    let to_local = scene.world_matrix(id).ok()?.inverse();
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for item in &scene.items {
        let Some(o) = item.usd_origin.as_deref() else {
            continue;
        };
        if o.file != file || !o.at_or_below(prim) || item.mesh.vertices.is_empty() {
            continue;
        }
        let Ok(world) = scene.world_matrix(item.id) else {
            continue;
        };
        let m = to_local * world;
        for v in &item.mesh.vertices {
            let p = m.transform_point3(*v);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    (lo.is_finite() && hi.is_finite()).then_some([lo, hi])
}

impl Operandi {
    /// `usd.payload load:<bool> all:<bool>`.
    pub(crate) fn usd_payloads_canonical(&mut self, text: &str) -> bool {
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        if !args
            .first()
            .is_some_and(|first| COMMANDS[0].eq_ignore_ascii_case(first))
        {
            return false;
        }
        let result = command_args::bind(COMMANDS[0], &args[1..], &["load", "all"]).and_then(|b| {
            let load = match b[0] {
                Some(v) => command_args::boolean("load", v)?,
                None => true,
            };
            let all = match b[1] {
                Some(v) => command_args::boolean("all", v)?,
                None => false,
            };
            self.set_payloads_loaded(load, all)
        });
        if let Err(e) = result {
            self.status = e;
        }
        true
    }

    /// Loads (`load`) or unloads the payloads of the selected items, or of
    /// every item in the scene (`all`). One undo step per file.
    pub(crate) fn set_payloads_loaded(
        &mut self,
        load: bool,
        all: bool,
    ) -> std::result::Result<(), String> {
        let scene = &self.editor.scene;
        let selected = scene.selected_items();
        // File, then (prim, item) of each payload to change.
        let mut targets: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
        for item in &scene.items {
            let Some(o) = item.usd_origin.as_deref() else {
                continue;
            };
            // Already as asked: nothing to do.
            if !o.payload || o.unloaded.is_none() == load || !(all || selected.contains(&item.id)) {
                continue;
            }
            targets
                .entry(o.file.clone())
                .or_default()
                .push((o.prim.clone(), item.id));
        }
        // A payload inside another one being unloaded goes with it.
        for list in targets.values_mut() {
            let prims: Vec<String> = list.iter().map(|(p, _)| p.clone()).collect();
            list.retain(|(p, _)| {
                !prims
                    .iter()
                    .any(|q| q != p && p.starts_with(q.as_str()) && p[q.len()..].starts_with('/'))
            });
        }
        if targets.is_empty() {
            return Err(if load {
                "Select an item whose payload is unloaded".into()
            } else {
                "Select an item from USD whose payload is loaded".into()
            });
        }
        let mut changed = 0;
        for (file, list) in targets {
            let scene = &self.editor.scene;
            let selections = scene
                .items
                .iter()
                .filter_map(|i| i.usd_origin.as_deref())
                .find(|o| o.file == file)
                .map(|o| o.selections.clone())
                .unwrap_or_default();
            let prims: Vec<String> = list.iter().map(|(p, _)| p.clone()).collect();
            let mut unload = unloaded_prims(scene, &file);
            let mut bounds = BTreeMap::new();
            if load {
                unload.retain(|p| !prims.contains(p));
            } else {
                for (prim, id) in &list {
                    if let Some(b) = bounds_below(scene, &file, prim, *id) {
                        bounds.insert(prim.clone(), b);
                    }
                }
                unload.extend(prims.iter().cloned());
            }
            let how = read_rs_variants::Composed {
                selections: Some(&selections),
                unload: &unload,
                load_none: false,
            };
            let imported =
                read_rs_variants::import_with(Path::new(&file), &how, &Default::default())?.scene;
            let label = if load { LOAD_PAYLOAD } else { UNLOAD_PAYLOAD };
            if self.run_ok(Command::UsdVariant(Box::new(VariantSwitch {
                file,
                prims: prims.clone(),
                selections,
                imported,
                label: label.into(),
                bounds,
            }))) {
                changed += prims.len();
            }
        }
        if changed > 0 {
            let verb = if load { "Loaded" } else { "Unloaded" };
            self.status = match changed {
                1 => format!("{verb} 1 payload"),
                n => format!("{verb} {n} payloads"),
            };
        }
        Ok(())
    }

    /// Properties rows for item `id` from USD with payloads: whether they
    /// are in, and Load or Unload (UIC-116 button, running `usd.payload`).
    /// An imported item's USD rows in Item Properties: its variant sets
    /// (usd_variants_ui.rs), then its payload.
    pub(crate) fn usd_origin_rows(&mut self, ui: &mut egui::Ui, id: u64) {
        self.usd_variant_rows(ui, id);
        self.usd_payload_rows(ui, id);
    }

    pub(crate) fn usd_payload_rows(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(unloaded) = self
            .editor
            .scene
            .item(id)
            .and_then(|i| i.usd_origin.as_deref())
            .filter(|o| o.payload)
            .map(|o| o.unloaded.is_some())
        else {
            return;
        };
        let (state, button, tip) = if unloaded {
            (
                "Payload unloaded: a box shows where it goes",
                "Load Payload",
                "Bring the payload's contents in (usd.payload load:true)",
            )
        } else {
            (
                "Payload loaded",
                "Unload Payload",
                "Leave the payload's contents out and show a box instead (usd.payload load:false)",
            )
        };
        ui.weak(state);
        if option_row::button(ui, button).on_hover_text(tip).clicked()
            && let Err(e) = self.set_payloads_loaded(unloaded, false)
        {
            self.status = e;
        }
    }
}

#[cfg(test)]
mod tests {
    /// Unload leaves a box and keeps the crate item; Load brings the lid
    /// back; both undo.
    #[test]
    fn unload_and_load_a_payload() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/usd/variants/variants.usda");
        let mut a = crate::tests::box_app();
        a.editor.scene = operandi_usd::import(&file, &Default::default())
            .unwrap()
            .scene;
        a.editor.next_item_id = a.editor.scene.next_id;
        let crate_item = |a: &crate::Operandi| {
            a.editor
                .scene
                .items
                .iter()
                .find(|i| i.name == "Crate")
                .unwrap()
                .clone()
        };
        let triangles = |a: &crate::Operandi| {
            a.editor
                .scene
                .items
                .iter()
                .flat_map(|i| i.mesh.faces.iter())
                .filter(|f| f.vertices.len() == 3)
                .count()
        };
        assert_eq!(triangles(&a), 1);
        let id = crate_item(&a).id;
        a.editor.scene.select_item(Some(id));
        a.execute("usd.payload load:false");
        assert_eq!(a.status, "Unloaded 1 payload");
        assert_eq!(triangles(&a), 0, "the lid is left out");
        let unloaded = crate_item(&a);
        let [lo, hi] = unloaded.usd_origin.as_ref().unwrap().unloaded.unwrap();
        assert!((hi.x - lo.x - 1.0).abs() < 1e-6, "the lid's box: {lo} {hi}");
        assert!(
            (unloaded.transform.translation.x - 2.0).abs() < 1e-9,
            "it stays where it was"
        );

        a.editor.scene.select_item(Some(unloaded.id));
        a.execute("usd.payload load:true");
        assert_eq!(a.status, "Loaded 1 payload");
        assert_eq!(triangles(&a), 1);
        assert!(
            crate_item(&a)
                .usd_origin
                .as_ref()
                .unwrap()
                .unloaded
                .is_none()
        );

        a.execute("app.undo");
        assert_eq!(triangles(&a), 0);
        a.execute("usd.payload load:true all:true");
        assert_eq!(triangles(&a), 1, "{}", a.status);
    }

    /// Import with Load Payloads off: the payload prim comes in as a box.
    #[test]
    fn importing_without_payloads_leaves_boxes() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/usd/variants/variants.usda");
        let options = operandi_core::interchange::UsdImportOptions {
            load_payloads: false,
            ..Default::default()
        };
        let scene = operandi_usd::import(&file, &options).unwrap().scene;
        let item = scene.items.iter().find(|i| i.name == "Crate").unwrap();
        let origin = item.usd_origin.as_ref().unwrap();
        assert!(origin.payload && origin.unloaded.is_some());
        assert!(
            scene
                .items
                .iter()
                .all(|i| i.mesh.faces.iter().all(|f| f.vertices.len() != 3)),
            "no lid"
        );
    }
}
