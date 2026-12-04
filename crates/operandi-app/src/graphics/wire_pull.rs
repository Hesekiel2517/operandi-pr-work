//! A big mesh's wire drawn from a table of its points.
//!
//! A wire kept one record per stroke (gpu_scene.rs `ItemGeometry::strokes`)
//! used to hold both ends of every stroke, 40 bytes a stroke, and was drawn
//! as six-corner instances, which cost about 20 ms a frame on an Apple GPU
//! with thousands of meshes in view (2026-12-03). Here the mesh's distinct
//! stroke ends go up once as a table of points (12 bytes each; a point is
//! an end of about six strokes), and a stroke is a 20-byte record naming
//! its two ends in that table. Nothing is stepped per instance: the draw is
//! six plain vertices a stroke, and the vertex stage finds its stroke from
//! the vertex number and reads the record and the two points itself
//! (`vs_pull*` in gpu.rs' world shader).
//!
//! The picture is the instanced wire's: the record holds the same colour,
//! width, uses and side normals, to the same precision.
//!
//! Needs storage buffers in the vertex stage and the whole point table in
//! one binding (`supported`, `PullWire::upload`); a device or a mesh that
//! can't have that keeps the instanced wire.
use crate::gpu_scene::EdgeVertex;
use egui_wgpu::wgpu::{self, util::DeviceExt};
use std::ops::Range;

/// The point table's and the stroke records' bindings in the wire
/// pipelines' group 2. The world shader declares them beside the scene's
/// group 2 bindings (which these pipelines don't use), so the numbers
/// follow the scene's last.
pub const POINTS_BINDING: u32 = crate::gpu::BEHIND_BINDING + 1;
pub const STROKES_BINDING: u32 = POINTS_BINDING + 1;

/// Bytes a stroke's record takes: its two ends' numbers in the point
/// table, its colour (RGBA8), then each side's normal as three signed
/// bytes with a fourth byte: `FLAG_*` after the first normal, the width
/// (gpu.rs `STROKE_WIDTH_STEPS`) after the second.
pub const RECORD_BYTES: usize = 20;
/// Bytes a point takes in the table: three floats.
const POINT_BYTES: usize = 12;
/// The record's flags byte: the stroke never fades (`EdgeVertex::always`),
/// and it stands for two polygons' strokes (`EdgeVertex::uses`).
const FLAG_ALWAYS: u8 = 1;
const FLAG_TWICE: u8 = 2;
/// Corners drawn per stroke.
const CORNERS: u32 = crate::gpu_scene::STROKE_CORNERS as u32;
/// Strokes whose ends are told apart together, on one core. Ends shared
/// by two runs go into the table twice; runs this long keep those few
/// (a run's rim against its inside).
const RUN: usize = 1 << 16;
/// Largest piece of stroke records, whatever the device allows (as
/// gpu_chunks.rs `MAX_CHUNK_BYTES`).
const MAX_PART_BYTES: u64 = 128 << 20;

/// Whether the device can draw a wire this way: two lists read in the
/// vertex stage.
pub fn supported(adapter: &wgpu::Adapter, device: &wgpu::Device) -> bool {
    adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::VERTEX_STORAGE)
        && device.limits().max_storage_buffers_per_shader_stage >= 2
}

thread_local! {
    /// Tests: keep per-stroke wires instanced, to compare the pictures.
    static INSTANCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests: strokes a piece, so a small wire crosses piece borders.
    static PART: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}
#[cfg(test)]
pub fn set_part(strokes: Option<u32>) {
    PART.with(|c| c.set(strokes));
}
#[cfg(test)]
pub fn set_instanced(on: bool) {
    INSTANCED.with(|c| c.set(on));
}
/// Whether a per-stroke wire goes up as a point table (always, in the app,
/// where the device can; `OPERANDI_WIRE_INSTANCED` keeps the instanced
/// wire, to measure one against the other).
pub fn wanted() -> bool {
    static ENV: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var_os("OPERANDI_WIRE_INSTANCED").is_some());
    !*ENV && !INSTANCED.with(std::cell::Cell::get)
}

/// A float as a signed normalized byte, as the wire's vertex buffers
/// store normals (gpu.rs `edge_vertex`).
pub fn snorm8(x: f32) -> u8 {
    ((x.clamp(-1., 1.) * 127.).round() as i8) as u8
}

/// A wire's point table and stroke records, as bytes for the card.
#[derive(Default, Debug, PartialEq)]
pub struct Packed {
    pub points: Vec<u8>,
    pub records: Vec<u8>,
}

/// One run's distinct ends and its strokes' ends among them.
type RunEnds = (Vec<[f32; 3]>, Vec<[u32; 2]>);

/// The distinct ends of `strokes` (told apart by their bits) in first-seen
/// order, and each stroke's two ends among them.
fn run_ends(strokes: &[EdgeVertex]) -> RunEnds {
    let mut seen: operandi_core::fxhash::FxHashMap<[u32; 3], u32> = Default::default();
    let mut points = Vec::new();
    let mut number = |p: [f32; 3]| {
        *seen.entry(p.map(f32::to_bits)).or_insert_with(|| {
            points.push(p);
            points.len() as u32 - 1
        })
    };
    let ends = strokes.iter().map(|s| [number(s.a), number(s.b)]).collect();
    (points, ends)
}

/// Stroke `v`'s record, its ends being points `ends` of the table.
fn record(v: &EdgeVertex, ends: [u32; 2], out: &mut [u8; RECORD_BYTES]) {
    let [n1, n2] = v.sides.map(|n| n.map(snorm8));
    let flags = if v.always { FLAG_ALWAYS } else { 0 } | if v.uses > 1.5 { FLAG_TWICE } else { 0 };
    let width = (v.width * crate::gpu::STROKE_WIDTH_STEPS)
        .round()
        .clamp(0., 255.) as u8;
    out[0..4].copy_from_slice(&ends[0].to_le_bytes());
    out[4..8].copy_from_slice(&ends[1].to_le_bytes());
    out[8..12].copy_from_slice(&v.color.to_array());
    out[12..16].copy_from_slice(&[n1[0], n1[1], n1[2], flags]);
    out[16..20].copy_from_slice(&[n2[0], n2[1], n2[2], width]);
}

/// `strokes` (one record each) as a point table and records. The ends are
/// told apart run by run on every core, and the runs' points follow each
/// other in the table, so the result doesn't depend on the core count.
pub fn pack(strokes: &[EdgeVertex]) -> Packed {
    use rayon::prelude::*;
    let runs: Vec<RunEnds> = strokes.par_chunks(RUN).map(run_ends).collect();
    let mut first = 0u32;
    let firsts: Vec<u32> = runs
        .iter()
        .map(|(points, _)| {
            let at = first;
            first += points.len() as u32;
            at
        })
        .collect();
    let mut points = Vec::with_capacity(first as usize * POINT_BYTES);
    for (run, _) in &runs {
        for p in run {
            points.extend(p.iter().flat_map(|f| f.to_le_bytes()));
        }
    }
    let mut records = vec![0u8; strokes.len() * RECORD_BYTES];
    records
        .par_chunks_mut(RUN * RECORD_BYTES)
        .zip(strokes.par_chunks(RUN))
        .zip(runs.par_iter().zip(&firsts))
        .for_each(|((out, strokes), ((_, ends), first))| {
            for ((out, v), e) in out
                .as_chunks_mut::<RECORD_BYTES>()
                .0
                .iter_mut()
                .zip(strokes)
                .zip(ends)
            {
                record(v, e.map(|k| k + first), out);
            }
        });
    Packed { points, records }
}

/// The pipelines that draw a wire from its point table, as gpu.rs
/// `StrokePipelines` draw an instanced one: the plain wire, the selection
/// x-ray and Topology Mode's.
pub struct Pipelines {
    /// Group 2: the point table and a piece of stroke records.
    layout: wgpu::BindGroupLayout,
    pub plain: wgpu::RenderPipeline,
    pub xray: wgpu::RenderPipeline,
    pub topology: wgpu::RenderPipeline,
}

/// The pipelines, over the world shader `shader`, with the resident
/// pipelines' camera, look and placement layouts (groups 0, 1 and 3).
pub fn pipelines(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    samples: u32,
    [camera, look, placement]: [&wgpu::BindGroupLayout; 3],
) -> Pipelines {
    let list = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Operandi wire from points"),
        entries: &[list(POINTS_BINDING), list(STROKES_BINDING)],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Operandi wire from points"),
        bind_group_layouts: &[camera, look, &layout, placement],
        push_constant_ranges: &[],
    });
    let parts = crate::gpu::PipelineParts {
        device,
        layout: &pipeline_layout,
        shader,
        samples,
    };
    let make = |entry, xray, always| {
        crate::gpu::resident_pipeline(&parts, entry, (0, &[]), false, false, xray, always)
    };
    Pipelines {
        plain: make("vs_pull", false, false),
        xray: make("vs_pull_xray", true, false),
        topology: make("vs_pull_topo", false, true),
        layout,
    }
}

/// Stroke records on the card, in pieces, each bound with the point table.
struct PullList {
    parts: Vec<(wgpu::BindGroup, Range<u32>)>,
}
impl PullList {
    /// `records` in pieces of `per` strokes, each with `points`.
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        points: &wgpu::Buffer,
        records: &[u8],
        per: u32,
    ) -> Self {
        let count = (records.len() / RECORD_BYTES) as u32;
        let parts = crate::gpu_chunks::chunk_ranges(count, per)
            .into_iter()
            .map(|r| {
                let bytes = r.start as usize * RECORD_BYTES..r.end as usize * RECORD_BYTES;
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Operandi wire strokes"),
                    contents: &records[bytes],
                    usage: wgpu::BufferUsages::STORAGE,
                });
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Operandi wire from points"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: POINTS_BINDING,
                            resource: points.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: STROKES_BINDING,
                            resource: buffer.as_entire_binding(),
                        },
                    ],
                });
                (group, r)
            })
            .collect();
        Self { parts }
    }
    /// Draws strokes `range` (clamped to the list), with a `Pipelines`
    /// pipeline and groups 0, 1 and 3 set. Sets group 2.
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        for (group, r) in &self.parts {
            let (a, b) = (range.start.max(r.start), range.end.min(r.end));
            if a >= b {
                continue;
            }
            pass.set_bind_group(2, group, &[]);
            pass.draw((a - r.start) * CORNERS..(b - r.start) * CORNERS, 0..1);
        }
    }
}

/// A mesh's wire on the card as a point table and stroke records.
pub struct PullWire {
    strokes: PullList,
    /// The strokes a fade never removes (gpu_scene.rs `WireCull::features`),
    /// their records again in that order.
    features: Option<PullList>,
    /// Bytes sent.
    pub bytes: u64,
}
impl PullWire {
    /// `strokes` sent to the card, with `features` (stroke numbers) as a
    /// list of their own. `None` when the device can't bind the whole
    /// point table at once.
    pub fn upload(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        strokes: &[EdgeVertex],
        features: &[u32],
    ) -> Option<Self> {
        let limits = device.limits();
        let most = limits
            .max_buffer_size
            .min(u64::from(limits.max_storage_buffer_binding_size));
        let per = (most.min(MAX_PART_BYTES) / RECORD_BYTES as u64).max(1) as u32;
        let per = PART.with(std::cell::Cell::get).unwrap_or(per);
        if strokes.is_empty() {
            return None;
        }
        let packed = pack(strokes);
        if packed.points.len() as u64 > most {
            return None;
        }
        let points = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Operandi wire points"),
            contents: &packed.points,
            usage: wgpu::BufferUsages::STORAGE,
        });
        let list = |records: &[u8]| PullList::new(device, &pipelines.layout, &points, records, per);
        let featured: Vec<u8> = features
            .iter()
            .flat_map(|&s| &packed.records[s as usize * RECORD_BYTES..][..RECORD_BYTES])
            .copied()
            .collect();
        Some(Self {
            strokes: list(&packed.records),
            features: (!featured.is_empty()).then(|| list(&featured)),
            bytes: (packed.points.len() + packed.records.len() + featured.len()) as u64,
        })
    }
    /// Draws strokes `range`; see `PullList::draw`. The caller sets the
    /// scene's group 2 back for what it draws next.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        self.strokes.draw(pass, range);
    }
    /// Draws entries `range` of the features.
    pub fn draw_features(&self, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        if let Some(features) = &self.features {
            features.draw(pass, range);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    fn stroke(a: [f32; 3], b: [f32; 3]) -> EdgeVertex {
        EdgeVertex {
            a,
            b,
            end: 0.,
            side: -1.,
            width: 0.,
            color: Color32::from_rgb(10, 20, 30),
            uses: 1.,
            sides: [[0., 0., 1.], [0., 1., 0.]],
            always: false,
        }
    }
    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }
    fn point(packed: &Packed, k: u32) -> [f32; 3] {
        [0, 4, 8].map(|o| f32::from_bits(u32_at(&packed.points, k as usize * POINT_BYTES + o)))
    }

    #[test]
    fn shared_ends_go_into_the_table_once() {
        // A square's four sides: four points, not eight.
        let p = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]];
        let strokes: Vec<_> = (0..4).map(|i| stroke(p[i], p[(i + 1) % 4])).collect();
        let packed = pack(&strokes);
        assert_eq!(packed.points.len(), 4 * POINT_BYTES);
        assert_eq!(packed.records.len(), 4 * RECORD_BYTES);
        for (i, s) in strokes.iter().enumerate() {
            let r = &packed.records[i * RECORD_BYTES..][..RECORD_BYTES];
            assert_eq!(point(&packed, u32_at(r, 0)), s.a);
            assert_eq!(point(&packed, u32_at(r, 4)), s.b);
        }
    }

    #[test]
    fn a_record_keeps_what_the_wire_shader_reads() {
        let mut s = stroke([0., 0., 0.], [1., 0., 0.]);
        (s.width, s.uses, s.always) = (2., 2., true);
        let packed = pack(&[s]);
        let r = &packed.records;
        assert_eq!(&r[8..12], &[10, 20, 30, 255]);
        assert_eq!(&r[12..16], &[0, 0, 127, FLAG_ALWAYS | FLAG_TWICE]);
        let width = (2. * crate::gpu::STROKE_WIDTH_STEPS) as u8;
        assert_eq!(&r[16..20], &[0, 127, 0, width]);
        // A plain stroke sets no flag; a normal's negative side survives.
        let mut plain = stroke([0., 0., 0.], [1., 0., 0.]);
        plain.sides[0] = [0., 0., -1.];
        let r = pack(&[plain]).records;
        assert_eq!(&r[12..16], &[0, 0, 129, 0]);
    }

    #[test]
    fn many_runs_number_their_points_after_each_other() {
        // A chain longer than two runs: each stroke's ends still read back,
        // and only the ends shared across a run's border are doubled.
        let n = RUN * 2 + 7;
        let strokes: Vec<_> = (0..n)
            .map(|i| stroke([i as f32, 0., 0.], [i as f32 + 1., 0., 0.]))
            .collect();
        let packed = pack(&strokes);
        assert_eq!(packed.points.len(), (n + 1 + 2) * POINT_BYTES);
        for i in [0, RUN - 1, RUN, 2 * RUN, n - 1] {
            let r = &packed.records[i * RECORD_BYTES..][..RECORD_BYTES];
            assert_eq!(point(&packed, u32_at(r, 0)), strokes[i].a);
            assert_eq!(point(&packed, u32_at(r, 4)), strokes[i].b);
        }
    }
}
