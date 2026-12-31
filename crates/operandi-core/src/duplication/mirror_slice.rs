//! Mirror's Slice at Plane (#1701): the polygons Mirror copies are cut
//! along its plane and the part on the far side goes, so the copy meets
//! what is left exactly on the plane.
//!
//! Only the copied polygons are cut. Polygons that weren't chosen stay
//! whole on both sides; one next to a cut only takes the new point on the
//! edge they share. A curve that crosses the plane is kept whole, as a
//! curve's shape depends on all its points.
use crate::clipboard::{subset, whole_faces};
use crate::{Mesh, Mode, Result, Scene, SymmetrizeSide};
use glam::{DMat3, DMat4, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// What the tool and the step say when the cut would leave nothing.
pub const NOTHING_KEPT: &str =
    "Slice at Plane leaves nothing to mirror: move the plane or change Keep Side";

/// Points this close to the plane count as on it: the distance a Merge
/// Distance of 0 welds, and on a big mesh this share of its largest
/// coordinate, so a cut never falls too near an edge's end to be made.
const ON_PLANE_OF_REACH: f64 = 1e-8;

/// The cutting plane in the mesh's own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlicePlane {
    pub origin: DVec3,
    /// Unit length, pointing to the side that stays.
    pub keep: DVec3,
}

/// A mesh cut for Mirror.
#[derive(Clone, Debug, PartialEq)]
pub struct Sliced {
    pub mesh: Mesh,
    /// What is left of the polygons to copy.
    pub source: Vec<usize>,
    /// Each input polygon's index in the result (`None`: cut away). A cut
    /// polygon's further pieces are only in `source`.
    pub face_map: Vec<Option<u32>>,
    /// Each input point's index in the result.
    pub point_map: Vec<Option<u32>>,
}

impl crate::duplicate::Mirror {
    /// The plane Slice at Plane cuts along, for a mesh placed by `world`;
    /// `None` with it off. The mirror's own values are in world space.
    pub(crate) fn slice_plane(&self, world: DMat4) -> Result<Option<SlicePlane>> {
        if !self.slice {
            return Ok(None);
        }
        let positive = self.plane_normal()?;
        let keep = match self.side {
            SymmetrizeSide::Positive => positive,
            SymmetrizeSide::Negative => -positive,
        };
        Ok(Some(SlicePlane {
            origin: world.inverse().transform_point3(self.center),
            // A plane's normal goes the other way through a transform.
            keep: (DMat3::from_mat4(world).transpose() * keep).normalize(),
        }))
    }
}

impl SlicePlane {
    /// How far `p` is on the side that stays.
    fn depth(&self, p: DVec3) -> f64 {
        self.keep.dot(p - self.origin)
    }

    /// How far polygon `f` reaches to the side that stays and to the one
    /// that goes.
    fn reach(&self, mesh: &Mesh, f: usize) -> (f64, f64) {
        let corners = mesh.faces[f].vertices.iter();
        corners.fold((0., 0.), |(near, far): (f64, f64), &v| {
            let d = self.depth(mesh.vertices[v as usize]);
            (near.max(d), far.max(-d))
        })
    }
}

/// `mesh` with its `source` polygons cut along `plane` and their far part
/// removed. Points only the removed polygons used go too.
pub fn slice_source(mesh: &Mesh, source: &[usize], plane: SlicePlane) -> Result<Sliced> {
    let largest = (mesh.vertices.iter()).fold(0_f64, |m, v| m.max(v.abs().max_element()));
    let on_plane = crate::duplicate::WELD_EXACT.max(largest * ON_PLANE_OF_REACH);
    let flat = flattened(mesh, source, plane, on_plane);
    let crossing: BTreeSet<usize> = source
        .iter()
        .copied()
        .filter(|&f| {
            let (near, far) = plane.reach(&flat, f);
            !flat.is_polyline(f) && near > on_plane && far > on_plane
        })
        .collect();
    let cut = if crossing.is_empty() {
        flat
    } else {
        let along = plane.keep.any_orthonormal_vector();
        let ((mut out, _, pieces), _) =
            crate::slice::plane_cut(&flat, plane.origin, plane.keep, along, 0., true, &crossing)?;
        let pieces: Vec<usize> = pieces.into_iter().map(|f| f as usize).collect();
        fill_cut_points(&mut out, &pieces, mesh.vertices.len(), plane, on_plane);
        out
    };
    // A cut polygon's first piece keeps its place in the list and its
    // other pieces are added at the end.
    let whole = source.iter().copied();
    let pieces: Vec<usize> = whole.chain(mesh.faces.len()..cut.faces.len()).collect();
    let gone = far_side(&cut, &pieces, plane, on_plane);
    let kept = whole_faces(&cut, |f| !gone.contains(&f));
    let mut face_map = vec![None; cut.faces.len()];
    for (i, k) in kept.iter().enumerate() {
        face_map[k.source] = Some(i as u32);
    }
    let left: Vec<usize> = pieces
        .iter()
        .filter_map(|&f| face_map[f].map(|i| i as usize))
        .collect();
    if left.is_empty() && !source.is_empty() {
        return Err(NOTHING_KEPT.into());
    }
    let (out, mut point_map) = subset(&cut, &kept, &crate::duplicate::loose_points(&cut))?;
    face_map.truncate(mesh.faces.len());
    point_map.truncate(mesh.vertices.len());
    Ok(Sliced {
        mesh: out,
        source: left,
        face_map,
        point_map,
    })
}

/// `mesh` with the points of `source` that are all but on the plane put
/// exactly on it, so the cut runs through them and the seam welds.
fn flattened(mesh: &Mesh, source: &[usize], plane: SlicePlane, on_plane: f64) -> Mesh {
    let mut out = mesh.clone();
    for &f in source {
        for &v in &mesh.faces[f].vertices {
            let p = mesh.vertices[v as usize];
            let depth = plane.depth(p);
            if depth != 0. && depth.abs() <= on_plane {
                out.vertices[v as usize] = p - plane.keep * depth;
            }
        }
    }
    out
}

/// Gives the points a cut added (from index `first` on) what the edges they
/// split carry: weights, morphs, the other point maps and the edges' sets.
/// The cutter itself only carries the polygons' and corners' data.
fn fill_cut_points(
    mesh: &mut Mesh,
    pieces: &[usize],
    first: usize,
    plane: SlicePlane,
    on_plane: f64,
) {
    // In the pieces a new point's old neighbours off the plane are the two
    // ends of the edge it split.
    let mut ends: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for &f in pieces {
        for (a, b) in mesh.element_spans(f) {
            for (new, old) in [(a, b), (b, a)] {
                let off = plane.depth(mesh.vertices[old as usize]).abs() > on_plane;
                if new as usize >= first && (old as usize) < first && off {
                    ends.entry(new).or_default().insert(old);
                }
            }
        }
    }
    for (new, ends) in ends {
        let [a, b] = ends.into_iter().collect::<Vec<_>>()[..] else {
            continue;
        };
        let at = |v: u32| mesh.vertices[v as usize];
        let t = at(a).distance(at(new)) / at(a).distance(at(b));
        let sources = [(a, 1. - t), (b, t)];
        // An absolute morph holds places: a point without one is at rest.
        let mut places = Vec::new();
        for name in &mesh.attributes.absolute_morphs {
            let map = &mesh.attributes.relative_morphs[name];
            if map.contains_key(&a) || map.contains_key(&b) {
                let place = |v: u32| map.get(&v).copied().unwrap_or(at(v));
                places.push((name.clone(), place(a).lerp(place(b), t)));
            }
        }
        crate::polygons::cdt_triangulate::blend_point_data(mesh, new, &sources);
        for (name, place) in places {
            if let Some(map) = mesh.attributes.relative_morphs.get_mut(&name) {
                map.insert(new, place);
            }
        }
        for set in mesh.attributes.edge_sets.values_mut() {
            if set.remove(&(a.min(b), a.max(b))) {
                set.extend([(a, new), (b, new)]);
            }
        }
    }
}

/// Which of `pieces` are on the side that goes.
fn far_side(mesh: &Mesh, pieces: &[usize], plane: SlicePlane, on_plane: f64) -> BTreeSet<usize> {
    let mut gone = BTreeSet::new();
    let mut lying = Vec::new();
    for &f in pieces {
        let (near, far) = plane.reach(mesh, f);
        if near <= on_plane && far <= on_plane {
            lying.push(f);
        } else if far > on_plane && (near <= on_plane || (far > near && !mesh.is_polyline(f))) {
            gone.insert(f);
        }
    }
    if !lying.is_empty() && !gone.is_empty() {
        let lids = far_lids(mesh, pieces, &lying, &gone, plane);
        gone.extend(lids);
    }
    gone
}

/// The polygons `lying` in the plane that close the part that goes. Each
/// connected patch of them goes with the polygons round it; where both
/// sides touch it, a polygon belongs to the side it has its back to.
fn far_lids(
    mesh: &Mesh,
    pieces: &[usize],
    lying: &[usize],
    gone: &BTreeSet<usize>,
    plane: SlicePlane,
) -> Vec<usize> {
    let mut on_edge: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for &f in pieces {
        for (a, b) in mesh.element_spans(f) {
            on_edge.entry((a.min(b), a.max(b))).or_default().push(f);
        }
    }
    let flat: BTreeSet<usize> = lying.iter().copied().collect();
    let mut seen = BTreeSet::new();
    let mut lids = Vec::new();
    for &start in lying {
        if !seen.insert(start) {
            continue;
        }
        let (mut near, mut far) = (false, false);
        let mut patch = vec![start];
        let mut next = 0;
        while let Some(&f) = patch.get(next) {
            next += 1;
            for (a, b) in mesh.element_spans(f) {
                for &g in &on_edge[&(a.min(b), a.max(b))] {
                    if !flat.contains(&g) {
                        far |= gone.contains(&g);
                        near |= !gone.contains(&g);
                    } else if seen.insert(g) {
                        patch.push(g);
                    }
                }
            }
        }
        if far {
            let closes_far = |f: &usize| !near || mesh.normal(*f).dot(plane.keep) > 0.;
            lids.extend(patch.into_iter().filter(closes_far));
        }
    }
    lids
}

/// Cuts the active mesh of `scene` along `plane`, keeps its selection on
/// what is left, and returns the polygons to copy.
pub(crate) fn slice_active(
    scene: &mut Scene,
    source: &[usize],
    plane: SlicePlane,
) -> Result<Vec<usize>> {
    let mesh = &scene.active().ok_or("Select a mesh")?.mesh;
    let sliced = slice_source(mesh, source, plane)?;
    let point = |v: u32| sliced.point_map.get(v as usize).copied().flatten();
    let s = &mut scene.selection;
    s.vertices = s.vertices.iter().filter_map(|&v| point(v)).collect();
    s.edges = s
        .edges
        .iter()
        .filter_map(|&(a, b)| Some((point(a)?, point(b)?)))
        .collect();
    let mut faces: Vec<u32> = if s.mode == Mode::Polygon && !s.faces.is_empty() {
        // Every piece of a selected polygon stays selected.
        sliced.source.iter().map(|&f| f as u32).collect()
    } else {
        let slot = |&f: &u32| sliced.face_map.get(f as usize).copied().flatten();
        s.faces.iter().filter_map(slot).collect()
    };
    faces.sort_unstable();
    s.faces = faces.into();
    scene.active_mut().ok_or("Select a mesh")?.mesh = sliced.mesh.into();
    Ok(sliced.source)
}

/// Whether a Mirror step in `scene` has Slice at Plane on.
pub(crate) fn has_mirror_slice(scene: &Scene) -> bool {
    let mut ops = (scene.items.iter())
        .filter_map(|i| i.mesh_stack.as_ref())
        .flat_map(|s| s.ops.iter());
    ops.any(|o| o.kind.type_id() == "mirror.clone.item" && o.kind.values()["slice"] == true)
}
