//! Instancer copies drawn as wire boxes, one stroke list per Instancer
//! kept on the graphics card (Leo, 2026-12-07: "Display mit Instanzern ist
//! etwas lahm"). Before, every boxed copy added its twelve strokes to the
//! frame's overlay, so 20,000 copies rebuilt, hashed and uploaded 240,000
//! strokes every frame (10 fps). Now each Instancer's boxes are built only
//! when a copy's placement, size or colour changes, and a still or
//! orbiting view only sends the card a key.
use crate::Color32;
use crate::gpu_scene::EdgeVertex;
use glam::DMat4;
use std::collections::BTreeMap;
use std::hash::Hasher;
use std::sync::Arc;

/// One frame's boxed copies, gathered per Instancer, and the stroke lists
/// built from earlier frames.
#[derive(Clone, Default)]
pub(crate) struct ReplicaBoxes {
    /// This frame's boxes: per (Instancer, colour), the hash of every
    /// copy's box so far and the boxes themselves.
    pending: BTreeMap<(u64, u32), Pending>,
    /// Built lists: per (Instancer, colour), the key they were built for
    /// and their strokes.
    built: BTreeMap<(u64, u32), Built>,
}

/// A built list: the key it was built for and its strokes.
type Built = (u64, Arc<Vec<EdgeVertex>>);

#[derive(Clone, Default)]
struct Pending {
    hash: operandi_core::fxhash::FxHasher,
    boxes: Vec<((glam::DVec3, glam::DVec3), DMat4)>,
}

/// One list for the graphics card: its id, key (generation) and strokes.
pub(crate) type BoxList = (u64, u64, Arc<Vec<EdgeVertex>>);

impl ReplicaBoxes {
    /// Copy box: Instancer `rep`'s copy with `bounds` placed by `matrix`,
    /// in `color`.
    pub(crate) fn add(
        &mut self,
        rep: u64,
        bounds: Option<(glam::DVec3, glam::DVec3)>,
        matrix: DMat4,
        color: Color32,
    ) {
        let Some(bounds) = bounds else {
            return;
        };
        let p = self
            .pending
            .entry((rep, u32::from_le_bytes(color.to_array())))
            .or_default();
        for v in bounds
            .0
            .to_array()
            .into_iter()
            .chain(bounds.1.to_array())
            .chain(matrix.to_cols_array())
        {
            p.hash.write_u64(v.to_bits());
        }
        p.boxes.push((bounds, matrix));
    }

    /// The frame's lists: each reused when its copies are as before, else
    /// built anew. Lists of Instancers with no boxed copy this frame stay
    /// built for a later frame or another view (`retain`).
    pub(crate) fn finish(&mut self) -> Vec<BoxList> {
        let mut out = Vec::with_capacity(self.pending.len());
        for ((rep, color), p) in std::mem::take(&mut self.pending) {
            let key = p.hash.finish() ^ u64::from(color).rotate_left(17);
            let entry = self.built.get(&(rep, color));
            let strokes = match entry {
                Some((k, strokes)) if *k == key => strokes.clone(),
                _ => {
                    let mut strokes = Vec::with_capacity(p.boxes.len() * 12 * 6);
                    let c = Color32::from_rgba_premultiplied(
                        color.to_le_bytes()[0],
                        color.to_le_bytes()[1],
                        color.to_le_bytes()[2],
                        color.to_le_bytes()[3],
                    );
                    for (bounds, matrix) in &p.boxes {
                        super::box_strokes(Some(*bounds), *matrix, c, &mut strokes);
                    }
                    let strokes = Arc::new(strokes);
                    self.built.insert((rep, color), (key, strokes.clone()));
                    strokes
                }
            };
            out.push((list_id(rep, color), key, strokes));
        }
        out
    }

    /// Forgets the lists of Instancers not in `reps` (deleted or gone from
    /// the scene).
    pub(crate) fn retain(&mut self, reps: &std::collections::BTreeSet<u64>) {
        self.built.retain(|(rep, _), _| reps.contains(rep));
        self.pending.retain(|(rep, _), _| reps.contains(rep));
    }

    /// The ids of every list still built, for the graphics card's buffers.
    pub(crate) fn ids(&self) -> std::collections::BTreeSet<u64> {
        self.built
            .keys()
            .map(|(rep, color)| list_id(*rep, *color))
            .collect()
    }
}

/// A list's id on the graphics card: the Instancer and the colour.
fn list_id(rep: u64, color: u32) -> u64 {
    let mut h = operandi_core::fxhash::FxHasher::default();
    h.write_u64(rep);
    h.write_u32(color);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn lists_are_built_once_and_rebuilt_on_change() {
        let mut boxes = ReplicaBoxes::default();
        let bounds = Some((DVec3::ZERO, DVec3::ONE));
        let add = |b: &mut ReplicaBoxes, x: f64| {
            for k in 0..3 {
                b.add(
                    7,
                    bounds,
                    DMat4::from_translation(DVec3::new(k as f64 + x, 0., 0.)),
                    Color32::WHITE,
                );
            }
        };
        add(&mut boxes, 0.);
        let first = boxes.finish();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].2.len(), 3 * 12 * 6);
        add(&mut boxes, 0.);
        let again = boxes.finish();
        assert_eq!(again[0].1, first[0].1);
        assert!(Arc::ptr_eq(&again[0].2, &first[0].2), "reused, not rebuilt");
        add(&mut boxes, 0.5);
        let moved = boxes.finish();
        assert_ne!(moved[0].1, first[0].1);
        assert!(!Arc::ptr_eq(&moved[0].2, &first[0].2));
        assert_eq!(boxes.ids().len(), 1);
        boxes.retain(&Default::default());
        assert!(boxes.ids().is_empty());
    }
}
