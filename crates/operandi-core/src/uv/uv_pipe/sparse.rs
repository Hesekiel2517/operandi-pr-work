//! Reuse the UV rows of a retired preview. Each buffer starts from the
//! proxy's immutable source; its face list describes every difference.
use super::*;
use crate::{Shared, uv_maps::UvRows};

type Maps = Shared<BTreeMap<String, UvRows>>;

#[derive(Debug, Default)]
pub(super) struct RowBuffers(Vec<(Maps, Arc<[usize]>)>);

impl UvProxy {
    /// For a sparse move walk the changed proxy points' incident faces.
    /// A broad deformation already visits most rows, so use the dense path.
    pub(super) fn sparse_faces(&self, moved: &[u32]) -> Option<Arc<[usize]>> {
        // At most one candidate per 64 faces, as in the view patcher.
        const SPARSE_FRACTION: usize = 64;
        let limit = (self.faces.len() / SPARSE_FRACTION).max(1);
        if moved.len() > limit {
            return None;
        }
        let around = self.mesh().point_faces();
        let mut faces = BTreeSet::new();
        for &id in moved {
            for &face in around.of(id) {
                faces.insert(self.faces[face as usize] as usize);
                if faces.len() > limit {
                    return None;
                }
            }
        }
        Some(faces.into_iter().collect())
    }

    /// Recycle only buffers with no readers. A retained preview, a staged
    /// editor or a history entry always keeps the exact rows it observed.
    pub(super) fn sparse_maps(&self, faces: &Arc<[usize]>, changed: &[bool], moved: &Mesh) -> Maps {
        let mut pool = self.row_buffers.lock().unwrap_or_else(|e| e.into_inner());
        let (mut maps, previous) = pool
            .0
            .iter()
            .position(|(m, _)| m.is_unique())
            .map(|i| pool.0.swap_remove(i))
            .unwrap_or_else(|| (self.source.uv_maps.clone(), Arc::default()));
        let source = &self.source.uv_maps[&self.map];
        let rows = maps.get_mut(&self.map).expect("proxy's source map");
        for &f in previous.iter() {
            rows[f].copy_from_slice(&source[f]);
        }
        for &f in faces.iter() {
            self.write_row(f, &mut rows[f], changed, moved);
        }
        // Double buffering also covers a renderer still reading the last
        // preview. Additional outstanding readers use ordinary copy-on-write.
        const BUFFER_COUNT: usize = 2;
        if pool.0.len() == BUFFER_COUNT {
            pool.0.remove(0);
        }
        pool.0.push((maps.clone(), faces.clone()));
        maps
    }

    pub(super) fn write_row(
        &self,
        f: usize,
        row: &mut [Option<DVec2>],
        changed: &[bool],
        moved: &Mesh,
    ) {
        for (c, &id) in self.corners[f].iter().enumerate() {
            if changed[id as usize] {
                row[c] = Some(moved.vertices[id as usize].truncate());
            }
        }
    }
}
