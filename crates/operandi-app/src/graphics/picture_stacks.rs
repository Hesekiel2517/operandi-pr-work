//! The materials' pictures on the graphics card, in stacks. Pictures of one
//! size lie on top of each other in one array texture, and the fill shader
//! reads (stack, layer). A shader may only read so many textures, and every
//! draw pays for every one bound, used or not (64 separate pictures made
//! views of many items 21 to 30% slower, Mac, 2026-12-30). With stacks the
//! number bound stays [`STACKS`] however many pictures a scene has.
//!
//! [`Plan`] says where each picture goes and how big it is there. Pictures
//! of other sizes share a stack only when there are more sizes than stacks
//! (stretched: a lookup's 0..1 still covers the whole picture, so every
//! tiling mode works as before). Pictures read as plain numbers
//! (`gpu_scene/picture_reads.rs`) have stacks of their own, since a texture
//! decodes sRGB for all its layers or for none. When all of them together would take more
//! memory than the pictures' share of the card, the big ones are halved
//! until they fit.
use crate::gpu_scene::{GpuMaterials, ImageData, MAX_IMAGE_SIDE};
use crate::material_gpu::{mip_chain, mip_pixel};
use egui_wgpu::wgpu;
use operandi_core::shader_wgsl::STACKS;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// The most one stack takes. DirectX 12 promises a texture of 2 GB only on
/// a card with 8 GB, and remaking a stack holds it twice for a moment.
const STACK_BYTES: u64 = 1 << 30;
/// The pictures' share of what the viewport may use on the card, in fifths;
/// the rest is for the meshes.
const SHARE: u64 = 2;
/// The pictures' share on a card that doesn't say what it has.
const UNKNOWN_BUDGET: u64 = 2 << 30;
/// Pictures are never halved below this side.
const LEAST_SIDE: u32 = 64;
/// More sizes than this are rounded to powers of two before being matched.
const MANY_SIZES: usize = 64;
/// Pixels made ready and sent before waiting for the card to take them.
const BATCH_BYTES: u64 = 256 << 20;

/// What the card has for the materials' pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Layers a stack may have.
    pub layers: u32,
    pub stack_bytes: u64,
    /// Bytes for all of them.
    pub budget: u64,
}
impl Default for Room {
    /// What every graphics card has, until the viewport says.
    fn default() -> Self {
        Self {
            layers: 256,
            stack_bytes: STACK_BYTES,
            budget: UNKNOWN_BUDGET,
        }
    }
}
impl Room {
    /// `card`: what the viewport may use in all (gpu_memory.rs), if known.
    pub fn new(limits: &wgpu::Limits, card: Option<u64>) -> Self {
        Self {
            layers: limits.max_texture_array_layers.max(1),
            stack_bytes: STACK_BYTES,
            budget: card
                .filter(|&b| b > 0)
                .map_or(UNKNOWN_BUDGET, |b| b / 5 * SHARE),
        }
    }
    /// Drivers' budgets wander. A new one counts once it is a quarter away
    /// from the one in use, or pictures near the edge would keep changing
    /// size.
    pub fn follow(&mut self, now: Self) {
        let near = now.budget.abs_diff(self.budget) < self.budget / 4;
        *self = Self {
            budget: if near { self.budget } else { now.budget },
            ..now
        };
    }
    fn stack_layers(&self, size: [u32; 2]) -> usize {
        ((self.stack_bytes / picture_bytes(size)) as usize).clamp(1, self.layers as usize)
    }
}

/// A picture as the card holds it: its key (`ImageData::key`), and whether
/// it gives the pixels as plain numbers rather than decoded to linear
/// colour. A picture read both ways is there twice.
type Read = (u64, bool);

/// A picture to find a place for.
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    pub id: u64,
    /// `ImageData::key`: two images reading one file share a place.
    pub key: u64,
    pub size: [u32; 2],
    /// Being painted: keeps its size, so strokes go straight in.
    pub painted: bool,
    /// Read as plain numbers.
    pub plain: bool,
}
impl Wanted {
    fn read(&self) -> Read {
        (self.key, self.plain)
    }
    /// Its size on the card when no side may be over `side`.
    fn sized(&self, side: u32) -> [u32; 2] {
        if self.painted {
            self.size
        } else {
            halved(self.size, side)
        }
    }
}

/// Which stack and layer each picture is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub stacks: Vec<Stack>,
    /// By image id: (stack, layer). Pictures there is no room for even so
    /// (thousands) are left out.
    pub places: HashMap<u64, [u32; 2]>,
    /// The place of each picture, for another image reading it.
    held: HashMap<Read, [u32; 2]>,
    room: Room,
    /// No picture's side is over this, but painted ones'.
    side: u32,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            stacks: Vec::new(),
            places: HashMap::new(),
            held: HashMap::new(),
            room: Room::default(),
            side: MAX_IMAGE_SIDE,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub size: [u32; 2],
    pub layers: u32,
    /// Its pictures are plain numbers, not sRGB colours.
    pub plain: bool,
}

/// A picture's bytes on the card, with its mip levels.
fn picture_bytes([w, h]: [u32; 2]) -> u64 {
    (u64::from(w) * u64::from(h) * 4 * 4).div_ceil(3)
}

/// `size` halved until neither side is over `side`: one of its mip levels.
fn halved([mut w, mut h]: [u32; 2], side: u32) -> [u32; 2] {
    while w.max(h) > side {
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    [w, h]
}

fn near_power(v: u32) -> u32 {
    let up = v.next_power_of_two();
    // Nearest by ratio: over the root of two short of it goes down.
    if u64::from(v) * u64::from(v) * 2 < u64::from(up) * u64::from(up) {
        up / 2
    } else {
        up
    }
    .max(1)
}

/// Pictures drawn at one size, read one way: their places in the list.
struct Class {
    plain: bool,
    size: [u32; 2],
    members: Vec<usize>,
}

fn classes(pictures: &[(bool, [u32; 2])]) -> Vec<Class> {
    let mut by: BTreeMap<(bool, [u32; 2]), Vec<usize>> = BTreeMap::new();
    for (i, &picture) in pictures.iter().enumerate() {
        by.entry(picture).or_default().push(i);
    }
    by.into_iter()
        .map(|((plain, size), members)| Class {
            plain,
            size,
            members,
        })
        .collect()
}

/// Joins classes, the ones that waste least first, until they need no more
/// than [`STACKS`] stacks (or joining no longer helps).
fn joined(mut all: Vec<Class>, room: &Room) -> Vec<Class> {
    let stacks = |n: usize, size| n.div_ceil(room.stack_layers(size));
    let mut need: usize = all.iter().map(|c| stacks(c.members.len(), c.size)).sum();
    while need > STACKS {
        let mut best: Option<(u64, usize, usize, [u32; 2], usize)> = None;
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate().skip(i + 1) {
                if a.plain != b.plain {
                    continue;
                }
                let size = [a.size[0].max(b.size[0]), a.size[1].max(b.size[1])];
                let (na, nb) = (a.members.len(), b.members.len());
                let saved =
                    (stacks(na, a.size) + stacks(nb, b.size)).saturating_sub(stacks(na + nb, size));
                let extra = picture_bytes(size) * (na + nb) as u64
                    - picture_bytes(a.size) * na as u64
                    - picture_bytes(b.size) * nb as u64;
                if saved > 0 && best.is_none_or(|b| extra < b.0) {
                    best = Some((extra, i, j, size, saved));
                }
            }
        }
        let Some((_, i, j, size, saved)) = best else {
            break;
        };
        let b = all.remove(j);
        all[i].size = size;
        all[i].members.extend(b.members);
        need -= saved;
    }
    all
}

impl Plan {
    pub fn new(wanted: &[Wanted], room: &Room) -> Self {
        // One place for each file, however many images read it.
        let mut first: HashMap<Read, usize> = HashMap::new();
        let mut each: Vec<&Wanted> = Vec::new();
        for w in wanted {
            first.entry(w.read()).or_insert_with(|| {
                each.push(w);
                each.len() - 1
            });
        }
        let mut side = MAX_IMAGE_SIDE;
        let chosen = loop {
            let mut sizes: Vec<[u32; 2]> = each.iter().map(|w| w.sized(side)).collect();
            if sizes.iter().collect::<BTreeSet<_>>().len() > MANY_SIZES {
                for (size, w) in sizes.iter_mut().zip(&each) {
                    if !w.painted {
                        *size = size.map(near_power);
                    }
                }
            }
            let pictures: Vec<_> = each.iter().map(|w| w.plain).zip(sizes).collect();
            let all = joined(classes(&pictures), room);
            let stacks: usize = all
                .iter()
                .map(|c| c.members.len().div_ceil(room.stack_layers(c.size)))
                .sum();
            let bytes: u64 = all
                .iter()
                .map(|c| picture_bytes(c.size) * c.members.len() as u64)
                .sum();
            if side <= LEAST_SIDE || (stacks <= STACKS && bytes <= room.budget) {
                break all;
            }
            side /= 2;
        };
        let mut plan = Self {
            room: *room,
            side,
            ..Self::default()
        };
        let mut placed: Vec<Option<[u32; 2]>> = vec![None; each.len()];
        for class in &chosen {
            for part in class.members.chunks(room.stack_layers(class.size)) {
                if plan.stacks.len() == STACKS {
                    break;
                }
                for (layer, &i) in part.iter().enumerate() {
                    placed[i] = Some([plan.stacks.len() as u32, layer as u32]);
                }
                plan.stacks.push(Stack {
                    size: class.size,
                    layers: part.len() as u32,
                    plain: class.plain,
                });
            }
        }
        plan.places = wanted
            .iter()
            .filter_map(|w| Some((w.id, placed[first[&w.read()]]?)))
            .collect();
        plan.held = (each.iter().zip(&placed))
            .filter_map(|(w, place)| Some((w.read(), (*place)?)))
            .collect();
        plan
    }

    /// A place for one more picture, the others staying where they are: on
    /// the stack of its size, a new one, or the one nearest in size.
    /// `None` when there is no room.
    pub fn add(&mut self, w: &Wanted) -> Option<[u32; 2]> {
        if let Some(&place) = self.held.get(&w.read()) {
            self.places.insert(w.id, place);
            return Some(place);
        }
        let size = w.sized(self.side);
        let room = self.room;
        let free =
            |s: &Stack| s.plain == w.plain && (s.layers as usize) < room.stack_layers(s.size);
        let mut open = self.stacks.iter().position(|s| s.size == size && free(s));
        if open.is_none() && self.stacks.len() < STACKS {
            self.stacks.push(Stack {
                size,
                layers: 0,
                plain: w.plain,
            });
            open = Some(self.stacks.len() - 1);
        }
        let open = open.or_else(|| {
            let away = |s: &Stack| picture_bytes(s.size).abs_diff(picture_bytes(size));
            let near = self.stacks.iter().enumerate().filter(|(_, s)| free(s));
            near.min_by_key(|(_, s)| away(s)).map(|(k, _)| k)
        })?;
        let place = [open as u32, self.stacks[open].layers];
        self.stacks[open].layers += 1;
        self.held.insert(w.read(), place);
        self.places.insert(w.id, place);
        Some(place)
    }
}

/// One stack on the card.
struct Held {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: [u32; 2],
    plain: bool,
    /// The picture in each layer.
    keys: Vec<Option<Read>>,
}

/// One level of a picture: its sides and RGBA pixels.
type Level = (u32, u32, Vec<u8>);

/// A painted picture on the card, with its levels' pixels as sent (level 0
/// first), so a stroke rewrites only its rectangle.
struct Painted {
    place: [u32; 2],
    levels: Vec<Level>,
    /// Its own pixels, when its layer has another size: a stroke then
    /// makes the whole layer again.
    own: Option<Level>,
}

/// The stacks a view's materials read.
pub struct Stacks {
    held: Vec<Held>,
    /// Bound where there is no stack.
    blank: wgpu::TextureView,
    painted: HashMap<Read, Painted>,
    /// OpenGL takes a texture's kind from its layer count: one layer is no
    /// array, and square ones in sixes are cubes.
    opengl: bool,
    /// Pictures sent so far.
    pub uploads: u64,
    /// Rectangles written into painted pictures so far.
    pub patches: u64,
}

fn levels_of(size: [u32; 2]) -> u32 {
    size[0].max(size[1]).max(1).ilog2() + 1
}

fn array(
    device: &wgpu::Device,
    size: [u32; 2],
    layers: u32,
    plain: bool,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Operandi pictures"),
        size: extent(size[0], size[1], layers),
        mip_level_count: levels_of(size),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if plain {
            wgpu::TextureFormat::Rgba8Unorm
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (texture, view)
}

fn extent(width: u32, height: u32, layers: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: layers,
    }
}

fn write(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    (level, layer): (u32, u32),
    (x, y): (u32, u32),
    (w, h): (u32, u32),
    rgba: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: level,
            origin: wgpu::Origin3d { x, y, z: layer },
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        extent(w, h, 1),
    );
}

fn write_levels(queue: &wgpu::Queue, texture: &wgpu::Texture, layer: u32, levels: &[Level]) {
    for (k, (w, h, rgba)) in levels.iter().enumerate() {
        write(queue, texture, (k as u32, layer), (0, 0), (*w, *h), rgba);
    }
}

/// `rgba` at `size` with its mip levels, level 0 first: as it is, one of
/// its own levels, or stretched.
fn fitted([w, h]: [u32; 2], rgba: &[u8], size: [u32; 2], plain: bool) -> Vec<Level> {
    let chain = mip_chain(w, h, rgba, plain);
    if [w, h] == size {
        return std::iter::once((w, h, rgba.to_vec()))
            .chain(chain)
            .collect();
    }
    if let Some(k) = chain.iter().position(|l| [l.0, l.1] == size) {
        return chain.into_iter().skip(k).collect();
    }
    let Some(whole) = image::RgbaImage::from_raw(w, h, rgba.to_vec()) else {
        return Vec::new();
    };
    let filter = image::imageops::FilterType::Triangle;
    let top = image::imageops::resize(&whole, size[0], size[1], filter).into_raw();
    let chain = mip_chain(size[0], size[1], &top, plain);
    std::iter::once((size[0], size[1], top))
        .chain(chain)
        .collect()
}

/// A picture to send: where, and whether its pixels are kept for strokes.
struct Upload<'a> {
    place: [u32; 2],
    image: &'a Arc<ImageData>,
    painted: bool,
}

impl Stacks {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, opengl: bool) -> Self {
        let grey = ImageData::unreadable();
        let (texture, blank) = array(device, [1, 1], if opengl { 2 } else { 1 }, false);
        write(queue, &texture, (0, 0), (0, 0), (1, 1), &grey.rgba);
        Self {
            held: Vec::new(),
            blank,
            painted: HashMap::new(),
            opengl,
            uploads: 0,
            patches: 0,
        }
    }

    pub fn clear(&mut self) {
        self.held.clear();
        self.painted.clear();
    }

    /// The texture bound for stack `k`.
    pub fn view(&self, k: usize) -> &wgpu::TextureView {
        self.held.get(k).map_or(&self.blank, |s| &s.view)
    }

    /// Bytes the stacks take on the card.
    #[cfg(test)]
    pub fn bytes(&self) -> u64 {
        self.held
            .iter()
            .map(|s| picture_bytes(s.size) * u64::from(s.texture.depth_or_array_layers()))
            .sum()
    }

    fn layers_for(&self, stack: &Stack) -> u32 {
        let odd = |n: u32| n == 1 || (stack.size[0] == stack.size[1] && n.is_multiple_of(6));
        stack.layers + u32::from(self.opengl && odd(stack.layers))
    }

    /// Puts `m`'s pictures in their places: those on the card at the right
    /// size stay or are copied there, new ones are sent.
    pub fn sync(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, m: &GpuMaterials) {
        let mut want: Vec<Vec<Option<Read>>> = m
            .stacks
            .iter()
            .map(|s| vec![None; s.layers as usize])
            .collect();
        let mut images: HashMap<[u32; 2], &Arc<ImageData>> = HashMap::new();
        for (image, &place) in m.images.iter().zip(&m.places) {
            let plain = m.stacks[place[0] as usize].plain;
            want[place[0] as usize][place[1] as usize] = Some((image.key, plain));
            images.insert(place, image);
        }
        let old = std::mem::take(&mut self.held);
        let painted: BTreeSet<u64> = m.painted.iter().map(|&(_, key)| key).collect();
        // Where the card has each picture now, by its size there. Not one
        // whose painted pixels were let go: strokes since then missed it.
        let mut at: HashMap<(Read, [u32; 2]), (usize, u32)> = HashMap::new();
        for (k, s) in old.iter().enumerate() {
            for (layer, key) in s.keys.iter().enumerate() {
                if let Some(key) = key
                    && (!painted.contains(&key.0) || self.painted.contains_key(key))
                {
                    at.insert((*key, s.size), (k, layer as u32));
                }
            }
        }
        let wanted: BTreeSet<(Read, [u32; 2])> = m
            .stacks
            .iter()
            .zip(&want)
            .flat_map(|(s, keys)| keys.iter().flatten().map(|&key| (key, s.size)))
            .collect();
        // A stack stays when nothing has to move into it or out of it.
        let stays = |k: usize, stack: &Stack| {
            old.get(k).is_some_and(|s| {
                (s.size, s.plain) == (stack.size, stack.plain)
                    && s.texture.depth_or_array_layers() == self.layers_for(stack)
                    && want[k].iter().zip(&s.keys).all(|(new, had)| {
                        new.is_none()
                            || new == had
                            || (!at.contains_key(&(new.unwrap(), s.size))
                                && had.is_none_or(|h| !wanted.contains(&(h, s.size))))
                    })
            })
        };
        let staying: Vec<bool> = (0..m.stacks.len())
            .map(|k| stays(k, &m.stacks[k]))
            .collect();
        let mut old: Vec<Option<Held>> = old.into_iter().map(Some).collect();
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut uploads = Vec::new();
        let mut held = Vec::new();
        // The ones that stay last: the others copy from what `old` has.
        for (k, stack) in m.stacks.iter().enumerate() {
            let fresh = (!staying[k])
                .then(|| array(device, stack.size, self.layers_for(stack), stack.plain));
            for (layer, key) in want[k].iter().enumerate() {
                let Some(key) = *key else {
                    continue;
                };
                let place = [k as u32, layer as u32];
                match (at.get(&(key, stack.size)), &fresh) {
                    (Some(_), None) => {}
                    (Some(&(from, from_layer)), Some((texture, _))) => {
                        let from = old[from].as_ref().expect("taken after the copies");
                        copy(
                            &mut encoder,
                            (&from.texture, from_layer),
                            (texture, layer as u32),
                            stack.size,
                        );
                    }
                    (None, _) => uploads.push(Upload {
                        place,
                        image: images[&place],
                        painted: painted.contains(&key.0),
                    }),
                }
            }
            held.push(fresh);
        }
        queue.submit([encoder.finish()]);
        self.held = held
            .into_iter()
            .enumerate()
            .map(|(k, fresh)| match fresh {
                Some((texture, view)) => Held {
                    texture,
                    view,
                    size: m.stacks[k].size,
                    plain: m.stacks[k].plain,
                    keys: want[k].clone(),
                },
                None => {
                    let mut s = old[k].take().expect("a stack stays once");
                    for (had, new) in s.keys.iter_mut().zip(&want[k]) {
                        *had = new.or(*had);
                    }
                    s
                }
            })
            .collect();
        drop(old);
        self.send(device, queue, &uploads);
        let places: HashMap<Read, [u32; 2]> = images
            .iter()
            .map(|(p, i)| ((i.key, m.stacks[p[0] as usize].plain), *p))
            .collect();
        self.painted.retain(|key, p| {
            places.get(key).is_some_and(|&place| {
                p.place = place;
                true
            })
        });
    }

    /// Makes the pictures' levels on every processor core and sends them, a
    /// batch at a time: hundreds of pictures waiting to be taken would
    /// otherwise be held in memory twice.
    fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, uploads: &[Upload]) {
        let mut rest = uploads;
        while !rest.is_empty() {
            let mut bytes = 0;
            let n = rest
                .iter()
                .take_while(|u| {
                    let before = bytes;
                    bytes += picture_bytes([u.image.width, u.image.height]);
                    before < BATCH_BYTES
                })
                .count();
            let (now, later) = rest.split_at(n);
            rest = later;
            let made: Vec<Vec<Level>> = now
                .par_iter()
                .map(|u| {
                    let stack = &self.held[u.place[0] as usize];
                    let native = [u.image.width, u.image.height];
                    fitted(native, &u.image.rgba, stack.size, stack.plain)
                })
                .collect();
            for (u, levels) in now.iter().zip(made) {
                let stack = &self.held[u.place[0] as usize];
                write_levels(queue, &stack.texture, u.place[1], &levels);
                self.uploads += 1;
                if u.painted {
                    let native = [u.image.width, u.image.height];
                    let own = (native != stack.size)
                        .then(|| (native[0], native[1], u.image.rgba.clone()));
                    let place = u.place;
                    self.painted
                        .insert((u.image.key, stack.plain), Painted { place, levels, own });
                }
            }
            if !rest.is_empty() {
                queue.submit([]);
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
            }
        }
    }

    /// Writes the changed rectangle `rect` (x0, y0, x1, y1, inclusive) of
    /// painted picture `key`, its 8-bit sRGB pixels `rgba` row by row, into
    /// its layer, and the mip levels above it. `false` when `key` isn't a
    /// painted picture on the card (the caller then uploads a new picture).
    pub fn patch(
        &mut self,
        queue: &wgpu::Queue,
        key: u64,
        rect: (u32, u32, u32, u32),
        rgba: &[u8],
    ) -> bool {
        let mut written = false;
        for plain in [false, true] {
            written |= self.patch_read(queue, (key, plain), rect, rgba);
        }
        self.patches += u64::from(written);
        written
    }

    /// [`Self::patch`] for the picture as one kind of read has it.
    fn patch_read(
        &mut self,
        queue: &wgpu::Queue,
        read: Read,
        rect: (u32, u32, u32, u32),
        rgba: &[u8],
    ) -> bool {
        let Some(p) = self.painted.get_mut(&read) else {
            return false;
        };
        let Some(stack) = self.held.get(p.place[0] as usize) else {
            return false;
        };
        let (x0, y0, x1, y1) = rect;
        let own = p.own.as_mut().unwrap_or(&mut p.levels[0]);
        let (w, h) = (own.0, own.1);
        let (rw, rh) = (x1.saturating_sub(x0) + 1, y1.saturating_sub(y0) + 1);
        if x1 >= w || y1 >= h || x0 > x1 || y0 > y1 || rgba.len() != (rw * rh * 4) as usize {
            return false;
        }
        for row in 0..rh {
            let to = (((y0 + row) * w + x0) * 4) as usize;
            let from = (row * rw * 4) as usize;
            own.2[to..to + (rw * 4) as usize]
                .copy_from_slice(&rgba[from..from + (rw * 4) as usize]);
        }
        let layer = p.place[1];
        if let Some((w, h, rgba)) = &p.own {
            p.levels = fitted([*w, *h], rgba, stack.size, stack.plain);
            write_levels(queue, &stack.texture, layer, &p.levels);
            return true;
        }
        write(queue, &stack.texture, (0, layer), (x0, y0), (rw, rh), rgba);
        // Each level below: the pixels over the changed ones, averaged
        // again from the level above (as `mip_chain` makes them).
        let (mut a, mut b) = ((x0, y0), (x1, y1));
        for k in 1..p.levels.len() {
            let (above, rest) = p.levels.split_at_mut(k);
            let (aw, ah, above) = &above[k - 1];
            let (nw, nh, next) = &mut rest[0];
            a = (a.0 / 2, a.1 / 2);
            b = ((b.0 / 2).min(*nw - 1), (b.1 / 2).min(*nh - 1));
            a = (a.0.min(b.0), a.1.min(b.1));
            let (rw, rh) = (b.0 - a.0 + 1, b.1 - a.1 + 1);
            let mut bytes = Vec::with_capacity((rw * rh * 4) as usize);
            for y in a.1..=b.1 {
                for x in a.0..=b.0 {
                    let px = mip_pixel(above, *aw, *ah, x, y, stack.plain);
                    let o = ((y * *nw + x) * 4) as usize;
                    next[o..o + 4].copy_from_slice(&px);
                    bytes.extend_from_slice(&px);
                }
            }
            write(
                queue,
                &stack.texture,
                (k as u32, layer),
                a,
                (rw, rh),
                &bytes,
            );
        }
        true
    }

    /// Painted picture `key`'s top level as the card was sent it.
    #[cfg(test)]
    pub fn painted_pixels(&self, key: u64) -> Option<&[u8]> {
        let read = |plain| self.painted.get(&(key, plain));
        let p = read(false).or_else(|| read(true))?;
        Some(p.levels[0].2.as_slice())
    }
}

/// Copies one layer with all its levels between stacks of `size`.
fn copy(
    encoder: &mut wgpu::CommandEncoder,
    (from, from_layer): (&wgpu::Texture, u32),
    (to, to_layer): (&wgpu::Texture, u32),
    [w, h]: [u32; 2],
) {
    let part = |texture, layer, level| wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: level,
        origin: wgpu::Origin3d {
            x: 0,
            y: 0,
            z: layer,
        },
        aspect: wgpu::TextureAspect::All,
    };
    for level in 0..levels_of([w, h]) {
        encoder.copy_texture_to_texture(
            part(from, from_layer, level),
            part(to, to_layer, level),
            extent((w >> level).max(1), (h >> level).max(1), 1),
        );
    }
}

#[cfg(test)]
#[path = "picture_stacks_tests.rs"]
mod tests;
