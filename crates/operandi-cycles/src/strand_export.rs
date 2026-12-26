//! Strands for Cycles: a polyline on a mesh with a "widths" weight map
//! (Grow Strands writes it, root to tip) renders as a round Cycles curve
//! with that width, shaded with a hair BSDF (`OcSurface.hair`). Polylines
//! without the map stay out of renders, as modeling curves always have.

use crate::RenderMesh;
use operandi_core::Mesh;
use operandi_core::meshop_strand_grow::WIDTHS_MAP;

/// The width of a strand point the map leaves out: Grow Strands' own
/// default root width (1 mm).
const DEFAULT_WIDTH: f64 = 0.001;

/// Polyline `index` of `mesh` as curve keys (x, y, z, radius), or `None`
/// when it isn't a strand: not a polyline, under two points, or a mesh
/// without the widths map.
pub(crate) fn strand_keys(mesh: &Mesh, index: usize) -> Option<Vec<[f32; 4]>> {
    let widths = mesh.attributes.typed_maps.get(WIDTHS_MAP)?;
    let face = mesh.faces.get(index)?;
    if !mesh.is_polyline(index) || face.vertices.len() < 2 {
        return None;
    }
    let keys = face.vertices.iter().map(|v| {
        let p = mesh.vertices[*v as usize];
        let width = widths.points.get(v).and_then(|w| w.first()).copied();
        let radius = 0.5 * width.unwrap_or(DEFAULT_WIDTH).max(0.0);
        [p.x as f32, p.y as f32, p.z as f32, radius as f32]
    });
    Some(keys.collect())
}

/// Adds one strand's keys to a strand mesh (`curve_firsts` starts as
/// `[0]`).
pub(crate) fn push_strand(r: &mut RenderMesh, keys: &[[f32; 4]]) {
    if r.curve_firsts.is_empty() {
        r.curve_firsts.push(0);
    }
    r.curve_keys.extend_from_slice(keys);
    r.curve_firsts.push(r.curve_keys.len() as u32);
}

/// True for a mesh Cycles draws as strands.
pub(crate) fn is_strands(r: &RenderMesh) -> bool {
    r.curve_firsts.len() >= 2 && r.curve_keys.len() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn strand_mesh(widths: bool) -> Mesh {
        let mut mesh = Mesh::default();
        for i in 0..3 {
            mesh.vertices.push(DVec3::new(0.0, f64::from(i) * 0.1, 0.0));
        }
        mesh.faces.push(operandi_core::Face {
            vertices: vec![0, 1, 2],
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
        mesh.attributes
            .representations
            .push(operandi_core::PolygonRepresentation::Polyline {
                closed: false,
                curve: operandi_core::CurveKind::Line,
            });
        if widths {
            let map = operandi_core::mesh_attributes::TypedMap {
                kind: "weight1".into(),
                dimension: 1,
                zero_default: true,
                points: [(0, vec![0.002]), (1, vec![0.001])].into(),
                corners: Vec::new(),
            };
            mesh.attributes.typed_maps.insert(WIDTHS_MAP.into(), map);
        }
        mesh
    }

    #[test]
    fn a_polyline_with_widths_becomes_keys_with_half_the_width() {
        let keys = strand_keys(&strand_mesh(true), 0).unwrap();
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0][3], 0.001);
        assert_eq!(keys[1][3], 0.0005);
        // Left out of the map: the default root width.
        assert_eq!(keys[2][3], 0.0005);
        assert!((keys[2][1] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn a_polyline_without_widths_is_no_strand() {
        assert!(strand_keys(&strand_mesh(false), 0).is_none());
    }

    /// A scene of one item: a box with a strand, with or without widths.
    fn strand_scene(widths: bool) -> operandi_core::Scene {
        let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        let first = mesh.vertices.len() as u32;
        let strand = strand_mesh(widths);
        mesh.vertices.extend(&strand.vertices);
        let mut face = strand.faces[0].clone();
        face.vertices.iter_mut().for_each(|v| *v += first);
        mesh.faces.push(face);
        let mut reps = mesh.attributes.representations.clone();
        reps.resize(
            mesh.faces.len() - 1,
            operandi_core::PolygonRepresentation::default(),
        );
        reps.push(strand.attributes.representations[0]);
        mesh.attributes.representations = reps;
        if let Some(map) = strand.attributes.typed_maps.get(WIDTHS_MAP) {
            let mut map = map.clone();
            map.points = map
                .points
                .iter()
                .map(|(k, w)| (k + first, w.clone()))
                .collect();
            mesh.attributes.typed_maps.insert(WIDTHS_MAP.into(), map);
        }
        let mut scene = operandi_core::Scene::default();
        scene.new_mesh().unwrap();
        scene.items.last_mut().unwrap().mesh = mesh.into();
        scene
    }

    #[test]
    fn a_strand_with_widths_renders_as_its_own_curve_mesh() {
        let meshes = crate::scene_meshes(&strand_scene(true)).unwrap();
        let strands: Vec<_> = meshes.iter().filter(|m| is_strands(m)).collect();
        assert_eq!(strands.len(), 1, "one strand mesh beside the box");
        let r = strands[0];
        assert!(r.triangles.is_empty());
        assert_eq!(r.curve_firsts, vec![0, 3]);
        assert_eq!(r.curve_keys[0][3], 0.001, "half the root width");
        let boxes = meshes.iter().filter(|m| !m.triangles.is_empty()).count();
        assert_eq!(boxes, 1, "the box still renders");
    }

    #[test]
    fn a_polyline_without_widths_stays_out_of_renders() {
        let meshes = crate::scene_meshes(&strand_scene(false)).unwrap();
        assert!(meshes.iter().all(|m| !is_strands(m)));
        assert_eq!(meshes.len(), 1);
    }

    #[test]
    fn strands_add_up_with_their_starts() {
        let mut r = RenderMesh::default();
        push_strand(&mut r, &[[0.0; 4]; 3]);
        push_strand(&mut r, &[[0.0; 4]; 2]);
        assert_eq!(r.curve_firsts, vec![0, 3, 5]);
        assert!(is_strands(&r));
    }
}
