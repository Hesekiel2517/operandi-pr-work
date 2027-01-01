//! Wireframe paint selection of polygons the view sees edge-on (#2972).
//!
//! A Wireframe paint stroke in Polygon mode takes every polygon a view ray
//! crosses at each sample. A polygon seen edge-on (a cube's sides in a
//! Front view) is never crossed by a view ray, so painting across it
//! skipped it although it shows as a line. Such a polygon paints like an
//! edge instead: when the stroke passes within the pick radius of it.
use super::*;

/// A polygon whose screen outline is thinner than this many points looks
/// like a line.
const EDGE_ON_THICKNESS: f32 = 1.;
/// How far a polygon may lean out of the line of sight and still count as
/// edge-on: the sine of the angle, about 6 degrees. Without it, a tiny
/// polygon that faces the view (a dense mesh) would count as a line too.
const EDGE_ON_LEAN: f64 = 0.1;

impl Operandi {
    /// The polygons seen edge-on whose screen outline passes within the
    /// pick radius of the stroke `from`–`to`. Points are projected once
    /// per move, as for Edge mode's candidates.
    pub(crate) fn edge_on_polygons_near(&self, from: Pos2, to: Pos2, r: Rect) -> Vec<(u64, u32)> {
        let radius = self.pick_radius();
        let reach = Rect::from_two_pos(from, to).expand(radius);
        let projector = self.camera.projector(r);
        let shown = self.editor.scene.shown_to_pick();
        let only = self.pick_only();
        let pick = self
            .editor
            .evaluated(operandi_core::evaluate::Purpose::Pick);
        let mut out = Vec::new();
        let mut outline: Vec<Pos2> = Vec::new();
        for item in pick
            .items
            .iter()
            .filter(|i| shown.has(i) && (only.is_empty() || only.contains(&i.id)))
        {
            let Ok(matrix) = self.editor.scene.world_matrix(item.id) else {
                continue;
            };
            // Smooth polygons show on their curved surface, which view
            // rays do cross.
            let smooth = self.subdivision_cache.smooth(item).is_some();
            let protection = (!item.elements.hidden.is_empty())
                .then(|| operandi_core::Protection::of(&item.mesh, &item.elements))
                .flatten();
            let projected: Vec<Option<Pos2>> = item
                .mesh
                .vertices
                .iter()
                .map(|&v| {
                    projector
                        .project(matrix.transform_point3(v))
                        .map(|(q, _)| q)
                })
                .collect();
            for (f, face) in item.mesh.faces.iter().enumerate() {
                if face.vertices.len() < 3
                    || (smooth && face.smooth)
                    || protection
                        .as_ref()
                        .is_some_and(|p| p.face_hidden.get(f).copied().unwrap_or(false))
                {
                    continue;
                }
                // Most polygons are nowhere near the stroke: drop them
                // before anything costlier.
                let mut bounds = Rect::NOTHING;
                outline.clear();
                outline.extend(
                    face.vertices
                        .iter()
                        .map_while(|&v| projected.get(v as usize).copied().flatten())
                        .inspect(|&q| bounds.extend_with(q)),
                );
                if outline.len() == face.vertices.len()
                    && bounds.intersects(reach)
                    && looks_like_a_line(&outline)
                    && outline_distance(&outline, from, to) < radius
                    && self.leans_little(face, item, matrix, outline[0], r)
                {
                    out.push((item.id, f as u32));
                }
            }
        }
        out
    }

    /// Whether the line of sight at the screen point `at` runs along `face`,
    /// give or take `EDGE_ON_LEAN`.
    fn leans_little(
        &self,
        face: &operandi_core::Face,
        item: &operandi_core::Item,
        matrix: glam::DMat4,
        at: Pos2,
        r: Rect,
    ) -> bool {
        let corner = |i: usize| {
            matrix.transform_point3(
                item.mesh.vertices[face.vertices[i % face.vertices.len()] as usize],
            )
        };
        let origin = corner(0);
        let normal: DVec3 = (1..face.vertices.len())
            .map(|i| (corner(i) - origin).cross(corner(i + 1) - origin))
            .sum();
        let (_, direction) = self.camera.ray(at, r);
        normal.normalize_or_zero() != DVec3::ZERO
            && normal.normalize().dot(direction).abs() < EDGE_ON_LEAN
    }
}

/// Whether the screen `outline` is thinner than `EDGE_ON_THICKNESS`: its
/// area over its longest extent.
fn looks_like_a_line(outline: &[Pos2]) -> bool {
    let n = outline.len();
    let twice_area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    let extent = Rect::from_points(outline).size().length();
    extent > 0. && twice_area.abs() * 0.5 < EDGE_ON_THICKNESS * extent
}

/// The nearest screen distance between the closed `outline` and the
/// segment `from`–`to`.
fn outline_distance(outline: &[Pos2], from: Pos2, to: Pos2) -> f32 {
    let n = outline.len();
    (0..n)
        .map(|i| segments_distance(outline[i], outline[(i + 1) % n], from, to))
        .fold(f32::INFINITY, f32::min)
}

fn segments_distance(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> f32 {
    let cross = |o: Pos2, p: Pos2, q: Pos2| (p - o).x * (q - o).y - (p - o).y * (q - o).x;
    let (d1, d2) = (cross(a, b, c), cross(a, b, d));
    let (d3, d4) = (cross(c, d, a), cross(c, d, b));
    if d1 * d2 < 0. && d3 * d4 < 0. {
        return 0.;
    }
    [
        input::segment_distance(a, c, d),
        input::segment_distance(b, c, d),
        input::segment_distance(c, a, b),
        input::segment_distance(d, a, b),
    ]
    .into_iter()
    .fold(f32::INFINITY, f32::min)
}
