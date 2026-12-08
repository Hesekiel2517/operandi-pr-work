//! UIC-225–227: one undoable Properties preset load with resolved channel
//! targets and values. Replay depends only on the scene and the command.
use crate::animation::ChannelKey;
use crate::{Command, Editor, Result};
use serde::Deserialize;
use serde_json::{Map, Value, json};

pub const NAME: &str = "operandi.channel.applyPreset";

#[derive(Clone)]
pub struct ApplyChannelPreset {
    pub name: String,
    pub values: Vec<(ChannelKey, f64)>,
}

impl ApplyChannelPreset {
    pub fn line(&self) -> String {
        let channels: Vec<_> = self.values.iter().map(|(key, v)| (key.text(), v)).collect();
        // The line tokenizer counts braces even within JSON string values.
        let escape_braces = |value: String| value.replace('{', "\\u007b").replace('}', "\\u007d");
        let name = escape_braces(json!(self.name).to_string());
        let channels = escape_braces(json!(channels).to_string());
        format!("{NAME} preset:{{{{\"name\":{name},\"channels\":{channels}}}}}")
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetArgument {
    name: String,
    channels: Vec<(String, f64)>,
}

pub fn parse(_: &mut Editor, _: &str, args: &Map<String, Value>) -> Result<Option<Command>> {
    let data = args
        .get("preset")
        .ok_or("Give preset: with name and channels")?;
    let preset: PresetArgument = match data {
        Value::String(text) => serde_json::from_str(text),
        value => serde_json::from_value(value.clone()),
    }
    .map_err(|e| format!("Invalid channel preset: {e}"))?;
    let values = preset
        .channels
        .into_iter()
        .map(|(key, value)| Ok((ChannelKey::parse(&key)?, value)))
        .collect::<Result<Vec<_>>>()?;
    if values.is_empty() {
        return Err(format!("Nothing here takes the preset \"{}\"", preset.name));
    }
    Ok(Some(Command::ApplyChannelPreset(ApplyChannelPreset {
        name: preset.name,
        values,
    })))
}

impl Editor {
    pub(crate) fn apply_channel_preset(&mut self, preset: ApplyChannelPreset) -> Result<()> {
        self.write_channels(&format!("Load Preset {}", preset.name), preset.values)?;
        self.command_note = Some(format!("Loaded preset \"{}\"", preset.name));
        Ok(())
    }
}
