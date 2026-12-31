//! The Create tab (version 3 of the 2026-12-31 mockups; Jason,
//! 2026-12-31): nested shapes and curves on top, the selection mode's own
//! tools and commands below.
use crate::form::command_form::{Control, Form, FormRef, Style};
use crate::toolbox_form::{self, CREATE_FORM, EDGE_FORM, POLYGON_FORM, VERTEX_FORM};
use crate::toolbox_form_tests::button_by_line;
use crate::*;

const SIZE: Vec2 = vec2(1440., 2000.);

fn create(mode: Mode) -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.category = toolbox::Category::Create;
    a.run(Command::Mode(mode));
    for _ in 0..2 {
        crate::tests::draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn form(id: &str) -> Form {
    toolbox_form::shipped_store(None).get(id).unwrap().clone()
}

/// The controls of the Create tab's section whose id is `id`.
fn section(id: &str) -> Vec<Control> {
    let create = form(CREATE_FORM);
    let start = create
        .controls
        .iter()
        .position(|c| c.id.as_deref() == Some(id))
        .unwrap_or_else(|| panic!("no section {id}"));
    let rest = create.controls[start + 1..].iter();
    rest.take_while(|c| c.divider.is_none()).cloned().collect()
}

/// Every command button in `controls`, those in rows and lists included.
fn buttons(controls: &[Control]) -> Vec<Control> {
    let mut out = Vec::new();
    for c in controls {
        match &c.form {
            Some(FormRef::Inline(inner)) => out.extend(buttons(&inner.controls)),
            _ if c.command.is_some() => out.push(c.clone()),
            _ => {}
        }
    }
    out
}

/// The buttons in the menu named `label` in `controls`' rows.
fn menu(controls: &[Control], label: &str) -> Vec<Control> {
    controls
        .iter()
        .find_map(|c| match &c.form {
            Some(FormRef::Inline(inner)) if inner.style == Style::Menu && c.label == label => {
                Some(inner.controls.clone())
            }
            Some(FormRef::Inline(inner)) => {
                Some(menu(&inner.controls, label)).filter(|m| !m.is_empty())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// The mode tools and commands are the same buttons as on the mode's own
/// tab (Pen is at the top already), so a change there must come here too.
#[test]
fn each_mode_s_tools_and_commands_match_its_own_tab() {
    for (tab, word, title) in [
        (VERTEX_FORM, "vertex", "Vertex"),
        (EDGE_FORM, "edge", "Edge"),
        (POLYGON_FORM, "polygon", "Polygon"),
    ] {
        let own = form(tab).controls;
        let split = own.iter().position(|c| c.heading.is_some()).unwrap();
        let here = section(&format!("create-{word}-tools"));
        let commands = menu(&here, "Commands");
        assert_eq!(commands, own[split + 1..], "{title} Commands");
        let pen = |c: &Control| c.command.as_deref() == Some("Polygon Pen");
        let mut want = buttons(&own[..split]);
        want.retain(|c| !pen(c));
        let mut tools = buttons(&here);
        tools.retain(|c| !commands.contains(c));
        assert_eq!(tools.remove(0).label, "DForm", "{title}: DForm leads");
        let key = |c: &Control| c.command.clone();
        want.sort_by_key(key);
        tools.sort_by_key(key);
        assert_eq!(tools, want, "{title} Tools");
    }
}

/// Items mode's groups hold what the Items toolbox does.
#[test]
fn the_item_groups_match_the_items_toolbox() {
    let items = form("toolbox.items").controls;
    let here = section("create-item-tools");
    for group in [
        "Duplicate",
        "Center and Pivot",
        "Match and Parent",
        "Clean Up",
    ] {
        let start = items
            .iter()
            .position(|c| c.divider.as_deref() == Some(group))
            .unwrap();
        let own: Vec<Control> = items[start + 1..]
            .iter()
            .take_while(|c| c.divider.is_none())
            .cloned()
            .collect();
        assert_eq!(menu(&here, group), buttons(&own), "{group}");
    }
}

/// The top never moves; the lower part shows the current mode's tools.
#[test]
fn the_lower_part_follows_the_selection_mode() {
    let (a, _) = create(Mode::Item);
    let top = ["Cube", "Text", "Polygon Pen", "Cut Selection"].map(|l| button_by_line(&a, l));
    assert!(a.form_rects.contains_key("item.create mesh"));
    assert!(!a.form_rects.contains_key("Center X"), "nothing to center");
    for (mode, tool) in [
        (Mode::Vertex, "Vertex Bevel"),
        (Mode::Edge, "Edge Bevel"),
        (Mode::Polygon, "Bevel"),
    ] {
        let (a, _) = create(mode);
        let now = ["Cube", "Text", "Polygon Pen", "Cut Selection"].map(|l| button_by_line(&a, l));
        assert_eq!(top, now, "{mode:?}: the top stays put");
        for line in ["Center X", "Bend++", tool, "menu:Commands"] {
            assert!(a.form_rects.contains_key(line), "{mode:?}: {line}");
        }
        assert!(!a.form_rects.contains_key("item.create mesh"), "{mode:?}");
    }
}

/// UIC-25/27: a button with a list behind it still turns into its held-key
/// alternate, and so does a line in the list.
#[test]
fn sphere_and_ellipsoid_keep_their_held_keys() {
    let shift = Modifiers::SHIFT;
    for (line, name) in [("Sphere", "Sphere"), ("Ellipsoid", "Teapot")] {
        let (mut a, ctx) = create(Mode::Item);
        crate::toolbox_form_tests::click_line(&mut a, &ctx, line, shift);
        let item = a.editor.scene.active().unwrap();
        assert!(item.name.starts_with(name), "{}: {}", item.name, a.status);
        assert!(!item.mesh.faces.is_empty());
        assert!(!a.editor.session.has_active_task(), "no drag");
    }
}

/// A click on a menu's line runs it (Measure, then Ruler).
#[test]
fn measure_opens_a_menu_of_its_tools() {
    let (mut a, ctx) = create(Mode::Polygon);
    crate::toolbox_form_tests::click_line(&mut a, &ctx, "Ruler", Modifiers::NONE);
    assert!(a.line_state("Ruler").unwrap().on, "{}", a.status);
}
