//! Particles and a body's thin wall (particle_world.rs `first_touch`): a
//! glass made of a mesh with no inside holds a crowd of particles that
//! Keep Apart presses against its wall and bottom.

use crate::test_scenes::*;
use crate::*;

/// The glass's radius and height, metres.
const RADIUS: f32 = 0.035;
const HEIGHT: f32 = 0.1;

/// An open cup of `sides` sides: a bottom and a wall, one sheet of
/// triangles each, no thickness.
fn cup(sides: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = vec![[0.0; 3]];
    for s in 0..sides {
        let a = s as f32 / sides as f32 * std::f32::consts::TAU;
        points.push([RADIUS * a.cos(), 0.0, RADIUS * a.sin()]);
        points.push([RADIUS * a.cos(), HEIGHT, RADIUS * a.sin()]);
    }
    let mut triangles = Vec::new();
    for s in 0..sides {
        let (a, b) = (1 + 2 * s, 1 + 2 * ((s + 1) % sides));
        triangles.push([0, b, a]);
        triangles.push([a, b, a + 1]);
        triangles.push([b, b + 1, a + 1]);
    }
    (points, triangles)
}

/// Pushed by their neighbours, particles moved through a wall with no
/// inside by less than their radius in a substep. The wall was only
/// cast against for moves longer than that, and from where the velocity
/// said the particle had been, not where Keep Apart had put it: past
/// the wall, the overlap test pushed it out on the far side.
#[test]
fn a_thin_walled_glass_holds_a_crowd_of_particles() {
    let frames = 36;
    let mut setup = falling_cubes(0, frames);
    setup.bodies.clear();
    setup.colliders.clear();
    let (points, triangles) = cup(32);
    setup.bodies.push(body(2, BodyKind::Static, [0.0; 3]));
    setup.colliders.push(collider(
        BodyId(2),
        ColliderShape::TriMesh { points, triangles },
    ));
    let mut system = ParticleSystemDesc::new(ParticleSystemId(20));
    system.radius = 0.0012;
    system.collide = true;
    system.keep_apart = true;
    system.friction = 0.5;
    system.max_particles = 10_000;
    let mut e = EmitterDesc::new(EmitterId(1), Pose::at([0.0, 0.05, 0.0]), 2, 3);
    e.source = EmitterSource::Box {
        half_extents: [0.022, 0.04, 0.022],
    };
    e.rate = 0.0;
    e.burst = 8000;
    e.speed = 0.0;
    e.lifetime = 0.0;
    system.emitters.push(e);
    setup.particles.push(system);
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(frames, &std::sync::atomic::AtomicBool::new(false), |_| {})
        .unwrap();
    for frame in [12, 24, 36] {
        let p = &sim.frame(frame).unwrap().state.particles[0];
        let out = (p.positions.iter())
            .filter(|p| p[0].hypot(p[2]) > RADIUS + 1.0e-3 || p[1] < -1.0e-3)
            .count();
        println!(
            "frame {frame}: {} particles, {out} out of the glass",
            p.positions.len()
        );
        assert!(p.positions.len() > 7000, "frame {frame}");
        assert_eq!(out, 0, "frame {frame}");
    }
}
