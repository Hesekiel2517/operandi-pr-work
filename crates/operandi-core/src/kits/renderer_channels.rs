//! A kit renderer's own settings as channels of the Render item, named
//! `<renderer id>/<key>`: what render/render_channels.rs and
//! anim/layer_channels.rs ask the scene for.
use crate::Result;
use crate::kit_render::{self, RendererSetting, SettingKind, SettingValue};
use crate::render_channels;
use crate::{Command, Scene};

/// The channel of `renderer`'s setting.
pub fn channel(renderer: &str, setting: &RendererSetting) -> String {
    format!("{renderer}/{}", setting.key)
}

/// Whether a setting's channel can hold keys: not free text, not a choice
/// whose list the kit changes (a key holds the place in the list), and with
/// a key that commands can name in a list of channels.
pub fn keyable(setting: &RendererSetting) -> bool {
    (setting.kind != SettingKind::String || !setting.choices.is_empty())
        && !setting.choices_change
        && !setting
            .key
            .contains(|c: char| c.is_whitespace() || c == ',' || c == '"')
}

/// The setting channel `name` is, with its renderer's id.
fn find(name: &str) -> Option<(String, RendererSetting)> {
    let (id, key) = name.split_once('/')?;
    let renderer = kit_render::renderer(id)?;
    let setting = renderer.setting(key)?.clone();
    Some((renderer.id, setting))
}

/// A value as its channel holds it: a choice by its place in the list, as
/// every choice channel.
fn number(setting: &RendererSetting, value: &SettingValue) -> Option<f64> {
    if setting.choices.is_empty() {
        return value.number();
    }
    let at = setting.choices.iter().position(|c| c.value == *value)?;
    Some(at as f64)
}

/// The value a channel's number stands for.
fn from_number(setting: &RendererSetting, value: f64) -> SettingValue {
    if let Some(last) = setting.choices.len().checked_sub(1) {
        let at = value.round().clamp(0., last as f64) as usize;
        return setting.choices[at].value.clone();
    }
    if setting.kind == SettingKind::Bool {
        // On from halfway, as every on/off channel poses.
        return SettingValue::Bool(value >= 0.5);
    }
    // A curve may run past the range between keys.
    let low = setting.min.map_or(value, |min| value.max(min));
    SettingValue::Float(setting.max.map_or(low, |max| low.min(max)))
}

impl Scene {
    /// Whether `name` is a setting of an installed kit renderer.
    pub(crate) fn has_renderer_setting(&self, name: &str) -> bool {
        find(name).is_some()
    }

    pub(crate) fn renderer_setting_keyable(&self, name: &str) -> bool {
        find(name).is_some_and(|(_, setting)| keyable(&setting))
    }

    /// Whole numbers, switches and choices step (TK-14).
    pub(crate) fn renderer_setting_steps(&self, name: &str) -> bool {
        find(name).is_some_and(|(_, s)| s.kind != SettingKind::Float)
    }

    /// The scene renderer's settings as channel names.
    pub(crate) fn renderer_setting_names(&self) -> Vec<String> {
        kit_render::renderer(&self.render.renderer).map_or_else(Vec::new, |r| {
            r.settings.iter().map(|s| channel(&r.id, s)).collect()
        })
    }

    pub(crate) fn renderer_setting_number(&self, name: &str) -> Option<f64> {
        let (id, setting) = find(name)?;
        number(
            &setting,
            &kit_render::setting_value(&self.render, &id, &setting),
        )
    }

    /// What Reset puts back.
    pub(crate) fn renderer_setting_default(&self, name: &str) -> Option<f64> {
        let (_, setting) = find(name)?;
        number(&setting, &setting.default)
    }

    pub(crate) fn set_renderer_setting_number(&mut self, name: &str, value: f64) -> Result<()> {
        let (id, setting) = find(name).ok_or("No such renderer setting")?;
        let value = from_number(&setting, value);
        kit_render::set_setting_value(&mut self.render, &id, &setting, &value)
    }

    pub(crate) fn renderer_setting_text(&self, name: &str) -> Option<String> {
        let (id, setting) = find(name)?;
        Some(kit_render::setting_value(&self.render, &id, &setting).to_string())
    }

    /// The one-step edit that sets a setting from typed text.
    pub(crate) fn renderer_setting_command(
        &self,
        name: &str,
        value: &str,
    ) -> Option<Result<Command>> {
        let (id, setting) = find(name)?;
        let Some(typed) = setting.parse(value) else {
            return Some(Err(format!("{name} takes {}", setting.takes())));
        };
        Some(render_channels::edit(self, |r| {
            kit_render::set_setting_value(r, &id, &setting, &typed)
        }))
    }
}
