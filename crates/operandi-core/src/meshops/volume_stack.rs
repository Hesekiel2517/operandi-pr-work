//! Deformers acting on a VDB Volume (VDB-Q2, provisional), the way they
//! act on Gaussian Splats (splat_stack.rs): the item's own Mesh Stack
//! takes Deformers-folder steps only, each shaped by its own Falloffs
//! slot, and Skin and Wrap go through a proxy mesh. The voxels are never
//! touched: turning the steps off shows the volume as read.
//!
//! How, and why this way: the viewport ray marches the brick atlas in the
//! volume's texel space (volume_gpu.rs), so a deformed volume needs, for
//! every point the ray passes, where that point was before the
//! deformation. That is the inverse of the deformation, which deformers
//! don't give. So:
//!
//! 1. a **lattice** of points over the volume's box (a cell beyond it on
//!    every side) is moved by the same steps that move splats, on the same
//!    carrier (`SplatDrive::run`), so every deformer, falloff, proxy and
//!    animated value behaves exactly as it does on splats and meshes;
//! 2. the moved cells are turned around into a **deformation field**: a
//!    regular grid over the moved lattice's box whose every point holds
//!    the texel it came from (Newton's method on the moved cell that
//!    holds it), or nothing where no cell reaches;
//! 3. the viewport draws the field's box and, at each sample, reads the
//!    field (trilinear) to find the texel to sample.
//!
//! The field is a few megabytes whatever the volume's size, is worked out
//! in the background (the app's volume_deform_cache.rs), and doesn't need
//! the voxels, only the box. Sharp folds smaller than a lattice cell are
//! smoothed out (provisional: 32 cells along the longest side, a 64-cell
//! field).
use crate::mesh_stack::OpStatus;
use crate::splat_cloud::Splat;
use crate::splat_stack::SplatDrive;
use crate::volume::Volume;
use crate::volume_bricks::{BRICK, Bricks, EMPTY};
use glam::{DMat3, DMat4, DVec3, Vec3};
use std::sync::atomic::{AtomicBool, Ordering};

/// What moves a VDB Volume: its proxy's points, then its own deformer
/// steps. The same as a Gaussian Splats item's, so the same code runs them.
pub type VolumeDrive = SplatDrive;

/// Lattice cells along the volume box's longest side.
pub const LATTICE_CELLS: u32 = 32;
/// Field cells along the moved lattice box's longest side.
pub const FIELD_CELLS: u32 = 64;

/// The points the deformers move: a regular grid over the volume's texel
/// box, one cell beyond it on every side, so the moved lattice covers the
/// whole volume and a little air around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Lattice {
    /// Cells per axis (points are one more).
    pub cells: [u32; 3],
    /// The first point, in texel space.
    pub origin: DVec3,
    /// Between neighbouring points, in texels.
    pub step: DVec3,
}

impl Lattice {
    /// The lattice for a texel box of size `dims`.
    pub fn new(dims: DVec3) -> Self {
        let dims = dims.max(DVec3::splat(1.0));
        let longest = dims.max_element();
        let inner = dims.to_array().map(|d| {
            ((f64::from(LATTICE_CELLS) * d / longest).ceil() as u32).clamp(1, LATTICE_CELLS)
        });
        let step = DVec3::new(
            dims.x / f64::from(inner[0]),
            dims.y / f64::from(inner[1]),
            dims.z / f64::from(inner[2]),
        );
        Self {
            cells: inner.map(|c| c + 2),
            origin: -step,
            step,
        }
    }

    pub fn counts(&self) -> [usize; 3] {
        self.cells.map(|c| c as usize + 1)
    }

    /// Point `(i, j, k)` in texel space.
    pub fn point(&self, i: usize, j: usize, k: usize) -> DVec3 {
        self.origin + DVec3::new(i as f64, j as f64, k as f64) * self.step
    }

    /// Every point in texel space, x fastest, then y, then z.
    pub fn points(&self) -> Vec<DVec3> {
        let [nx, ny, nz] = self.counts();
        let mut out = Vec::with_capacity(nx * ny * nz);
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    out.push(self.point(i, j, k));
                }
            }
        }
        out
    }
}

/// Where each point of the deformed volume was before the deformation.
#[derive(Clone, Debug, PartialEq)]
pub struct DeformField {
    /// Field space (the box from 0 to `dims`) into the item's space: a
    /// move and an even scale, so a field unit is about one texel.
    pub box_to_item: DMat4,
    /// The box's size in field units.
    pub dims: DVec3,
    /// Grid cells per axis (points are one more).
    pub cells: [u32; 3],
    /// Per grid point (x fastest): the texel it came from, and 1 in `w`
    /// where a moved cell reaches it (0 where none does).
    pub rest: Vec<[f32; 4]>,
    /// The most the deformation squeezes the volume (moved length over
    /// rest length, at most 1): the viewport's empty-brick jumps shrink by
    /// it, so a squeezed brick isn't jumped over.
    pub shrink: f32,
}

impl DeformField {
    /// Points per axis.
    pub fn counts(&self) -> [usize; 3] {
        self.cells.map(|c| c as usize + 1)
    }

    /// The deformed volume's box in the item's space.
    pub fn item_bounds(&self) -> [DVec3; 2] {
        [
            self.box_to_item.transform_point3(DVec3::ZERO),
            self.box_to_item.transform_point3(self.dims),
        ]
    }

    /// The texel field point `f` came from, as the viewport reads it
    /// (trilinear over the grid points a cell reaches); `None` outside
    /// what the moved lattice covers.
    pub fn rest_at(&self, f: DVec3) -> Option<DVec3> {
        let cells = DVec3::new(
            f64::from(self.cells[0]),
            f64::from(self.cells[1]),
            f64::from(self.cells[2]),
        );
        let g = f / self.dims * cells;
        if !g.is_finite() || g.cmplt(DVec3::ZERO).any() || g.cmpgt(cells).any() {
            return None;
        }
        let base = g.floor().min(cells - 1.0).max(DVec3::ZERO);
        let t = g - base;
        let [nx, ny, _] = self.counts();
        let (bx, by, bz) = (base.x as usize, base.y as usize, base.z as usize);
        let (mut sum, mut weight) = (DVec3::ZERO, 0.0);
        for c in 0..8 {
            let (dx, dy, dz) = (c & 1, (c >> 1) & 1, (c >> 2) & 1);
            let w = if dx == 1 { t.x } else { 1.0 - t.x }
                * if dy == 1 { t.y } else { 1.0 - t.y }
                * if dz == 1 { t.z } else { 1.0 - t.z };
            let r = self.rest[(bz + dz) * nx * ny + (by + dy) * nx + bx + dx];
            sum += DVec3::new(r[0].into(), r[1].into(), r[2].into()) * (w * f64::from(r[3]));
            weight += w * f64::from(r[3]);
        }
        (weight >= 0.5).then(|| sum / weight)
    }
}

/// A lattice point as a splat for the splat carrier (`SplatDrive::run`):
/// only its centre is read back.
fn lattice_splat(p: Vec3, size: f32) -> Splat {
    Splat {
        position: p,
        axis_u: Vec3::X * size,
        axis_v: Vec3::Y * size,
        rgb: Vec3::ZERO,
        alpha: 1.0,
        max_scale: size,
        sh1: [0.0; 9],
        radius: size,
        index: 0,
    }
}

/// The deformation field for a volume whose texel box (from 0 to `dims`)
/// sits in the item's space by `box_to_item` ([`Volume::box_to_item`]),
/// as `drive` moves it, and how each step ended. `None` when `cancel` is
/// set. Uses every core.
pub fn deformation_field(
    box_to_item: DMat4,
    dims: DVec3,
    drive: &VolumeDrive,
    cancel: &AtomicBool,
) -> Option<(DeformField, Vec<OpStatus>)> {
    let lattice = Lattice::new(dims);
    let rest = lattice.points();
    let size = (box_to_item.transform_vector3(lattice.step).length() / 3f64.sqrt()) as f32;
    let splats: Vec<Splat> = rest
        .iter()
        .map(|p| lattice_splat(box_to_item.transform_point3(*p).as_vec3(), size))
        .collect();
    let (deformation, statuses) = drive.run(&splats, None, cancel)?;
    // A point a step couldn't move (not finite) stays where it was.
    let moved: Vec<DVec3> = deformation
        .moved
        .iter()
        .zip(&splats)
        .map(|(q, s)| if q.is_finite() { *q } else { s.position }.as_dvec3())
        .collect();
    // Field units: about one texel, the volume's own sample spacing.
    let det = DMat3::from_mat4(box_to_item).determinant().abs();
    let per_unit = if det.is_finite() && det > 1e-300 {
        1.0 / det.cbrt()
    } else {
        1.0
    };
    let lo = moved
        .iter()
        .fold(DVec3::splat(f64::INFINITY), |a, p| a.min(*p));
    let hi = moved
        .iter()
        .fold(DVec3::splat(f64::NEG_INFINITY), |a, p| a.max(*p));
    let field_dims = ((hi - lo) * per_unit).max(DVec3::splat(1.0));
    let longest = field_dims.max_element();
    let cells = field_dims
        .to_array()
        .map(|d| ((f64::from(FIELD_CELLS) * d / longest).ceil() as u32).clamp(1, FIELD_CELLS));
    let cell = field_dims
        / DVec3::new(
            f64::from(cells[0]),
            f64::from(cells[1]),
            f64::from(cells[2]),
        );
    let field: Vec<DVec3> = moved.iter().map(|q| (*q - lo) * per_unit).collect();
    let field_rest = invert(&lattice, &field, cells, cell, cancel)?;
    let shrink = squeeze(&lattice, &rest, &field) as f32;
    let box_to_item = DMat4::from_translation(lo) * DMat4::from_scale(DVec3::splat(1.0 / per_unit));
    Some((
        DeformField {
            box_to_item,
            dims: field_dims,
            cells,
            rest: field_rest,
            shrink,
        },
        statuses,
    ))
}

/// The lattice cell corner `c` (bit 0 x, bit 1 y, bit 2 z) of cell
/// `(i, j, k)`, as an index into the lattice's points.
fn corner(lattice: &Lattice, i: usize, j: usize, k: usize, c: usize) -> usize {
    let [nx, ny, _] = lattice.counts();
    (k + ((c >> 2) & 1)) * nx * ny + (j + ((c >> 1) & 1)) * nx + i + (c & 1)
}

/// The trilinear point at `u` of a cell with corners `p`, and its
/// derivative.
fn trilinear(p: &[DVec3; 8], u: DVec3) -> (DVec3, DMat3) {
    let (mut x, mut du, mut dv, mut dw) = (DVec3::ZERO, DVec3::ZERO, DVec3::ZERO, DVec3::ZERO);
    for (c, q) in p.iter().enumerate() {
        let (a, b, d) = (c & 1 == 1, (c >> 1) & 1 == 1, (c >> 2) & 1 == 1);
        let wx = if a { u.x } else { 1.0 - u.x };
        let wy = if b { u.y } else { 1.0 - u.y };
        let wz = if d { u.z } else { 1.0 - u.z };
        let sx = if a { 1.0 } else { -1.0 };
        let sy = if b { 1.0 } else { -1.0 };
        let sz = if d { 1.0 } else { -1.0 };
        x += *q * (wx * wy * wz);
        du += *q * (sx * wy * wz);
        dv += *q * (wx * sy * wz);
        dw += *q * (wx * wy * sz);
    }
    (x, DMat3::from_cols(du, dv, dw))
}

/// Where in a moved cell with corners `p` the point `x` is (each of u, v,
/// w in 0..1), by Newton's method from the cell's middle.
fn inside_cell(p: &[DVec3; 8], x: DVec3, tolerance: f64) -> Option<DVec3> {
    let mut u = DVec3::splat(0.5);
    for _ in 0..20 {
        let (at, d) = trilinear(p, u);
        let miss = at - x;
        if miss.length() <= tolerance {
            let slack = 1e-4;
            return (u.cmpge(DVec3::splat(-slack)).all()
                && u.cmple(DVec3::splat(1.0 + slack)).all())
            .then_some(u);
        }
        let det = d.determinant();
        if !det.is_finite() || det.abs() < 1e-18 {
            return None;
        }
        u = (u - d.inverse() * miss).clamp(DVec3::splat(-0.5), DVec3::splat(1.5));
    }
    None
}

/// The field grid's rest texels: for every grid point, the texel of the
/// first moved cell (in lattice order) that holds it.
fn invert(
    lattice: &Lattice,
    field: &[DVec3],
    cells: [u32; 3],
    cell: DVec3,
    cancel: &AtomicBool,
) -> Option<Vec<[f32; 4]>> {
    let [cx, cy, cz] = lattice.cells.map(|c| c as usize);
    let counts = cells.map(|c| c as usize + 1);
    let limit = DVec3::new(
        f64::from(cells[0]),
        f64::from(cells[1]),
        f64::from(cells[2]),
    );
    // Each moved cell's corners and the grid points its box covers.
    struct Cell {
        at: [usize; 3],
        corners: [DVec3; 8],
        lo: [usize; 3],
        hi: [usize; 3],
    }
    let mut boxes = Vec::with_capacity(cx * cy * cz);
    for k in 0..cz {
        for j in 0..cy {
            for i in 0..cx {
                let corners: [DVec3; 8] =
                    std::array::from_fn(|c| field[corner(lattice, i, j, k, c)]);
                let lo = corners
                    .iter()
                    .fold(DVec3::splat(f64::INFINITY), |a, p| a.min(*p));
                let hi = corners
                    .iter()
                    .fold(DVec3::splat(f64::NEG_INFINITY), |a, p| a.max(*p));
                let g_lo = (lo / cell - 1e-6).ceil().max(DVec3::ZERO);
                let g_hi = (hi / cell + 1e-6).floor().min(limit);
                if g_lo.cmpgt(g_hi).any() {
                    continue;
                }
                boxes.push(Cell {
                    at: [i, j, k],
                    corners,
                    lo: g_lo.to_array().map(|v| v as usize),
                    hi: g_hi.to_array().map(|v| v as usize),
                });
            }
        }
    }
    let plane = counts[0] * counts[1];
    let mut out = vec![[0f32; 4]; plane * counts[2]];
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, counts[2]);
    let planes_each = counts[2].div_ceil(threads);
    let tolerance = cell.min_element() * 1e-4;
    std::thread::scope(|scope| {
        for (n, part) in out.chunks_mut(plane * planes_each).enumerate() {
            let boxes = &boxes;
            scope.spawn(move || {
                let first = n * planes_each;
                let last = first + part.len() / plane;
                for b in boxes {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    for gz in b.lo[2].max(first)..=b.hi[2].min(last.saturating_sub(1)) {
                        for gy in b.lo[1]..=b.hi[1] {
                            for gx in b.lo[0]..=b.hi[0] {
                                let slot = &mut part[(gz - first) * plane + gy * counts[0] + gx];
                                if slot[3] > 0.0 {
                                    continue;
                                }
                                let x = DVec3::new(gx as f64, gy as f64, gz as f64) * cell;
                                if let Some(u) = inside_cell(&b.corners, x, tolerance) {
                                    let at =
                                        DVec3::new(b.at[0] as f64, b.at[1] as f64, b.at[2] as f64);
                                    let r = lattice.origin + (at + u) * lattice.step;
                                    *slot = [r.x as f32, r.y as f32, r.z as f32, 1.0];
                                }
                            }
                        }
                    }
                }
            });
        }
    });
    (!cancel.load(Ordering::Relaxed)).then_some(out)
}

/// The smallest moved-over-rest length of any lattice edge, at most 1.
fn squeeze(lattice: &Lattice, rest: &[DVec3], field: &[DVec3]) -> f64 {
    let [nx, ny, nz] = lattice.counts();
    let mut least: f64 = 1.0;
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let a = k * nx * ny + j * nx + i;
                let next = [
                    (i + 1 < nx).then_some(a + 1),
                    (j + 1 < ny).then_some(a + nx),
                    (k + 1 < nz).then_some(a + nx * ny),
                ];
                for b in next.into_iter().flatten() {
                    let r = rest[b].distance(rest[a]);
                    if r > 0.0 {
                        least = least.min(field[b].distance(field[a]) / r);
                    }
                }
            }
        }
    }
    least.max(0.0)
}

/// `count` points spread through the volume's non-empty bricks (a few per
/// brick), in the item's space: the points of a new proxy mesh.
pub fn proxy_points(volume: &Volume, bricks: &Bricks, count: usize) -> Vec<DVec3> {
    let full: Vec<usize> = (0..bricks.indirection.len())
        .filter(|&s| bricks.indirection[s] != EMPTY)
        .collect();
    if full.is_empty() {
        return Vec::new();
    }
    // Points along each brick edge: n³ per brick, so about `count` in all.
    let per_brick = (count.max(1) as f64 / full.len() as f64).cbrt().floor();
    let n = (per_brick as usize).clamp(1, BRICK as usize);
    let [sx, sy, _] = bricks.slots.map(|s| s as usize);
    let m = volume.box_to_item(bricks);
    let edge = f64::from(BRICK) / n as f64;
    let mut out = Vec::with_capacity(full.len() * n * n * n);
    for s in full {
        let base = DVec3::new(
            (s % sx) as f64,
            ((s / sx) % sy) as f64,
            (s / (sx * sy)) as f64,
        ) * f64::from(BRICK);
        for k in 0..n {
            for j in 0..n {
                for i in 0..n {
                    let p = base + (DVec3::new(i as f64, j as f64, k as f64) + 0.5) * edge;
                    out.push(m.transform_point3(p));
                }
            }
        }
    }
    let step = (out.len() as f64 / count.max(1) as f64).max(1.0);
    (0..count.min(out.len()))
        .filter_map(|i| out.get((i as f64 * step) as usize).copied())
        .collect()
}

/// What moves VDB Volume `item` in `shown` (the evaluated scene; `scene`
/// is the document): its proxy's points, then its own deformer steps.
/// `current` evaluates linked stacks now; without it, `Ok(None)` while a
/// linked result is pending.
pub fn drive(
    scene: &crate::Scene,
    shown: &crate::Scene,
    runtime: &crate::mesh_stack::Runtime,
    item: u64,
    current: bool,
) -> crate::Result<Option<VolumeDrive>> {
    let it = scene
        .item(item)
        .filter(|i| i.is_volume())
        .ok_or("Select a VDB Volume")?;
    let volume = it.volume.as_deref().ok_or("Select a VDB Volume")?;
    let (ops, inputs) = match &it.mesh_stack {
        Some(stack) => match runtime.op_inputs(scene, it, current) {
            Some(inputs) => (stack.ops.clone(), inputs),
            None => return Ok(None),
        },
        None => (Vec::new(), Vec::new()),
    };
    let proxy = if volume.proxy == 0 {
        None
    } else {
        Some(crate::splat_item::proxy_points(
            scene,
            shown,
            item,
            volume.proxy,
        )?)
    };
    Ok(Some(VolumeDrive { proxy, ops, inputs }))
}
