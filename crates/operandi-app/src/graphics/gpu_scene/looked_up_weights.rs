//! Which item's weights the graphics card looks up by point number
//! (gpu/point_values.rs), and the list it looks them up in: the falloff's
//! (FS-01), or those of the weight map being edited (HT-5).
//!
//! A weight map's colours used to be carried by the corners, so each step of
//! a weight brush or tool built and sent the whole mesh again. The card holds
//! one list, so it goes to the one item being edited; the other meshes that
//! have the map carry their weights as before.
use super::{Resident, Shared, Tints};
use crate::gpu::point_values::PointValues;
use operandi_core::{Item, Scene};

/// The item whose corners name their points for the card to look up.
pub(crate) fn listed_item() -> Option<u64> {
    super::TINTS.with(|c| {
        let shown = c.borrow();
        shown.falloff.or(shown.looked_up)
    })
}

impl Resident {
    /// `Tints::looked_up`: the item whose weights in the map `shown` names
    /// are looked up.
    ///
    /// `active` becomes it when its mesh has to be built again anyway, for
    /// weights that changed or a map that wasn't drawn, so turning to
    /// looking up costs no build of its own. It stays the one until another
    /// mesh's weights are edited. A falloff has the list to itself, and
    /// distortion colours have no room beside a point's number.
    pub(crate) fn weights_looked_up(
        &self,
        active: Option<&Item>,
        scene: &Scene,
        shown: &Tints,
    ) -> Option<u64> {
        #[cfg(test)]
        if CARRIED.get() {
            return None;
        }
        let name = shown.weights.as_ref()?;
        if shown.falloff.is_some() || shown.distortion {
            return None;
        }
        if let Some(item) = active.filter(|item| self.weights_need_build(item, name)) {
            return Some(item.id);
        }
        let id = self.point_values.weighed()?;
        let stays = |item: &Item| {
            let entry = self.items.get(&id);
            entry.is_some_and(|e| e.key.tints.looked_up.is_some())
                && (item.mesh.is_packed() || has_map(item, name))
        };
        scene.item(id).is_some_and(stays).then_some(id)
    }

    /// Whether `item`, which has the weight map `name`, is drawn with other
    /// weights than its own.
    fn weights_need_build(&self, item: &Item, name: &str) -> bool {
        // A packed mesh isn't being edited, and reading it would open it.
        if item.mesh.is_packed() || !has_map(item, name) {
            return false;
        }
        let Some(drawn) = self.items.get(&item.id).map(|e| &e.key) else {
            return true;
        };
        let had = &drawn.tints;
        if had.looked_up.is_some()
            || had.weights.as_deref() != Some(name)
            // Gone now, so the mesh is built again.
            || had.falloff.is_some()
            || had.distortion
        {
            return true;
        }
        drawn.mesh.open().is_some_and(|old| {
            let (old, new) = (&old.attributes, &item.mesh.attributes);
            !Shared::same(old, new) && old.point_weights.get(name) != new.point_weights.get(name)
        })
    }

    /// The value per point the card looks up for `item`, the `listed_item`
    /// as it is drawn.
    ///
    /// A giant mesh whose polygons just changed still shows as it was while
    /// it is built behind the frames (`built_behind`). Its corners then name
    /// the old mesh's points, so the list made for that one stays too. So it
    /// does while the corners still ask for the other kind of weight.
    pub(crate) fn point_values(&mut self, item: Option<&Item>) -> Option<PointValues> {
        let Some(item) = item else {
            self.point_values.clear();
            return None;
        };
        let shown = super::tints().for_item(item.id);
        let drawn = self.items.get(&item.id).map(|e| &e.key);
        let old = drawn.is_some_and(|key| {
            let had = [key.tints.falloff, key.tints.looked_up];
            !key.mesh.numbered_as(item)
                || had != [None; 2] && had != [shown.falloff, shown.looked_up]
        });
        if old && let Some(last) = self.point_values.last() {
            return Some(last);
        }
        let cage = drawn
            .is_some_and(|key| key.subdivision.is_some())
            .then_some(item);
        if shown.falloff.is_some() {
            let tint = super::falloff().filter(|tint| tint.item == item.id)?;
            return Some(self.point_values.falloff(&tint, cage));
        }
        let name = super::tints().weights?;
        Some(self.point_values.weight_map(item, &name, cage))
    }
}

fn has_map(item: &Item, name: &str) -> bool {
    item.mesh.attributes.point_weights.contains_key(name)
}

#[cfg(test)]
thread_local! {
    /// Tests: corners carry their weights, as every mesh's did before.
    static CARRIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
#[path = "looked_up_weights_tests.rs"]
pub(crate) mod tests;
