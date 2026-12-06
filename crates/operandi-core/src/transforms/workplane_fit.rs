//! Align the work plane to the selection (issue #142): the work plane is
//! fixed through the middle of what is selected, lying in the major plane
//! that faces the selection.
//!
//! Operandi's work plane is a major plane (XZ, YZ or XY) with a centre
//! (`Workplane`); it can't be turned onto a slanted selection yet
//! (docs/TOOL_GAPS.md, "Work Plane frames"). So the fit picks the major
//! plane whose normal is nearest the selection's normal (provisional,
//! WP-FIT-Q1 in docs/SPECIFICATION_QUESTIONS.md).
use crate::{Mode, Scene, Workplane};
use glam::DVec3;

/// The command line that aligns the work plane to the selection: what the
/// Work Plane button and Work Plane Settings run (UIC-220/221).
pub const ALIGN_TO_SELECTION: &str = "operandi.workPlane.alignToSelection";

/// The work plane fitted to `scene`'s selection, or `None` when nothing is
/// selected (the caller then goes back to the automatic plane).
///
/// - Polygon, Edge and Vertex mode: the selected components of the active
///   mesh, in world space. The centre is the middle of their bounding box
///   (as the Selection action centre); the normal is the sum of the
///   selected polygons' normals, or in Edge and Vertex mode of the polygons
///   around the selected points. When those cancel out (a ring around a
///   cylinder) or there are none (loose points), the direction the points
///   spread least in stands in (`selection_axes`).
/// - Item mode: the selected items' world positions; the normal is the
///   primary item's own up (Y) axis.
pub fn fit_workplane(scene: &Scene) -> Option<Workplane> {
    let (center, normal) = if scene.selection.mode == Mode::Item {
        fit_items(scene)?
    } else {
        fit_components(scene)?
    };
    if !center.is_finite() {
        return None;
    }
    Some(Workplane {
        fixed: true,
        plane: nearest_major_plane(normal),
        center,
    })
}

/// The major plane (0 XZ, 1 YZ, 2 XY, as `Workplane::plane`) whose normal
/// is nearest `normal`. A zero or broken normal gives the ground (XZ).
pub fn nearest_major_plane(normal: DVec3) -> u8 {
    let n = normal.abs();
    if !n.is_finite() || n.max_element() <= 0. {
        return 0;
    }
    if n.y >= n.x && n.y >= n.z {
        0
    } else if n.x >= n.z {
        1
    } else {
        2
    }
}

fn fit_components(scene: &Scene) -> Option<(DVec3, DVec3)> {
    let item = scene.active()?;
    let mesh = &item.mesh;
    let sel = &scene.selection;
    let count = mesh.vertices.len() as u32;
    let points: Vec<u32> = match sel.mode {
        Mode::Vertex => sel.vertices.to_vec(),
        Mode::Edge => sel.edges.iter().flat_map(|&(a, b)| [a, b]).collect(),
        Mode::Polygon => sel
            .faces
            .iter()
            .filter_map(|&f| mesh.faces.get(f as usize))
            .flat_map(|face| face.vertices.iter().copied())
            .collect(),
        Mode::Item => return None,
    };
    let points: Vec<u32> = points.into_iter().filter(|&v| v < count).collect();
    if points.is_empty() {
        return None;
    }
    let world = scene.world_matrix(item.id).ok()?;
    let center = crate::box_centre(
        points
            .iter()
            .map(|&v| world.transform_point3(mesh.vertices[v as usize])),
    );
    // The polygons whose normals vote: the selected ones, or those around
    // the selected points. One pass over the mesh; this runs on a click.
    let local_normal: DVec3 = if sel.mode == Mode::Polygon {
        sel.faces
            .iter()
            .filter(|&&f| (f as usize) < mesh.faces.len())
            .map(|&f| mesh.normal(f as usize))
            .sum()
    } else {
        let mut touched = vec![false; mesh.vertices.len()];
        for &v in &points {
            touched[v as usize] = true;
        }
        (0..mesh.faces.len())
            .filter(|&f| {
                mesh.faces[f]
                    .vertices
                    .iter()
                    .any(|&v| touched.get(v as usize) == Some(&true))
            })
            .map(|f| mesh.normal(f))
            .sum()
    };
    // Normals turn with the inverse transpose, so a stretched item keeps
    // its faces' true facing.
    let normal = world
        .inverse()
        .transpose()
        .transform_vector3(local_normal)
        .normalize_or_zero();
    // Normals that cancel out (a ring around a cylinder) or no polygons at
    // all (loose points): the selection's own least-spread axis.
    let normal = if normal != DVec3::ZERO && local_normal.length() > 1e-6 {
        normal
    } else {
        crate::selection_axes::selection_axes(mesh, sel, world, None).z_axis
    };
    Some((center, normal))
}

fn fit_items(scene: &Scene) -> Option<(DVec3, DVec3)> {
    let ids = scene.selected_items();
    let primary = *ids.first()?;
    let matrices: Vec<_> = ids
        .iter()
        .filter_map(|&id| scene.world_matrix(id).ok())
        .collect();
    if matrices.is_empty() {
        return None;
    }
    let center = crate::box_centre(matrices.iter().map(|m| m.w_axis.truncate()));
    let up = scene.world_matrix(primary).ok()?.y_axis.truncate();
    Some((center, up))
}
