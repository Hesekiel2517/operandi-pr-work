//! The Input Map's Modifier Keys section (input-map spec G13, IM-06):
//! make any key a modifier (Designate Modifier), or take one back.
//!
//! A modifier key works like Shift: while it's held, other keys run the
//! chords that name it (`input_devices/custom_modifiers.rs`). Removing one
//! that keys still use warns "N assignments use this modifier" and waits
//! for Remove Anyway (IM-06); those keys stay in the map but can't fire
//! until it's a modifier again. Saved by Save Input Map, with the keys.
use crate::input_devices::custom_modifiers;
use crate::input_devices::keymap::Binding;
use crate::settings::input_map_editor::{Recording, shortcut_button};
use crate::{Operandi, theme};
use eframe::egui::{self, Key, RichText};
use std::collections::BTreeMap;

/// The key `chord` names when it's a single key with no modifiers, as
/// the input map spells it.
pub fn single_key(chord: &str) -> Result<String, String> {
    if chord.contains('+') {
        return Err("A modifier key is one key: press it without Shift, Alt, Ctrl or Cmd".into());
    }
    let key = Key::from_name(chord).ok_or_else(|| format!("{chord} can't be a modifier key"))?;
    if let Some(why) = custom_modifiers::refusal(key) {
        return Err(why.into());
    }
    Ok(key.name().to_owned())
}

/// How many of the keys (`actions`' chords and `extras`) use the custom
/// modifier `name`.
pub fn use_count(actions: &BTreeMap<String, String>, extras: &[Binding], name: &str) -> usize {
    let chords = actions
        .values()
        .map(String::as_str)
        .chain(extras.iter().map(|b| b.chord.as_str()));
    custom_modifiers::uses(chords, name)
}

/// How many keys are `name` itself, with or without modifiers: they stop
/// working while it's a modifier.
pub fn own_key_count(actions: &BTreeMap<String, String>, extras: &[Binding], name: &str) -> usize {
    actions
        .values()
        .map(String::as_str)
        .chain(extras.iter().map(|b| b.chord.as_str()))
        .filter(|chord| {
            chord
                .rsplit('+')
                .next()
                .is_some_and(|last| !last.is_empty() && last.eq_ignore_ascii_case(name))
        })
        .count()
}

impl Operandi {
    /// Make the key `chord` (just recorded) a modifier in the draft.
    pub(crate) fn designate_modifier(&mut self, chord: &str) {
        let name = match single_key(chord) {
            Ok(name) => name,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let ui = &mut self.input_map_ui;
        if ui.modifiers_draft.contains(&name) {
            self.status = format!("{name} already is a modifier key");
            return;
        }
        ui.modifiers_draft.push(name.clone());
        let own = own_key_count(&ui.bindings_draft, &ui.extra_keys_draft, &name);
        self.status = if own == 0 {
            format!("{name} is a modifier key (not saved yet)")
        } else {
            format!(
                "{name} is a modifier key (not saved yet); its {own} key(s) of its own stop working"
            )
        };
    }

    /// Take `name` off the modifier keys, or ask first when keys use it.
    fn remove_modifier(&mut self, name: &str, confirmed: bool) {
        let ui = &mut self.input_map_ui;
        let uses = use_count(&ui.bindings_draft, &ui.extra_keys_draft, name);
        if uses > 0 && !confirmed {
            ui.removing = Some(name.to_owned());
            return;
        }
        ui.modifiers_draft.retain(|m| m != name);
        ui.removing = None;
        self.status = format!("{name} is an ordinary key again (not saved yet)");
    }

    /// The Modifier Keys section of the Input Map.
    pub(crate) fn input_map_modifier_keys(&mut self, ui: &mut egui::Ui) {
        let mut remove = None;
        egui::CollapsingHeader::new("Modifier Keys")
            .id_salt("input-map-modifier-keys")
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "Make any key a modifier, like Shift: hold it and press another key \
                         to record a chord such as D+W. On its own it runs nothing.",
                    )
                    .small()
                    .color(theme::weak_text()),
                );
                ui.horizontal_wrapped(|ui| {
                    for name in self.input_map_ui.modifiers_draft.clone() {
                        if ui
                            .button(format!("{name}  ✕"))
                            .on_hover_text(format!("Make {name} an ordinary key again"))
                            .clicked()
                        {
                            remove = Some((name, false));
                        }
                    }
                    let waiting = self.input_map_ui.recording == Some(Recording::Modifier);
                    let text = if waiting {
                        "Press a key…"
                    } else {
                        "Designate Modifier"
                    };
                    if ui
                        .add(shortcut_button(RichText::new(text), waiting, 0.))
                        .on_hover_text("Press the key to make a modifier (Esc cancels)")
                        .clicked()
                    {
                        self.input_map_ui.recording = (!waiting).then_some(Recording::Modifier);
                    }
                });
                if let Some(name) = self.input_map_ui.removing.clone() {
                    let ui_state = &self.input_map_ui;
                    let uses =
                        use_count(&ui_state.bindings_draft, &ui_state.extra_keys_draft, &name);
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            theme::orange(),
                            format!(
                                "{uses} assignment(s) use {name}. They stay but won't work \
                                 until {name} is a modifier again."
                            ),
                        );
                        if ui.button("Remove Anyway").clicked() {
                            remove = Some((name.clone(), true));
                        }
                        if ui.button("Keep").clicked() {
                            self.input_map_ui.removing = None;
                        }
                    });
                }
            });
        if let Some((name, confirmed)) = remove {
            self.remove_modifier(&name, confirmed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modifier_is_one_plain_key() {
        assert_eq!(single_key("D").unwrap(), "D");
        assert_eq!(single_key("Space").unwrap(), "Space");
        assert!(single_key("Shift+D").is_err());
        assert!(single_key("Escape").is_err());
    }

    #[test]
    fn counts_the_keys_that_use_a_modifier_and_its_own_keys() {
        let actions = BTreeMap::from([
            ("Move".to_owned(), "D+W".to_owned()),
            ("Rotate".to_owned(), "D+Shift+E".to_owned()),
            ("Scale".to_owned(), "R".to_owned()),
            ("Drop".to_owned(), "Shift+D".to_owned()),
        ]);
        let extras = [Binding::row("Frame Selection", "Space+D+F")];
        assert_eq!(use_count(&actions, &extras, "D"), 3);
        assert_eq!(use_count(&actions, &extras, "Space"), 1);
        assert_eq!(own_key_count(&actions, &extras, "D"), 1);
        assert_eq!(own_key_count(&actions, &extras, "R"), 1);
    }
}
