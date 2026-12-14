//! Viewport colour management (Advanced viewport §6): each Advanced view
//! shows its surfaces through sRGB (as drawn, the default), Linear (the raw
//! linear values, no display encoding) or OCIO.
//!
//! OCIO uses the config in `$OCIO`, else the built-in CG config, with its
//! default display and view. The pure-Rust `ocio` crate bakes that display
//! transform once into a table the fill shader looks pixels up in
//! (`view_colour.wgsl`). The table is optional shading: it is made only
//! when a view chooses OCIO and fits the card-memory headroom, and goes
//! again under memory pressure; without it OCIO views draw as sRGB.
//! Provisional: VCM-Q01 in docs/SPECIFICATION_QUESTIONS.md.
use super::*;
use crate::view::advanced_view::ColorSpace;
use std::sync::{Arc, OnceLock};
use wgpu::util::DeviceExt;

/// Grid points along each axis of the baked table. 33 is the common
/// size for display LUTs (OCIO's own `.cube` bakes default to it).
pub(crate) const LUT_SIZE: u32 = 33;
/// One table entry on the card: an RGBA `f32` (WGSL `vec4<f32>`).
const ENTRY_BYTES: u64 = 16;
/// The scene group binding. It follows the reflection snapshot
/// (`BEHIND_BINDING + 1`) and wire_pull.rs' two bindings, which the world
/// shader declares beside the scene's.
pub(crate) const BINDING: u32 = BEHIND_BINDING + 3;
/// Colour spaces tried, in order, as the source of the display transform:
/// the viewport's values are linear Rec.709 / sRGB primaries. A config
/// without any of them falls back to its `scene_linear` role.
const SOURCE_SPACES: [&str; 4] = [
    "lin_rec709_srgb",
    "Linear Rec.709 (sRGB)",
    "Utility - Linear - sRGB",
    "scene_linear",
];
/// The built-in config used when `$OCIO` names none.
const BUILTIN_CONFIG: &str = "ocio://default";

/// The card bytes of a full table.
pub(crate) const fn lut_bytes() -> u64 {
    (LUT_SIZE as u64).pow(3) * ENTRY_BYTES
}

/// The baked display transform: `LUT_SIZE`³ RGBA entries, red fastest.
/// Entry (r, g, b) holds the display value for the pixel whose
/// sRGB-encoded value is (r, g, b) / (LUT_SIZE - 1).
pub(crate) struct Table {
    pub rgba: Vec<f32>,
    /// "config: display / view", for the log and tests.
    pub label: String,
}

/// The table for this run, baked on first use. The config is read once:
/// `$OCIO` doesn't change while the app runs.
pub(crate) fn table() -> Result<Arc<Table>, String> {
    static TABLE: OnceLock<Result<Arc<Table>, String>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let config = std::env::var("OCIO")
                .ok()
                .filter(|path| !path.is_empty())
                .unwrap_or_else(|| BUILTIN_CONFIG.into());
            bake(&config).map(Arc::new)
        })
        .clone()
}

/// Bakes the default display and view of the config at `path` (a file,
/// an `.ocioz` archive or an `ocio://` built-in).
pub(crate) fn bake(path: &str) -> Result<Table, String> {
    let fail = |e: ocio::Error| format!("OCIO config {path}: {e}");
    let config = ocio::Config::create_from_file(path).map_err(fail)?;
    let source = SOURCE_SPACES
        .into_iter()
        .find(|name| config.get_color_space(name).is_some())
        .ok_or_else(|| format!("OCIO config {path}: no linear sRGB or scene_linear space"))?;
    let display = config.default_display();
    let view = config.default_view(&display);
    let processor = config
        .get_display_view_processor(source, &display, &view)
        .map_err(fail)?;
    let n = LUT_SIZE as usize;
    let step = |i: usize| srgb_decode(i as f32 / (n - 1) as f32);
    let mut rgba = Vec::with_capacity(n * n * n * 4);
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                rgba.extend([step(r), step(g), step(b), 1.]);
            }
        }
    }
    processor
        .default_cpu_processor()
        .apply_rgba_slice(&mut rgba);
    Ok(Table {
        rgba,
        label: format!("{path}: {display} / {view}"),
    })
}

/// The sRGB transfer function's inverse (IEC 61966-2-1), as the shader's
/// `view_srgb_decode`.
pub(crate) fn srgb_decode(e: f32) -> f32 {
    if e <= 0.04045 {
        e / 12.92
    } else {
        ((e + 0.055) / 1.055).powf(2.4)
    }
}

/// The table on the card, or a one-entry stand-in that keeps the binding
/// valid (the shader then draws OCIO views as sRGB).
pub(super) struct Lut {
    buffer: wgpu::Buffer,
    /// Card bytes counted against the optional headroom; 0 for the
    /// stand-in.
    bytes: u64,
}

impl Lut {
    pub fn placeholder(device: &wgpu::Device) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Operandi viewport colour table (none)"),
                size: ENTRY_BYTES,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
            bytes: 0,
        }
    }

    fn new(device: &wgpu::Device, table: &Table) -> Self {
        let contents: Vec<u8> = table.rgba.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self {
            buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Operandi viewport colour table (OCIO)"),
                contents: &contents,
                usage: wgpu::BufferUsages::STORAGE,
            }),
            bytes: lut_bytes(),
        }
    }

    pub fn binding(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: BINDING,
            resource: self.buffer.as_entire_binding(),
        }
    }
}

pub(super) fn layout_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: BINDING,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(super) fn world_shader() -> String {
    include_str!("view_colour.wgsl")
        .replace("{binding}", &BINDING.to_string())
        .replace("{size}", &format!("{LUT_SIZE}u"))
}

/// Whether a view's looks show an Advanced surface through OCIO.
fn wants_ocio(world: &WorldDraw) -> bool {
    world.looks.iter().any(|look| {
        look.style == crate::view_display::Style::Advanced
            && look.advanced.color_space == ColorSpace::Ocio
    })
}

impl ViewportGpu {
    pub(crate) fn colour_lut_bytes(&self) -> u64 {
        self.colour_lut.bytes
    }

    /// Makes the OCIO table the first time a view needs it and the card
    /// has room. Returns whether the scene group must be rebuilt.
    pub(super) fn sync_colour_lut(&mut self, world: &WorldDraw) -> bool {
        if self.colour_lut.bytes != 0
            || !wants_ocio(world)
            || lut_bytes() > self.optional_surface_headroom
        {
            return false;
        }
        let table = match table() {
            Ok(table) => table,
            Err(error) => {
                // Once per run: the table is never retried.
                if !self.colour_lut_failed {
                    self.colour_lut_failed = true;
                    crate::log_ring::log_line!("OCIO views draw as sRGB. {error}");
                }
                return false;
            }
        };
        self.colour_lut = Lut::new(&self.state.device, &table);
        self.optional_surface_headroom -= self.colour_lut.bytes;
        crate::log_ring::log_line!("OCIO viewport colour: {}", table.label);
        true
    }

    /// Memory pressure: OCIO views draw as sRGB until there is room again.
    pub(super) fn drop_colour_lut(&mut self) -> bool {
        if self.colour_lut.bytes == 0 {
            return false;
        }
        self.colour_lut = Lut::placeholder(&self.state.device);
        self.rebuild_scene_group();
        for target in self.targets.values_mut() {
            target.drawn = None;
        }
        true
    }
}
