//! A graph's view is kept from one set of looks to the next, and only
//! while it still holds.
use super::*;
use operandi_core::Scene;
use operandi_core::node_graph::{GraphMaterial, MaterialXGraph, StoredGraph};
use operandi_core::shader_eval::{Ch, Surface};

fn text(colour: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<materialx version=\"1.39\">\n  <open_pbr_surface name=\"surface\" type=\"surfaceshader\">\n    <input name=\"base_color\" type=\"color3\" value=\"{colour}\" />\n  </open_pbr_surface>\n  <surfacematerial name=\"M\" type=\"material\">\n    <input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"surface\" />\n  </surfacematerial>\n</materialx>\n"
    )
}

fn stored(colour: &str) -> StoredGraph {
    StoredGraph {
        id: 1,
        material: GraphMaterial {
            name: "M".into(),
            output: "Material Output".into(),
            nodes: Vec::new(),
            links: Vec::new(),
            exposed: Vec::new(),
            groups_used: Vec::new(),
            extra: Default::default(),
        },
        groups: Vec::new(),
        source: Default::default(),
        licence: Default::default(),
        materialx: Some(MaterialXGraph::new(
            "M",
            std::path::Path::new(""),
            text(colour),
        )),
    }
}

/// Materials "A" and "B", a graph each.
fn two_graphs() -> Scene {
    let mut scene = Scene::default();
    scene
        .put_node_graph_for_tag("A", stored("0.1, 0.2, 0.3"))
        .unwrap();
    scene
        .put_node_graph_for_tag("B", stored("0.4, 0.5, 0.6"))
        .unwrap();
    scene
}

fn recolour(scene: &mut Scene, which: usize, colour: &str) {
    scene.shader_tree.node_graphs.graphs[which].materialx = stored(colour).materialx;
}

fn surface(looks: &MaterialLooks, tag: &str) -> Surface {
    looks.surface(0, tag, None, 0).unwrap()
}

/// The views these looks worked out or took over, by graph id.
fn views(looks: &MaterialLooks) -> Vec<(String, Arc<View>)> {
    let kept = looks.graph_views.lock();
    let mut all: Vec<_> = kept
        .views
        .iter()
        .flat_map(|(k, v)| v.iter().map(|v| (k.clone(), v.clone())))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

fn carried(scene: &Scene, old: &MaterialLooks) -> MaterialLooks {
    let mut looks = MaterialLooks::of(scene);
    looks.carry_graph_views(old);
    looks
}

#[test]
fn only_the_edited_graph_is_worked_out_again() {
    let mut scene = two_graphs();
    let old = MaterialLooks::of(&scene);
    for tag in ["A", "B"] {
        surface(&old, tag);
    }
    recolour(&mut scene, 0, "0.9, 0.2, 0.3");
    let new = carried(&scene, &old);
    let fresh = MaterialLooks::of(&scene);
    for tag in ["A", "B"] {
        assert_eq!(surface(&new, tag), surface(&fresh, tag));
    }
    assert_ne!(surface(&new, "A"), surface(&old, "A"));
    let same = |tag| new.same_fold(&old, |looks| looks.tree.as_ref(), (0, tag, None));
    assert!(!same("A"));
    assert!(same("B"));
    let (was, now) = (views(&old), views(&new));
    assert_eq!((was.len(), now.len()), (2, 2));
    assert!(!Arc::ptr_eq(&was[0].1, &now[0].1));
    assert!(Arc::ptr_eq(&was[1].1, &now[1].1));
}

#[test]
fn a_view_is_not_used_for_a_mesh_with_other_bounds() {
    let mut scene = two_graphs();
    let nodes = "  <position name=\"p\" type=\"vector3\">\n    <input name=\"space\" type=\"string\" value=\"world\" />\n  </position>\n  <convert name=\"c\" type=\"color3\">\n    <input name=\"in\" type=\"vector3\" nodename=\"p\" />\n  </convert>\n  <open_pbr_surface";
    let position = text("0.1, 0.2, 0.3")
        .replace("  <open_pbr_surface", nodes)
        .replace("value=\"0.1, 0.2, 0.3\"", "nodename=\"c\"");
    scene.shader_tree.node_graphs.graphs[0].materialx =
        Some(MaterialXGraph::new("M", std::path::Path::new(""), position));
    let mut looks = MaterialLooks::of(&scene);
    let moved = operandi_core::graph_view::GraphSpace {
        to_world: [2., 0., 0., 5., 0., 1., 0., 0., 0., 0., 1., 0.],
        ..Default::default()
    };
    looks.graph_spaces.insert(7, moved);
    let here = looks.surface(0, "A", None, 0).unwrap();
    let there = looks.surface(7, "A", None, 0).unwrap();
    assert_ne!(here.get(Ch::DiffuseColor), there.get(Ch::DiffuseColor));
    assert_eq!(views(&looks).len(), 2);
}

#[test]
fn views_nothing_draws_are_let_go() {
    let mut scene = two_graphs();
    let mut looks = MaterialLooks::of(&scene);
    for step in 0..5 {
        for tag in ["A", "B"] {
            surface(&looks, tag);
        }
        recolour(&mut scene, 0, &format!("0.{step}, 0.2, 0.3"));
        looks = carried(&scene, &looks);
        assert_eq!(looks.graph_views.lock().before.len(), 2);
        let held: usize = looks.graph_views.lock().before.values().map(Vec::len).sum();
        assert_eq!(held, 2);
    }
}
