//! Node graph plan 4.10 and 6.1 (#1858, #1411): value ports on a Mesh
//! Stack graph (`stack_ports.rs`; NG-288b..288d).
use super::schematic_channel_pick::{pick_line, pick_rows};
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{PortRef, Side};
use crate::tests::box_app;
use operandi_core::Command;
use operandi_core::rigging::rig_node_maps::map_of;
use operandi_core::schematic_layout::ADD;
use operandi_core::stack_level;

const CUBE: &str = "prim.cube.item";

/// The app with a mesh holding one Cube step, and a locator: the mesh,
/// the step and the locator.
fn setup() -> (crate::Operandi, u64, u64, u64) {
    let mut app = box_app();
    app.editor.scene.new_mesh().unwrap();
    let mesh = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.selection.item = Some(mesh);
    app.editor
        .dispatch(Command::MeshOpCreate(CUBE.into()))
        .unwrap();
    let op = app
        .editor
        .scene
        .item(mesh)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .id;
    let locator = app.editor.scene.add_locator().unwrap();
    app.execute(&format!("operandi.graph.openLevel level:stack:{mesh}"));
    (app, mesh, op, locator)
}

fn event(app: &mut crate::Operandi, mesh: u64, e: CanvasEvent) {
    let g = stack_level::build(&app.editor, mesh).unwrap();
    let mut lines = Vec::new();
    app.stack_event(&g, &stack_level::address(mesh), mesh, e, &mut lines);
    app.stack_run(lines);
}

fn plus(node: &str, side: Side) -> PortRef {
    PortRef::new(node, ADD, side)
}

fn click(node: &str, side: Side) -> CanvasEvent {
    CanvasEvent::Clicked(Hits {
        port: Some(plus(node, side)),
        ..Hits::default()
    })
}

#[test]
fn ng288c_a_step_has_in_and_out_buttons_an_item_out_only() {
    let (mut app, mesh, op, locator) = setup();
    app.execute(&format!(
        "operandi.graph.place level:stack:{mesh} nodes:{{item:{locator}}} along:{{40}} across:{{0}}"
    ));
    let g = stack_level::build(&app.editor, mesh).unwrap();
    let sides = |key: &str| -> Vec<Side> {
        super::stack_ports::add_ports(g.node(key).unwrap())
            .iter()
            .map(|p| p.side)
            .collect()
    };
    assert_eq!(sides(&format!("op:{op}")), [Side::Input, Side::Output]);
    assert_eq!(sides(&format!("item:{locator}")), [Side::Output]);
    assert!(sides(stack_level::BASE).is_empty());
    assert!(
        super::stack_ports::add_ports(g.node(&format!("op:{op}")).unwrap())
            .iter()
            .all(|p| p.button && p.label.as_deref().is_some_and(|l| l == "IN" || l == "OUT"))
    );
}

#[test]
fn ng288c_the_plus_menu_lists_the_steps_values_and_maps_the_pick() {
    let (mut app, mesh, op, _) = setup();
    let step = format!("op:{op}");
    event(&mut app, mesh, click(&step, Side::Input));
    let pick = app.schematic.pick.clone().expect("the menu opened");
    let rows = pick_rows(&app.editor.scene, &pick);
    assert!(!rows.is_empty());
    // A step's values, by key: no `op<id>.` prefix, no item channels.
    assert!(
        rows.iter()
            .all(|r| !r.name.starts_with("op") && r.name != "pos.X")
    );
    let name = rows[0].name.clone();
    app.schematic.pick = None;
    app.stack_run(vec![pick_line(&pick, &name)]);
    let map = map_of(&app.editor.scene, mesh).expect("mapped on the mesh");
    assert_eq!(map.inputs, [format!("op{op}.{name}")]);
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(g.node(&step).unwrap().input(&name).is_some());
    // Unwired, it has its ✕, and the ✕ unmaps it (one undo step).
    let n = g.node(&step).unwrap();
    assert!(super::stack_ports::removable(&g, n, &name, Side::Input));
    event(
        &mut app,
        mesh,
        CanvasEvent::RemovePort(PortRef::new(&step, &name, Side::Input)),
    );
    assert!(map_of(&app.editor.scene, mesh).is_none(), "{}", app.status);
    app.editor.dispatch(Command::Undo).unwrap();
    assert!(map_of(&app.editor.scene, mesh).is_some());
}

#[test]
fn ng288b_a_wire_let_go_on_a_steps_plus_links_the_picked_value() {
    let (mut app, mesh, op, locator) = setup();
    app.execute(&format!(
        "operandi.graph.place level:stack:{mesh} nodes:{{item:{locator}}} along:{{40}} across:{{0}}"
    ));
    app.execute(&format!(
        "operandi.graph.map level:stack:{mesh} node:item:{locator} channel:pos.X as:output"
    ));
    let step = format!("op:{op}");
    event(
        &mut app,
        mesh,
        CanvasEvent::WireDropped {
            from: PortRef::new(format!("item:{locator}"), "pos.X", Side::Output),
            lifted: None,
            drop: WireDrop::Incompatible {
                to: plus(&step, Side::Input),
            },
        },
    );
    let pick = app.schematic.pick.clone().expect("the menu opened");
    let name = pick_rows(&app.editor.scene, &pick)
        .into_iter()
        .find(|r| r.refused.is_none())
        .expect("a value that fits")
        .name;
    app.schematic.pick = None;
    app.stack_run(vec![pick_line(&pick, &name)]);
    let link = app
        .editor
        .scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| p.kind == "link")
        .unwrap_or_else(|| panic!("a rig link: {}", app.status));
    assert_eq!(link.item, mesh);
    assert_eq!(link.names["driven"], format!("op{op}.{name}"));
    assert_eq!(link.names["driver"], "pos.X");
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(g.wires.iter().any(|w| w.to == step && w.to_port == name));
}

#[test]
fn ng288d_the_add_browser_lists_the_scenes_items_and_places_one() {
    let (mut app, mesh, _, locator) = setup();
    let entries = super::stack_add::item_entries(&app.editor.scene, mesh);
    assert!(entries.iter().any(|e| e.id == format!("item:{locator}")));
    assert!(!entries.iter().any(|e| e.id == format!("item:{mesh}")));
    let line = super::stack_add::item_line(
        &stack_level::address(mesh),
        &format!("item:{locator}"),
        eframe::egui::Pos2::new(10., 20.),
    );
    app.stack_run(vec![line]);
    let g = stack_level::build(&app.editor, mesh).unwrap();
    assert!(
        g.node(&format!("item:{locator}")).is_some(),
        "{}",
        app.status
    );
}

/// Whether the stack graph offers the ✕ on `step`'s port `name`.
fn offers_remove(app: &crate::Operandi, mesh: u64, step: &str, name: &str) -> bool {
    let g = stack_level::build(&app.editor, mesh).unwrap();
    let found = std::cell::Cell::new(false);
    eframe::egui::__run_test_ui(|ui| {
        let none = Default::default();
        let mut model = super::stack_canvas::stack_model(ui, &g, &none, None, None, &[]);
        super::stack_ports::keep_wired(&app.editor.scene, &g, &mut model);
        let node = model.boxes.iter().find(|b| b.id.0 == step).unwrap();
        let port = node.ports.iter().find(|p| p.name == name);
        found.set(port.expect("the port shows").removable);
    });
    found.get()
}

/// Jason's review of #2456: the ✕ unmaps a port and deletes its wires, so
/// a value driving something outside the stack doesn't offer it.
#[test]
fn ng288c_a_value_wired_outside_the_stack_has_no_remove_button() {
    let (mut app, mesh, op, locator) = setup();
    let step = format!("op:{op}");
    event(&mut app, mesh, click(&step, Side::Output));
    let pick = app.schematic.pick.take().expect("the menu opened");
    let name = pick_rows(&app.editor.scene, &pick)[0].name.clone();
    app.stack_run(vec![pick_line(&pick, &name)]);
    assert!(
        offers_remove(&app, mesh, &step, &name),
        "mapped with no wire: it can be removed"
    );
    app.execute(&format!(
        "operandi.rig.linkAdd driven:{locator}:pos.X driver:{mesh}:op{op}.{name}"
    ));
    let wired = |app: &crate::Operandi| {
        let pieces = &app.editor.scene.animation.rig.pieces;
        pieces.iter().any(|p| p.kind == "link")
    };
    assert!(wired(&app), "{}", app.status);
    assert!(
        !offers_remove(&app, mesh, &step, &name),
        "wired outside the stack"
    );
}

/// The same for a Math modifier driving a value mapped as an output: its
/// wire isn't drawn on the stack graph, and `as:none` would remove it.
#[test]
fn ng288c_a_value_a_modifier_drives_has_no_remove_button() {
    let (mut app, mesh, op, locator) = setup();
    let step = format!("op:{op}");
    event(&mut app, mesh, click(&step, Side::Output));
    let pick = app.schematic.pick.take().expect("the menu opened");
    let name = pick_rows(&app.editor.scene, &pick)[0].name.clone();
    app.stack_run(vec![pick_line(&pick, &name)]);
    assert!(offers_remove(&app, mesh, &step, &name));
    app.execute(&format!(
        "operandi.rig.modifierAdd kind:math output:{mesh}:op{op}.{name} \
         inputs:a={locator}:pos.X,b={locator}:pos.Y op:add"
    ));
    let pieces = &app.editor.scene.animation.rig.pieces;
    assert!(
        pieces.iter().any(|p| p.kind == "mod.math"),
        "{}",
        app.status
    );
    assert!(!offers_remove(&app, mesh, &step, &name));
}
