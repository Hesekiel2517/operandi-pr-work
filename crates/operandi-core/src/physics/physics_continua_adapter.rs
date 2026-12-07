//! Turns material bodies (physics_continua.rs) into the physics crate's
//! MPM bodies (sand, snow, soil, slurry) and FLIP domains (liquid). Part of
//! the adapter (`physics_adapter.rs`): read once, at the solver's start
//! frame; the mesh only says where the material starts.
use glam::DVec3;
use operandi_physics as op;

use crate::physics_adapter::SolverSetup;
use crate::physics_continua::{ContinuumKind, ContinuumSettings};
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
        if c.kind.is_flip() {
            out.setup.flips.push(flip_desc(item.id, c, &shape));
        } else {
            out.setup.mpms.push(mpm_desc(item.id, c, shape));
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

fn corners(c: &ContinuumSettings, shape: &WorldShape) -> (op::Vec3, op::Vec3) {
    let (lo, hi) = c.domain(shape.lo, shape.hi);
    (lo.as_vec3().to_array(), hi.as_vec3().to_array())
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

fn mpm_desc(id: u64, c: &ContinuumSettings, shape: WorldShape) -> op::MpmDesc {
    let (dmin, dmax) = corners(c, &shape);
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

fn flip_desc(id: u64, c: &ContinuumSettings, shape: &WorldShape) -> op::FlipDesc {
    let (dmin, dmax) = corners(c, shape);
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
    d
}
