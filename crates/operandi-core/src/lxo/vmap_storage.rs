//! Where LXO's absolute morphs live on a mesh, in one place for both
//! directions.
//!
//! On main, an absolute morph is a typed map of kind `absolute_position3`
//! (stored positions, a missing point at its base position, MRF C8). The
//! morph maps build moves them into `relative_morphs`, named in
//! `absolute_morphs`; this file is what changes when it lands.
use crate::{Mesh, TypedMap};
use glam::DVec3;
use std::collections::BTreeMap;

const ABSOLUTE_KIND: &str = "absolute_position3";

/// Stores an absolute morph read from a file (`SPOT`).
pub(super) fn put_absolute_morph(mesh: &mut Mesh, name: &str, values: BTreeMap<u32, DVec3>) {
    let map = mesh
        .attributes
        .typed_maps
        .entry(name.to_owned())
        .or_insert_with(|| TypedMap {
            kind: ABSOLUTE_KIND.into(),
            dimension: 3,
            zero_default: false,
            points: BTreeMap::new(),
            corners: Vec::new(),
        });
    for (v, p) in values {
        map.points.insert(v, p.to_array().to_vec());
    }
}

/// The mesh's absolute morph `name`: each stored point's position. `None`
/// when `name` isn't an absolute morph.
pub(super) fn absolute_morph(mesh: &Mesh, name: &str) -> Option<BTreeMap<u32, DVec3>> {
    let map = mesh.attributes.typed_maps.get(name)?;
    (map.kind == ABSOLUTE_KIND).then(|| {
        map.points
            .iter()
            .map(|(&v, p)| (v, DVec3::new(p[0], p[1], p[2])))
            .collect()
    })
}

/// Whether the absolute morph `name` also holds per-corner positions,
/// which LXO can't carry (LXV-Q02).
pub(super) fn absolute_has_corners(mesh: &Mesh, name: &str) -> bool {
    mesh.attributes
        .typed_maps
        .get(name)
        .is_some_and(|m| m.corners.iter().flatten().any(Option::is_some))
}
