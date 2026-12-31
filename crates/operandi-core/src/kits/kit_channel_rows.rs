//! Channel rows that make their own channel (`create = true` on a
//! `[[properties.field]]`, docs/KITS.md "Properties sections"). Until
//! someone changes the row the item has no channel and the row shows the
//! kit's default. The first change adds a user channel (RG-53) and sets it,
//! with the same commands a script would use, so the value is saved with
//! the scene, keys and undoes like any other user channel, and stays when
//! the kit is gone.
use super::kit_properties::FieldDecl;
use crate::Result;
use crate::animation::{ChannelKey, read};
use crate::kit_manifest::{MeshOpField, check_fields};
use crate::kits::kit_fields;
use crate::rig::{UserChannel, UserType, mode_components};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The kind only these rows add to those of `[[setting]]`.
pub const COLOR: &str = "color";

/// The user channel type a row of `kind` keeps its value in.
fn user_type(kind: &str) -> Option<UserType> {
    Some(match kind {
        "distance" => UserType::Distance,
        "angle" => UserType::Angle,
        "percent" => UserType::Percentage,
        "number" | COLOR => UserType::Float,
        "count" => UserType::Integer,
        "choice" => UserType::Choice,
        "check" => UserType::Boolean,
        "text" => UserType::String,
        _ => return None,
    })
}

/// `text` as one word of a command line, whatever is in it: in quotes, a
/// quote itself in braces.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"{\"}\""))
}

impl FieldDecl {
    /// The row as a form field holding its default.
    pub fn created_field(&self) -> Option<MeshOpField> {
        Some(self.row()?.field())
    }

    pub(super) fn check_created(&self, channel: &str) -> Result<()> {
        // What `userChannelAdd` or the command line itself would refuse.
        if channel.contains(|c: char| c.is_whitespace() || ":,\"{}".contains(c)) {
            return Err(format!(
                "{channel}: a user channel has no space, colon, comma, quote or brace"
            ));
        }
        if self.choices.iter().any(|c| c.contains(',')) {
            return Err(format!("{channel}: a choice has no comma with create"));
        }
        let kind = self.kind.as_deref().unwrap_or_default();
        if kind != COLOR {
            return Ok(());
        }
        if self.min.is_some() || self.max.is_some() {
            return Err(format!("{channel}: only a number takes min and max"));
        }
        check_fields("it", &self.created_field(), &[COLOR])
    }

    /// The lines that add the row's channel to `item`, holding the row's
    /// default. A colour or text default needs a line of its own, as a
    /// user channel's default is one number.
    pub fn create_lines(&self, item: u64) -> Result<Vec<String>> {
        let (Some(name), Some(field)) = (&self.channel, self.created_field()) else {
            return Err("only a channel row makes a channel".into());
        };
        let ty = user_type(&field.kind).ok_or("no user channel holds this kind")?;
        let default = kit_fields::default_value(&field)?;
        let mut line = format!(
            "operandi.rig.userChannelAdd item:{item} name:{name} type:{} display:{}",
            ty.name(),
            quoted(&field.label)
        );
        if field.kind == COLOR {
            line.push_str(" mode:rgb");
        } else if let Some(x) = number(&default) {
            line.push_str(&format!(" default:{x}"));
        }
        for (word, limit) in [("min", self.min), ("max", self.max)] {
            if let Some(x) = limit {
                line.push_str(&format!(" {word}:{x}"));
            }
        }
        if !self.choices.is_empty() {
            line.push_str(&format!(" choices:{}", quoted(&self.choices.join(","))));
        }
        let mut lines = vec![line];
        if number(&default).is_none() {
            lines.extend(set_lines(item, name, &default));
        }
        Ok(lines)
    }
}

/// A row's value as a user channel's number; none for text and colours.
fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_bool().map(|on| on.into()))
}

/// The lines that set user channel `name` of `item` to a row's `value`.
pub fn set_lines(item: u64, name: &str, value: &Value) -> Vec<String> {
    let set = |name: &str, what: &str, value: &str| {
        format!("operandi.rig.userChannelSet item:{item} name:{name} {what}:{value}")
    };
    match value {
        Value::Array(rgb) => rgb
            .iter()
            .zip(["R", "G", "B"])
            .map(|(x, part)| set(&format!("{name}.{part}"), "value", &x.to_string()))
            .collect(),
        Value::String(text) => vec![set(name, "text", &quoted(text))],
        other => number(other)
            .map(|x| set(name, "value", &x.to_string()))
            .into_iter()
            .collect(),
    }
}

/// `item`'s user channel `name` itself, whatever its components.
pub fn user_channel<'a>(scene: &'a crate::Scene, item: u64, name: &str) -> Option<&'a UserChannel> {
    let mut all = scene.animation.rig.user.iter();
    all.find(|u| u.item == item && u.name == name)
}

/// What `channel` holds now (its keys and links count): a number, a list
/// with one number for each component, or its text. None for a divider.
pub fn user_value(scene: &crate::Scene, channel: &UserChannel) -> Option<Value> {
    if channel.ty == UserType::String {
        return Some(json!(channel.text));
    }
    let now = |name: &str| {
        let key = ChannelKey::new(channel.item, name);
        read(scene, &key).or_else(|| channel.get(name))
    };
    let names = channel.channel_names();
    if mode_components(&channel.mode).is_none_or(|parts| parts == [""]) {
        return now(names.first()?).map(|x| json!(x));
    }
    let all: Option<Vec<f64>> = names.iter().map(|n| now(n)).collect();
    all.map(|x| json!(x))
}

/// What `item`'s user channels hold now, by name.
pub fn user_values(scene: &crate::Scene, item: u64) -> BTreeMap<String, Value> {
    let all = scene.animation.rig.user.iter();
    all.filter(|u| u.item == item)
        .filter_map(|u| Some((u.name.clone(), user_value(scene, u)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Editor;

    fn field(kind: &str, default: Option<toml::Value>) -> FieldDecl {
        let mut table = toml::Table::new();
        table.insert("channel".into(), "toy.value".into());
        table.insert("label".into(), "A \"Value\"".into());
        table.insert("kind".into(), kind.into());
        table.insert("create".into(), true.into());
        if let Some(default) = default {
            table.insert("default".into(), default);
        }
        if kind == "choice" {
            let names = ["Low", "Very High"].map(toml::Value::from).to_vec();
            table.insert("choices".into(), names.into());
        }
        toml::Value::Table(table).try_into().unwrap()
    }

    /// Every kind keeps its default and then another value, through the
    /// command lines alone.
    #[test]
    fn every_kind_makes_a_channel_that_holds_it() {
        let colour = toml::Value::Array([1., 0.5, 0.25].map(toml::Value::from).to_vec());
        for (kind, default, next) in [
            ("distance", 0.5.into(), json!(2.)),
            ("angle", 0.5.into(), json!(1.)),
            ("percent", 0.5.into(), json!(0.25)),
            ("number", 1.5.into(), json!(-3.)),
            ("count", 3.into(), json!(7.)),
            ("choice", 1.into(), json!(0.)),
            ("check", true.into(), json!(0.)),
            ("text", "two words".into(), json!("say \"hi\"")),
            (COLOR, colour, json!([4., 0., 0.125])),
        ] {
            let mut e = Editor::default();
            let item = e.scene.add_group_locator().unwrap();
            let row = field(kind, Some(default));
            row.check_created("toy.value").unwrap();
            let run = |e: &mut Editor, lines: Vec<String>| {
                for line in lines {
                    crate::command_line::run_line(e, &line).unwrap().unwrap();
                }
            };
            let held = |e: &Editor| {
                let channel = user_channel(&e.scene, item, "toy.value").unwrap();
                user_value(&e.scene, channel).unwrap()
            };
            run(&mut e, row.create_lines(item).unwrap());
            let default = kit_fields::default_value(&row.created_field().unwrap()).unwrap();
            let expected = number(&default).map_or(default, |x| json!(x));
            assert_eq!(held(&e), expected, "{kind}");
            run(&mut e, set_lines(item, "toy.value", &next));
            assert_eq!(held(&e), next, "{kind}");
        }
    }

    #[test]
    fn a_keyed_channel_reads_at_the_current_frame() {
        let mut e = Editor::default();
        let item = e.scene.add_group_locator().unwrap();
        let run = |e: &mut Editor, line: String| {
            crate::command_line::run_line(e, &line).unwrap().unwrap();
        };
        for line in field(COLOR, None).create_lines(item).unwrap() {
            run(&mut e, line);
        }
        for (frame, red) in [(0, 0.), (10, 4.)] {
            run(&mut e, format!("operandi.time.set frame:{frame}"));
            for line in set_lines(item, "toy.value", &json!([red, 0., 1.])) {
                run(&mut e, line);
            }
            let red = ChannelKey::new(item, "toy.value.R");
            e.key_channels(&[red], "Key").unwrap();
        }
        let mut red_at = |frame: u32| {
            run(&mut e, format!("operandi.time.set frame:{frame}"));
            let held = &user_values(&e.scene, item)["toy.value"];
            assert_eq!(held[2], json!(1.));
            held[0].as_f64().unwrap()
        };
        assert_eq!(red_at(0), 0.);
        assert_eq!(red_at(10), 4.);
        let between = red_at(5);
        assert!(0. < between && between < 4., "{between}");
    }
}
