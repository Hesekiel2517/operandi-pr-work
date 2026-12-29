//! The hints a kit renderer gives its settings (`<helper> list`;
//! docs/guide/src/kits/renderers.md): choices, a range, tabs, sections and
//! what greys a row out; and that a bad hint never hides a setting.
#![cfg(unix)]
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_render::{self, KitRenderer, SettingValue};
use operandi_core::render_settings::RenderSettings;
use operandi_core::{Command, Editor};
use std::os::unix::fs::PermissionsExt;

/// A kit whose helper lists one renderer, `moon.fast`, with `settings`.
fn listed(tag: &str, settings: &str) -> KitRenderer {
    let root = std::env::temp_dir().join(format!("operandi-hints-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let kit = root.join("Kits/moon");
    std::fs::create_dir_all(&kit).unwrap();
    std::fs::write(
        kit.join("kit.toml"),
        "[kit]\nid = \"moon\"\nname = \"Moon\"\nversion = \"1.0.0\"\napi_version = 3\nlicence = \"MIT\"\n\n\
         [[renderer]]\nname = \"fast\"\nlabel = \"Fast\"\ndiscover = true\n\n[renderer.helper]\nany = \"run.sh\"\n",
    )
    .unwrap();
    let helper = kit.join("run.sh");
    std::fs::write(
        &helper,
        format!(
            "#!/bin/sh\ncat <<'JSON'\n{{\"renderers\": [{{\"name\": \"fast\", \"label\": \"Fast\", \"settings\": {settings}}}]}}\nJSON\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut state = KitState::default();
    state.enabled.insert("moon".into());
    let found = kit_folder::discover(&root.join("Kits"));
    let mut report = kit_render::load(&found, &state, &root.join("caches"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let _ = std::fs::remove_dir_all(&root);
    report.renderers.remove(0)
}

fn text(t: &str) -> SettingValue {
    SettingValue::Text(t.into())
}

const SETTINGS: &str = r#"[
 {"key": "mode", "label": "Mode", "type": "string", "default": "path", "tab": "Kernel",
  "choices": ["path", {"value": "pt", "label": "Photon Tracing"}]},
 {"key": "quality", "label": "Quality", "type": "int", "default": 1, "section": "Speed",
  "choices": [{"value": 0, "label": "Draft"}, {"value": 1, "label": "Final"}]},
 {"key": "photons", "label": "Photons", "type": "int", "default": 100, "min": 1, "max": 1000,
  "tab": "Kernel", "section": "Light", "enabled_by": {"key": "mode", "is": ["pt"]}},
 {"key": "fog", "label": "Fog", "type": "bool", "default": false, "tab": "Kernel", "section": "Light"},
 {"key": "thickness", "label": "Thickness", "type": "float", "default": 0.5, "min": 0, "max": 1,
  "unit": "percent", "tab": "Kernel", "section": "Light", "enabled_by": "fog"},
 {"key": "plain", "label": "Plain", "type": "float", "default": 2, "enabled_by": "!fog"}]"#;

#[test]
fn values_outside_the_choices_or_the_range_are_refused() {
    let r = listed("accept", SETTINGS);
    let mut s = RenderSettings::new_scene();
    let mut set = |key: &str, typed: &str| {
        let setting = r.setting(key).unwrap();
        let value = setting
            .parse(typed)
            .ok_or_else(|| format!("{} takes {}", setting.label, setting.takes()))?;
        kit_render::set_setting_value(&mut s, &r.id, setting, &value)?;
        Ok::<_, String>(kit_render::setting_value(&s, &r.id, setting))
    };
    // A choice by its value or by the name people see, in any case.
    assert_eq!(set("mode", "pt").unwrap(), text("pt"));
    assert_eq!(set("mode", "photon tracing").unwrap(), text("pt"));
    assert_eq!(set("quality", "Draft").unwrap(), SettingValue::Int(0));
    assert_eq!(set("quality", "1").unwrap(), SettingValue::Int(1));
    assert_eq!(set("photons", "1000").unwrap(), SettingValue::Int(1000));
    for (key, typed, why) in [
        ("mode", "warp", "Mode takes one of path, Photon Tracing"),
        ("quality", "2", "Quality takes one of Draft, Final"),
        (
            "photons",
            "0",
            "Photons takes a whole number from 1 to 1000",
        ),
        ("thickness", "1.5", "Thickness takes a number from 0 to 1"),
    ] {
        assert_eq!(set(key, typed).unwrap_err(), why);
    }
}

#[test]
fn a_scene_from_another_version_of_the_kit_is_brought_into_range() {
    let r = listed("fit", SETTINGS);
    let mut e = Editor::default();
    e.scene.render.renderer = r.id.clone();
    let kept = [
        ("photons", SettingValue::Int(5000)),
        ("mode", text("gone")),
        ("quality", SettingValue::Int(0)),
        ("retired", SettingValue::Bool(true)),
    ];
    let kept = kept.map(|(k, v)| (k.to_owned(), v)).into();
    e.scene.render.renderer_settings.insert(r.id.clone(), kept);
    let value =
        |key: &str| kit_render::setting_value(&e.scene.render, &r.id, r.setting(key).unwrap());
    assert_eq!(value("photons"), SettingValue::Int(1000));
    assert_eq!(
        value("mode"),
        text("path"),
        "no longer a choice: the default"
    );
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // The kit is off: everything goes as the scene has it.
    kit_render::set_kit_renderers(Vec::new());
    assert_eq!(kit_render::sent_settings(&e.scene.render).len(), 4);
    kit_render::set_kit_renderers(vec![r]);
    let sent = kit_render::sent_settings(&e.scene.render);
    kit_render::set_kit_renderers(Vec::new());
    // The renderer gets what the panel shows; what the kit no longer
    // lists goes as it is.
    assert_eq!(sent["photons"], SettingValue::Int(1000));
    assert_eq!(sent["quality"], SettingValue::Int(0));
    assert_eq!(sent["retired"], SettingValue::Bool(true));
    assert!(!sent.contains_key("mode"));
    // Reading changed nothing in the scene.
    assert_eq!(e.scene.render.renderer_settings["moon.fast"].len(), 4);
}

#[test]
fn settings_sit_in_the_tabs_and_sections_they_name() {
    let r = listed("place", SETTINGS);
    assert_eq!(r.setting_tabs(), ["Kernel"]);
    let place = |tab: Option<&str>| -> Vec<(Option<String>, Vec<String>)> {
        r.setting_sections(tab)
            .into_iter()
            .map(|s| (s.name, s.settings.into_iter().map(|s| s.key).collect()))
            .collect()
    };
    // Rows without a section come first, wherever the kit lists them.
    let keys = |k: &[&str]| k.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        place(None),
        [
            (None, keys(&["plain"])),
            (Some("Speed".into()), keys(&["quality"]))
        ]
    );
    assert_eq!(
        place(Some("Kernel")),
        [
            (None, keys(&["mode"])),
            (Some("Light".into()), keys(&["photons", "fog", "thickness"]))
        ]
    );
}

#[test]
fn a_setting_is_greyed_out_until_the_one_it_names_allows_it() {
    let mut r = listed("grey", SETTINGS);
    let mut s = RenderSettings::new_scene();
    let why =
        |r: &KitRenderer, s: &RenderSettings, key: &str| r.greyed_out(s, r.setting(key).unwrap());
    let set = |r: &KitRenderer, s: &mut RenderSettings, key: &str, v: SettingValue| {
        kit_render::set_setting_value(s, &r.id, r.setting(key).unwrap(), &v).unwrap();
    };
    assert_eq!(
        why(&r, &s, "photons").unwrap(),
        "Used while Mode is Photon Tracing"
    );
    assert_eq!(why(&r, &s, "thickness").unwrap(), "Used while Fog is on");
    assert_eq!(why(&r, &s, "plain"), None);
    set(&r, &mut s, "mode", text("pt"));
    set(&r, &mut s, "fog", SettingValue::Bool(true));
    assert_eq!(why(&r, &s, "photons"), None);
    assert_eq!(why(&r, &s, "thickness"), None);
    assert_eq!(why(&r, &s, "plain").unwrap(), "Used while Fog is off");
    // A row under a greyed-out switch is greyed out with it.
    let fog = r.settings.iter_mut().find(|s| s.key == "fog").unwrap();
    fog.enabled_by = Some(serde_json::from_str(r#"{"key": "mode", "is": ["path"]}"#).unwrap());
    assert_eq!(why(&r, &s, "thickness").unwrap(), "Used while Mode is path");
    // Two that name each other end (and stay usable here: both are on).
    let fog = r.settings.iter_mut().find(|s| s.key == "fog").unwrap();
    fog.enabled_by = Some(serde_json::from_str("\"thickness\"").unwrap());
    assert_eq!(why(&r, &s, "thickness"), None);
}

#[test]
fn a_bad_hint_is_left_out_and_the_setting_stays() {
    let r = listed(
        "bad",
        r#"[
 {"key": "a", "label": "A", "type": "int", "default": 5, "min": 9, "max": 1, "tab": 7, "unit": " "},
 {"key": "b", "label": "B", "type": "string", "default": "x", "choices": ["y", "z"], "min": 0},
 {"key": "c", "label": "C", "type": "bool", "default": true, "choices": [true], "enabled_by": "nobody"},
 {"key": "d", "label": "D", "type": "float", "default": 1, "choices": "many", "enabled_by": "d",
  "someday": {"new": true}},
 {"key": "e", "label": "E", "type": "int", "default": 1, "min": 0.5},
 {"key": "r", "label": "R", "type": "float", "default": 1, "tab": "Look",
  "color": {"label": "Tint", "green": "g", "blue": "bl"}},
 {"key": "g", "label": "G", "type": "float", "default": 1},
 {"key": "bl", "label": "Bl", "type": "float", "default": 1}]"#,
    );
    assert_eq!(r.settings.len(), 8);
    for s in &r.settings[..5] {
        assert!(
            s.choices.is_empty() && s.min.is_none() && s.max.is_none(),
            "{s:?}"
        );
        assert!(
            s.tab.is_none() && s.unit.is_none() && s.enabled_by.is_none(),
            "{s:?}"
        );
    }
    // A colour's three numbers sit together, where the red one says.
    assert!(
        r.settings[5..]
            .iter()
            .all(|s| s.tab.as_deref() == Some("Look"))
    );
}

#[test]
fn the_commands_list_the_hints_and_take_a_choice_by_name() {
    let r = listed("commands", SETTINGS);
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    kit_render::set_kit_renderers(vec![r]);
    let mut e = Editor::default();
    let mut run = |line: &str| {
        operandi_core::command_line::run_line(&mut e, line)
            .expect("a headless command line")
            .map(Option::unwrap_or_default)
    };
    run("operandi.render.renderer name:moon.fast").unwrap();
    run("operandi.render.rendererSetting key:mode value:{Photon Tracing}").unwrap();
    let refused = run("operandi.render.rendererSetting key:photons value:0");
    let list = run("operandi.render.rendererSetting");
    kit_render::set_kit_renderers(Vec::new());
    assert!(refused.unwrap_err().contains("from 1 to 1000"));
    assert_eq!(
        e.scene.render.renderer_settings["moon.fast"]["mode"],
        text("pt")
    );
    let list = list.unwrap();
    assert!(
        list.contains("Photon Tracing") && list.contains("enabled_by"),
        "{list}"
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.render.renderer_settings.is_empty());
}

#[test]
fn the_render_item_is_named_after_the_kit_renderer() {
    let _turn = super::kit_renderers::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let r = listed("name", "[]");
    let with = |label: &str| {
        kit_render::set_kit_renderers(vec![KitRenderer {
            label: label.into(),
            ..r.clone()
        }]);
        kit_render::render_item_name("moon.fast")
    };
    assert_eq!(with("Octane"), "Octane Renderer");
    assert_eq!(with("Silica Render"), "Silica Render");
    assert_eq!(kit_render::render_item_name("cycles"), "Render");
    kit_render::set_kit_renderers(Vec::new());
    // Missing: its name isn't known.
    assert_eq!(kit_render::render_item_name("moon.fast"), "Render");
}
