//! Motion blur for Particle Surfaces (physics_motion.rs). On a scene moved
//! off the frame its simulation shows, a surface is the shown frame's
//! surface (built from the particles as that frame shows them, so the one
//! already cached) with each of its points moved at the velocity of the
//! particles around it. Every sample across the shutter then has the same
//! polygons and Cycles blurs the surface; built again from the moved
//! particles, each sample would have other polygons and nothing would blur.
//!
//! A point's velocity is the particles' within the surface's reach,
//! weighted (1 − d²/r²)³ like the mesher's own falloff; a point smoothing
//! carried beyond that reach takes its nearest particle's. *Provisional*
//! (PHYS-Q45).

use glam::DVec3;

use crate::fxhash::FxHashMap;
use crate::physics_motion::Moved;
use crate::{Mesh, MeshSlot, Result, Scene};

/// Surface `id` on a scene moved as `moved` says: `None` when it isn't an
/// enabled surface with a source, as `Scene::particle_surface_mesh`.
pub(crate) fn moved_slot(scene: &Scene, id: u64, moved: &Moved) -> Option<Result<MeshSlot>> {
    let job = scene.particle_surface_job(id, &moved.points)?;
    let slot = match job.and_then(|j| j.run()) {
        Ok(slot) => slot,
        Err(e) => return Some(Err(e)),
    };
    Some(Ok(moved_surface(scene, id, moved, &slot).unwrap_or(slot)))
}

/// The shown frame's surface `slot` moved as far as `moved` says; `None`
/// where it stays (its source isn't simulated, or has no velocities).
fn moved_surface(scene: &Scene, id: u64, moved: &Moved, slot: &MeshSlot) -> Option<MeshSlot> {
    let s = scene.item(id)?.particle_surface()?;
    let source = s.source?;
    let data = &moved.points.get(source)?.data;
    let seconds = scene.physics_motion.parts()?.seconds.get(&source)? * moved.frames;
    if data.is_empty() || data.velocities.len() != data.len() {
        return None;
    }
    let largest = if s.use_sizes {
        data.sizes.iter().copied().fold(1.0, f64::max)
    } else {
        1.0
    };
    let field = VelocityField::new(
        &data.positions,
        &data.velocities,
        s.radius * s.reach * largest,
    );
    let world = scene.world_matrix(id).ok()?;
    let local = world.inverse();
    let mesh: &Mesh = slot;
    let vertices = (mesh.vertices.iter())
        .map(|p| {
            let at = world.transform_point3(*p);
            local.transform_point3(at + field.at(at) * seconds)
        })
        .collect();
    Some(
        Mesh {
            vertices,
            ..Mesh::clone(mesh)
        }
        .into(),
    )
}

/// The particles' velocities, looked up near a point through a grid of
/// cells one reach wide.
pub(crate) struct VelocityField<'a> {
    positions: &'a [DVec3],
    velocities: &'a [DVec3],
    reach: f64,
    cells: FxHashMap<[i64; 3], Vec<u32>>,
}

impl<'a> VelocityField<'a> {
    pub(crate) fn new(positions: &'a [DVec3], velocities: &'a [DVec3], reach: f64) -> Self {
        let reach = reach.max(f64::MIN_POSITIVE);
        let mut cells: FxHashMap<[i64; 3], Vec<u32>> = FxHashMap::default();
        for (i, p) in positions.iter().enumerate() {
            cells.entry(cell(*p, reach)).or_default().push(i as u32);
        }
        Self {
            positions,
            velocities,
            reach,
            cells,
        }
    }

    /// The velocity at `x`: the particles' within reach, weighted; else
    /// the nearest one's in the cells around; else none.
    pub(crate) fn at(&self, x: DVec3) -> DVec3 {
        let [cx, cy, cz] = cell(x, self.reach);
        let r2 = self.reach * self.reach;
        let (mut sum, mut weight) = (DVec3::ZERO, 0.0);
        let mut nearest = (f64::INFINITY, DVec3::ZERO);
        for key in (-1..=1).flat_map(|i| {
            (-1..=1).flat_map(move |j| (-1..=1).map(move |k| [cx + i, cy + j, cz + k]))
        }) {
            for &n in self.cells.get(&key).into_iter().flatten() {
                let (p, v) = (self.positions[n as usize], self.velocities[n as usize]);
                let d2 = p.distance_squared(x);
                if d2 < nearest.0 {
                    nearest = (d2, v);
                }
                let q = 1.0 - d2 / r2;
                if q > 0.0 {
                    let w = q * q * q;
                    sum += v * w;
                    weight += w;
                }
            }
        }
        if weight > 0.0 {
            sum / weight
        } else {
            nearest.1
        }
    }
}

/// The cell `p` falls in, for cells `size` wide.
fn cell(p: DVec3, size: f64) -> [i64; 3] {
    let c = (p / size).floor();
    [c.x as i64, c.y as i64, c.z as i64]
}
