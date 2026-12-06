//! Built mesh shapes kept between solver starts. A solver starts again on
//! every setup change and on load; without this a convex decomposition
//! (VHACD, seconds on a big mesh) and every hull would be rebuilt each
//! time even when its points didn't change.

use std::collections::HashMap;

use rapier3d::prelude::SharedShape;

use crate::setup::{ColliderShape, hash_json};

/// Shapes by the fingerprint of their description. A hit is compared in
/// full, so two different shapes with the same fingerprint never mix.
#[derive(Default)]
pub(crate) struct ShapeCache {
    shapes: HashMap<u64, Vec<(ColliderShape, SharedShape)>>,
}

impl ShapeCache {
    /// The built shape for `shape`, building it with `build` the first time.
    /// Only mesh shapes are kept; primitives are cheaper to build than to
    /// look up. `build` returns `None` when the shape can't be built.
    pub fn get_or_build(
        &mut self,
        shape: &ColliderShape,
        build: impl FnOnce() -> Option<SharedShape>,
    ) -> Option<SharedShape> {
        if shape.primitive_volume().is_some() {
            return build();
        }
        let entries = self.shapes.entry(hash_json(shape)).or_default();
        if let Some((_, built)) = entries.iter().find(|(s, _)| s == shape) {
            return Some(built.clone());
        }
        let built = build()?;
        entries.push((shape.clone(), built.clone()));
        Some(built)
    }

    /// Forgets every shape `keep` doesn't use, so the cache holds no more
    /// than the current setup.
    pub fn retain_only<'a>(&mut self, keep: impl Iterator<Item = &'a ColliderShape>) {
        let keep: Vec<&ColliderShape> = keep.collect();
        for entries in self.shapes.values_mut() {
            entries.retain(|(s, _)| keep.contains(&s));
        }
        self.shapes.retain(|_, entries| !entries.is_empty());
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.shapes.values().map(Vec::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_is_built_once_and_primitives_never_kept() {
        let mut cache = ShapeCache::default();
        let hull = ColliderShape::ConvexHull {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let mut builds = 0;
        for _ in 0..3 {
            cache.get_or_build(&hull, || {
                builds += 1;
                Some(SharedShape::ball(1.0))
            });
        }
        assert_eq!(builds, 1);
        let ball = ColliderShape::Sphere { radius: 1.0 };
        cache.get_or_build(&ball, || Some(SharedShape::ball(1.0)));
        assert_eq!(cache.len(), 1);
        cache.retain_only([&ball].into_iter());
        assert_eq!(cache.len(), 0);
    }
}
