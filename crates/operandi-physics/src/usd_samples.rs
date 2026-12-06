//! Simulated motion as a USD text layer (`.usda`): one Xform per body with
//! translate and orient time samples per frame, and its colliders as meshes
//! (Operandi's USD import reads meshes, not Cube / Sphere / Capsule prims),
//! so the result can be looked at in today's Operandi (File > Import) or any
//! USD viewer. Plain text, no OpenUSD.
//!
//! Y is up, one unit is one metre, time codes are frame numbers.

use std::fmt::Write;

use crate::collider_mesh::shape_mesh;
use crate::particles::ParticleSystemDesc;
use crate::results::FrameState;
use crate::setup::{BodyId, ColliderDesc, Pose, Quat, Vec3};
use crate::simulation::Simulation;

/// The prim every body sits under.
const ROOT_PRIM: &str = "Simulation";

impl Simulation {
    /// Every cached frame (valid or stale) of the range as a USD layer.
    pub fn to_usda(&self) -> String {
        let s = &self.setup.settings;
        let frames: Vec<&FrameState> = (s.frame_start..=s.frame_end)
            .filter_map(|f| self.frame(f).map(|v| v.state))
            .collect();
        let last = frames.last().map_or(s.frame_start, |f| f.frame);
        let fps = s.frame_rate.fps();
        let mut out = String::new();
        // Writing to a String can't fail.
        let _ = write!(
            out,
            "#usda 1.0\n(\n    defaultPrim = \"{ROOT_PRIM}\"\n    framesPerSecond = {fps}\n    \
             timeCodesPerSecond = {fps}\n    startTimeCode = {}\n    endTimeCode = {last}\n    \
             metersPerUnit = 1\n    upAxis = \"Y\"\n)\n\ndef Xform \"{ROOT_PRIM}\"\n{{\n",
            s.frame_start
        );
        for body in &self.setup.bodies {
            let poses: Vec<(i32, Pose)> = frames
                .iter()
                .filter_map(|f| f.body(body.id).map(|b| (f.frame, b.pose)))
                .collect();
            let colliders: Vec<&ColliderDesc> = self
                .setup
                .colliders
                .iter()
                .filter(|c| c.body == body.id)
                .collect();
            write_body(&mut out, body.id, &poses, &colliders);
        }
        for system in &self.setup.particles {
            write_particles(&mut out, system, &frames);
        }
        out.push_str("}\n");
        out
    }
}

fn write_body(out: &mut String, id: BodyId, poses: &[(i32, Pose)], colliders: &[&ColliderDesc]) {
    let _ = writeln!(out, "    def Xform \"body_{}\"\n    {{", id.0);
    let indent = "        ";
    let moves = poses.windows(2).any(|w| w[0].1 != w[1].1);
    if moves {
        let _ = writeln!(out, "{indent}float3 xformOp:translate.timeSamples = {{");
        for (frame, pose) in poses {
            let _ = writeln!(out, "{indent}    {frame}: {},", vec3(pose.position));
        }
        let _ = writeln!(
            out,
            "{indent}}}\n{indent}quatf xformOp:orient.timeSamples = {{"
        );
        for (frame, pose) in poses {
            let _ = writeln!(out, "{indent}    {frame}: {},", quat(pose.rotation));
        }
        let _ = writeln!(out, "{indent}}}");
    } else {
        let pose = poses.first().map_or(Pose::IDENTITY, |p| p.1);
        write_static_pose(out, indent, pose);
    }
    let _ = writeln!(
        out,
        "{indent}uniform token[] xformOpOrder = [\"xformOp:translate\", \"xformOp:orient\"]"
    );
    for (i, collider) in colliders.iter().enumerate() {
        write_collider(out, i, collider);
    }
    let _ = writeln!(out, "    }}");
}

fn write_static_pose(out: &mut String, indent: &str, pose: Pose) {
    let _ = writeln!(
        out,
        "{indent}float3 xformOp:translate = {}",
        vec3(pose.position)
    );
    let _ = writeln!(
        out,
        "{indent}quatf xformOp:orient = {}",
        quat(pose.rotation)
    );
}

fn write_collider(out: &mut String, index: usize, collider: &ColliderDesc) {
    let indent = "            ";
    let mesh = shape_mesh(&collider.shape);
    let counts: Vec<String> = mesh.polygons.iter().map(|p| p.len().to_string()).collect();
    let indices: Vec<String> = mesh.polygons.iter().flatten().map(u32::to_string).collect();
    let points: Vec<String> = mesh.points.iter().map(|&p| vec3(p)).collect();
    let _ = writeln!(out, "        def Mesh \"collider_{index}\"\n        {{");
    let _ = writeln!(
        out,
        "{indent}int[] faceVertexCounts = [{}]",
        counts.join(", ")
    );
    let _ = writeln!(
        out,
        "{indent}int[] faceVertexIndices = [{}]",
        indices.join(", ")
    );
    let _ = writeln!(out, "{indent}point3f[] points = [{}]", points.join(", "));
    let _ = writeln!(out, "{indent}uniform token subdivisionScheme = \"none\"");
    write_static_pose(out, indent, collider.offset);
    let _ = writeln!(
        out,
        "{indent}uniform token[] xformOpOrder = [\"xformOp:translate\", \"xformOp:orient\"]\n        }}"
    );
}

/// A particle system as a `Points` prim: positions, ids, widths,
/// orientations and velocities as time samples per frame (stage 4). A
/// renderer draws spheres; a PointInstancer reads the same ids,
/// orientations and `primvars:prototype` indices.
fn write_particles(out: &mut String, system: &ParticleSystemDesc, frames: &[&FrameState]) {
    let indent = "        ";
    let _ = writeln!(out, "    def Points \"particles_{}\"\n    {{", system.id.0);
    let of_system = |f: &&FrameState| {
        f.particles
            .iter()
            .find(|p| p.system == system.id)
            .map(|p| (f.frame, p.clone()))
    };
    let samples: Vec<(i32, crate::particles::ParticleFrame)> =
        frames.iter().filter_map(of_system).collect();
    let mut attribute =
        |kind: &str, name: &str, value: &dyn Fn(&crate::particles::ParticleFrame) -> String| {
            let _ = writeln!(out, "{indent}{kind} {name}.timeSamples = {{");
            for (frame, p) in &samples {
                let _ = writeln!(out, "{indent}    {frame}: [{}],", value(p));
            }
            let _ = writeln!(out, "{indent}}}");
        };
    attribute("point3f[]", "points", &|p| {
        join(p.positions.iter().map(|&v| vec3(v)))
    });
    attribute("int64[]", "ids", &|p| {
        join(p.ids.iter().map(u64::to_string))
    });
    attribute("float[]", "widths", &|p| {
        join(
            p.scales
                .iter()
                .map(|s| (2.0 * system.radius * s).to_string()),
        )
    });
    attribute("vector3f[]", "velocities", &|p| {
        join(p.velocities.iter().map(|&v| vec3(v)))
    });
    attribute("quatf[]", "primvars:orientation", &|p| {
        join(p.orientations.iter().map(|&q| quat(q)))
    });
    attribute("int[]", "primvars:prototype", &|p| {
        join(p.prototypes.iter().map(u32::to_string))
    });
    let _ = writeln!(out, "    }}");
}

fn join(items: impl Iterator<Item = String>) -> String {
    items.collect::<Vec<_>>().join(", ")
}

fn vec3(v: Vec3) -> String {
    format!("({}, {}, {})", v[0], v[1], v[2])
}

/// USD writes quaternions real part first.
fn quat(q: Quat) -> String {
    format!("({}, {}, {}, {})", q[3], q[0], q[1], q[2])
}
