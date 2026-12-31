//! The Cage Deformer and Mesh Wrap steps' Binding rows in Properties (deformer sources
//! step 6): whether it is bound and to how many cage points, and Bind,
//! which takes the cage as it is now as its rest shape. Bind writes the
//! Rest value with the ordinary set-values command, so it is one undo step
//! (UIC-224) and the same as `operandi.cage.bind`, as Wrap's Rebind does.
use eframe::egui;

/// The step's way to fit a cage: item and step to its Rest value.
pub(crate) type Bind =
    fn(&operandi_core::Scene, u64, u64) -> operandi_core::Result<serde_json::Value>;

/// How a step that binds to a cage does it.
pub(crate) fn binder(def_id: &str) -> Option<Bind> {
    match def_id {
        operandi_core::meshop_cage::CAGE_ID => Some(operandi_core::meshop_cage::bind),
        operandi_core::meshop_mesh_wrap::MESH_WRAP_ID => {
            Some(operandi_core::meshop_mesh_wrap::bind)
        }
        _ => None,
    }
}

/// Draws the rows; returns why a Bind failed.
pub(crate) fn section(
    ui: &mut egui::Ui,
    scene: &operandi_core::Scene,
    values: &serde_json::Value,
    item: u64,
    op: u64,
    bind: Bind,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    use crate::form::rows;
    use crate::unavailable::Gate as _;
    let bound = values["rest"].as_array().map_or(0, Vec::len);
    let has_cage = values["cage"].as_u64().is_some_and(|c| c != 0);
    let mut failed = None;
    rows::section(ui, "Binding", false, |ui| {
        let shown = if bound == 0 {
            "Not bound".to_owned()
        } else {
            format!("{bound} cage points")
        };
        rows::value(ui, "Bound", &shown);
        // UIC-117: greyed with its reason, never hidden.
        ui.gated_ui(
            crate::unavailable::unless(has_cage, "Pick a Cage first"),
            |ui| {
                let label = if bound == 0 { "Bind" } else { "Rebind" };
                if rows::button(ui, label)
                    .on_hover_text(
                        "Take the Cage as it is now as its rest shape; the mesh then follows \
                         the Cage's moves from here",
                    )
                    .clicked()
                {
                    match bind(scene, item, op) {
                        Ok(v) => {
                            changes.insert("rest".into(), v);
                        }
                        Err(e) => failed = Some(e.to_string()),
                    }
                }
            },
        );
        rows::note(
            ui,
            "The mesh moves with the Cage's points, smoothly in between. Bind with the \
             Cage around the mesh, in its rest pose; Rebind after changing the Cage's \
             points or the mesh below.",
        );
    });
    failed
}
