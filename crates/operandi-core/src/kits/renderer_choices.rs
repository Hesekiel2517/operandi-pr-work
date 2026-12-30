//! Choices a kit gives a renderer setting while it runs
//! (`operandi.render.rendererChoices`; docs/guide/src/kits/renderers.md,
//! "Choices that change"): the views of the colour config someone picked,
//! or what the renderer itself offers. The setting says so with
//! `choices_change`, so a scene opened before the kit has named them keeps
//! its value.
use super::kit_render::{self, KitRenderer, RendererSetting, SettingChoice};
use crate::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// What a kit gave one setting.
struct Given {
    /// The setting as the kit declares it.
    declared: RendererSetting,
    choices: Vec<SettingChoice>,
}

/// By renderer id and setting key. Only taken while the renderer table is.
static GIVEN: Mutex<BTreeMap<(String, String), Given>> = Mutex::new(BTreeMap::new());

/// Gives setting `key` of kit renderer `id` the choices in `value`, in
/// place of the ones it has.
pub fn set(id: &str, key: &str, value: &Value) -> Result<()> {
    let listed = read(value).ok_or_else(|| {
        format!("the choices of {key} are a list of values, or of {{value, label}} pairs")
    })?;
    kit_render::change(id, |renderer| {
        let who = renderer.label.clone();
        let setting = renderer.settings.iter_mut().find(|s| s.key == key);
        let setting = setting.ok_or_else(|| format!("{who} has no setting {key}"))?;
        if !setting.choices_change {
            return Err(format!(
                "{key} doesn't say choices_change = true, so its choices are fixed"
            ));
        }
        let choices = setting.usable_choices(listed);
        if !choices.iter().any(|c| c.value == setting.default) {
            return Err(format!(
                "the choices of {key} need its default, \"{}\"",
                setting.default
            ));
        }
        let mut given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
        given
            .entry((id.to_owned(), key.to_owned()))
            .or_insert_with(|| Given {
                declared: setting.clone(),
                choices: Vec::new(),
            })
            .choices
            .clone_from(&choices);
        setting.choices = choices;
        Ok(())
    })
    .unwrap_or_else(|| Err(format!("{id} isn't installed or its kit is off")))
}

/// Puts the given choices into `renderers`, a new table, and forgets those
/// of settings that are gone or declared another way now.
pub(super) fn keep(renderers: &mut [KitRenderer]) {
    let mut given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
    given.retain(|(id, key), given| {
        let renderer = renderers.iter_mut().find(|r| r.id == *id);
        let setting = renderer.and_then(|r| r.settings.iter_mut().find(|s| s.key == *key));
        let Some(setting) = setting.filter(|s| **s == given.declared) else {
            return false;
        };
        setting.choices.clone_from(&given.choices);
        true
    });
}

/// A list, or JSON text of one.
fn read(value: &Value) -> Option<Vec<SettingChoice>> {
    match value {
        Value::String(text) => serde_json::from_str(text).ok(),
        list => serde_json::from_value(list.clone()).ok(),
    }
}
