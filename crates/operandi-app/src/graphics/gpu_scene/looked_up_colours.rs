//! Which item's Vertex Map style colours the graphics card looks up by
//! point number (gpu/point_values.rs), and what it looks them up in.
//!
//! As a weight map's own display (looked_up_weights.rs): the style's colours
//! used to be carried by the corners, so each step of a weight brush, and
//! each other map picked, built and sent the whole mesh again. The card
//! holds one list of colours, for the item being edited; other meshes carry
//! theirs. So does a mesh whose map has values per corner, which a list by
//! point has no room for.
use super::{Mesh, Resident, Shared, Tints, VertexMap, VertexMapFill};
use crate::gpu::point_values::PointValues;
use eframe::egui::Color32;
use operandi_core::{Item, Scene};

/// What a corner's vertex-map alpha has over its polygon's mark (under an
/// unmarked polygon's 255) when its colour is a point's number, and a
/// polygon's. The marks are all multiples of 8.
pub(crate) const POINT: u8 = 1;
const POLYGON: u8 = 2;
/// Numbers a corner's three colour bytes hold.
const MOST: usize = 1 << 24;

/// Point `point`'s number, or polygon `f`'s, as a corner's vertex-map colour
/// on a polygon with `mark`.
pub(super) fn numbered(f: usize, point: Option<u32>, mark: u8) -> Color32 {
    let (number, kind) = point.map_or((f as u32, POLYGON), |v| (v, POINT));
    let [r, g, b, _] = number.to_le_bytes();
    let alpha = if mark == super::NO_MARK {
        mark - kind
    } else {
        mark + kind
    };
    Color32::from_rgba_premultiplied(r, g, b, alpha)
}

/// `mesh`'s map for `fill`, when it has one value per point.
fn by_point<'a>(mesh: &'a Mesh, fill: &VertexMapFill) -> Option<VertexMap<'a>> {
    if mesh.vertices.len().max(mesh.faces.len()) > MOST {
        return None;
    }
    let map = VertexMap::of(mesh, Some(fill));
    let by_point = matches!(
        map,
        VertexMap::Weights { corners: None, .. } | VertexMap::Colors { corners: None, .. }
    );
    by_point.then_some(map)
}

/// The colour `fill` gives each of `mesh`'s points (`VertexMap::color`).
pub(crate) fn point_colours(mesh: &Mesh, fill: &VertexMapFill) -> Option<Vec<[u8; 4]>> {
    let points = mesh.vertices.len();
    fn listed<T: Copy>(
        points: usize,
        map: Option<&std::collections::BTreeMap<u32, T>>,
        unset: Color32,
        colour: impl Fn(T) -> Color32,
    ) -> Vec<[u8; 4]> {
        let mut out = vec![unset.to_array(); points];
        for (&v, &value) in map.into_iter().flatten() {
            if let Some(to) = out.get_mut(v as usize) {
                *to = colour(value).to_array();
            }
        }
        out
    }
    match by_point(mesh, fill)? {
        VertexMap::Weights { points: map, .. } => {
            let unset = super::weight_color(0.);
            Some(listed(points, map, unset, super::weight_color))
        }
        VertexMap::Colors { points: map, .. } => {
            let unset = super::UNSET_COLOR;
            Some(listed(points, map, unset, |v| super::rgb(v.x, v.y, v.z)))
        }
        VertexMap::None | VertexMap::Typed(..) => None,
    }
}

/// Each polygon's average of its points' `colours` (`Source::average_map`).
pub(crate) fn polygon_colours(mesh: &Mesh, colours: &[[u8; 4]]) -> Vec<[u8; 4]> {
    use rayon::prelude::*;
    (mesh.faces.par_iter())
        .map(|f| {
            super::average_colour(f.vertices.iter().map(|&v| {
                let [r, g, b, _] = colours.get(v as usize).copied().unwrap_or_default();
                Color32::from_rgb(r, g, b)
            }))
            .to_array()
        })
        .collect()
}

/// The item whose corners name their points for the Vertex Map style.
pub(crate) fn listed_item() -> Option<u64> {
    super::TINTS.with(|c| c.borrow().colours_looked_up)
}

impl Resident {
    /// `Tints::colours_looked_up`: the item whose Vertex Map style colours
    /// are looked up. Chosen as `weights_looked_up` chooses: `active` when
    /// its mesh has to be built again anyway, and then until another mesh's
    /// map is edited.
    pub(crate) fn colours_looked_up(
        &self,
        active: Option<&Item>,
        scene: &Scene,
        shown: &Tints,
    ) -> Option<u64> {
        #[cfg(test)]
        if CARRIED.get() {
            return None;
        }
        let fill = shown.vertex_map.as_ref()?;
        if let Some(item) = active.filter(|item| self.colours_need_build(item, fill)) {
            return Some(item.id);
        }
        let id = self.point_colours.weighed()?;
        let stays = |item: &Item| {
            let entry = self.items.get(&id);
            entry.is_some_and(|e| e.key.tints.colours_looked_up.is_some())
                && (item.mesh.is_packed() || by_point(&item.mesh, fill).is_some())
        };
        scene.item(id).is_some_and(stays).then_some(id)
    }

    /// Whether `item`, whose map for `fill` has a value per point, is drawn
    /// with other colours than its own.
    fn colours_need_build(&self, item: &Item, fill: &VertexMapFill) -> bool {
        // A packed mesh isn't being edited, and reading it would open it.
        if item.mesh.is_packed() {
            return false;
        }
        let Some(map) = by_point(&item.mesh, fill) else {
            return false;
        };
        let Some(drawn) = self.items.get(&item.id).map(|e| &e.key) else {
            return true;
        };
        if drawn.tints.colours_looked_up.is_some() || drawn.tints.vertex_map.as_ref() != Some(fill)
        {
            return true;
        }
        drawn.mesh.open().is_some_and(|old| {
            !Shared::same(&old.attributes, &item.mesh.attributes)
                && VertexMap::of(old, Some(fill)) != map
        })
    }

    /// The colour per point the card looks up for `item`, the `listed_item`
    /// as it is drawn. While its corners still name an older mesh's points
    /// the list stays the one made for that (`point_values`).
    pub(crate) fn point_colours(&mut self, item: Option<&Item>) -> Option<PointValues> {
        let Some(item) = item else {
            self.point_colours.clear();
            return None;
        };
        let drawn = self.items.get(&item.id).map(|e| &e.key);
        if drawn.is_some_and(|key| !key.mesh.numbered_as(item))
            && let Some(last) = self.point_colours.last()
        {
            return Some(last);
        }
        let cage = drawn
            .is_some_and(|key| key.subdivision.is_some())
            .then_some(item);
        let fill = super::tints().vertex_map?;
        self.point_colours.colours(item, &fill, cage)
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: corners carry their colours, as every mesh's did before.
    static CARRIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
#[path = "looked_up_colours_tests.rs"]
mod tests;
