//! Panel presets (UIC-103 for every panel, after the 3D view's): saved
//! channel values of one tab ("One Tab ▾") or of several tabs ("All Tabs
//! ▾") of a panel, kept per kind of thing the panel shows (a Spot Light, a
//! Material, a Mesh…) and loaded back onto whatever of that kind is
//! selected, as one undo step.
//!
//! A preset holds plain values by channel name (the names `item.channel`
//! and the channel panel use), so it is not tied to the item it was saved
//! from: any item or shader layer with channels of those names takes it.
//! Channels the target lacks are skipped. The store lives in the user's
//! data folder (the app saves it) and survives restarts.
//!
//! Provisional: presets hold the numeric channels the rows key (floats,
//! whole numbers, switches, choices and colour components); text and
//! item-link settings are not held yet.
use crate::Result;
use crate::animation::ChannelKey;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// One channel's value in a preset, and the tab it was saved from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Value {
    pub tab: String,
    pub channel: String,
    pub value: f64,
}

/// A saved preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// Saved from One Tab ▾ (one tab) rather than All Tabs ▾.
    #[serde(default)]
    pub one_tab: bool,
    /// The tabs it holds, in panel order.
    pub tabs: Vec<String>,
    pub values: Vec<Value>,
}

impl Preset {
    pub fn holds(&self, tab: &str) -> bool {
        self.tabs.iter().any(|t| t == tab)
    }
    /// The value saved for `channel`, if any.
    pub fn value(&self, channel: &str) -> Option<f64> {
        self.values
            .iter()
            .find(|v| v.channel == channel)
            .map(|v| v.value)
    }
}

/// Every panel preset, by the kind of thing it is for ("Spot Light",
/// "Material"…).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelPresets {
    pub kinds: BTreeMap<String, Vec<Preset>>,
}

impl ChannelPresets {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }
    /// The presets for `kind`, both lists, in the order saved.
    pub fn of(&self, kind: &str) -> &[Preset] {
        self.kinds.get(kind).map(Vec::as_slice).unwrap_or(&[])
    }
    /// One Tab presets of `kind` for `tab`, as (index, preset).
    pub fn one_tab(&self, kind: &str, tab: &str) -> Vec<(usize, &Preset)> {
        self.of(kind)
            .iter()
            .enumerate()
            .filter(|(_, p)| p.one_tab && p.holds(tab))
            .collect()
    }
    /// All Tabs presets of `kind`, as (index, preset).
    pub fn all_tabs(&self, kind: &str) -> Vec<(usize, &Preset)> {
        self.of(kind)
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.one_tab)
            .collect()
    }
    /// Saves `values` under `name` for `kind`. A preset of the same name
    /// in the same list (and, for One Tab, of the same tab) is replaced.
    /// Refused for a blank name or no values.
    pub fn add(&mut self, kind: &str, name: &str, one_tab: bool, values: Vec<Value>) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the preset a name".into());
        }
        if values.is_empty() {
            return Err("Nothing here a preset can hold".into());
        }
        let mut tabs: Vec<String> = Vec::new();
        for v in &values {
            if !tabs.contains(&v.tab) {
                tabs.push(v.tab.clone());
            }
        }
        let preset = Preset {
            name: name.to_owned(),
            one_tab,
            tabs,
            values,
        };
        let list = self.kinds.entry(kind.to_owned()).or_default();
        list.retain(|p| {
            !(p.name == preset.name && p.one_tab == one_tab && (!one_tab || p.tabs == preset.tabs))
        });
        list.push(preset);
        Ok(())
    }
    pub fn rename(&mut self, kind: &str, index: usize, name: &str) -> bool {
        let name = name.trim();
        match self.kinds.get_mut(kind).and_then(|l| l.get_mut(index)) {
            Some(p) if !name.is_empty() => {
                p.name = name.to_owned();
                true
            }
            _ => false,
        }
    }
    pub fn delete(&mut self, kind: &str, index: usize) -> bool {
        let Some(list) = self.kinds.get_mut(kind) else {
            return false;
        };
        if index >= list.len() {
            return false;
        }
        list.remove(index);
        if list.is_empty() {
            self.kinds.remove(kind);
        }
        true
    }
}

/// The values a preset saves: for each channel name among `keys` (as the
/// rows of each tab showed them), the first target's value. `keys` pairs a
/// tab with the channels its rows stand for.
pub fn capture(scene: &crate::Scene, keys: &[(String, ChannelKey)]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for (tab, key) in keys {
        if out.iter().any(|v| v.channel == key.channel) {
            continue;
        }
        if let Some(value) = crate::animation::read(scene, key) {
            out.push(Value {
                tab: tab.clone(),
                channel: key.channel.clone(),
                value,
            });
        }
    }
    out
}

/// What applying `preset` to `keys` (the channels showing now) writes:
/// each key whose channel the preset holds, with that value.
pub fn pairs(preset: &Preset, keys: &[ChannelKey]) -> Vec<(ChannelKey, f64)> {
    keys.iter()
        .filter_map(|k| Some((k.clone(), preset.value(&k.channel)?)))
        .collect()
}

impl crate::Editor {
    /// Loads `preset` onto `keys`, the channels the panel shows now: each
    /// takes the preset's value of its name; the rest are left. One undo
    /// step named after the preset.
    pub fn apply_channel_preset(&mut self, preset: &Preset, keys: &[ChannelKey]) -> Result<()> {
        let pairs: Vec<(ChannelKey, f64)> = pairs(preset, keys)
            .into_iter()
            .filter(|(k, _)| crate::animation::read(&self.scene, k).is_some())
            .collect();
        if pairs.is_empty() {
            return Err(format!("Nothing here takes the preset \"{}\"", preset.name));
        }
        self.write_channels(&format!("Load Preset {}", preset.name), pairs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(tab: &str, channel: &str, value: f64) -> Value {
        Value {
            tab: tab.into(),
            channel: channel.into(),
            value,
        }
    }

    #[test]
    fn add_replace_rename_delete_and_reload() {
        let mut p = ChannelPresets::default();
        assert!(
            p.add("Spot Light", " ", true, vec![v("A", "x", 1.)])
                .is_err()
        );
        assert!(p.add("Spot Light", "Soft", true, vec![]).is_err());
        p.add("Spot Light", "Soft", true, vec![v("Spot", "radiance", 2.)])
            .unwrap();
        p.add("Spot Light", "Soft", true, vec![v("Spot", "radiance", 3.)])
            .unwrap();
        assert_eq!(p.of("Spot Light").len(), 1, "same name, same tab: replaced");
        p.add("Spot Light", "Soft", true, vec![v("Display", "size", 1.)])
            .unwrap();
        p.add("Spot Light", "Soft", false, vec![v("Spot", "radiance", 1.)])
            .unwrap();
        assert_eq!(p.of("Spot Light").len(), 3);
        assert_eq!(p.one_tab("Spot Light", "Spot").len(), 1);
        assert_eq!(
            p.one_tab("Spot Light", "Spot")[0].1.value("radiance"),
            Some(3.)
        );
        assert_eq!(p.all_tabs("Spot Light").len(), 1);
        assert!(p.one_tab("Mesh", "Mesh").is_empty());
        assert!(p.rename("Spot Light", 0, "Hard"));
        assert!(!p.rename("Spot Light", 0, "  "));
        assert!(!p.rename("Spot Light", 9, "X"));

        let dir = std::env::temp_dir().join(format!("op-channel-presets-{}", std::process::id()));
        let path = dir.join("panel-presets.json");
        p.save(&path).unwrap();
        let mut back = ChannelPresets::load(&path);
        assert_eq!(back, p);
        assert!(back.delete("Spot Light", 0));
        assert!(back.delete("Spot Light", 0));
        assert!(back.delete("Spot Light", 0));
        assert!(back.kinds.is_empty(), "an emptied kind goes");
        assert_eq!(
            ChannelPresets::load(&dir.join("missing.json")),
            ChannelPresets::default()
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tabs_follow_the_values_in_order() {
        let mut p = ChannelPresets::default();
        p.add(
            "Mesh",
            "All",
            false,
            vec![
                v("Mesh", "a", 1.),
                v("Display", "b", 2.),
                v("Mesh", "c", 3.),
            ],
        )
        .unwrap();
        assert_eq!(p.of("Mesh")[0].tabs, ["Mesh", "Display"]);
    }
}
