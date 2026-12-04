//! The scoped input map's data and "most specific wins" (IM-01..05,
//! IM-20..23).
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, Here, KeyMap, MODES, Panel, Scope, When};
use operandi_core::Mode;

fn here(panel: Panel, mode: Mode) -> Here<'static> {
    Here {
        panel,
        mode,
        live: false,
        tool: None,
        region: None,
    }
}

fn binding(chord: &str, command: &str, scope: Scope) -> Binding {
    Binding {
        chord: chord.into(),
        command: command.into(),
        scope,
    }
}

/// The commands `map` runs for its L key `here`.
fn l_runs(map: &KeyMap, at: &Here<'_>) -> Vec<String> {
    map.resolve(|b| b.chord == "L" && b.scope.applies(at))
        .into_iter()
        .map(|b| b.command.clone())
        .collect()
}

#[test]
fn default_scopes_come_from_where_the_command_works() {
    let loop_ = Scope::of_action("Loop");
    assert_eq!(loop_.panel, Panel::Any);
    for mode in MODES {
        assert_eq!(loop_.when.has(mode, false), mode != Mode::Item, "{mode:?}");
        assert!(!loop_.when.has(mode, true), "{mode:?} with a tool");
    }
    assert_eq!(Scope::of_action("Snapping Toggle").when, When::ALL);
    // View keys need a view under the pointer; the Render window's keys
    // live in that window.
    assert_eq!(Scope::of_action("Top View").panel, Panel::View);
    assert_eq!(Scope::of_action("Drop Selection").panel, Panel::View);
    let viewer = crate::image_viewer_ui::FIT;
    assert_eq!(Scope::of_action(viewer).panel, Panel::RenderWindow);
    // Drop Cube is a Cube-tool key.
    let cube = Scope::of_action("Drop Cube");
    assert_eq!(
        cube.tools,
        vec![operandi_core::Tool::Box.label().to_owned()]
    );
    let items_l = Scope::of_action("Items List: Add Locator");
    assert_eq!(items_l.panel, Panel::ItemsList);
}

#[test]
fn the_most_specific_binding_wins() {
    let map = KeyMap::from_actions(&input::default_bindings());
    // L: Loop in the component modes, Add Locator in Items mode, and Add
    // Locator over the Items list whatever the mode.
    assert_eq!(l_runs(&map, &here(Panel::View, Mode::Edge)), ["Loop"]);
    assert_eq!(l_runs(&map, &here(Panel::Any, Mode::Polygon)), ["Loop"]);
    assert_eq!(
        l_runs(&map, &here(Panel::View, Mode::Item)),
        ["Add Locator"]
    );
    for mode in MODES {
        assert_eq!(
            l_runs(&map, &here(Panel::ItemsList, mode)),
            ["Add Locator"],
            "{mode:?}"
        );
    }
}

#[test]
fn equally_specific_overlapping_bindings_clash_and_others_do_not() {
    let any = Scope::default();
    let edge = Scope {
        when: When::of_action("Edge Bevel"),
        ..Scope::default()
    };
    let polygon = Scope {
        when: When::of_action("Bevel"),
        ..Scope::default()
    };
    let list = Scope {
        panel: Panel::ItemsList,
        ..Scope::default()
    };
    // Different modes: never both.
    assert!(!edge.overlaps(&polygon));
    // A mode-only key is more specific than an everywhere key: it wins.
    assert!(edge.overlaps(&any) && !edge.clashes(&any));
    // A panel key beats a global one there.
    assert!(list.overlaps(&any) && !list.clashes(&any));
    // Two everywhere keys clash.
    assert!(any.clashes(&Scope::default()));
    let map = KeyMap {
        bindings: vec![
            binding("X", "Snapping Toggle", any.clone()),
            binding("X", "Frame All", any.clone()),
            binding("X", "Add Locator", list.clone()),
        ],
    };
    // Pressed anywhere: the clash; over the list: the list's key.
    let fire = |at: Here<'_>| {
        map.resolve(|b| b.scope.applies(&at))
            .into_iter()
            .map(|b| b.command.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(fire(here(Panel::Any, Mode::Item)).len(), 2);
    assert_eq!(fire(here(Panel::ItemsList, Mode::Item)), ["Add Locator"]);
}

#[test]
fn tool_keys_need_their_tool() {
    let cube = Scope::of_action("Drop Cube");
    let box_label = operandi_core::Tool::Box.label();
    let mut at = here(Panel::View, Mode::Polygon);
    at.live = true;
    assert!(!cube.applies(&at));
    at.tool = Some(box_label);
    assert!(cube.applies(&at));
    at.tool = Some(operandi_core::Tool::Bevel.label());
    assert!(!cube.applies(&at));
}

#[test]
fn scopes_round_trip_and_defaults_stay_out_of_the_file() {
    let plain = binding("L", "Loop", Scope::default());
    let text = serde_json::to_string(&plain).unwrap();
    assert_eq!(text, r#"{"chord":"L","command":"Loop"}"#);
    let scoped = binding(
        "L",
        "Add Locator",
        Scope {
            panel: Panel::ItemsList,
            when: When::of_action("Add Locator"),
            tools: vec!["Move".into()],
            region: Some("name".into()),
        },
    );
    let text = serde_json::to_string(&scoped).unwrap();
    let back: Binding = serde_json::from_str(&text).unwrap();
    assert_eq!(back, scoped);
    assert!(text.contains(r#""panel":"items_list""#), "{text}");
}
