//! Item Properties > Item Transform: the Reset and Freeze action menus
//! (spec freeze-transforms-2026-11-14 section 1). Each is a pop-up button
//! (UIC-116, #141): no left label, its name across the field column and ▾
//! at its right end; the name never changes. Picking an entry runs `transform.reset` or
//! `transform.freeze` on the item selection at once and closes the menu,
//! through the same command the Item > Transform menu and scripts use
//! (buttons, menus and commands share one operation). Shear is listed now
//! that items hold one (item_shear.rs; hidden until then, section 10 Q6).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::camera_props::TransformReset;

/// The new Freeze's tooltip (section 10 Q1): unlike Geometry > Subdivision
/// > Freeze, it bakes the item's transform.
pub(crate) const FREEZE_TIP: &str = "Bake the transform into the geometry";
/// The closed texts of the two action menus: the action's name, never a
/// value (section 1: the label never changes; UIC-116: a pop-up button).
pub(crate) const MENU_TEXTS: [&str; 2] = ["Reset", "Freeze"];
pub(crate) const RESET_TIP: &str =
    "Put the transform back to identity; the item moves, its geometry doesn't";

/// The typed line an entry runs.
pub(crate) fn line(action: &str, part: TransformReset) -> String {
    format!("transform.{action} {}", part.script_word())
}

impl Operandi {
    /// The Reset dropdown (every item type) and, on a mesh item, the
    /// Freeze dropdown, at the foot of the Item Transform section.
    pub(crate) fn transform_action_rows(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let targets = self.transform_targets();
        let all_locked = !targets.is_empty() && targets.iter().all(|i| i.is_locked());
        // Greyed with a reason (unavailable.rs): a live tool, or every
        // selected item locked; a mixed selection skips the locked ones.
        let gate = crate::unavailable::first([
            None,
            crate::unavailable::unless(!all_locked, crate::unavailable::LOCKED),
        ]);
        let mut picked: Option<(&str, TransformReset)> = None;
        ui.gated_ui(gate, |ui| {
            if let Some(part) = action_menu(
                ui,
                &format!("item-reset-{}", item.id),
                MENU_TEXTS[0],
                RESET_TIP,
            ) {
                picked = Some(("reset", part));
            }
            // Freeze only on items that own geometry (section 1).
            if item.is_mesh()
                && let Some(part) = action_menu(
                    ui,
                    &format!("item-freeze-{}", item.id),
                    MENU_TEXTS[1],
                    FREEZE_TIP,
                )
            {
                picked = Some(("freeze", part));
            }
        });
        if let Some((action, part)) = picked {
            self.run_command_line(&line(action, part));
        }
    }
}

/// One action pop-up button (UIC-116): no left label, `title` as its
/// closed text across the field column, the parts in its list; the picked
/// part, if any. (It used to repeat the title in the label column with the
/// parts as closed text, #141.)
fn action_menu(ui: &mut Ui, id: &str, title: &str, tip: &str) -> Option<TransformReset> {
    let r = crate::form::rows::popup_button(ui, id, title, |ui| {
        let mut picked = None;
        for part in TransformReset::ALL {
            if ui.selectable_label(false, part.label()).clicked() {
                picked = Some(part);
            }
        }
        picked
    });
    r.response.on_hover_text(tip);
    r.inner
}
