//! Morph Push (`morph.push`, MORPH-PUSH.md MCG-01..05): moves the picked
//! morph's points along the base mesh's normals.
use crate::morph_maps;
use crate::{Editor, Mesh, Result, Scene};
use glam::DVec3;

/// Morph Push's rows. All off and 0 at the start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MorphPush {
    /// How far, in meters; negative goes inward.
    pub distance: f64,
    /// The push replaces a point's stored move instead of adding to it.
    pub absolute: bool,
    /// A point that has a move is pushed along it, not along its normal.
    pub push_existing: bool,
    /// A point where polygons meet at an angle is pushed farther (MCG-03).
    pub angle_correction: bool,
}

/// Every point's outward direction: the average of its polygons' normals,
/// weighted by the polygons' angles there (MCG-02). Zero for a point on no
/// polygon.
fn directions(mesh: &Mesh) -> Vec<DVec3> {
    let mut sums = vec![DVec3::ZERO; mesh.vertices.len()];
    for (f, face) in mesh.faces.iter().enumerate() {
        if mesh.is_polyline(f) {
            continue;
        }
        let normal = mesh.normal(f);
        let corners = &face.vertices;
        let n = corners.len();
        for (i, &v) in corners.iter().enumerate() {
            let at = |i: usize| mesh.vertices[corners[i % n] as usize];
            let (before, after) = (at(i + n - 1) - at(i), at(i + 1) - at(i));
            // A corner with an edge of no length has no angle.
            if before != DVec3::ZERO && after != DVec3::ZERO {
                sums[v as usize] += normal * before.angle_between(after);
            }
        }
    }
    sums.into_iter().map(DVec3::normalize_or_zero).collect()
}

/// How much farther Angle Correction pushes each point (MCG-03): the square
/// root of the number of polygons meeting there minus, for each edge two of
/// them share, the cosine of the angle between their normals without its
/// sign; never below 1. A polygon that shares no edge there doesn't count.
fn lengths(mesh: &Mesh) -> Vec<f64> {
    // Per point, each edge there: its other end and the polygon it is on.
    let mut spokes: Vec<Vec<(u32, u32)>> = vec![Vec::new(); mesh.vertices.len()];
    let faces = mesh.faces.iter().enumerate();
    for (f, face) in faces.filter(|(f, _)| !mesh.is_polyline(*f)) {
        let corners = &face.vertices;
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            if a != b {
                spokes[a as usize].push((b, f as u32));
                spokes[b as usize].push((a, f as u32));
            }
        }
    }
    (spokes.iter_mut())
        .map(|around| {
            around.sort_unstable();
            around.dedup();
            let mut joined = Vec::new();
            let mut flat = 0.;
            for pair in around.windows(2) {
                let ((a, f), (b, g)) = (pair[0], pair[1]);
                if a == b {
                    flat += (mesh.normal(f as usize).dot(mesh.normal(g as usize))).abs();
                    joined.extend([f, g]);
                }
            }
            joined.sort_unstable();
            joined.dedup();
            (joined.len() as f64 - flat).max(1.).sqrt()
        })
        .collect()
}

/// Pushes `points` of morph `name`. Direction and length come from the whole
/// base mesh, whatever the points (MCG-05).
fn push(mesh: &mut Mesh, name: &str, points: &[u32], how: MorphPush) {
    let normals = directions(mesh);
    let lengths = how.angle_correction.then(|| lengths(mesh));
    let Some(old) = morph_maps::offsets(mesh, name) else {
        return;
    };
    let moves: Vec<(u32, DVec3)> = points
        .iter()
        .filter_map(|&v| {
            let had = old.get(&v).copied().unwrap_or_default();
            let normal = *normals.get(v as usize)?;
            let along = if how.push_existing {
                had.try_normalize().unwrap_or(normal)
            } else {
                normal
            };
            if along == DVec3::ZERO {
                return None;
            }
            let start = if how.absolute { DVec3::ZERO } else { had };
            let farther = lengths.as_ref().map_or(1., |l| l[v as usize]);
            let moved = start + along * (how.distance * farther);
            Some((v, mesh.vertices[v as usize] + moved))
        })
        .collect();
    drop(old);
    morph_maps::write_points(mesh, name, &moves);
}

impl Editor {
    /// Morph Push on every active mesh that has the picked morph, the first
    /// one picked (MCG-04). One step.
    pub(super) fn push_morph(&mut self, how: MorphPush) -> Result<()> {
        self.require_idle()?;
        let before = self.scene.clone();
        self.push_picked(how)?;
        if self.scene != before {
            self.record("Morph Push".into(), before);
        }
        Ok(())
    }

    /// The scene as Morph Push would leave `from`, with no undo step: what
    /// a drag shows until it is let go (MCG-12).
    pub fn preview_morph_push(&mut self, from: &Scene, how: MorphPush) -> Result<()> {
        self.scene = from.clone();
        self.push_picked(how)
    }

    fn push_picked(&mut self, how: MorphPush) -> Result<()> {
        if !how.distance.is_finite() {
            return Err("The distance must be a number".into());
        }
        let name = self
            .edit_morph()
            .ok_or("Select a morph map first")?
            .to_owned();
        let mut meshes = self.scene.active_meshes();
        meshes.retain(|&id| {
            let item = self.scene.item(id);
            item.is_some_and(|i| i.mesh.attributes.relative_morphs.contains_key(&name))
        });
        let points = crate::new_map_points::new_map_points(&self.scene, &meshes);
        for (id, points) in points {
            if let Some(item) = self.scene.item_mut(id).filter(|_| !points.is_empty()) {
                push(&mut item.mesh, &name, &points, how);
            }
        }
        Ok(())
    }
}
