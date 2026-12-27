//! USD export of Blender Node Material layers (usd-gaps-3): a Material
//! Group shown by a Node Material layer whose graph came from Blender
//! (Cycles nodes, `node_graph`) goes out as the MaterialX nodes those
//! nodes map to (`operandi_core::materialx::from_cycles`), onto an
//! open_pbr_surface, so other programs see the graph rather than a Preview
//! Surface average.
use crate::materialx_out::Network;
use operandi_core::Scene;
use operandi_core::materialx::from_cycles::{document, safe};
use operandi_core::shader_tree::{NodeId, NodeKind};
use std::collections::BTreeMap;

/// The network of group `group` when its first enabled layer is a fully
/// opaque Node Material with a Blender graph; `None` for any other group.
pub fn group_network(
    scene: &Scene,
    group: NodeId,
) -> Result<Option<(Network, Vec<String>)>, String> {
    let tree = &scene.shader_tree;
    let Some(top) = tree.children(Some(group)).find(|n| n.layer.enable) else {
        return Ok(None);
    };
    let NodeKind::NodeMaterial(m) = &top.kind else {
        return Ok(None);
    };
    let Some(graph) = m.graph.and_then(|g| tree.node_graphs.get(g)) else {
        return Ok(None);
    };
    if graph.materialx.is_some() {
        return Ok(None);
    }
    if top.layer.opacity < 1. {
        return Err("a Node Material layer below full opacity".into());
    }
    let flat = graph.flatten(&tree.exposed_values(m, &BTreeMap::new()))?;
    let name = graph.material.name.clone();
    let (doc, notes) = document(&flat, &name)?;
    let net =
        crate::materialx_graph_out::flat_network(&doc, &safe(&name), std::path::Path::new(""))?;
    Ok(Some((net, notes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::node_graph::{FlatGraph, FlatLink, FlatNode, FlatValue};

    fn node(cycles: &'static str, name: &str, values: Vec<(&str, FlatValue)>) -> FlatNode {
        FlatNode {
            cycles,
            name: name.into(),
            values: values
                .into_iter()
                .map(|(s, v)| (s.to_string(), v))
                .collect(),
        }
    }
    fn link(from: usize, fs: &str, to: usize, ts: &str) -> FlatLink {
        FlatLink {
            from,
            from_socket: fs.into(),
            to,
            to_socket: ts.into(),
        }
    }

    #[test]
    fn principled_math_and_pictures_map_and_the_rest_is_named() {
        let flat = FlatGraph {
            nodes: vec![
                node("output", "Material Output", vec![]),
                node(
                    "principled_bsdf",
                    "Principled BSDF",
                    vec![
                        ("Metallic", FlatValue::Float(1.)),
                        ("Specular IOR Level", FlatValue::Float(0.25)),
                    ],
                ),
                node(
                    "image_texture",
                    "Image Texture",
                    vec![
                        ("Filename", FlatValue::Text("/p/wood.png".into())),
                        ("Colorspace", FlatValue::Text("__builtin_srgb".into())),
                    ],
                ),
                node(
                    "math",
                    "Math",
                    vec![
                        ("Type", FlatValue::Text("multiply".into())),
                        ("Value2", FlatValue::Float(0.5)),
                    ],
                ),
                node("noise_texture", "Noise Texture", vec![]),
            ],
            links: vec![
                link(1, "BSDF", 0, "Surface"),
                link(2, "Color", 1, "Base Color"),
                link(2, "Alpha", 3, "Value1"),
                link(3, "Value", 1, "Roughness"),
                link(4, "Fac", 1, "Coat Weight"),
            ],
        };
        let (doc, notes) = document(&flat, "Wood").unwrap();
        let s = doc
            .elements
            .iter()
            .find(|e| e.category == "open_pbr_surface")
            .unwrap();
        assert_eq!(
            s.input("base_metalness").unwrap().value.as_deref(),
            Some("1")
        );
        assert_eq!(
            s.input("specular_weight").unwrap().value.as_deref(),
            Some("0.5")
        );
        assert!(s.input("base_color").unwrap().nodename.is_some());
        assert!(s.input("coat_weight").is_none());
        let m = doc
            .elements
            .iter()
            .find(|e| e.category == "multiply")
            .unwrap();
        assert_eq!(m.input("in2").unwrap().value.as_deref(), Some("0.5"));
        let image = doc.elements.iter().find(|e| e.category == "image").unwrap();
        assert_eq!(image.ty, "color4");
        assert_eq!(
            image.input("file").unwrap().colorspace.as_deref(),
            Some("srgb_texture")
        );
        assert!(
            notes.iter().any(|n| n.contains("Noise Texture")),
            "{notes:?}"
        );
        // It is a network the USD writer takes.
        let net = crate::materialx_graph_out::flat_network(&doc, "Wood", std::path::Path::new(""))
            .unwrap();
        assert!(net.nodes.iter().any(|n| n.id == "ND_image_color4"));
    }

    #[test]
    fn a_glass_surface_is_refused() {
        let flat = FlatGraph {
            nodes: vec![
                node("output", "Material Output", vec![]),
                node("glass_bsdf", "Glass", vec![]),
            ],
            links: vec![link(1, "BSDF", 0, "Surface")],
        };
        assert!(document(&flat, "G").unwrap_err().contains("Glass"));
    }
}
