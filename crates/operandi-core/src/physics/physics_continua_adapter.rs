//! Turns material bodies (physics_continua.rs) into the physics crate's
//! MPM bodies (sand, snow, soil, slurry) and FLIP domains (liquid). Part of
//! the adapter (`physics_adapter.rs`): read once, at the solver's start
//! frame; the mesh only says where the material starts.
use glam::DVec3;
use operandi_physics as op;

use crate::physics_adapter::SolverSetup;
use crate::physics_continua::{ContinuumKind, ContinuumSettings};
use crate::physics_items::BodyRole;
use crate::{Item, Result, Scene};

/// Adds every enabled material body of solver `solver_id`, from `start`,
/// the scene at the start frame.
pub(crate) fn add_continua(start: &Scene, solver_id: u64, out: &mut SolverSetup) -> Result<()> {
    for item in start.continua() {
        let c = item.continuum().expect("filtered");
        if !c.enabled || start.solver_of_continuum(item) != Some(solver_id) {
            continue;
        }
        let shape = match world_triangles(start, item) {
            Ok(shape) => shape,
            Err(e) => {
                out.problems.push(format!("{}: {e}", item.name));
                continue;
            }
        };
        let (mut lo, hi) = c.domain(shape.lo, shape.hi);
        if c.domain_min.is_none()
            && let Some(top) = ground_below(start, solver_id, item.id, shape.lo.y, lo, hi)
        {
            let floor = top - FLOOR_BELOW_GROUND_CELLS * c.resolution;
            if floor < lo.y {
                let mut deeper = lo;
                deeper.y = floor;
                if fits_the_grid(deeper, hi, c.resolution) {
                    lo = deeper;
                } else {
                    out.problems.push(format!(
                        "{}: the ground is too far below for the automatic domain; \
                         set the domain box or use larger cells",
                        item.name
                    ));
                }
            }
        }
        let corners = (lo.as_vec3().to_array(), hi.as_vec3().to_array());
        if c.kind.is_flip() {
            out.setup.flips.push(flip_desc(item.id, c, &shape, corners));
        } else {
            out.setup.mpms.push(mpm_desc(item.id, c, shape, corners));
        }
    }
    Ok(())
}

/// A mesh's points in world space, its polygons as triangles, and its
/// world bounds.
pub(crate) struct WorldShape {
    pub points: Vec<op::Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub lo: DVec3,
    pub hi: DVec3,
}

pub(crate) fn world_triangles(scene: &Scene, item: &Item) -> Result<WorldShape> {
    let world = scene.world_matrix(item.id)?;
    let mesh = &item.mesh;
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let mut points = Vec::with_capacity(mesh.vertices.len());
    for p in &mesh.vertices {
        let w = world.transform_point3(*p);
        if !w.is_finite() {
            return Err("a point isn't finite".into());
        }
        lo = lo.min(w);
        hi = hi.max(w);
        points.push(w.as_vec3().to_array());
    }
    let mut triangles = Vec::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        if mesh.is_polyline(f) || face.vertices.len() < 3 {
            continue;
        }
        let first = face.vertices[0];
        for pair in face.vertices[1..].windows(2) {
            if first != pair[0] && pair[0] != pair[1] && first != pair[1] {
                triangles.push([first, pair[0], pair[1]]);
            }
        }
    }
    if triangles.is_empty() {
        return Err(
            "sand, snow, soil and liquids fill a closed mesh; this one has no polygons".into(),
        );
    }
    Ok(WorldShape {
        points,
        triangles,
        lo,
        hi,
    })
}

/// How far below the ground's top the automatic domain's floor goes, in
/// cells: past the domain's wall cells, so the ground holds the material
/// and the floor never does.
const FLOOR_BELOW_GROUND_CELLS: f64 = 4.0;

/// The top of the highest collider or kinematic body of solver `solver_id`
/// that lies under the material (its top below `bottom`, the material's
/// lowest point) and overlaps the domain `lo`..`hi` seen from above. The
/// automatic domain reaches down to it, so the material falls onto the
/// ground instead of stopping on the domain's floor in the air.
fn ground_below(
    start: &Scene,
    solver_id: u64,
    material: u64,
    bottom: f64,
    lo: DVec3,
    hi: DVec3,
) -> Option<f64> {
    start
        .items
        .iter()
        .filter(|i| i.id != material && start.solver_of(i) == Some(solver_id))
        .filter(|i| {
            i.physics_body()
                .is_some_and(|b| b.role != BodyRole::Dynamic)
        })
        .filter_map(|i| world_triangles(start, i).ok())
        .filter(|g| g.hi.y <= bottom)
        .filter(|g| g.lo.x <= hi.x && g.hi.x >= lo.x && g.lo.z <= hi.z && g.hi.z >= lo.z)
        .map(|g| g.hi.y)
        .reduce(f64::max)
}

/// Whether a domain `lo`..`hi` with `cell` sized cells stays within the
/// solvers' grid limits (the smaller of MPM's and FLIP's).
fn fits_the_grid(lo: DVec3, hi: DVec3, cell: f64) -> bool {
    if cell <= 0.0 {
        return false;
    }
    let n = ((hi - lo) / cell).ceil() + DVec3::ONE;
    let nodes = n.x * n.y * n.z;
    nodes <= (op::MAX_MPM_GRID_NODES as f64).min(op::MAX_FLIP_VOXELS as f64)
}

fn mpm_material(c: &ContinuumSettings) -> op::MpmMaterial {
    match c.kind {
        ContinuumKind::Sand => op::MpmMaterial::Sand {
            friction_angle: c.friction_angle as f32,
        },
        ContinuumKind::Snow => op::MpmMaterial::snow(),
        ContinuumKind::Soil => op::MpmMaterial::Soil {
            friction_angle: c.friction_angle as f32,
            cohesion: c.cohesion as f32,
        },
        ContinuumKind::Slurry | ContinuumKind::Liquid => op::MpmMaterial::Liquid {
            bulk_modulus: 2.0e5,
            viscosity: c.viscosity as f32,
        },
    }
}

fn mpm_desc(
    id: u64,
    c: &ContinuumSettings,
    shape: WorldShape,
    (dmin, dmax): (op::Vec3, op::Vec3),
) -> op::MpmDesc {
    let source = op::MpmSource::Mesh {
        points: shape.points,
        triangles: shape.triangles,
    };
    let mut d = op::MpmDesc::new(
        op::MpmId(id),
        mpm_material(c),
        source,
        c.resolution as f32,
        dmin,
        dmax,
    );
    if c.stiffness > 0.0 {
        d.youngs_modulus = c.stiffness as f32;
    }
    if c.density > 0.0 {
        d.density = c.density as f32;
    }
    d.initial_velocity = c.velocity.as_vec3().to_array();
    d.gravity_scale = c.gravity_scale as f32;
    d.collide = c.collide;
    d.friction = c.friction as f32;
    d
}

const _: () = assert!(
    crate::physics_continua::MAX_NARROW_BAND == op::MAX_NARROW_BAND,
    "the settings' narrow band limit is the solver's"
);

fn flip_desc(
    id: u64,
    c: &ContinuumSettings,
    shape: &WorldShape,
    (dmin, dmax): (op::Vec3, op::Vec3),
) -> op::FlipDesc {
    let mut d = op::FlipDesc::new(op::FlipId(id), dmin, dmax, c.resolution as f32);
    let triangles = shape
        .triangles
        .iter()
        .map(|t| t.map(|i| shape.points[i as usize]))
        .collect();
    d.fills.push(op::FlipFill {
        shape: op::FlipShape::Mesh { triangles },
        frame: op::Pose::IDENTITY,
        velocity: c.velocity.as_vec3().to_array(),
    });
    d.flip_ratio = c.flip_ratio as f32;
    d.gravity_scale = c.gravity_scale as f32;
    d.collide = c.collide;
    d.no_slip = c.no_slip;
    d.closed_walls[3] = !c.open_top;
    d.transfer = if c.apic {
        op::FlipTransfer::Apic
    } else {
        op::FlipTransfer::Flip
    };
    d.reseed = c.reseed;
    d.keep_sheets = c.reseed;
    d.surface_tension = c.surface_tension as f32;
    d.narrow_band = c.narrow_band;
    d
}
