//! Groups on the Node Material graph (NG-311a): a MaterialX nodegraph
//! folds into one card, a Blender group node opens, going in shows only
//! the group's nodes with interface nodes, and the trail and level
//! address walk in and out.
use crate::nodes::node_graph_canvas::graph_model;
use crate::nodes::node_graph_scope::{NODEGRAPH, Step, is_group, level, nodegraphs, opens};
use crate::nodes::schematic_editor::LEVEL_UP;
use crate::tests::box_app;
use operandi_core::node_graph::{MaterialXGraph, StoredGraph};

/// An original MaterialX material: a nodegraph `NG` (a picture times a
/// tint) feeding a surface's base colour, and a node that feeds nothing.
const DOC: &str = r#"<materialx version="1.39">
  <nodegraph name="NG">
    <input name="tint" type="color3" value="0.5, 0.5, 0.5" />
    <image name="img" type="color3">
      <input name="file" type="filename" value="a.png" />
    </image>
    <multiply name="m" type="color3">
      <input name="in1" type="color3" nodename="img" />
      <input name="in2" type="color3" interfacename="tint" />
    </multiply>
    <output name="out" type="color3" nodename="m" />
  </nodegraph>
  <noise3d name="unused" type="float" />
  <open_pbr_surface name="s" type="surfaceshader">
    <input name="base_color" type="color3" nodegraph="NG" output="out" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#;

/// The MaterialX material as the graph level reads it (its view).
fn mtlx_view() -> StoredGraph {
    let doc = operandi_core::materialx::doc::parse(DOC).expect("a document");
    let material = operandi_core::materialx::view::graph(&doc, None).expect("a view");
    let mut g = blender_graph();
    g.material = material;
    g.groups.clear();
    g
}

/// An original Blender graph: a group node instancing group `Tint`
/// (Group Input → Mix → Group Output) feeding a shader.
fn blender_graph() -> StoredGraph {
    serde_json::from_value(serde_json::json!({
        "id": 9,
        "material": {
            "name": "Grouped",
            "nodes": [
                {"name": "Tinted", "type": "ShaderNodeGroup", "props": {"group": "Tint"}},
                {"name": "Shader", "type": "ShaderNodeBsdfPrincipled"},
                {"name": "Material Output", "type": "ShaderNodeOutputMaterial"}
            ],
            "links": [
                {"from": ["Tinted", "Color"], "to": ["Shader", "Base Color"]},
                {"from": ["Shader", "BSDF"], "to": ["Material Output", "Surface"]}
            ]
        },
        "groups": [{
            "name": "Tint",
            "nodes": [
                {"name": "Group Input", "type": "NodeGroupInput"},
                {"name": "Mix", "type": "ShaderNodeMix"},
                {"name": "Group Output", "type": "NodeGroupOutput"}
            ],
            "links": [
                {"from": ["Group Input", "Color"], "to": ["Mix", "A"]},
                {"from": ["Mix", "Result"], "to": ["Group Output", "Color"]}
            ],
            "inputs": [], "outputs": []
        }]
    }))
    .expect("a graph")
}

fn names(g: &StoredGraph) -> Vec<&str> {
    g.material.nodes.iter().map(|n| n.name.as_str()).collect()
}

fn links(g: &StoredGraph) -> Vec<String> {
    g.material
        .links
        .iter()
        .map(|l| {
            format!(
                "{}.{} > {}.{}",
                l.from.node(),
                l.from.key(),
                l.to.node(),
                l.to.key()
            )
        })
        .collect()
}

#[test]
fn ng311a_a_nodegraph_folds_into_one_group_card() {
    let g = mtlx_view();
    assert_eq!(nodegraphs(&g), ["NG"]);
    let top = level(&g, &[]).unwrap();
    assert_eq!(names(&top), ["NG", "s", "M", "unused"]);
    assert_eq!(top.material.nodes[0].idname, NODEGRAPH);
    // The card's output is named by the inside node it comes from.
    assert_eq!(
        links(&top),
        ["NG.m > s.base_color", "s.out > M.surfaceshader"]
    );
    let model = graph_model(&top, None, true);
    let card = &model.boxes[0];
    assert!(card.opens, "the card has its go-in mark");
    assert_eq!(card.look.lead, Some('▸'));
    assert!(card.look.contour.is_some(), "the group's double contour");
    assert!(!model.boxes[1].opens, "a plain node opens nothing");
    // Not on a Material Group "As rendered": no go-in marks there.
    assert!(!graph_model(&top, None, false).boxes[0].opens);
}

#[test]
fn ng311a_inside_a_nodegraph_shows_its_nodes_and_a_group_output() {
    let g = mtlx_view();
    let top = level(&g, &[]).unwrap();
    assert_eq!(opens(&g, &top, 0), Some(Step::NodeGraph(0)));
    assert_eq!(opens(&g, &top, 1), None);
    let inside = level(&g, &[Step::NodeGraph(0)]).unwrap();
    assert_eq!(inside.material.name, "NG");
    assert_eq!(names(&inside), ["img", "m", "Group Output"]);
    assert_eq!(
        links(&inside),
        ["img.out > m.in1", "m.out > Group Output.m"]
    );
    // The tint the nodegraph's interface gives shows on the node.
    assert_eq!(
        inside.material.nodes[1].inputs["in2"].numbers(),
        vec![0.5, 0.5, 0.5]
    );
}

#[test]
fn ng311a_a_blender_group_node_opens_onto_the_group() {
    let g = blender_graph();
    let top = level(&g, &[]).unwrap();
    assert_eq!(
        names(&top),
        names(&g),
        "a Blender graph's top level is as stored"
    );
    assert!(is_group(&g, &top.material.nodes[0]));
    assert!(!is_group(&g, &top.material.nodes[1]));
    assert_eq!(opens(&g, &top, 0), Some(Step::Group(0)));
    let inside = level(&g, &[Step::Group(0)]).unwrap();
    assert_eq!(inside.material.name, "Tint");
    assert_eq!(names(&inside), ["Group Input", "Mix", "Group Output"]);
    assert_eq!(links(&inside).len(), 2);
}

#[test]
fn ng311a_steps_that_name_no_group_are_refused() {
    let g = mtlx_view();
    assert!(level(&g, &[Step::NodeGraph(1)]).is_none());
    assert!(
        level(&g, &[Step::Group(0)]).is_none(),
        "the view has no Blender groups"
    );
    let b = blender_graph();
    // A nodegraph is only at the top level.
    assert!(level(&b, &[Step::Group(0), Step::NodeGraph(0)]).is_none());
    for s in [Step::Group(3), Step::NodeGraph(0)] {
        assert_eq!(Step::parse(&s.word()), Some(s));
    }
    assert_eq!(Step::parse("x1"), None);
    assert_eq!(Step::parse("g"), None);
}

/// An app with the MaterialX material stored as a graph; its id.
fn app_with_graph() -> (crate::Operandi, u64) {
    let mut app = box_app();
    let mut g = blender_graph();
    g.groups.clear();
    g.id = 41;
    g.materialx = Some(MaterialXGraph::new(
        "M",
        std::path::Path::new(""),
        DOC.into(),
    ));
    app.editor.scene.shader_tree.node_graphs.graphs.push(g);
    (app, 41)
}

#[test]
fn ng311a_the_trail_goes_into_a_nodegraph_and_back_out() {
    let (mut app, graph) = app_with_graph();
    app.execute(&format!("operandi.graph.openLevel level:mtlx:{graph}"));
    assert_eq!(app.graph_window.graph, Some(graph), "{}", app.status);
    // The go-in mark, as the canvas reports it.
    let (whole, _) =
        crate::nodes::node_material_ui::graph_shown(&app.editor.scene.shader_tree, graph).unwrap();
    let top = level(&whole, &[]).unwrap();
    app.graph_window.open = Some(0);
    app.graph_window_go_in(&whole, &top);
    assert_eq!(
        app.graph_window.inside,
        [(Step::NodeGraph(0), "NG".to_string())]
    );
    let path = app.schematic_path();
    assert!(path.text().ends_with(" › NG"), "{}", path.text());
    assert_eq!(
        path.here().unwrap().address.to_string(),
        format!("mtlxgroup:{graph}-n0")
    );
    app.execute(LEVEL_UP);
    assert!(app.graph_window.inside.is_empty(), "{}", app.status);
    assert_eq!(
        app.schematic_path().here().unwrap().address.to_string(),
        format!("mtlx:{graph}")
    );
    // The trail's address goes straight back in.
    app.execute(&format!(
        "operandi.graph.openLevel level:mtlxgroup:{graph}-n0"
    ));
    assert_eq!(app.graph_window.inside.len(), 1, "{}", app.status);
}

#[test]
fn ng311a_a_group_address_that_names_nothing_is_refused() {
    let (mut app, graph) = app_with_graph();
    for bad in [
        format!("mtlxgroup:{graph}-n4"),
        format!("mtlxgroup:{graph}-q0"),
        format!("mtlxgroup:{graph}"),
        "mtlxgroup:999-n0".to_string(),
    ] {
        app.status.clear();
        app.execute(&format!("operandi.graph.openLevel level:{bad}"));
        assert_eq!(app.status, format!("There is no level {bad}"));
        assert!(app.graph_window.inside.is_empty());
    }
}

#[test]
fn ng311a_the_grouped_fixture_imports_and_opens_its_group() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/node-graphs/tinted_noise_group.json"
    );
    let mut app = box_app();
    app.execute(&format!("operandi.nodeMaterial.import filename:{file}"));
    let stored = app
        .editor
        .scene
        .shader_tree
        .node_graphs
        .graphs
        .last()
        .expect("imported");
    assert_eq!(stored.groups.len(), 1, "{}", app.status);
    let id = stored.id;
    app.execute(&format!("operandi.graph.openLevel level:mtlxgroup:{id}-g0"));
    assert_eq!(
        app.graph_window.inside,
        [(Step::Group(0), "Tint".to_string())],
        "{}",
        app.status
    );
    assert!(app.schematic_path().text().ends_with(" › Tint"));
}
