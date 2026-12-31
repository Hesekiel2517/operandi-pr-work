//! The Render item's Renderer choice as commands (renderer kits slice A):
//! `operandi.render.renderer`, `operandi.render.renderers`,
//! `operandi.render.snapshot` and `operandi.render.rendererSetting` (a
//! kit renderer's own settings, Hydra step H2) with
//! `operandi.render.rendererChoices` (what one of them offers; docs/guide/src/kits/
//! renderers.md).
use crate::kit_render;
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};

pub const RENDERER: &str = "operandi.render.renderer";
pub const RENDERERS: &str = "operandi.render.renderers";
pub const SNAPSHOT: &str = "operandi.render.snapshot";
pub const SETTING: &str = "operandi.render.rendererSetting";
pub const CHOICES: &str = "operandi.render.rendererChoices";

fn text<'a>(a: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    a.get(key).and_then(Value::as_str).map(str::trim)
}

/// The read-only forms: the renderer (`name:?` or no name), the table,
/// and a snapshot written to a folder (which changes nothing in the
/// scene). The choices a kit gives a setting are no part of the scene
/// either.
pub fn answer(e: &Editor, name: &str, a: &Map<String, Value>) -> Option<Result<String>> {
    match name {
        RENDERER if text(a, "name").is_none_or(|n| n == "?" || n.is_empty()) => {
            let id = &e.scene.render.renderer;
            Some(Ok(
                match kit_render::choices(id).iter().find(|c| c.id == *id) {
                    Some(c) if c.missing => {
                        format!("{id} (missing: its kit isn't installed or is off)")
                    }
                    Some(c) => format!("{id} ({})", c.label),
                    None => id.clone(),
                },
            ))
        }
        RENDERERS => {
            let list: Vec<Value> = kit_render::choices(&e.scene.render.renderer)
                .into_iter()
                .map(|c| {
                    serde_json::json!({
                        "id": c.id,
                        "label": c.label,
                        "kit": c.kit,
                        "available": c.available,
                        "missing": c.missing,
                        "outputs": c.outputs,
                        "settings": kit_render::renderer(&c.id)
                            .map(|r| r.settings)
                            .unwrap_or_default(),
                        "buttons": kit_render::renderer(&c.id)
                            .map(|r| r.buttons)
                            .unwrap_or_default(),
                    })
                })
                .collect();
            Some(serde_json::to_string_pretty(&list).map_err(|e| e.to_string()))
        }
        SETTING
            if text(a, "value").is_none() && !matches!(a.get("value"), Some(v) if !v.is_null()) =>
        {
            Some(setting_values(e, a))
        }
        CHOICES => Some((|| {
            let r = settings_renderer(e, a)?;
            let key = text(a, "key").ok_or(format!("{CHOICES} needs key:<setting key>"))?;
            let choices = a.get("choices").unwrap_or(&Value::Null);
            crate::kits::renderer_choices::set(&r.id, key, choices)?;
            Ok(format!("{} has new choices for {key}", r.label))
        })()),
        SNAPSHOT => Some((|| {
            let path = text(a, "path")
                .filter(|p| !p.is_empty())
                .ok_or(format!("{SNAPSHOT} needs path:<folder>"))?;
            let frame = match a.get("frame") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_f64()
                        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                        .ok_or("frame is a number")?
                        .round() as i64,
                ),
            };
            crate::render_snapshot::write_for_editor(e, std::path::Path::new(path), frame)
        })()),
        _ => None,
    }
}

/// The renderer `renderer:` names, else the scene's, which must be an
/// installed kit renderer that declares settings.
fn settings_renderer(e: &Editor, a: &Map<String, Value>) -> Result<kit_render::KitRenderer> {
    let id = text(a, "renderer")
        .filter(|id| !id.is_empty())
        .unwrap_or(&e.scene.render.renderer);
    let r = kit_render::renderer(id).ok_or_else(|| {
        if kit_render::is_built_in(id) {
            format!(
                "{} has no renderer settings of its own; its rows are in the Render item",
                kit_render::label_of(id)
            )
        } else {
            format!("{id} isn't installed or its kit is off, so its settings aren't known")
        }
    })?;
    if r.settings.is_empty() {
        return Err(format!("{} declares no settings", r.label));
    }
    Ok(r)
}

/// `operandi.render.rendererSetting [key:<k>] [renderer:<id>]` without a
/// value: the renderer's settings as JSON (key, label, type, default, value
/// and the hints it declares, such as choices, min and max), or one value.
fn setting_values(e: &Editor, a: &Map<String, Value>) -> Result<String> {
    let r = settings_renderer(e, a)?;
    let key = text(a, "key");
    let render = &e.scene.render;
    if let Some(key) = key.filter(|k| !k.is_empty() && *k != "?") {
        let s = r
            .setting(key)
            .ok_or_else(|| format!("{} has no setting {key}", r.label))?;
        return Ok(kit_render::setting_value(render, &r.id, s).to_string());
    }
    let list: Vec<Value> = r
        .settings
        .iter()
        .map(|s| {
            let mut row = serde_json::json!(s);
            row["value"] = serde_json::json!(kit_render::setting_value(render, &r.id, s));
            row
        })
        .collect();
    serde_json::to_string_pretty(&list).map_err(|e| e.to_string())
}

/// `operandi.render.rendererSetting key:<k> value:<v> [renderer:<id>]`: one Render
/// Settings undo step. The value is read as the setting's kind; the
/// default value removes the stored one.
fn set_setting(e: &mut Editor, a: &Map<String, Value>) -> Result<Option<Command>> {
    let r = settings_renderer(e, a)?;
    let key = text(a, "key").ok_or(format!("{SETTING} needs key:<setting key>"))?;
    let s = r
        .setting(key)
        .ok_or_else(|| format!("{} has no setting {key}", r.label))?;
    let value = match a.get("value") {
        Some(Value::Bool(b)) => kit_render::SettingValue::Bool(*b),
        Some(Value::Number(n)) => kit_render::SettingValue::Float(n.as_f64().unwrap_or(0.0)),
        Some(Value::String(t)) => s
            .parse(t)
            .ok_or_else(|| format!("{} takes {}", s.label, s.takes()))?,
        _ => return Err(format!("{SETTING} needs value:<value>")),
    };
    let mut settings = e.scene.render.clone();
    kit_render::set_setting_value(&mut settings, &r.id, s, &value)?;
    e.set_render_settings(settings)?;
    Ok(None)
}

/// `operandi.render.renderer name:<id>`: one Render Settings undo step.
/// Any well-formed id is taken, installed or not, so scripts can set up
/// a scene for a kit that isn't on here (KIT-1); Render then refuses.
pub fn run(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    if name == SETTING {
        return set_setting(e, a);
    }
    if name != RENDERER {
        return Err(format!("Unknown command {name}"));
    }
    let id = text(a, "name").ok_or(format!("{RENDERER} needs name:<renderer id>"))?;
    kit_render::check_id(id)?;
    let mut settings = e.scene.render.clone();
    settings.renderer = id.to_owned();
    e.set_render_settings(settings)?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(pairs: &[(&str, &str)]) -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Value::String((*v).to_owned())))
            .collect()
    }

    #[test]
    fn set_query_and_undo_the_renderer() {
        let mut e = Editor::default();
        assert_eq!(
            answer(&e, RENDERER, &args(&[("name", "?")]))
                .unwrap()
                .unwrap(),
            "cycles (Cycles)"
        );
        run(&mut e, RENDERER, &args(&[("name", "moonray.moonray")])).unwrap();
        assert_eq!(e.scene.render.renderer, "moonray.moonray");
        assert!(
            answer(&e, RENDERER, &Map::new())
                .unwrap()
                .unwrap()
                .contains("missing")
        );
        assert!(
            kit_render::check(&e.scene.render.renderer)
                .unwrap_err()
                .contains("isn't installed")
        );
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene.render.renderer, "cycles");
        let Err(bad) = run(&mut e, RENDERER, &args(&[("name", "Moon Ray")])) else {
            panic!("a bad id is refused");
        };
        assert!(bad.contains("isn't a renderer id"), "{bad}");
    }

    #[test]
    fn the_table_lists_cycles_and_a_missing_scene_renderer() {
        let mut e = Editor::default();
        e.scene.render.renderer = "gone.away".into();
        let json: Value =
            serde_json::from_str(&answer(&e, RENDERERS, &Map::new()).unwrap().unwrap()).unwrap();
        assert_eq!(json[0]["id"], "cycles");
        let last = json.as_array().unwrap().last().unwrap();
        assert_eq!(last["id"], "gone.away");
        assert_eq!(last["missing"], true);
    }
}
