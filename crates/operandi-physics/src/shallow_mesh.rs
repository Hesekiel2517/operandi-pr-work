//! The water of a [`ShallowFrame`] as a mesh to show and render: a point
//! over every cell's centre at the surface, two triangles between every
//! four that have water. Where a corner is dry its point sinks a little
//! under the ground, so the mesh meets the ground along the shore instead
//! of ending in a step.
//!
//! Each point carries the water's depth, speed and foam there, for
//! shading (deep water darker, foam white, wet sand where it is thin).

use crate::setup::Vec3;
use crate::shallow::ShallowFrame;
use crate::shallow_grid::DRY;

/// How far under the ground a dry corner's point sits, as a share of a
/// cell: deep enough not to show through it, shallow enough that the
/// shore doesn't slope.
const SINK_SHARE: f32 = 0.25;

/// A water surface mesh with values per point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterMesh {
    pub positions: Vec<Vec3>,
    /// Counter-clockwise seen from above.
    pub triangles: Vec<[u32; 3]>,
    /// Per point: water depth (m), speed (m/s) and foam (0 to 1).
    pub depth: Vec<f32>,
    pub speed: Vec<f32>,
    pub foam: Vec<f32>,
    /// Per point: the water's velocity (for motion blur).
    pub velocity: Vec<Vec3>,
}

impl ShallowFrame {
    /// The water as a mesh. Only points that a triangle uses are kept.
    pub fn surface_mesh(&self) -> WaterMesh {
        let (nx, nz) = (self.nx as usize, self.nz as usize);
        if nx < 2 || nz < 2 {
            return WaterMesh::default();
        }
        let wet = |c: usize| self.depth[c] > DRY;
        let mut index = vec![u32::MAX; nx * nz];
        let mut mesh = WaterMesh::default();
        let mut point = |c: usize, mesh: &mut WaterMesh| -> u32 {
            if index[c] == u32::MAX {
                index[c] = mesh.positions.len() as u32;
                let (i, j) = (c % nx, c / nx);
                let x = self.corner[0] + (i as f32 + 0.5) * self.cell;
                let z = self.corner[1] + (j as f32 + 0.5) * self.cell;
                let y = if wet(c) {
                    self.surface[c]
                } else {
                    self.surface[c] - SINK_SHARE * self.cell
                };
                let [u, w] = self.velocity_at(c);
                mesh.positions.push([x, y, z]);
                mesh.depth.push(self.depth[c]);
                mesh.speed.push((u * u + w * w).sqrt());
                mesh.foam.push(self.foam.get(c).copied().unwrap_or(0.0));
                mesh.velocity.push([u, 0.0, w]);
            }
            index[c]
        };
        for j in 0..nz - 1 {
            for i in 0..nx - 1 {
                let corners = [
                    i + j * nx,
                    i + 1 + j * nx,
                    i + 1 + (j + 1) * nx,
                    i + (j + 1) * nx,
                ];
                if !corners.iter().any(|&c| wet(c)) {
                    continue;
                }
                let [a, b, c, d] = corners.map(|c| point(c, &mut mesh));
                // X right, Z towards the viewer: a, d, c and a, c, b turn
                // counter-clockwise seen from +Y.
                mesh.triangles.push([a, d, c]);
                mesh.triangles.push([a, c, b]);
            }
        }
        mesh
    }
}
