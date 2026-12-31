//! A material graph's state lines and Make Unique (NG-311f, #2727).
use super::super::material_canvas::tests::{app, frame, model, node};
use super::*;
use crate::node_canvas::events::CanvasEvent;
use crate::nodes::schematic_path::{LevelAddress, MTLX};
use crate::nodes::schematic_tabs::{Tab, Tabs};
use crate::tests::box_app;
use eframe::egui::{self, Context, Rect, Shape, pos2};
use operandi_core::Command;
use operandi_core::node_graph::{self, MaterialXGraph};
use operandi_core::shader_tree::ShaderTreeEdit;

const BLENDER: &str = include_str!("../../../../fixtures/node-graphs/noise_ramp.json");

fn edit(app: &mut Operandi, edit: ShaderTreeEdit) {
    app.editor.dispatch(Command::ShaderTree(edit)).unwrap();
}

fn graph_of(app: &Operandi, layer: NodeId) -> u64 {
    let tree = &app.editor.scene.shader_tree;
    tree.node_material_graph(layer).unwrap().id
}

/// The sample graph shared by two layers, opened from the first.
fn shared() -> (Operandi, u64, NodeId, NodeId) {
    let (mut app, graph) = app();
    let first = app.editor.scene.shader_tree.node_graph_users(graph)[0];
    let second = app.editor.scene.shader_tree.next_id;
    edit(&mut app, ShaderTreeEdit::Duplicate(vec![first]));
    assert_eq!(graph_of(&app, second), graph);
    app.material_select_layer(first);
    (app, graph, first, second)
}

/// An imported Blender-style graph, shown.
fn blender() -> Operandi {
    let mut app = box_app();
    let graphs = node_graph::import(BLENDER, None).unwrap();
    edit(
        &mut app,
        ShaderTreeEdit::ImportNodeGraphs {
            graphs,
            images: vec![],
            selected: None,
        },
    );
    let id = app.editor.scene.shader_tree.node_graphs.graphs[0].id;
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
    app
}

/// Every text the level draws.
fn texts(app: &mut Operandi) -> Vec<String> {
    drawn(|ui| app.material_level_body(ui))
}

fn drawn(mut draw: impl FnMut(&mut Ui)) -> Vec<String> {
    let ctx = Context::default();
    let mut out = Vec::new();
    // The first frame lays the panels out.
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_max(pos2(0., 0.), pos2(1200., 700.))),
            ..Default::default()
        };
        let shapes = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(ui));
        });
        out = shapes
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
    }
    out
}

fn says(texts: &[String], part: &str) -> bool {
    texts.iter().any(|t| t.contains(part))
}

#[test]
fn a_graph_one_layer_uses_has_no_state_line() {
    let (mut app, _) = app();
    let all = texts(&mut app);
    for part in ["Used by", "Read only", "Not rendering", MAKE_UNIQUE] {
        assert!(!says(&all, part), "{part}: {all:?}");
    }
}

#[test]
fn a_shared_graph_says_how_many_layers_use_it() {
    let (mut app, _, _, _) = shared();
    let all = texts(&mut app);
    assert!(says(&all, "Used by 2 layers"), "{all:?}");
    assert!(all.iter().any(|t| t == MAKE_UNIQUE), "{all:?}");
    // With no layer of the graph selected, it asks which one.
    app.shading.selected.clear();
    let all = texts(&mut app);
    assert!(says(&all, "Make Unique ▾"), "{all:?}");
}

#[test]
fn make_unique_shows_the_layers_copy_in_the_same_tab_and_undo_goes_back() {
    let (mut app, graph, first, second) = shared();
    app.schematic_tabs_frame();
    let tabs = |app: &mut Operandi| {
        let tabs = &app.schematics.current_mut().tabs;
        (tabs.list.len(), tabs.active_tab().cloned())
    };
    let before = tabs(&mut app);
    app.graph_window.zoom = 0.7;
    app.material_make_unique(second);
    let copy = graph_of(&app, second);
    assert_ne!(copy, graph);
    assert_eq!(graph_of(&app, first), graph, "the other keeps its graph");
    assert_eq!(app.graph_window.graph, Some(copy));
    assert_eq!(app.graph_window.zoom, 0.7, "the view stays");
    assert_eq!(app.shading.selected, [second]);
    assert!(app.status.contains("its own copy"), "{}", app.status);
    app.schematic_tabs_frame();
    let after = tabs(&mut app);
    assert_eq!(after.0, before.0, "no second tab");
    assert_eq!(after.1, before.1, "the material's own tab");
    // One step back and forth, the view staying with the layer.
    app.execute("app.undo");
    app.schematic_tabs_frame();
    assert_eq!(app.graph_window.graph, Some(graph));
    assert_eq!(tabs(&mut app), before);
    app.execute("app.redo");
    app.schematic_tabs_frame();
    assert_eq!(app.graph_window.graph, Some(copy));
    assert_eq!(tabs(&mut app), after);
}

#[test]
fn make_unique_is_for_the_selected_layer_only_when_it_uses_the_graph() {
    let (mut app, _, first, second) = shared();
    let level = app.material_level().unwrap();
    assert_eq!(app.material_unique_layer(&level), Some(first));
    app.material_select_layer(second);
    assert_eq!(app.material_unique_layer(&level), Some(second));
    app.shading.selected = vec![second + 1000];
    assert_eq!(app.material_unique_layer(&level), None);
}

#[test]
fn a_refused_make_unique_changes_nothing() {
    let (mut app, graph) = app();
    let layer = app.editor.scene.shader_tree.node_graph_users(graph)[0];
    let steps = app.editor.history.undo.len();
    app.material_make_unique(layer);
    assert!(app.status.contains("of its own"), "{}", app.status);
    assert_eq!(app.graph_window.graph, Some(graph));
    assert_eq!(app.editor.history.undo.len(), steps);
}

#[test]
fn ng83_a_blender_style_graph_says_why_it_is_locked_and_lights_when_edited() {
    let mut app = blender();
    let all = texts(&mut app);
    assert!(
        says(&all, "Read only. This is a Blender-style graph"),
        "{all:?}"
    );
    let m = model(&mut app);
    let nodes = || m.boxes.iter().filter(|b| b.banks.is_none());
    assert!(nodes().count() > 0 && nodes().all(|b| b.look.locked));
    assert!(!m.wires.is_empty() && m.wires.iter().all(|w| w.dashed));
    app.material_canvas_event(CanvasEvent::Refused("moved".into()));
    assert!(app.graph_window.level.refusal.asked);
    assert!(app.status.contains("Blender-style"), "{}", app.status);
}

#[test]
fn a_graph_that_edits_has_no_locks_and_lights_nothing() {
    let (mut app, _) = app();
    let m = model(&mut app);
    assert!(m.boxes.iter().all(|b| !b.look.locked));
    assert!(m.wires.iter().all(|w| !w.dashed));
    app.material_canvas_event(CanvasEvent::Refused("no".into()));
    assert_eq!(app.status, "no");
    assert!(!app.graph_window.level.refusal.asked);
}

/// The sample graph with a node nothing renders.
fn unrendered() -> Operandi {
    let (mut app, id) = app();
    let graphs = &mut app.editor.scene.shader_tree.node_graphs.graphs;
    let graph = graphs.iter_mut().find(|g| g.id == id).unwrap();
    let own = graph.materialx.as_ref().unwrap();
    // A kind of node Operandi doesn't know.
    let text = own.text.replace("noise3d", "nosuch3d");
    let other = MaterialXGraph::new(&own.material, own.folder.as_ref(), text);
    graph.materialx = Some(other);
    app
}

#[test]
fn a_node_that_stops_the_graph_is_red_and_can_be_shown() {
    let mut app = unrendered();
    let level = app.material_level().unwrap();
    assert_eq!(level.problems.len(), 1, "{:?}", level.problems);
    let all = texts(&mut app);
    assert!(says(&all, "Not rendering: Noise (nosuch3d)"), "{all:?}");
    assert!(all.iter().any(|t| t == "Show") && !says(&all, "Next"));
    let m = model(&mut app);
    assert_eq!(node(&m, "free:Noise").look.outline, theme::error());
    assert_ne!(node(&m, "free:Surface").look.outline, theme::error());
    app.material_show_problem(&level, 0);
    let selected = &app.graph_window.level.shell.selected;
    assert!(selected.len() == 1 && selected.contains("free:Noise"));
    assert_eq!(app.graph_window.zoom, 0., "a fit is asked for");
    frame(&mut app, &Context::default(), vec![]);
    assert!(app.graph_window.zoom > 0.);
}

/// Core names one node at a time on a MaterialX graph, so a second is added
/// by hand.
#[test]
fn several_problems_are_shown_one_by_one() {
    let mut app = unrendered();
    let mut level = (*app.material_level().unwrap()).clone();
    let mut second = level.problems[0].clone();
    second.node = level
        .graph
        .nodes
        .iter()
        .map(|n| n.key.clone())
        .find(|k| k.to_string() == "free:Mix");
    second.reason = "Mix (other) can't be rendered".into();
    level.problems.push(second);
    let all = drawn(|ui| app.material_state_lines(ui, &level));
    assert!(says(&all, "Next (1 of 2)"), "{all:?}");
    app.material_show_problem(&level, 1);
    assert!(app.graph_window.level.shell.selected.contains("free:Mix"));
    let all = drawn(|ui| app.material_state_lines(ui, &level));
    assert!(
        says(&all, "Mix (other)") && says(&all, "Next (2 of 2)"),
        "{all:?}"
    );
    // One fixed: the line shows the one left.
    level.problems.pop();
    let all = drawn(|ui| app.material_state_lines(ui, &level));
    assert!(
        says(&all, "Noise (nosuch3d)") && !says(&all, "Next"),
        "{all:?}"
    );
}

/// A graph opened with no layer has a tab of its own, which goes with the
/// layer picked for Make Unique.
#[test]
fn a_tab_on_the_graph_itself_moves_to_the_copy() {
    let of = |graph| Tab::Material(LevelAddress::of(MTLX, graph));
    let mut tabs = Tabs::default();
    tabs.sync(of(1));
    tabs.material_graph_changed(1, 2);
    assert_eq!(tabs.tabs(), [of(2)]);
    // Never two tabs on one graph.
    tabs.sync(of(3));
    tabs.material_graph_changed(3, 2);
    assert_eq!(tabs.tabs(), [of(2), of(3)]);
}

/// The two sample scenes of the GUI checklist still open and still show
/// their state.
#[test]
fn the_sample_scenes_show_their_state() {
    let shows = |bytes: &[u8]| {
        let mut app = box_app();
        app.editor.scene = operandi_core::persistence::decode(bytes).unwrap();
        let id = app.editor.scene.shader_tree.node_graphs.graphs[0].id;
        let layer = app.editor.scene.shader_tree.node_graph_users(id)[0];
        app.material_select_layer(layer);
        app.execute(&format!("operandi.graph.openLevel level:mtlx:{id}"));
        texts(&mut app)
    };
    let all = shows(include_bytes!(
        "../../../../fixtures/material-graph/blender-style.opscene"
    ));
    assert!(says(&all, "Read only. This is a Blender-style"), "{all:?}");
    let all = shows(include_bytes!(
        "../../../../fixtures/material-graph/not-rendering.opscene"
    ));
    assert!(says(&all, "Not rendering: Noise (nosuch3d)"), "{all:?}");
}
