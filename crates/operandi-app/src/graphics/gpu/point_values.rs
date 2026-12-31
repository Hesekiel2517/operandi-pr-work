//! One value per mesh point, kept in a list of its own on the graphics card
//! and looked up as the mesh is drawn, so a display that only colours the
//! mesh can change without building the mesh's drawing again.
//!
//! The falloff's shading (FS-01) is the first to use it. A corner used to
//! carry the falloff's weight itself, so every change of the falloff built
//! and sent the whole mesh again: 0.2 s at 500,000 points, which is why
//! bigger meshes showed no shading. Now a corner carries its point's
//! number (`Tint::of_point`), once, and only the list goes up again: a
//! megabyte for a million points.
//!
//! The list is a picture, one byte a pixel, read by the vertex stage: every
//! card the app runs on has those, and it takes none of the 16 buffers Metal
//! allows there (gpu.rs `patch_scene_layout`). Its second layer holds a value
//! per polygon, for subdivided surfaces, whose pieces take their cage
//! polygon's average.
//!
//! A weight map being edited is drawn the same way (HT-5,
//! gpu_scene/looked_up_weights.rs).
use super::*;
use crate::gpu_scene::{FalloffTint, Tint};
use operandi_core::{Item, MeshAttributes, Shared};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The scene group binding, after view_colour.rs' table.
pub(crate) const BINDING: u32 = view_colour::BINDING + 1;
/// Values in one row of the list, and the most rows: the picture size every
/// card has (wgpu's default limit, which the app asks for).
const SIDE: usize = 8192;
/// The most values a list holds.
pub(crate) const MOST: usize = SIDE * SIDE;
/// The value of a point the list doesn't name: weight 0 (`Tint::weight`).
const NONE: u8 = 127;

/// The list a view draws with.
#[derive(Clone, Debug)]
pub struct PointValues {
    /// Different for every list, so a view knows a changed one.
    pub generation: u64,
    /// By point number, as `Tint::weight`'s first byte.
    pub points: Arc<[u8]>,
    /// By polygon number, its points' average; empty unless the mesh draws
    /// as a subdivided surface.
    pub polygons: Arc<[u8]>,
}

/// The list as it was last made, with what it was made from.
#[derive(Default)]
pub(crate) struct PointValuesMemo(Option<Made>);
struct Made {
    from: MadeOf,
    /// The mesh whose polygons were averaged (`MeshSlot::cache_id`).
    averaged: Option<usize>,
    values: PointValues,
}

enum MadeOf {
    Falloff(FalloffTint),
    Map {
        item: u64,
        name: String,
        /// The mesh's content (`MeshSlot::stamp`), its number of points and,
        /// while it is open, its attributes: moved points keep those.
        stamp: u64,
        points: usize,
        attributes: Option<Shared<MeshAttributes>>,
    },
}

impl MadeOf {
    /// Whether this is weight map `name` of `item`, unchanged.
    fn is_map(&self, item: &Item, name: &str) -> bool {
        let Self::Map {
            item: id,
            name: made,
            stamp,
            points,
            attributes,
        } = self
        else {
            return false;
        };
        let kept = || {
            let same = |a: &Shared<_>| Shared::same(a, &item.mesh.attributes);
            !item.mesh.is_packed()
                && attributes.as_ref().is_some_and(same)
                && *points == item.mesh.vertices.len()
        };
        *id == item.id && made == name && (*stamp == item.mesh.stamp() || kept())
    }
}

impl PointValuesMemo {
    /// The list last made.
    pub fn last(&self) -> Option<PointValues> {
        self.0.as_ref().map(|m| m.values.clone())
    }
    pub fn clear(&mut self) {
        self.0 = None;
    }
    /// The list for falloff weights `tint`, with an average for each of
    /// `cage`'s polygons when given. Made once and kept.
    pub fn falloff(&mut self, tint: &FalloffTint, cage: Option<&Item>) -> PointValues {
        if let Some(made) = &self.0
            && let MadeOf::Falloff(from) = &made.from
            && from.item == tint.item
            && Arc::ptr_eq(&from.weights, &tint.weights)
            && made.averaged == cage.map(|item| item.mesh.cache_id())
        {
            return made.values.clone();
        }
        // Points `weights` doesn't list (a tool that adds points) count as 0.
        let at = |v: u32| f64::from(tint.weights.get(v as usize).copied().unwrap_or(0.));
        let from = MadeOf::Falloff(tint.clone());
        self.make(from, tint.weights.len(), at, cage)
    }

    /// The item whose weight map the list last made holds.
    pub fn weighed(&self) -> Option<u64> {
        match self.0.as_ref()?.from {
            MadeOf::Map { item, .. } => Some(item),
            MadeOf::Falloff(_) => None,
        }
    }

    /// The list for `item`'s weight map `name`, as `falloff`'s. Points the
    /// map leaves out count as 0 (HT-5).
    pub fn weight_map(&mut self, item: &Item, name: &str, cage: Option<&Item>) -> PointValues {
        if let Some(made) = &mut self.0
            && made.from.is_map(item, name)
            && made.averaged == cage.map(|item| item.mesh.cache_id())
        {
            if let MadeOf::Map { attributes, .. } = &mut made.from
                && item.mesh.is_packed()
            {
                // Lets go of the open mesh's.
                *attributes = None;
            }
            return made.values.clone();
        }
        let mut weights = vec![0.; item.mesh.vertices.len()];
        for (&v, &w) in item
            .mesh
            .attributes
            .point_weights
            .get(name)
            .into_iter()
            .flatten()
        {
            if let Some(to) = weights.get_mut(v as usize) {
                *to = w;
            }
        }
        let from = MadeOf::Map {
            item: item.id,
            name: name.to_owned(),
            stamp: item.mesh.stamp(),
            points: weights.len(),
            attributes: Some(item.mesh.attributes.clone()),
        };
        let at = |v: u32| weights.get(v as usize).copied().unwrap_or(0.);
        self.make(from, weights.len(), at, cage)
    }

    /// The list of `points` weights `at` gives, kept as made from `from`.
    fn make(
        &mut self,
        from: MadeOf,
        points: usize,
        at: impl Fn(u32) -> f64 + Sync,
        cage: Option<&Item>,
    ) -> PointValues {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let values = PointValues {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            points: (0..points as u32).map(|v| Tint::weight(at(v))[0]).collect(),
            polygons: cage.map_or_else(Default::default, |c| averages(&c.mesh, &at)),
        };
        self.0 = Some(Made {
            from,
            averaged: cage.map(|item| item.mesh.cache_id()),
            values: values.clone(),
        });
        values
    }
}

/// Each polygon's average of the weights `at` gives its points.
fn averages(mesh: &operandi_core::Mesh, at: &(impl Fn(u32) -> f64 + Sync)) -> Arc<[u8]> {
    use rayon::prelude::*;
    let bytes: Vec<u8> = (mesh.faces.par_iter())
        .map(|f| {
            let sum: f64 = f.vertices.iter().map(|&v| at(v)).sum();
            Tint::weight(sum / f.vertices.len().max(1) as f64)[0]
        })
        .collect();
    bytes.into()
}

/// The list on the card, or a one-value stand-in that keeps the binding
/// valid.
pub(super) struct PointList {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// The list it holds; 0 for none.
    generation: u64,
}

impl PointList {
    pub fn placeholder(device: &wgpu::Device) -> Self {
        Self::sized(device, [1, 1, 1])
    }
    fn sized(device: &wgpu::Device, [width, height, layers]: [u32; 3]) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Operandi values per point"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        Self {
            texture,
            view,
            generation: 0,
        }
    }
    pub fn binding(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: BINDING,
            resource: wgpu::BindingResource::TextureView(&self.view),
        }
    }
    fn size(&self) -> [u32; 3] {
        let size = self.texture.size();
        [size.width, size.height, size.depth_or_array_layers]
    }
    /// Writes `values` as layer `layer`; the bytes sent.
    fn write(&self, queue: &wgpu::Queue, layer: u32, values: &[u8]) -> u64 {
        let [width, height, _] = self.size();
        let whole = width as usize * height as usize;
        let mut bytes = Vec::with_capacity(whole);
        bytes.extend_from_slice(&values[..values.len().min(whole)]);
        bytes.resize(whole, NONE);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        whole as u64
    }
}

/// Width, height and layers of the picture that holds `values`.
fn size_of(values: &PointValues) -> [u32; 3] {
    let most = (values.points.len().max(values.polygons.len())).clamp(1, MOST);
    let width = most.min(SIDE);
    let layers = if values.polygons.is_empty() { 1 } else { 2 };
    [width as u32, most.div_ceil(width) as u32, layers]
}

pub(super) fn layout_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: BINDING,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

/// `op_point_tint`: a corner's tints with its point's (or polygon's) number
/// turned into the value the list holds for it. Other corners' tints pass
/// through.
pub(super) fn world_shader() -> String {
    include_str!("point_values.wgsl")
        .replace("{binding}", &BINDING.to_string())
        .replace("{polygon}", &format!("{}u", Tint::POLYGON))
        .replace("{of_map}", &format!("{}u", Tint::OF_MAP))
        .replace("{none}", &format!("{NONE}.0"))
}

impl ViewportGpu {
    /// Sends `world`'s list when it isn't the one on the card. Returns
    /// whether the scene group must be rebuilt.
    pub(super) fn sync_point_values(&mut self, world: &WorldDraw) -> bool {
        let Some(values) = &world.point_values else {
            // No list: give its room back.
            let held = self.point_list.generation != 0;
            if held {
                self.point_list = PointList::placeholder(&self.state.device);
            }
            return held;
        };
        if self.point_list.generation == values.generation {
            return false;
        }
        let size = size_of(values);
        let resized = self.point_list.size() != size;
        if resized {
            self.point_list = PointList::sized(&self.state.device, size);
        }
        self.uploaded += self.point_list.write(&self.state.queue, 0, &values.points);
        if !values.polygons.is_empty() {
            self.uploaded += (self.point_list).write(&self.state.queue, 1, &values.polygons);
        }
        self.point_list.generation = values.generation;
        resized
    }
}

#[cfg(test)]
#[path = "point_values_tests.rs"]
mod tests;
