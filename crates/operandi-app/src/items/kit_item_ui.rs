//! The tab of an item a kit adds (`[[item]]`, kit_items.rs in the core):
//! one row per value the kit declares, in its order, in the option-row
//! layout of the other item tabs (UIC-87, UIC-100). A change is
//! `Command::SetKitItemValue`, the same as `item.channel` (UIC-164); a
//! drag is one undo step (SAFE-13). While the kit is off the tab says so
//! and shows nothing to edit (KIT-1).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::kit_manifest::MeshOpField;
use operandi_core::kits::kit_items;
use serde_json::{Value, json};

/// The tab's name.
pub(crate) const KIT_ITEM_TAB: &str = "Kit Item";

type Convert = fn(f64) -> f64;

impl Operandi {
    pub(crate) fn kit_item_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(data) = item.kit.as_deref() else {
            return;
        };
        let Some(kind) = kit_items::kind(&data.kind) else {
            crate::form::rows::note(ui, &data.needs_text());
            return;
        };
        let items: Vec<(u64, String)> = std::iter::once((0, "(none)".to_owned()))
            .chain(
                self.editor
                    .scene
                    .items
                    .iter()
                    .filter(|i| i.id != item.id)
                    .map(|i| (i.id, i.name.clone())),
            )
            .collect();
        let mut change = None;
        let mut dragged = false;
        crate::form::rows::section(ui, &kind.label, false, |ui| {
            // UIC-307: lit with a tool on; the value's command settles the
            // tool's work and starts it again.
            let locked = crate::unavailable::unless(!item.is_locked(), crate::unavailable::LOCKED);
            ui.gated_ui(locked, |ui| {
                for f in &kind.fields {
                    let value = data.values.get(&f.key).cloned();
                    let (r, next) = field_row(ui, f, value, &items);
                    dragged |= r.dragged();
                    if let Some(v) = next {
                        change = Some((f.key.clone(), v));
                    }
                }
            });
        });
        let Some((key, value)) = change else {
            return;
        };
        // One undo step per drag (SAFE-13), as the Mesh Stack's fields.
        let dragging = dragged || ui.input(|i| i.pointer.any_down());
        let memo = ui.make_persistent_id(("kit-item-gesture", item.id));
        let gesture = match ui.data(|d| d.get_temp::<u64>(memo)) {
            Some(g) if dragging => g,
            _ => crate::colour_field::next_gesture(),
        };
        ui.data_mut(|d| {
            if dragging {
                d.insert_temp(memo, gesture);
            } else {
                d.remove::<u64>(memo);
            }
        });
        let previous = self.editor.history.undo_fold.replace(gesture);
        self.run(Command::SetKitItemValue {
            item: item.id,
            key,
            value,
        });
        self.editor.history.undo_fold = previous;
    }
}

/// One value's row; the new value when the user changed it.
pub(crate) fn field_row(
    ui: &mut Ui,
    f: &MeshOpField,
    value: Option<Value>,
    items: &[(u64, String)],
) -> (egui::Response, Option<Value>) {
    use crate::form::{Unit, rows};
    let default = operandi_core::kits::kit_fields::default_value(f).unwrap_or(Value::Null);
    let value = value.unwrap_or_else(|| default.clone());
    let tip = f.hint.clone().unwrap_or_default();
    let label = f.label.as_str();
    let mut out = None;
    let r = match f.kind.as_str() {
        "check" => {
            let mut on = value.as_bool().unwrap_or(false);
            let r = rows::check_d(ui, label, &mut on, default.as_bool().unwrap_or(false), &tip);
            if r.changed() {
                out = Some(json!(on));
            }
            r
        }
        "text" => {
            let mut text = value.as_str().unwrap_or_default().to_owned();
            let r = rows::text_d(ui, label, &mut text, default.as_str().unwrap_or(""), &tip);
            if r.changed() {
                out = Some(json!(text));
            }
            r
        }
        "choice" => {
            let mut at = value.as_u64().unwrap_or(0) as usize;
            let options: Vec<(usize, &str)> = f
                .choices
                .iter()
                .enumerate()
                .map(|(i, c)| (i, c.as_str()))
                .collect();
            let d = default.as_u64().unwrap_or(0) as usize;
            let r = rows::choice_d(ui, label, &mut at, &d, &options, &tip);
            if r.changed() {
                out = Some(json!(at));
            }
            r
        }
        "item" => {
            let mut id = value.as_u64().unwrap_or(0);
            let options: Vec<(u64, &str)> = items.iter().map(|(i, n)| (*i, n.as_str())).collect();
            let r = rows::choice_d(ui, label, &mut id, &0, &options, &tip);
            if r.changed() {
                out = Some(json!(id));
            }
            r
        }
        "count" => {
            let mut n = value.as_u64().unwrap_or(0) as u32;
            let range = f.min.unwrap_or(0)..=f.max.unwrap_or(1000);
            let d = default.as_u64().unwrap_or(0) as u32;
            let r = rows::number_d(ui, label, &mut n, d, Unit::Scalar, range, &tip);
            if r.changed() {
                out = Some(json!(n));
            }
            r
        }
        "color" => {
            let read = |v: &Value| -> [f64; 3] {
                let a = v.as_array();
                std::array::from_fn(|i| {
                    a.and_then(|a| a.get(i))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.8)
                })
            };
            let mut rgb = read(&value);
            let row = crate::option_row::field_row(ui, label, |ui| {
                crate::colour_field::show(ui, &mut rgb, crate::colour_field::Options::ui())
            });
            let field = row.inner;
            if field.reset {
                out = Some(json!(read(&default)));
            } else if field.changed {
                out = Some(json!(rgb));
            }
            field.response.on_hover_text(tip.clone())
        }
        "items" => rows::value(ui, label, &items_text(&value, items))
            .on_hover_text(format!("Set with item.channel {} <ids> (1,2,3)", f.key)),
        _ => {
            let (unit, shown, back): (Unit, Convert, Convert) = match f.kind.as_str() {
                "angle" => (Unit::Angle, f64::to_degrees, f64::to_radians),
                "percent" => (Unit::Percent, |v| v * 100., |v| v / 100.),
                "distance" => (Unit::Distance, |v| v, |v| v),
                _ => (Unit::Scalar, |v| v, |v| v),
            };
            let mut x = shown(value.as_f64().unwrap_or(0.));
            let d = shown(default.as_f64().unwrap_or(0.));
            let r = rows::number_d(ui, label, &mut x, d, unit, -1e9..=1e9, &tip);
            if r.changed() {
                out = Some(json!(back(x)));
            }
            r
        }
    };
    (r, out)
}

/// A list of item ids as their names (`Lamp, Floor`).
fn items_text(value: &Value, items: &[(u64, String)]) -> String {
    let names: Vec<&str> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .filter_map(|id| {
            items
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, n)| n.as_str())
        })
        .collect();
    if names.is_empty() {
        "(none)".into()
    } else {
        names.join(", ")
    }
}
