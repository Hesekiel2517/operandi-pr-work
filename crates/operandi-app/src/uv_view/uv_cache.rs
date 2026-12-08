//! What the UV view draws, worked out once per mesh version instead of on
//! every frame. A user's ~486k-quad mesh made every pointer move in the UV
//! layout take seconds (2026-12-02): each frame rebuilt the UV polygons,
//! the seam map and the overlays from scratch.
//!
//! Entries are keyed on the item, its mesh's content stamp
//! (`MeshSlot::stamp`, which changes on every edit) and the map, so a hit
//! always holds exactly what recomputing would. The overlays (Overlap,
//! Distortion, Flipped) and the coverage figure are worked out the first
//! time a frame asks for them. The memo is per thread, like core's
//! topology memo, so tests running side by side never share it.
use super::*;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

/// Which mesh version and map an entry describes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct UvKey {
    pub item: u64,
    pub stamp: u64,
    pub map: String,
}

/// One mesh version's UV map, ready to draw and pick.
pub(super) struct UvData {
    pub key: UvKey,
    faces: operandi_core::shared::WeakShared<Vec<operandi_core::Face>>,
    pub geometry: UvGeometry,
    /// Each polygon's UV bounds (low, high), in `geometry.polygons` order.
    pub bounds: Vec<(DVec2, DVec2)>,
    overlap: OnceCell<Vec<bool>>,
    distortion: OnceCell<Vec<Color32>>,
    flipped: OnceCell<Vec<bool>>,
    coverage: OnceCell<f64>,
    point_copies: OnceCell<Vec<(u32, DVec2)>>,
    /// The GPU layers made from this version (uv_layers.rs).
    pub gpu: super::uv_layers::GpuLayers,
}

impl UvData {
    fn new(key: UvKey, mesh: &operandi_core::Mesh) -> Self {
        let geometry = uv_geometry(mesh, &key.map);
        let bounds: Vec<(DVec2, DVec2)> = geometry
            .polygons
            .iter()
            .map(|(_, _, q)| super::uv_patch::bounds(q))
            .collect();
        Self {
            key,
            faces: mesh.faces.downgrade(),
            geometry,
            bounds,
            overlap: OnceCell::new(),
            distortion: OnceCell::new(),
            flipped: OnceCell::new(),
            coverage: OnceCell::new(),
            point_copies: OnceCell::new(),
            gpu: Default::default(),
        }
    }

    fn patch(&mut self, key: &UvKey, mesh: &operandi_core::Mesh) -> bool {
        if self.key.item != key.item
            || self.key.map != key.map
            || !self.faces.is(&mesh.faces)
            || self
                .geometry
                .patch_rows(mesh, &key.map, &mut self.bounds)
                .is_none()
        {
            return false;
        }
        self.key.stamp = key.stamp;
        self.overlap.take();
        self.distortion.take();
        self.flipped.take();
        self.coverage.take();
        self.point_copies.take();
        self.gpu = Default::default();
        true
    }

    pub fn point_copies(&self) -> &[(u32, DVec2)] {
        self.point_copies
            .get_or_init(|| super::uv_partners::point_copies(&self.geometry))
    }

    /// UVV-02: per polygon, whether its UVs overlap another polygon's.
    pub fn overlap(&self) -> &[bool] {
        self.overlap
            .get_or_init(|| overlapping(&self.geometry.polygons))
    }

    /// UVV-03: per polygon, its distortion colour. `mesh` must be the mesh
    /// this entry was made from (the caller looked it up by the same key).
    pub fn distortion(&self, mesh: &operandi_core::Mesh) -> &[Color32] {
        self.distortion
            .get_or_init(|| distortion_colours(mesh, &self.geometry.polygons))
    }

    /// UVT-110: per polygon, whether its UVs wind clockwise.
    pub fn flipped(&self) -> &[bool] {
        self.flipped.get_or_init(|| {
            self.geometry
                .polygons
                .iter()
                .map(|(_, _, q)| {
                    let area: f64 = (0..q.len())
                        .map(|i| q[i].perp_dot(q[(i + 1) % q.len()]))
                        .sum();
                    area < 0.
                })
                .collect()
        })
    }

    /// UVT-111: the share of the 0-1 tile under UV polygons.
    pub fn coverage(&self) -> f64 {
        *self
            .coverage
            .get_or_init(|| coverage(&self.geometry.polygons))
    }

    /// The polygons (indices into `geometry.polygons`) whose UV bounds
    /// meet the UV box `lo..hi`: what a view showing that box can see.
    pub fn visible(&self, lo: DVec2, hi: DVec2) -> impl Iterator<Item = usize> + '_ {
        self.bounds
            .iter()
            .enumerate()
            .filter(move |(_, (a, b))| a.x <= hi.x && b.x >= lo.x && a.y <= hi.y && b.y >= lo.y)
            .map(|(k, _)| k)
    }
}

thread_local! {
    /// The last entry asked for. One is enough: the UV views all show the
    /// active mesh's map, and a new mesh version replaces the old one.
    static LAST: RefCell<Option<Rc<UvData>>> = const { RefCell::new(None) };
}

/// The UV data of `item`'s mesh in `map`, from the memo when the mesh hasn't
/// changed since it was made.
pub(super) fn uv_data(item: &operandi_core::Item, map: &str) -> Rc<UvData> {
    let key = UvKey {
        item: item.id,
        stamp: item.mesh.stamp(),
        map: map.to_owned(),
    };
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some(hit) = last.as_ref().filter(|d| d.key == key) {
            return hit.clone();
        }
        if let Some(entry) = last.as_mut()
            && let Some(data) = Rc::get_mut(entry)
            && data.patch(&key, &item.mesh)
        {
            return entry.clone();
        }
        let made = Rc::new(UvData::new(key, &item.mesh));
        *last = Some(made.clone());
        made
    })
}
