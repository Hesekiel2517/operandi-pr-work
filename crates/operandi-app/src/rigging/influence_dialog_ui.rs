//! The Fill by Distance dialog (MUSCLES stage 2, MU-62) in the shared
//! form dialog (UIC-80..97): Radius, then OK runs one
//! `operandi.skin.fillByDistance` line, one undo step (UIC-96); Cancel
//! changes nothing. The Rig tab's Fill by Distance button and the Skin
//! list's influence menu open it.
use crate::command_handlers::Commands;
use crate::*;
use operandi_core::command_registry::{self as table, Area};

const TITLE: &str = "Fill by Distance";

fn rows() -> Vec<form::Row> {
    use form::{Row, Unit};
    vec![
        Row::number(
            "radius",
            "Radius",
            Unit::Distance,
            operandi_core::skin_influence::DEFAULT_RADIUS,
        )
        .range(0.0001, 1000.)
        .tip("Points this near the item get weight: full at the item, fading to nothing at the Radius"),
    ]
}

/// The `operandi.skin.fillByDistance` line the dialog's values make;
/// `target` is `item:<mesh> influences:<id>` from the Skin list's menu, or
/// empty for the selection.
pub(crate) fn fill_line(v: &form::Values, target: &str) -> String {
    let line = format!("operandi.skin.fillByDistance radius:{}", v.number("radius"));
    if target.is_empty() {
        line
    } else {
        format!("{line} {target}")
    }
}

pub(crate) fn register(r: &mut Commands) {
    r.add_host_command(
        table::script(
            "operandi.skin.fillByDistanceDialog",
            Area::Items,
            "Opens the Fill by Distance dialog (MU-62) for the selected influences and bound mesh.",
        )
        .operandi()
        .ui(),
        |a, c| a.open_fill_by_distance(c.rest.trim()),
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

impl Operandi {
    /// Opens the dialog; `target` as in [`fill_line`].
    pub(crate) fn open_fill_by_distance(&mut self, target: &str) {
        if !crate::anim_switch::enabled() {
            self.status = "Animation is off (OPERANDI_ANIMATION=0 in the environment)".into();
            return;
        }
        if self.has_modal() || self.skeleton.fill.is_some() {
            self.status = "Close the open dialog before Fill by Distance".into();
            return;
        }
        self.skeleton.fill = Some((self.form_dialog(TITLE, rows()), target.to_owned()));
    }

    pub(crate) fn fill_by_distance_dialog(&mut self, ctx: &Context) {
        let Some((mut dialog, target)) = self.skeleton.fill.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog) {
            form::Outcome::Cancel => self.status = "Fill by Distance canceled".into(),
            form::Outcome::Ok => {
                let mark = self.editor.history_mark();
                self.execute(&fill_line(&dialog.values, &target));
                if self.editor.history_mark() != mark {
                    self.remember_form(&dialog);
                } else {
                    // UIC-88: the reason stays in the dialog.
                    dialog.error = Some(self.status.clone());
                    self.skeleton.fill = Some((dialog, target));
                }
            }
            _ => self.skeleton.fill = Some((dialog, target)),
        }
    }
}
