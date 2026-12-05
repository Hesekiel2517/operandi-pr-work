//! Importing the reference app's key map files (G9, KF-01..44). The
//! sample entries are made up for the tests; they follow the format
//! spec's syntax only.
use crate::input_devices::input;
use crate::input_devices::keymap::{Panel, When};
use crate::input_devices::keymap_file::Keys;
use crate::input_devices::reference_keymap::{self, Change, Entry, Skip};

/// The app's tool table, as the Input Map passes it.
fn tools(id: &str) -> Option<&'static str> {
    crate::Operandi::tool_label_for_id(id)
}

fn change(entry: &Entry) -> Change {
    reference_keymap::change(entry, &tools)
}

/// A file with one key map section holding `hashes`.
fn file(hashes: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<configuration>\n<atom type=\"Other\"><hash type=\"Region\" \
         key=\".global+(stateless)+.anywhere@ctrl-k\">Undo</hash></atom>\n\
         <atom type=\"InputRemapping\">\n<!-- a comment -->\n{hashes}\n</atom>\n</configuration>"
    )
}

fn region(key: &str, text: &str) -> Entry {
    Entry {
        kind: "Region".into(),
        key: key.into(),
        text: text.into(),
    }
}

#[test]
fn only_the_key_map_section_is_read_with_entities_unescaped() {
    let text = file(
        "<hash type=\"Region\" key=\".global+(contextless)/(stateless)+.anywhere@ctrl-shift-f7\">\
         select.convert &quot;edge&quot;</hash>",
    );
    assert!(reference_keymap::looks_like(text.as_bytes()));
    assert!(!reference_keymap::looks_like(b"  {\"version\": 2}"));
    let entries = reference_keymap::entries(&text).unwrap();
    assert_eq!(entries.len(), 1, "the other section is left out");
    assert_eq!(entries[0].text, "select.convert \"edge\"");
    assert!(reference_keymap::entries("<configuration/>").is_err());
    assert!(reference_keymap::entries("not xml").is_err());
}

#[test]
fn combos_become_operandi_chords() {
    let chord = |combo: &str| match change(&region(
        &format!(".global+(stateless)+.anywhere@{combo}"),
        "Undo",
    )) {
        Change::Bind(b) => Some(b.chord),
        _ => None,
    };
    // ctrl is Command on a Mac: Operandi's Cmd.
    let ctrl_shift_k = chord("shift-ctrl-k").unwrap();
    assert!(
        input::same_chord(&ctrl_shift_k, "Shift+Cmd+K"),
        "{ctrl_shift_k}"
    );
    assert!(input::same_chord(
        &chord("ctrl-shift-k").unwrap(),
        "Shift+Cmd+K"
    ));
    assert_eq!(chord("top3").as_deref(), Some("3"));
    assert_eq!(chord("numeric3").as_deref(), Some("Numpad3"));
    assert_eq!(chord("numericperiod").as_deref(), Some("NumpadDecimal"));
    assert_eq!(chord("alt-f12").as_deref(), Some("Alt+F12"));
    assert_eq!(chord("up").as_deref(), Some("ArrowUp"));
    for combo in [
        "backquote",
        "openbracket",
        "apostrophe",
        "forwardslash",
        "pagedown",
    ] {
        let c = chord(combo).unwrap_or_else(|| panic!("{combo}"));
        assert!(input::chord(&c).is_some(), "{combo} -> {c}");
    }
    // KF-Q2: keypad + has no name yet.
    assert_eq!(chord("numericplus"), None);
}

#[test]
fn scopes_follow_map_context_and_state() {
    let bind = |key: &str, text: &str| match change(&region(key, text)) {
        Change::Bind(b) => b,
        other => panic!("{key}: {other:?}"),
    };
    let global = bind(".global+(stateless)+.anywhere@ctrl-k", "Undo");
    assert_eq!(global.scope.panel, Panel::Any);
    assert_eq!(global.scope.when, When::ALL);
    let items = bind("meshList+.itemMode/(stateless)+.anywhere@k", "Undo");
    assert_eq!(items.scope.panel, Panel::ItemsList);
    assert!(items.scope.when.has(operandi_core::Mode::Item, false));
    assert!(!items.scope.when.has(operandi_core::Mode::Polygon, false));
    let component = bind(
        "view3DSelect+.componentMode/(stateless)+.anywhere@k",
        "Undo",
    );
    assert_eq!(component.scope.panel, Panel::View);
    assert!(!component.scope.when.has(operandi_core::Mode::Item, true));
    assert!(component.scope.when.has(operandi_core::Mode::Edge, true));
    // A tool state: live only, with that tool.
    let tool = bind(
        "view3DTools+(contextless)/tool.poly.bevel+.anywhere@k",
        "Undo",
    );
    assert_eq!(tool.scope.tools, ["Bevel"]);
    assert!(!tool.scope.when.has(operandi_core::Mode::Polygon, false));
    assert!(tool.scope.when.has(operandi_core::Mode::Polygon, true));
    // A focused tree is the Items list.
    let tree = bind(".global+treeActive/(stateless)+.anywhere@k", "Undo");
    assert_eq!(tree.scope.panel, Panel::ItemsList);
}

#[test]
fn what_operandi_lacks_is_skipped_with_a_reason() {
    let skip = |key: &str, text: &str| match change(&region(key, text)) {
        Change::Skip(s) => s,
        other => panic!("{key}: {other:?}"),
    };
    let anywhere = ".global+(stateless)+.anywhere@k";
    assert_eq!(
        skip("schematicView+(stateless)+.anywhere@k", "Undo"),
        Some(Skip::NoPanel("schematicView".into()))
    );
    assert_eq!(
        skip(".global+(stateless)+.anywhere@lmb", "Undo"),
        Some(Skip::Mouse)
    );
    assert_eq!(
        skip(".global+(stateless)+polygon@k", "Undo"),
        Some(Skip::Region)
    );
    assert_eq!(
        skip(".global+layout_Model/(stateless)+.anywhere@k", "Undo"),
        Some(Skip::Layout)
    );
    assert_eq!(
        skip(".global+(contextless)/tool.no.such+.anywhere@k", "Undo"),
        Some(Skip::UnknownTool)
    );
    assert_eq!(
        skip(anywhere, "no.such.command 1"),
        Some(Skip::UnknownCommand)
    );
    assert_eq!(skip(anywhere, "@myScript.py"), Some(Skip::ScriptOrForm));
    assert_eq!(
        skip(anywhere, "attr.formPopover {abc:sheet}"),
        Some(Skip::ScriptOrForm)
    );
    assert_eq!(
        skip(anywhere, "tool.set no.such.tool on"),
        Some(Skip::UnknownTool)
    );
    assert_eq!(
        skip(".global+(stateless)+.anywhere@anykey-anybutton", "Undo"),
        None
    );
    assert_eq!(skip("commonComps+(stateless)+.anywhere@k", "Undo"), None);
    assert_eq!(skip("nonsense", "Undo"), Some(Skip::Unreadable));
    let event = Entry {
        kind: "Event".into(),
        key: "view3DNavigate+(stateless)+rotate".into(),
        text: "alt-lmb".into(),
    };
    assert_eq!(change(&event), Change::Skip(Some(Skip::Mouse)));
    // tool.set with a tool Operandi has goes across unchanged.
    assert!(matches!(
        change(&region(anywhere, "tool.set poly.bevel on")),
        Change::Bind(_)
    ));
}

#[test]
fn an_import_binds_removes_and_reports() {
    let factory = Keys::factory();
    let entries = vec![
        region(".global+(stateless)+.anywhere@ctrl-alt-shift-k", "Undo"),
        // Takes the factory F away in component modes over a view.
        region(
            "view3DSelect+.componentMode/(stateless)+.anywhere@f",
            "(none)",
        ),
        region("schematicView+(stateless)+.anywhere@k", "Undo"),
        // The same key again is left out.
        region(".global+(stateless)+.anywhere@ctrl-alt-shift-k", "Undo"),
    ];
    let (keys, report) = reference_keymap::import(factory.clone(), &entries, &tools);
    assert_eq!(report.bound, 1, "{report:?}");
    assert!(
        keys.extras
            .iter()
            .any(|b| b.command == "Undo" && input::same_chord(&b.chord, "Alt+Shift+Cmd+K"))
    );
    assert!(report.removed >= 1, "{report:?}");
    assert_eq!(keys.actions["Flip"], "", "F taken from Flip");
    assert_eq!(
        keys.actions["Items: Frame Selection"], factory.actions["Items: Frame Selection"],
        "Items mode keeps its F"
    );
    let text = report.text();
    assert!(text.starts_with("1 bound"), "{text}");
    assert!(text.contains("schematicView"), "{text}");
}

#[test]
fn an_imported_key_wins_a_clash_and_a_more_specific_key_stays() {
    use crate::input_devices::keymap::{Binding, Scope};
    let mut mine = Keys::factory();
    // Mine, everywhere: Freeze on Alt+Shift+Cmd+K.
    mine.extras.push(Binding {
        chord: "Alt+Shift+Cmd+K".into(),
        command: "Freeze".into(),
        scope: Scope::default(),
    });
    // Mine, over the Items list only: Unhide on the same key.
    mine.extras.push(Binding {
        chord: "Alt+Shift+Cmd+K".into(),
        command: "Unhide".into(),
        scope: Scope {
            panel: Panel::ItemsList,
            ..Scope::default()
        },
    });
    let entries = vec![region(
        ".global+(stateless)+.anywhere@ctrl-alt-shift-k",
        "Undo",
    )];
    let (keys, report) = reference_keymap::import(mine, &entries, &tools);
    let on_k = |command: &str| {
        keys.extras
            .iter()
            .any(|b| b.command == command && input::same_chord(&b.chord, "Alt+Shift+Cmd+K"))
    };
    assert!(on_k("Undo"));
    assert!(!on_k("Freeze"), "the clashing key let go");
    assert!(on_k("Unhide"), "the more specific key stays");
    assert_eq!(report.replaced.len(), 1, "{report:?}");
    assert!(report.text().contains("Freeze"), "{}", report.text());
}
