// SPDX-License-Identifier: MIT
//! Example kit for Operandi: two modeling tools written in Rust, the same
//! two as `native_demo` in C.
//!
//! Each tool is one function. It gets the mesh from before the tool and
//! gives back what it changed. Operandi does the drags, the handles, Tool
//! Properties, undo, Apply and cancel (docs/guide/src/kits/rust-tools.md).
use operandi_kit::{Call, Edit, Mesh, Polygons, Result};

operandi_kit::export!(lift, poke);

/// Lift: the points of the selected polygons move up by `height`, times the
/// falloff.
fn lift(call: &Call) -> Result<Edit> {
    let mesh = call.mesh();
    let height = call.number("height")?;
    let mut edit = mesh.edit();
    if height == 0.0 {
        return Ok(edit); // No change: the mesh stays as it is.
    }
    let points = edit.points_mut();
    for point in mesh.chosen_points() {
        points[point as usize][1] += height * mesh.falloff(point);
    }
    Ok(edit)
}

/// Poke: each selected polygon gets a point in its middle and becomes a fan
/// of triangles around it. Each triangle says which polygon it came from, so
/// it takes over that one's material, part, UVs and other maps.
fn poke(call: &Call) -> Result<Edit> {
    let mesh = call.mesh();
    let height = call.number("height")?;
    let mut chosen = vec![false; mesh.polygon_count()];
    for polygon in mesh.chosen_polygons() {
        let polygon = polygon as usize;
        chosen[polygon] = mesh.is_surface(polygon) && mesh.polygon(polygon).len() >= 3;
    }
    if !chosen.contains(&true) {
        return Err("Poke needs a polygon with three or more points".into());
    }
    let mut edit = mesh.edit();
    let mut polygons = Polygons::new();
    for (number, corners) in mesh.polygons().enumerate() {
        let from = Some(number as u32);
        if !chosen[number] {
            polygons.push(corners, from);
            continue;
        }
        let middle = edit.add_point(middle_of(&mesh, corners, height));
        for (i, &corner) in corners.iter().enumerate() {
            let next = corners[(i + 1) % corners.len()];
            polygons.push(&[corner, next, middle], from);
        }
    }
    edit.set_polygons(polygons);
    Ok(edit)
}

/// The middle of a polygon, moved `height` along the way it faces.
fn middle_of(mesh: &Mesh, corners: &[u32], height: f64) -> [f64; 3] {
    let at = |corner: u32| mesh.points()[corner as usize];
    let count = corners.len() as f64;
    let (mut sum, mut normal, mut weight) = ([0.0; 3], [0.0; 3], 0.0);
    for (i, &corner) in corners.iter().enumerate() {
        let (a, b) = (at(corner), at(corners[(i + 1) % corners.len()]));
        // Newell's method: right for polygons that aren't flat, too.
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            sum[axis] += a[axis];
            normal[axis] += (a[u] - b[u]) * (a[v] + b[v]);
        }
        weight += mesh.falloff(corner);
    }
    let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
    let out = if length > 0.0 {
        height * weight / count / length
    } else {
        0.0
    };
    std::array::from_fn(|axis| sum[axis] / count + normal[axis] * out)
}
