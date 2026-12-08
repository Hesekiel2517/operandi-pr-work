//! A big mesh's fill stored by corner numbers (`ItemGeometry::indices`),
//! made as its triangles come in: from a finished plain fill
//! (`ItemGeometry::index_fill`), or run by run while a big mesh is drawn
//! on every core (gpu_scene.rs `build_in_parallel`), so the plain fill of
//! every triangle's three corners never has to exist all at once. A
//! 48M-triangle scan's plain fill is 7.5 GB; built whole and then
//! indexed, its first frame peaked 15 GB above where it settled
//! (2026-12-03).
use crate::graphics::gpu_scene::{IndexPiece, WorldVertex};

/// Indexing must leave at most this share of the corners to be worth the
/// index list (a mesh of faceted quads keeps four of every six).
const INDEXED_SHARE: f64 = 0.7;
/// The most corners an indexed fill numbers: its numbers are `u32`, with
/// room to spare.
const MOST_CORNERS: usize = u32::MAX as usize / 2;

/// A fill indexed so far, taking triangles in order.
pub(crate) struct FillIndexer {
    /// The most corners a piece keeps (`indexed_piece`).
    most: usize,
    /// Per hash slot, the last distinct corner seen there.
    last: Vec<u32>,
    distinct: Vec<WorldVertex>,
    indices: Vec<u32>,
    pieces: Vec<IndexPiece>,
    /// Where the current piece starts in `distinct` and `indices`.
    piece_corners: u32,
    piece_indices: u32,
    /// Corners past `MOST_CORNERS`, kept plain: the fill then stays plain.
    rest: Vec<WorldVertex>,
}

/// A finished indexed fill: `ItemGeometry`'s `fill`, `indices` and
/// `index_pieces`.
pub(crate) struct Indexed {
    pub fill: Vec<WorldVertex>,
    pub indices: Vec<u32>,
    pub pieces: Vec<IndexPiece>,
}

impl FillIndexer {
    /// An empty index for about `corners` corners, `slots` hash slots (a
    /// power of two) and pieces of at most `most` corners.
    pub fn new(corners: usize, slots: usize, most: usize) -> Self {
        debug_assert!(slots.is_power_of_two());
        Self {
            most,
            last: vec![u32::MAX; slots],
            distinct: Vec::with_capacity(corners / 4),
            indices: Vec::with_capacity(corners),
            pieces: Vec::new(),
            piece_corners: 0,
            piece_indices: 0,
            rest: Vec::new(),
        }
    }

    /// Adds `fill`'s triangles (three corners each), after those already
    /// added.
    ///
    /// Corners are matched through a table of the last corner seen at
    /// each position's hash: equal corners of neighbouring polygons come
    /// close together in the list, so nearly all are found without
    /// keeping every one in a map. A corner seen in an earlier piece
    /// doesn't match (each piece's numbers name only its own corners).
    pub fn push(&mut self, fill: &[WorldVertex]) {
        let slots = self.last.len();
        for triangle in fill.chunks(3) {
            if !self.rest.is_empty() || self.indices.len() + triangle.len() > MOST_CORNERS {
                self.rest.extend_from_slice(triangle);
                continue;
            }
            // A new piece when this triangle might not fit.
            if self.distinct.len() - self.piece_corners as usize + triangle.len() > self.most {
                self.close_piece();
            }
            for v in triangle {
                let slot = &mut self.last[corner_hash(v) as usize & (slots - 1)];
                if *slot == u32::MAX
                    || *slot < self.piece_corners
                    || self.distinct[*slot as usize] != *v
                {
                    *slot = self.distinct.len() as u32;
                    self.distinct.push(*v);
                }
                self.indices.push(*slot - self.piece_corners);
            }
        }
    }

    /// Adds a run indexed on its own (`IndexedRun::of`), after what was
    /// added already: its corners and numbers are appended as they are,
    /// the numbers moved to count from the piece's first corner. Corners
    /// the run shares with those before it are stored again (a row of
    /// polygons along each run's edge), which is what a parallel build
    /// pays to index its runs on every core instead of here, one corner at
    /// a time: joining a 5-million-triangle mesh's runs took 1.2 s of its
    /// 4 s build that way (2026-12-06).
    pub fn push_run(&mut self, run: IndexedRun) {
        let fits = self.rest.is_empty()
            && self.indices.len() + run.indices.len() <= MOST_CORNERS
            && run.distinct.len() <= self.most;
        if !fits {
            // Past the limits: corner by corner, as `push` keeps them.
            let plain: Vec<WorldVertex> = (run.indices.iter())
                .map(|&i| run.distinct[i as usize])
                .collect();
            return self.push(&plain);
        }
        if self.distinct.len() - self.piece_corners as usize + run.distinct.len() > self.most {
            self.close_piece();
        }
        let base = self.distinct.len() as u32 - self.piece_corners;
        self.distinct.extend_from_slice(&run.distinct);
        self.indices.extend(run.indices.iter().map(|i| i + base));
    }

    fn close_piece(&mut self) {
        self.pieces.push(IndexPiece {
            corners: self.piece_corners..self.distinct.len() as u32,
            indices: self.piece_indices..self.indices.len() as u32,
        });
        self.piece_corners = self.distinct.len() as u32;
        self.piece_indices = self.indices.len() as u32;
    }

    /// The indexed fill, or `Err` with the index when indexing doesn't
    /// save enough (or there were too many corners): the fill then stays
    /// plain triangles (`into_plain`).
    pub fn finish(mut self) -> Result<Indexed, Box<Self>> {
        let corners = self.indices.len() + self.rest.len();
        let refused = corners == 0
            || !self.rest.is_empty()
            || self.distinct.len() as f64 > corners as f64 * INDEXED_SHARE;
        #[cfg(test)]
        tally::add(refused as usize, corners, self.distinct.len());
        if refused {
            return Err(Box::new(self));
        }
        self.close_piece();
        Ok(Indexed {
            fill: self.distinct,
            indices: self.indices,
            pieces: self.pieces,
        })
    }

    /// Every triangle's three corners in turn, as they were added.
    pub fn into_plain(mut self) -> Vec<WorldVertex> {
        self.close_piece();
        let mut out = Vec::with_capacity(self.indices.len() + self.rest.len());
        for piece in &self.pieces {
            let base = piece.corners.start as usize;
            let own = &self.indices[piece.indices.start as usize..piece.indices.end as usize];
            out.extend(own.iter().map(|&i| self.distinct[base + i as usize]));
        }
        out.extend_from_slice(&self.rest);
        out
    }
}

/// One run of a fill's triangles indexed on its own, for
/// `FillIndexer::push_run`: its distinct corners, and each triangle corner
/// as a number into them.
pub(crate) struct IndexedRun {
    distinct: Vec<WorldVertex>,
    indices: Vec<u32>,
}

impl IndexedRun {
    /// `fill`'s triangles (three corners each) indexed, corners matched
    /// as `FillIndexer::push` matches them, with `slots` hash slots at
    /// most (a power of two).
    pub fn of(fill: &[WorldVertex], slots: usize) -> Self {
        let slots = slots.min((fill.len() * RUN_SLOTS_PER_CORNER).next_power_of_two());
        let mut last = vec![u32::MAX; slots];
        let mut distinct: Vec<WorldVertex> = Vec::with_capacity(fill.len() / 4);
        let mut indices = Vec::with_capacity(fill.len());
        for v in fill {
            let slot = &mut last[corner_hash(v) as usize & (slots - 1)];
            if *slot == u32::MAX || distinct[*slot as usize] != *v {
                *slot = distinct.len() as u32;
                distinct.push(*v);
            }
            indices.push(*slot);
        }
        Self { distinct, indices }
    }

    /// The corners the run's triangles have, three each.
    pub fn corners(&self) -> usize {
        self.indices.len()
    }
}

/// Hash slots a run's table has for each of its corners (as
/// gpu_scene.rs `SLOTS_PER_CORNER`: with one, a grid's corners pushed one
/// another out).
const RUN_SLOTS_PER_CORNER: usize = 4;

/// A fill corner's position, hashed for the index's table.
fn corner_hash(v: &WorldVertex) -> u32 {
    let [x, y, z] = v.position.map(f32::to_bits);
    let h = (x.wrapping_mul(0x9E37_79B1) ^ y.rotate_left(13)).wrapping_mul(0x85EB_CA6B)
        ^ z.wrapping_mul(0xC2B2_AE35).rotate_left(7);
    // Mixed down into the low bits, which pick the slot: without this a
    // small table's slot came almost from x alone, so a grid's corners
    // one row apart pushed one another out and half were stored twice.
    let h = (h ^ (h >> 16)).wrapping_mul(0x85EB_CA6B);
    h ^ (h >> 13)
}

/// What indexing did so far, for the big-scene probe: fills, their
/// corners and the distinct ones, for fills kept indexed (`[0]`), fills
/// left plain because too few corners repeat (`[1]`) and fills never
/// tried (`[2]`: a mesh being edited).
#[cfg(test)]
pub(crate) mod tally {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static COUNTS: [[AtomicU64; 3]; 3] = [const { [const { AtomicU64::new(0) }; 3] }; 3];
    pub fn add(kind: usize, corners: usize, distinct: usize) {
        for (count, more) in COUNTS[kind].iter().zip([1, corners, distinct]) {
            count.fetch_add(more as u64, Relaxed);
        }
    }
    pub fn read() -> [[u64; 3]; 3] {
        [0, 1, 2].map(|k| [0, 1, 2].map(|n| COUNTS[k][n].load(Relaxed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Corner `k`, at a position with every bit in use, like a real
    /// mesh's (whole numbers would all hash to one slot).
    fn corner(k: f32) -> WorldVertex {
        WorldVertex {
            position: [k * 0.371 + 0.123, k * 0.017, 1.0 / (k + 3.)],
            normal: [0., 0., 1.],
            color: eframe::egui::Color32::WHITE,
            map: eframe::egui::Color32::WHITE,
            uv: [0., 0.],
            program: 0,
            tint: Default::default(),
        }
    }
    /// A strip of triangles sharing corners: (0,1,2), (1,2,3), ...
    fn strip(n: usize) -> Vec<WorldVertex> {
        (0..n)
            .flat_map(|t| (t..t + 3).map(|k| corner(k as f32)))
            .collect()
    }

    /// Triangles added run by run index as they do added at once, and
    /// expand back to the same plain fill.
    #[test]
    fn runs_index_as_the_whole_fill_does() {
        let fill = strip(1000);
        let mut whole = FillIndexer::new(fill.len(), 1 << 12, 100);
        whole.push(&fill);
        let mut runs = FillIndexer::new(fill.len(), 1 << 12, 100);
        for run in fill.chunks(3 * 37) {
            runs.push(run);
        }
        let (Ok(a), Ok(b)) = (whole.finish(), runs.finish()) else {
            panic!("a strip indexes");
        };
        assert!(a.fill == b.fill && a.indices == b.indices && a.pieces == b.pieces);
        assert!(a.pieces.len() > 1 && a.fill.len() < fill.len() / 2);
        let mut again = FillIndexer::new(0, 1 << 12, 100);
        again.push(&fill);
        assert!(again.into_plain() == fill);
    }

    /// Runs indexed on their own and joined (`push_run`) name the same
    /// triangles in the same order, in pieces no bigger than asked, and
    /// store only the corners along the runs' edges again.
    #[test]
    fn runs_indexed_apart_join_into_the_same_triangles() {
        let fill = strip(4000);
        for most in [50, 400, usize::MAX / 2] {
            let mut whole = FillIndexer::new(fill.len(), 1 << 12, most);
            whole.push(&fill);
            let mut joined = FillIndexer::new(fill.len(), 1 << 12, most);
            for run in fill.chunks(3 * 250) {
                joined.push_run(IndexedRun::of(run, 1 << 12));
            }
            let (whole, joined) = (whole.finish().ok().unwrap(), joined.finish().ok().unwrap());
            for piece in &joined.pieces {
                assert!(piece.corners.len() <= most.max(250 * 3), "{most}");
            }
            let plain = |i: &Indexed| -> Vec<WorldVertex> {
                (i.pieces.iter())
                    .flat_map(|p| {
                        let own = &i.indices[p.indices.start as usize..p.indices.end as usize];
                        own.iter().map(|&n| i.fill[(p.corners.start + n) as usize])
                    })
                    .collect()
            };
            assert_eq!(plain(&joined), fill, "{most}");
            assert_eq!(plain(&whole), fill, "{most}");
            // Two corners along each of the 15 joins, at most, stored twice.
            assert!(joined.fill.len() <= whole.fill.len() + 2 * 15 + 2, "{most}");
        }
    }

    /// A fill of corners that never repeat stays plain, unchanged.
    #[test]
    fn a_fill_without_shared_corners_stays_plain() {
        let fill: Vec<_> = (0..300).map(|k| corner(k as f32)).collect();
        let mut index = FillIndexer::new(fill.len(), 1 << 10, 1000);
        index.push(&fill[..150]);
        index.push(&fill[150..]);
        let Err(plain) = index.finish() else {
            panic!("nothing to share");
        };
        assert!(plain.into_plain() == fill);
        assert!(FillIndexer::new(0, 1 << 4, 10).finish().is_err());
    }
}
