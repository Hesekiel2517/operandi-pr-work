//! A kit's Properties row that makes its own channel (`create = true`,
//! core `kit_channel_rows.rs`; docs/KITS.md "Properties sections"). It is
//! never grey for want of a channel: it shows the kit's default, and the
//! first change adds the user channel and sets it as one undo step.
use super::kit_property_ui::{KitSection, in_range, read_value};
use crate::items::kit_item_ui::field_row;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::channels::{self, Target};
use operandi_core::kits::kit_channel_rows::{COLOR, set_lines, user_channel, user_value};
use operandi_core::kits::kit_properties::FieldDecl;
use serde_json::Value;

impl Operandi {
    /// What item `id`'s row shows, or why it can't: nothing yet when the
    /// item has no such channel.
    fn created_value(&self, field: &FieldDecl, id: u64) -> Result<Option<Value>> {
        let (Some(name), Some(row)) = (&field.channel, field.row()) else {
            return Ok(None);
        };
        let scene = &self.editor.scene;
        let user = user_channel(scene, id, name);
        let wrong = || format!("{name} holds something that isn't a {}", row.kind);
        if row.kind == COLOR {
            let held = user.map(|u| user_value(scene, u));
            return match held {
                None => Ok(None),
                Some(Some(Value::Array(rgb))) if rgb.len() == 3 => Ok(Some(rgb.into())),
                Some(_) => Err(wrong()),
            };
        }
        match channels::get(scene, Target::Item(id), name) {
            Ok(text) => read_value(&row, &text).map(Some).map_err(|_| wrong()),
            Err(_) if user.is_none() => Ok(None),
            Err(_) => Err(wrong()),
        }
    }

    pub(super) fn kit_section_created(
        &mut self,
        ui: &mut Ui,
        section: &KitSection,
        field: &FieldDecl,
        id: u64,
        locked: bool,
    ) {
        let (Some(name), Some(row)) = (&field.channel, field.row()) else {
            return;
        };
        let value = self.created_value(field, id);
        let why = match &value {
            Ok(_) => crate::unavailable::unless(!locked, crate::unavailable::LOCKED),
            Err(why) => Some(why.as_str()),
        };
        let held = value.as_ref().ok().cloned().flatten();
        let look = row.field();
        let shown = held.clone();
        let (response, next) = ui
            .gated_ui(why, |ui| field_row(ui, &look, shown, &[]))
            .inner;
        self.form_rects.insert(section.key(name), response.rect);
        let Some(next) = next.map(|v| in_range(&row, v)) else {
            return;
        };
        if Some(&next) == held.as_ref() {
            return;
        }
        let exists = held.is_some();
        // A channel Operandi has itself, not one the row made.
        if exists && user_channel(&self.editor.scene, id, name).is_none() {
            self.set_kit_section_channel(ui, id, name, &row, &next, response.dragged());
            return;
        }
        let mut lines = Vec::new();
        if !exists {
            match field.create_lines(id) {
                Ok(create) => lines = create,
                Err(why) => return form::rows::note(ui, &why),
            }
        }
        lines.extend(set_lines(id, name, &next));
        self.run_kit_channel_lines(ui, id, name, &lines, response.dragged());
    }
}
