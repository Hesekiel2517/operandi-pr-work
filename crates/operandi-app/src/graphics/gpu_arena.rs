//! Small items' geometry packed into shared buffers (perf task 2,
//! 2026-11-13), so a scene of thousands of separate objects draws with a
//! few draw calls instead of one per item.
//!
//! Each item still owns its block of vertices (a `Slot`): it is uploaded,
//! patched by drags and freed on its own, exactly as when every item had
//! buffers of its own. What changes is where the block lives: items smaller
//! than a quarter of a shared buffer go into the next free stretch of one,
//! so items built one after another sit side by side, and the draw code
//! (`Runs`) joins neighbouring blocks drawn the same way into one call.
//! Bigger items keep buffers of their own (`Store::Own`); they cost one call
//! each anyway.
//!
//! A small item's fill stored by corner numbers (`Store::SharedIndexed`)
//! shares the same way: its distinct corners in one shared buffer and its
//! numbers in another (`Arena::with_numbers`), the numbers counted from
//! the corner buffer's start, so neighbours still join into one call.
use crate::gpu_chunks::VertexChunks;
use egui_wgpu::wgpu;
use std::ops::Range;

/// Bytes per shared buffer.
const CHUNK_BYTES: u64 = 64 << 20;

/// Where an item's block is: shared buffer `chunk`, vertices
/// `first..first + count`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub chunk: u32,
    pub first: u32,
    pub count: u32,
}

/// Shared vertex buffers of one layout, `stride` bytes a vertex.
pub struct Arena {
    label: &'static str,
    stride: u64,
    /// The shared buffers, each with the vertices it holds; `None` for one
    /// given back to the graphics card once its last block was released
    /// (`release`). A block names its buffer by its place here, so a place
    /// is never removed, only filled again.
    chunks: Vec<Option<(wgpu::Buffer, u32)>>,
    /// Free stretches: (chunk, first, count).
    free: Vec<Slot>,
    /// How far each chunk has been handed out.
    used: Vec<u32>,
    /// How many blocks of each chunk are in use.
    live: Vec<u32>,
    usage: wgpu::BufferUsages,
    /// Shared buffers of corner numbers (`u32`), for fills stored that
    /// way (`Store::SharedIndexed`).
    numbers: Option<Box<Arena>>,
}

/// Bytes a corner number takes.
const NUMBER_BYTES: u64 = std::mem::size_of::<u32>() as u64;

impl Arena {
    pub fn new(label: &'static str, stride: u64) -> Self {
        Self {
            label,
            stride,
            chunks: Vec::new(),
            free: Vec::new(),
            used: Vec::new(),
            live: Vec::new(),
            usage: wgpu::BufferUsages::VERTEX,
            numbers: None,
        }
    }
    /// Shared buffers that also take fills stored by corner numbers.
    pub fn with_numbers(label: &'static str, stride: u64) -> Self {
        Self {
            numbers: Some(Box::new(Self {
                usage: wgpu::BufferUsages::INDEX,
                ..Self::new("Operandi shared fill numbers", NUMBER_BYTES)
            })),
            ..Self::new(label, stride)
        }
    }
    /// Every allocation has retired. Release whole pools in one pass,
    /// including index buffers, without rebuilding the per-block free list.
    pub(super) fn clear(&mut self) {
        self.chunks.clear();
        self.free.clear();
        self.used.clear();
        self.live.clear();
        if let Some(numbers) = &mut self.numbers {
            numbers.clear();
        }
    }

    /// Vertices a shared buffer holds: whole triangles and strokes.
    fn capacity(&self, device: &wgpu::Device) -> u32 {
        crate::gpu_chunks::vertices_per_chunk(
            self.stride,
            CHUNK_BYTES.min(device.limits().max_buffer_size),
        )
    }
    /// A block of `count` vertices, or `None` when the item is too big to
    /// share (a quarter of a buffer or more).
    fn alloc(&mut self, device: &wgpu::Device, count: u32) -> Option<Slot> {
        let capacity = self.capacity(device);
        if count == 0 || count >= capacity / 4 {
            return None;
        }
        // The same size freed earlier first (a rebuilt item), then any
        // stretch big enough, then the end of the last buffer.
        let fit = self
            .free
            .iter()
            .position(|s| s.count == count)
            .or_else(|| self.free.iter().position(|s| s.count > count));
        if let Some(i) = fit {
            let s = self.free[i];
            if s.count == count {
                self.free.swap_remove(i);
            } else {
                self.free[i] = Slot {
                    chunk: s.chunk,
                    first: s.first + count,
                    count: s.count - count,
                };
            }
            self.live[s.chunk as usize] += 1;
            return Some(Slot { count, ..s });
        }
        // The end of the last buffer made, while it has room; otherwise a
        // new buffer.
        let last = self
            .chunks
            .len()
            .checked_sub(1)
            .filter(|&i| self.chunks[i].is_some() && capacity - self.used[i] >= count);
        let chunk = match last {
            Some(i) => i,
            None => self.new_chunk(device, capacity),
        };
        let first = self.used[chunk];
        self.used[chunk] += count;
        self.live[chunk] += 1;
        Some(Slot {
            chunk: chunk as u32,
            first,
            count,
        })
    }
    /// A new shared buffer of `capacity` vertices, and its place.
    fn new_chunk(&mut self, device: &wgpu::Device, capacity: u32) -> usize {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(self.label),
            size: u64::from(capacity) * self.stride,
            usage: self.usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.chunks.push(Some((buffer, capacity)));
        self.used.push(0);
        self.live.push(0);
        self.chunks.len() - 1
    }
    /// Give a block back. A buffer whose last block this was goes back to
    /// the graphics card: kept, the buffers of a scene's heavy form stayed
    /// on the card after every item had left it (8.5 GB of a 12 GB card
    /// held with nothing drawn but boxes, so the boxes never had room to
    /// come back; tester report 2026-12-04).
    fn release(&mut self, slot: Slot) {
        if slot.count == 0 {
            return;
        }
        let chunk = slot.chunk as usize;
        let Some(live) = self.live.get_mut(chunk) else {
            return;
        };
        *live = live.saturating_sub(1);
        if *live > 0 {
            self.free.push(slot);
            return;
        }
        self.free.retain(|s| s.chunk != slot.chunk);
        if chunk + 1 == self.chunks.len() {
            // The last place goes with its buffer, and any emptied places
            // before it, so the list doesn't grow for ever.
            while self
                .chunks
                .last()
                .is_some_and(|c| c.is_none() || self.live.last() == Some(&0))
            {
                self.chunks.pop();
                self.used.pop();
                self.live.pop();
            }
        } else {
            self.chunks[chunk] = None;
            self.used[chunk] = 0;
        }
    }
    /// Shared buffer `chunk`, while the card holds it.
    fn chunk(&self, chunk: u32) -> Option<&(wgpu::Buffer, u32)> {
        self.chunks.get(chunk as usize)?.as_ref()
    }
    /// How many shared buffers the card holds for this arena (tests).
    #[cfg(test)]
    fn buffers(&self) -> usize {
        self.chunks.iter().flatten().count()
    }
    fn write(&self, queue: &wgpu::Queue, slot: Slot, first: u32, bytes: &[u8]) {
        let count = (bytes.len() as u64 / self.stride) as u32;
        debug_assert!(
            first + count <= slot.count,
            "a write outside the item's block"
        );
        if let Some((buffer, _)) = self.chunk(slot.chunk) {
            queue.write_buffer(buffer, u64::from(slot.first + first) * self.stride, bytes);
        }
    }
}

/// An item's vertices: a block in shared buffers, or buffers of its own.
pub enum Store {
    Shared(Slot),
    Own(VertexChunks),
    /// A small mesh's fill stored by corner numbers, in shared buffers:
    /// its distinct corners in block `corners` and its numbers in block
    /// `numbers` of the arena's number buffers. The numbers on the card
    /// count from the corner buffer's start. Never patched.
    SharedIndexed {
        corners: Slot,
        numbers: Slot,
    },
    /// A big mesh's fill stored by corner numbers (gpu_scene.rs
    /// `ItemGeometry::indices`), in pieces: each piece's distinct corners
    /// in one buffer and its triangles' corner numbers in another. Drawn
    /// through the numbers; never patched.
    Indexed(Vec<IndexedPiece>),
}

/// One piece of an indexed fill on the graphics card.
pub struct IndexedPiece {
    corners: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Its numbers among the whole fill's (where a draw range counts).
    numbers: Range<u32>,
}

/// A staging write the caller fills: vertices `.1` (counted from the
/// write's first) go into `.0` when it drops.
pub type View = (wgpu::QueueWriteBufferView, std::ops::Range<u32>);

impl Store {
    /// Staging writes for `count` vertices from `first` on, pushed to
    /// `out`, for the caller to pack straight into (no copy of its own).
    /// `None` when the queue can't give one (write with `write` instead).
    pub fn views(
        &self,
        arena: &Arena,
        queue: &wgpu::Queue,
        first: u32,
        count: u32,
        out: &mut Vec<View>,
    ) -> Option<()> {
        match self {
            Store::Shared(slot) => {
                debug_assert!(
                    first + count <= slot.count,
                    "a write outside the item's block"
                );
                let (buffer, _) = arena.chunk(slot.chunk)?;
                let size = wgpu::BufferSize::new(u64::from(count) * arena.stride)?;
                let view = queue.write_buffer_with(
                    buffer,
                    u64::from(slot.first + first) * arena.stride,
                    size,
                )?;
                out.push((view, 0..count));
                Some(())
            }
            Store::Own(chunks) => chunks.views(queue, first, count, out),
            Store::SharedIndexed { .. } | Store::Indexed(_) => None,
        }
    }
    /// A small fill stored by corner numbers, in the shared buffers:
    /// `corners` (a vertex list's bytes) and `numbers` into them. `None`
    /// when the arena has no room for it to share (too big, or it keeps
    /// no numbers): `indexed` stores it instead.
    pub fn shared_indexed(
        arena: &mut Arena,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        corners: &[u8],
        numbers: &[u32],
    ) -> Option<Self> {
        let count = (corners.len() as u64 / arena.stride) as u32;
        let slot = arena.alloc(device, count)?;
        let shared = arena.numbers.as_deref_mut();
        let Some(at) = shared.and_then(|n| {
            let at = n.alloc(device, numbers.len() as u32)?;
            let bytes: Vec<u8> = numbers
                .iter()
                .flat_map(|i| (slot.first + i).to_le_bytes())
                .collect();
            n.write(queue, at, 0, &bytes);
            Some(at)
        }) else {
            arena.release(slot);
            return None;
        };
        arena.write(queue, slot, 0, corners);
        Some(Store::SharedIndexed {
            corners: slot,
            numbers: at,
        })
    }
    /// A fill stored by corner numbers, given piece by piece: each
    /// piece's corners (a vertex list's bytes) and its numbers (u32 corner
    /// numbers into those corners, three a triangle).
    pub fn indexed(
        device: &wgpu::Device,
        label: &str,
        pieces: impl IntoIterator<Item = (Vec<u8>, Vec<u8>)>,
    ) -> Self {
        use wgpu::util::DeviceExt;
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let mut first = 0u32;
        let pieces = pieces
            .into_iter()
            .map(|(corners, indices)| {
                let count = (indices.len() / std::mem::size_of::<u32>()) as u32;
                let piece = IndexedPiece {
                    corners: buffer(&corners, wgpu::BufferUsages::VERTEX),
                    indices: buffer(&indices, wgpu::BufferUsages::INDEX),
                    numbers: first..first + count,
                };
                first += count;
                piece
            })
            .collect();
        Store::Indexed(pieces)
    }
    /// Upload `bytes` (`arena.stride` bytes a vertex).
    pub fn upload(
        arena: &mut Arena,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        bytes: &[u8],
    ) -> Self {
        let count = (bytes.len() as u64 / arena.stride) as u32;
        match arena.alloc(device, count) {
            Some(slot) => {
                arena.write(queue, slot, 0, bytes);
                Store::Shared(slot)
            }
            None => Store::Own(VertexChunks::new(
                device,
                label,
                bytes,
                arena.stride,
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            )),
        }
    }
    /// Overwrite vertices from `first` on (a drag patch).
    pub fn write(&self, arena: &Arena, queue: &wgpu::Queue, first: u32, bytes: &[u8]) {
        match self {
            Store::Shared(slot) => arena.write(queue, *slot, first, bytes),
            Store::Own(chunks) => chunks.write(queue, first, bytes),
            Store::SharedIndexed { .. } | Store::Indexed(_) => {
                debug_assert!(false, "an indexed fill is never patched")
            }
        }
    }
    /// Give a shared block back (the item was rebuilt or left the view).
    pub fn release(self, arena: &mut Arena) {
        match self {
            Store::Shared(slot) => arena.release(slot),
            Store::SharedIndexed { corners, numbers } => {
                arena.release(corners);
                if let Some(shared) = arena.numbers.as_deref_mut() {
                    shared.release(numbers);
                }
            }
            Store::Own(_) | Store::Indexed(_) => {}
        }
    }
}

/// What one draw call draws from.
#[derive(Clone, Copy)]
enum Source<'a> {
    /// Vertices of shared buffer `.0`.
    Shared(u32, &'a wgpu::Buffer),
    Own(&'a VertexChunks),
    /// Corner numbers in shared number buffer `.2`, naming corners of
    /// shared buffer `.0`.
    SharedIndexed(u32, &'a wgpu::Buffer, u32, &'a wgpu::Buffer),
    /// The pieces of a fill stored by corner numbers.
    Indexed(&'a [IndexedPiece]),
}

/// One draw call: vertices `range` of `source`, with look bind group
/// `look` (group 1) and placement `placement` (group 3).
struct Run<'a> {
    instance: u32,
    look: Option<&'a wgpu::BindGroup>,
    placement: &'a wgpu::BindGroup,
    source: Source<'a>,
    range: Range<u32>,
}

/// The draw calls of one pass, in drawing order; neighbouring blocks of the
/// same shared buffer drawn with the same bind groups become one call.
#[derive(Default)]
pub struct Runs<'a> {
    runs: Vec<Run<'a>>,
}

impl<'a> Runs<'a> {
    /// Draw vertices `range` of `store`, `range` counted from its start.
    pub fn push(
        &mut self,
        arena: &'a Arena,
        store: &'a Store,
        range: Range<u32>,
        look: Option<&'a wgpu::BindGroup>,
        placement: &'a wgpu::BindGroup,
    ) {
        self.push_material(arena, store, range, look, placement, 0);
    }
    /// The first instance selects a uniform material without adding a vertex
    /// attribute. Only neighbours using that same material can share a call.
    pub fn push_material(
        &mut self,
        arena: &'a Arena,
        store: &'a Store,
        range: Range<u32>,
        look: Option<&'a wgpu::BindGroup>,
        placement: &'a wgpu::BindGroup,
        instance: u32,
    ) {
        if range.is_empty() {
            return;
        }
        let (source, range) = match store {
            Store::Shared(slot) => {
                let Some((buffer, _)) = arena.chunk(slot.chunk) else {
                    return;
                };
                (
                    Source::Shared(slot.chunk, buffer),
                    slot.first + range.start..slot.first + range.end.min(slot.count),
                )
            }
            Store::Own(chunks) => (Source::Own(chunks), range),
            Store::SharedIndexed { corners, numbers } => {
                let shared = arena.numbers.as_deref();
                let Some(((corner_buffer, _), (number_buffer, _))) = arena
                    .chunk(corners.chunk)
                    .zip(shared.and_then(|n| n.chunk(numbers.chunk)))
                else {
                    return;
                };
                (
                    Source::SharedIndexed(
                        corners.chunk,
                        corner_buffer,
                        numbers.chunk,
                        number_buffer,
                    ),
                    numbers.first + range.start..numbers.first + range.end.min(numbers.count),
                )
            }
            Store::Indexed(pieces) => (Source::Indexed(pieces), range),
        };
        if let Some(last) = self.runs.last_mut()
            && last.instance == instance
            && same_buffers(last.source, source)
            && last.range.end == range.start
            && same(last.look, look)
            && std::ptr::eq(last.placement, placement)
        {
            last.range.end = range.end;
            return;
        }
        self.runs.push(Run {
            instance,
            look,
            placement,
            source,
            range,
        });
    }
    /// How many draw calls `draw` makes (tests).
    #[cfg(test)]
    pub fn calls(&self) -> usize {
        self.runs.len()
    }
    /// Make the draw calls, with the pipeline and the other groups set.
    pub fn draw(self, pass: &mut wgpu::RenderPass<'_>, look_slot: u32, placement_slot: u32) {
        self.draw_runs(pass, look_slot, placement_slot, None);
    }
    /// `draw`, each call drawing `instances` (Instancer copies drawn by
    /// instancing, their list in vertex slot 1; instance_draw.rs).
    pub fn draw_instances(
        self,
        pass: &mut wgpu::RenderPass<'_>,
        look_slot: u32,
        placement_slot: u32,
        instances: Range<u32>,
    ) {
        self.draw_runs(pass, look_slot, placement_slot, Some(instances));
    }

    fn draw_runs(
        self,
        pass: &mut wgpu::RenderPass<'_>,
        look_slot: u32,
        placement_slot: u32,
        instances: Option<Range<u32>>,
    ) {
        let mut bound: Option<u32> = None;
        let mut numbers_bound: Option<u32> = None;
        let mut look_bound: Option<&wgpu::BindGroup> = None;
        let mut placement_bound: Option<&wgpu::BindGroup> = None;
        for run in self.runs {
            if let Some(look) = run.look
                && !look_bound.is_some_and(|b| std::ptr::eq(b, look))
            {
                pass.set_bind_group(look_slot, look, &[]);
                look_bound = Some(look);
            }
            if !placement_bound.is_some_and(|b| std::ptr::eq(b, run.placement)) {
                pass.set_bind_group(placement_slot, run.placement, &[]);
                placement_bound = Some(run.placement);
            }
            let instance = instances.clone().unwrap_or(run.instance..run.instance + 1);
            match run.source {
                Source::Shared(chunk, buffer) => {
                    if bound != Some(chunk) {
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        bound = Some(chunk);
                    }
                    pass.draw(run.range, instance);
                    crate::graphics::draw_calls::count();
                }
                Source::Own(chunks) => {
                    chunks.draw_instance(pass, run.range, instance);
                    bound = None;
                }
                Source::SharedIndexed(chunk, corners, at, numbers) => {
                    if bound != Some(chunk) {
                        pass.set_vertex_buffer(0, corners.slice(..));
                        bound = Some(chunk);
                    }
                    if numbers_bound != Some(at) {
                        pass.set_index_buffer(numbers.slice(..), wgpu::IndexFormat::Uint32);
                        numbers_bound = Some(at);
                    }
                    pass.draw_indexed(run.range, 0, instance);
                    crate::graphics::draw_calls::count();
                }
                Source::Indexed(pieces) => {
                    draw_indexed(pass, pieces, run.range, instance);
                    (bound, numbers_bound) = (None, None);
                }
            }
        }
    }
}

/// Draw the numbers `range` (counted over the whole fill) of an indexed
/// fill, piece by piece.
fn draw_indexed(
    pass: &mut wgpu::RenderPass<'_>,
    pieces: &[IndexedPiece],
    range: Range<u32>,
    instance: Range<u32>,
) {
    for piece in pieces {
        let from = range.start.max(piece.numbers.start);
        let to = range.end.min(piece.numbers.end);
        if from >= to {
            continue;
        }
        pass.set_vertex_buffer(0, piece.corners.slice(..));
        pass.set_index_buffer(piece.indices.slice(..), wgpu::IndexFormat::Uint32);
        let first = piece.numbers.start;
        pass.draw_indexed(from - first..to - first, 0, instance.clone());
        crate::graphics::draw_calls::count();
    }
}

/// Whether two draws read the same shared buffers (so one call can make
/// both when their ranges touch).
fn same_buffers(a: Source<'_>, b: Source<'_>) -> bool {
    match (a, b) {
        (Source::Shared(a, _), Source::Shared(b, _)) => a == b,
        (Source::SharedIndexed(a, _, an, _), Source::SharedIndexed(b, _, bn, _)) => {
            (a, an) == (b, bn)
        }
        _ => false,
    }
}

fn same(a: Option<&wgpu::BindGroup>, b: Option<&wgpu::BindGroup>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_reused_and_neighbours_draw_together() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            println!("no graphics device");
            return;
        };
        let (device, queue) = (&state.device, &state.queue);
        let mut arena = Arena::new("test", 44);
        let bytes = |n: usize| vec![1u8; n * 44];
        let a = Store::upload(&mut arena, device, queue, "a", &bytes(30));
        let b = Store::upload(&mut arena, device, queue, "b", &bytes(60));
        let (Store::Shared(sa), Store::Shared(sb)) = (&a, &b) else {
            panic!("small items share a buffer");
        };
        assert_eq!((sa.chunk, sa.first, sb.first), (0, 0, 30));
        // A rebuilt item of the same size takes its old block back.
        let sa = *sa;
        a.release(&mut arena);
        let again = Store::upload(&mut arena, device, queue, "a", &bytes(30));
        assert!(matches!(again, Store::Shared(s) if s == sa));
        // A huge item gets buffers of its own.
        let capacity = arena.capacity(device) as usize;
        let big = Store::upload(&mut arena, device, queue, "big", &bytes(capacity / 2));
        assert!(matches!(big, Store::Own(_)));
        // Neighbours with the same groups: one call; a different placement
        // or an own buffer: separate calls.
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[],
        });
        let group = |_: u8| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &group_layout,
                entries: &[],
            })
        };
        let (p, q) = (group(0), group(1));
        let mut runs = Runs::default();
        runs.push(&arena, &again, 0..30, None, &p);
        runs.push(&arena, &b, 0..60, None, &p);
        assert_eq!(runs.calls(), 1);
        runs.push(&arena, &big, 0..6, None, &p);
        runs.push(&arena, &again, 0..30, None, &q);
        assert_eq!(runs.calls(), 3);
    }

    /// A shared buffer goes back to the card with its last block, and its
    /// place is used again; one with a block left stays.
    #[test]
    fn an_emptied_buffer_goes_back_to_the_card() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            println!("no graphics device");
            return;
        };
        let (device, queue) = (&state.device, &state.queue);
        let mut arena = Arena::new("test", 44);
        // Blocks of a fifth of a buffer: five fit, the sixth starts the
        // next buffer.
        let count = arena.capacity(device) as usize / 5;
        let bytes = vec![1u8; count * 44];
        let upload = |arena: &mut Arena| Store::upload(arena, device, queue, "block", &bytes);
        let mut blocks: Vec<Store> = (0..11).map(|_| upload(&mut arena)).collect();
        assert!(blocks.iter().all(|b| matches!(b, Store::Shared(_))));
        assert_eq!(arena.buffers(), 3);
        // The first buffer's five blocks go: so does the buffer.
        for block in blocks.drain(..4) {
            block.release(&mut arena);
        }
        assert_eq!(arena.buffers(), 3, "one block left in it");
        blocks.remove(0).release(&mut arena);
        assert_eq!(arena.buffers(), 2);
        assert!(arena.free.iter().all(|s| s.chunk != 0));
        // The rest go: nothing is held.
        for block in blocks.drain(..) {
            block.release(&mut arena);
        }
        assert_eq!(arena.buffers(), 0);
        assert!(arena.free.is_empty());
        // And the arena works on.
        let again = upload(&mut arena);
        assert!(matches!(again, Store::Shared(s) if s.first == 0));
        assert_eq!(arena.buffers(), 1);
    }

    #[test]
    fn small_indexed_fills_share_buffers_and_draw_together() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            println!("no graphics device");
            return;
        };
        let (device, queue) = (&state.device, &state.queue);
        let mut arena = Arena::with_numbers("test", 44);
        let corners = |n: usize| vec![1u8; n * 44];
        let numbers = |n: u32| (0..n).collect::<Vec<u32>>();
        let mut store = |c: usize, n: u32| {
            Store::shared_indexed(&mut arena, device, queue, &corners(c), &numbers(n))
                .expect("a small fill shares")
        };
        let (a, b) = (store(8, 12), store(20, 30));
        let (
            Store::SharedIndexed {
                corners: ac,
                numbers: an,
            },
            Store::SharedIndexed {
                corners: bc,
                numbers: bn,
            },
        ) = (&a, &b)
        else {
            panic!("small indexed fills share buffers");
        };
        assert_eq!((ac.first, bc.first, an.first, bn.first), (0, 8, 0, 12));
        let plain = Store::upload(&mut arena, device, queue, "plain", &corners(30));
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[],
        });
        let p = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &group_layout,
            entries: &[],
        });
        // Neighbours by numbers: one call; plain triangles: another.
        let mut runs = Runs::default();
        runs.push(&arena, &a, 0..12, None, &p);
        runs.push(&arena, &b, 0..30, None, &p);
        assert_eq!(runs.calls(), 1);
        runs.push(&arena, &plain, 0..30, None, &p);
        assert_eq!(runs.calls(), 2);
        // Both blocks come back when the fill goes.
        let (ac, an) = (*ac, *an);
        a.release(&mut arena);
        let again = Store::shared_indexed(&mut arena, device, queue, &corners(8), &numbers(12));
        assert!(matches!(
            again,
            Some(Store::SharedIndexed { corners, numbers }) if (corners, numbers) == (ac, an)
        ));
        // An arena that keeps no numbers shares none.
        let mut bare = Arena::new("bare", 44);
        let none = Store::shared_indexed(&mut bare, device, queue, &corners(8), &numbers(12));
        assert!(none.is_none() && bare.buffers() == 0);
    }
}
