//! The timeline's Key Set menu (KYS-02): picks the current key set, makes,
//! fills, renames and deletes sets. The Key button beside it keys every
//! channel of the current one (KYS-10).
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::anim::key_sets::{NO_CURRENT, NO_MEMBER_CHANNELS};
use operandi_core::command_record::quote_text;

const NO_PICK: &str = "Click rows' labels to pick channels first";
/// The Key button.
const KEY: &str = "Key This Set";
const NO_ITEMS: &str = "Select items first";

impl Operandi {
    /// Making the scene's first key set, in the Channel Set menu: the
    /// button row has no room to spare for a menu with nothing in it.
    pub(crate) fn first_key_set(&self, ui: &mut Ui, lines: &mut Vec<String>) {
        if !self.editor.scene.animation.key_sets.is_empty() {
            return;
        }
        ui.separator();
        let picked = unless(!self.editor.anim.selected_channels.is_empty(), NO_PICK);
        for (label, from, why) in [
            ("New Key Set From Selected Channels", "channels", picked),
            ("New Empty Key Set", "empty", None),
        ] {
            let r = ui.gated(why, egui::Button::new(label));
            let tip = "Channels that key together. The Key Set menu then shows on the timeline";
            if r.on_hover_text(tip).clicked() {
                lines.push(format!("operandi.keySet.new from:{from}"));
                ui.close();
            }
        }
    }

    /// The menu once the scene has a key set, and the Key button while one
    /// is current.
    pub(crate) fn key_set_menu(&mut self, ui: &mut Ui) {
        if !crate::anim_switch::enabled() || self.editor.scene.animation.key_sets.is_empty() {
            return;
        }
        let current = self.editor.scene.current_key_set();
        let name = current.map_or("(none)", |s| s.name.as_str());
        // Whether the current set has channels to key.
        let has_channels = current.map(|s| !s.channels.is_empty());
        let r = ui.button(format!("Key Set: {name} ⏷")).on_hover_text(
            "Channels that key together: pick a set, or make one. The button beside this keys them all",
        );
        let mut lines = Vec::new();
        egui::Popup::menu(&r)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                self.key_set_list(ui, &mut lines);
                ui.separator();
                self.key_set_edits(ui, &mut lines);
            });
        if let Some(ok) = has_channels {
            let key = ui.gated(unless(ok, NO_MEMBER_CHANNELS), egui::Button::new(KEY));
            let tip = "Key every channel in the current key set, whatever is selected";
            if key.on_hover_text(tip).clicked() {
                lines.push("operandi.keySet.key".into());
            }
        }
        for l in lines {
            self.execute(&l);
        }
    }

    /// The sets with "none", the current one marked (KYS-04).
    fn key_set_list(&self, ui: &mut Ui, lines: &mut Vec<String>) {
        let scene = &self.editor.scene;
        let current = scene.current_key_set().map(|s| s.id);
        if ui.radio(current.is_none(), "(none)").clicked() {
            lines.push("operandi.keySet.current set:none".into());
        }
        for set in &scene.animation.key_sets {
            if ui.radio(current == Some(set.id), &set.name).clicked() {
                lines.push(format!("operandi.keySet.current set:{}", set.id));
            }
        }
    }

    /// New with its three contents (KYS-03), then what edits the current set.
    fn key_set_edits(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let draft = Id::new("key-set-name-draft");
        let mut name: String =
            ui.data_mut(|d| d.get_temp(draft).unwrap_or_else(|| "Key Set".into()));
        ui.horizontal(|ui| {
            ui.label("Name");
            let field =
                ui.add(crate::controls::field_edit::singleline(&mut name).desired_width(140.));
            self.text_editors.insert(field.id);
            crate::numeric_tab::register(ui, &field, Some(&name));
        });
        ui.data_mut(|d| d.insert_temp(draft, name.clone()));
        let name = quote_text(&name);
        let picked = unless(!self.editor.anim.selected_channels.is_empty(), NO_PICK);
        let items = unless(!self.editor.scene.selected_items().is_empty(), NO_ITEMS);
        for (label, from, why) in [
            ("New Empty Key Set", "empty", None),
            ("New From Selected Channels", "channels", picked),
            ("New From Selected Items", "items", items),
        ] {
            if ui.gated(why, egui::Button::new(label)).clicked() {
                lines.push(format!("operandi.keySet.new name:{name} from:{from}"));
                ui.close();
            }
        }
        ui.separator();
        let none = unless(self.editor.scene.current_key_set().is_some(), NO_CURRENT);
        for (label, why, line) in [
            ("Add Selected Channels", none.or(picked), "add".to_owned()),
            ("Remove Selected Channels", none.or(picked), "remove".into()),
            ("Rename to Name", none, format!("rename name:{name}")),
            ("Delete Set", none, "delete".into()),
        ] {
            if ui.gated(why, egui::Button::new(label)).clicked() {
                lines.push(format!("operandi.keySet.{line}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{box_app, draw};

    fn drawn(a: &mut Operandi, ctx: &Context) -> String {
        let mut text = String::new();
        for pass in 0..3 {
            for shape in draw(a, ctx, vec2(1900., 900.), vec![]).shapes {
                if let egui::Shape::Text(t) = &shape.shape
                    && pass == 2
                {
                    text += t.galley.text();
                    text.push('\n');
                }
            }
        }
        text
    }

    /// KYS-02: the menu shows the current set once there is one, and its
    /// Key button only while one is current.
    #[test]
    fn the_timeline_shows_the_current_key_set() {
        let ctx = Context::default();
        let mut a = box_app();
        a.timeline.open = true;
        let text = drawn(&mut a, &ctx);
        assert!(!text.contains("Key Set:"), "{text}");
        assert!(!text.contains(KEY));
        a.execute("operandi.keySet.new name:Hands");
        let text = drawn(&mut a, &ctx);
        assert!(text.contains("Key Set: Hands"), "{text}");
        assert!(text.contains(KEY), "{text}");
        a.execute("operandi.keySet.current set:none");
        let text = drawn(&mut a, &ctx);
        assert!(text.contains("Key Set: (none)"), "{text}");
        assert!(!text.contains(KEY));
    }
}
