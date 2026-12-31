//! Kit materials in the Shader Tree's Add Layer and in the material
//! board's Add Node browser.
use crate::render_kit_tests::TABLE;
use crate::*;
use egui::{Event, Key, Modifiers, RawInput};
use operandi_core::kits::kit_materials::KitMaterialKind;
use operandi_core::kits::{kit_manifest::KitManifest, kit_materials};
use operandi_core::shader_tree::NewLayer;
use std::sync::MutexGuard;

const STUDIO: &str = r#"
[kit]
id = "studio"
name = "Studio Renderer"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"
[[material]]
name = "paint"
label = "Car Paint"
[[material]]
name = "clouds"
label = "Clouds"
output = "studio.texture"
[[material]]
name = "image"
label = "Image"
output = "studio.texture"
[[menu]]
path = "Studio/Add Node/Image"
command = "operandi.shader.create studio.image"
[[menu]]
path = "Studio/Add Node/Noise/Clouds"
command = "operandi.shader.create studio.clouds"
"#;

/// The studio kit's kinds, on until it is dropped.
struct KitOn {
    previous: Vec<KitMaterialKind>,
    _turn: MutexGuard<'static, ()>,
}

impl KitOn {
    fn new() -> Self {
        let turn = TABLE.lock().unwrap_or_else(|e| e.into_inner());
        let previous = kit_materials::kit_material_kinds();
        let manifest = KitManifest::parse(STUDIO).unwrap();
        kit_materials::set_kit_material_kinds(KitMaterialKind::of_kit("studio", &manifest));
        Self {
            previous,
            _turn: turn,
        }
    }
}

impl Drop for KitOn {
    fn drop(&mut self) {
        kit_materials::set_kit_material_kinds(std::mem::take(&mut self.previous));
    }
}

fn kit_kind(app: &Operandi, id: u64) -> Option<String> {
    let node = app.editor.scene.shader_tree.get(id)?;
    Some(node.extras.kit.as_deref()?.kind.clone())
}

/// A scene with one Material Group, selected; its id.
fn app_with_group() -> (Operandi, u64) {
    let mut app = crate::tests::box_app();
    app.shading_add(NewLayer::Group);
    let group = app.shading.selected[0];
    (app, group)
}

#[test]
fn add_layer_puts_a_kit_material_in_the_selected_group() {
    let _kit = KitOn::new();
    let (mut app, group) = app_with_group();
    app.shading.collapsed_for_test(group);
    let steps = app.editor.history.undo.len();
    app.add_kit_layer("studio.paint");
    let new = app.shading.selected[0];
    assert_eq!(kit_kind(&app, new).as_deref(), Some("studio.paint"));
    let parent = app.editor.scene.shader_tree.get(new).unwrap().parent;
    assert_eq!(parent, Some(group), "beside what was selected");
    assert!(!app.shading.is_collapsed(group), "the new row shows");
    assert_eq!(app.editor.history.undo.len(), steps + 1);
    app.execute("app.undo");
    assert!(app.editor.scene.shader_tree.get(new).is_none());

    // The kit went off while the menu was open: nothing is added.
    let before = app.editor.scene.shader_tree.clone();
    app.add_kit_layer("studio.gone");
    assert_eq!(app.editor.scene.shader_tree, before);
}

#[test]
fn the_board_browser_lists_the_kit_in_its_own_folders() {
    let _kit = KitOn::new();
    let catalog = crate::nodes::board_add::catalog();
    assert_eq!(catalog.roots, ["Nodes", "Studio Renderer"]);
    let folder = |label: &str| {
        let entry = catalog.entries.iter().find(|e| e.label == label);
        entry
            .unwrap_or_else(|| panic!("no {label}"))
            .folder
            .join("/")
    };
    assert_eq!(folder("Car Paint"), "Studio Renderer/Materials");
    assert_eq!(folder("Image"), "Studio Renderer");
    assert_eq!(folder("Clouds"), "Studio Renderer/Noise");
    assert_eq!(folder("Math"), "Nodes/Value");
    // Search results say which kit an entry is from; ours say nothing.
    let note = |label: &str| {
        let entry = catalog.entries.iter().find(|e| e.label == label).unwrap();
        catalog.note(entry)
    };
    assert_eq!(note("Clouds"), Some("Studio Renderer"));
    assert_eq!(note("Math"), None);
}

#[test]
fn a_kit_node_picked_on_the_board_lands_there_in_one_step() {
    let _kit = KitOn::new();
    let (mut app, group) = app_with_group();
    let steps = app.editor.history.undo.len();
    app.board_add_picked(group, "kit:studio.clouds", egui::pos2(30., 70.));
    let new = app.shading.selected[0];
    assert_eq!(kit_kind(&app, new).as_deref(), Some("studio.clouds"));
    let name = format!("layer:{new}");
    let board = app.editor.scene.shader_tree.board(group).unwrap();
    assert_eq!(board.get(&name).unwrap().at, Some([30., 70.]));
    assert_eq!(app.graph_window.board.selected, Some(name));
    assert_eq!(app.editor.history.undo.len(), steps + 1);
}

#[test]
fn tab_over_the_board_opens_the_browser_and_escape_adds_nothing() {
    let _kit = KitOn::new();
    let (mut app, group) = app_with_group();
    app.graph_window.group = Some(group);
    let ctx = egui::Context::default();
    let frame = |app: &mut Operandi, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200., 800.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| app.group_board_body(ui, group));
        });
    };
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    // Tab is the Sub-D shortcut too, so the input hook holds it back first.
    let hook = |app: &mut Operandi| {
        let mut raw = RawInput {
            events: vec![key(Key::Tab)],
            ..Default::default()
        };
        eframe::App::raw_input_hook(app, &ctx, &mut raw);
        assert!(raw.events.is_empty(), "held back for the shortcut");
    };
    frame(&mut app, vec![]);
    hook(&mut app);
    frame(&mut app, vec![]);
    assert_eq!(
        app.held_tab.len(),
        1,
        "away from the board it stays Sub-D's"
    );
    assert!(app.graph_window.board.adding.is_none());
    app.held_tab.clear();
    frame(&mut app, vec![Event::PointerMoved(egui::pos2(300., 600.))]);
    let steps = app.editor.history.undo.len();
    hook(&mut app);
    frame(&mut app, vec![]);
    assert!(app.held_tab.is_empty(), "the board took it");
    assert!(app.graph_window.board.adding.is_some());
    frame(&mut app, vec![]);
    frame(&mut app, vec![key(Key::Escape)]);
    frame(&mut app, vec![]);
    assert!(app.graph_window.board.adding.is_none());
    assert_eq!(app.editor.history.undo.len(), steps);
}

/// A kit's layer names its kit in the Shader Tree, also with the kit off.
#[test]
fn shader_tree_rows_name_the_kit() {
    let kit = KitOn::new();
    let (mut app, group) = app_with_group();
    app.add_kit_layer("studio.clouds");
    let new = app.shading.selected[0];
    let suffix = |app: &Operandi, id: u64| {
        let rows = app.shading_tree_rows();
        let row = rows
            .into_iter()
            .find(|r| r.key == crate::shading_panel::ShaderKey::Layer(id));
        row.expect("a row").suffix
    };
    assert_eq!(suffix(&app, new).as_deref(), Some("(Studio Renderer)"));
    assert_eq!(suffix(&app, group), None);
    // A name that says it already isn't repeated.
    let mut node = app.editor.scene.shader_tree.get(new).unwrap().clone();
    node.name = "Studio Clouds".into();
    app.run(Command::ShaderTree(
        operandi_core::shader_tree::ShaderTreeEdit::Replace {
            node,
            continuing: false,
        },
    ));
    assert_eq!(suffix(&app, new), None);
    app.execute("app.undo");
    kit_materials::set_kit_material_kinds(vec![]);
    assert_eq!(suffix(&app, new).as_deref(), Some("(studio)"));
    drop(kit);
}
