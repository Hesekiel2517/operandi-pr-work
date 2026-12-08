//! Catmull-Clark polygons as patches (`polygonal`) are exactly the stored
//! surface: its points, its polygons, its shading normals and its traced
//! wire.
use super::tests::{bumpy_grid, quad_sphere};
use super::*;
use crate::MeshCrease;
use crate::subdivision::{display_surface, display_surface_edges};

/// `mesh` with every smooth polygon the Catmull-Clark kind.
fn catmull_clark(mut mesh: Mesh) -> Mesh {
    for r in &mut mesh.attributes.representations {
        if *r == PolygonRepresentation::Subdivs {
            *r = PolygonRepresentation::CatmullClark;
        }
    }
    mesh
}

fn settings(rule: BoundaryRule) -> SubdivisionSettings {
    SubdivisionSettings {
        boundary_rule: rule,
        ..Default::default()
    }
}

fn control(net: &PatchNet, i: u32) -> DVec3 {
    v3(net.controls[i as usize])
}

/// Patch `p`'s cell `k` (the stored polygon at its corner `k`).
fn cell(net: &PatchNet, p: usize, k: usize) -> [u32; 4] {
    let ids = &net.patches[p];
    [
        ids[k],
        ids[4 + k],
        net.centre_base + p as u32,
        ids[4 + (k + 3) % 4],
    ]
}

/// The net's cells are the stored surface's polygons, in its order, with
/// its points, owners and shading normals; its wire is the traced one.
fn same_as_stored(mesh: &Mesh, rule: BoundaryRule) -> std::result::Result<(), String> {
    let settings = settings(rule);
    let (surface, sources, traced) =
        display_surface_edges(mesh, &settings).map_err(|e| e.to_string())?;
    let (_, net) = PatchState::for_settings(mesh, &settings).ok_or("not drawn as patches")?;
    if !net.polygonal() || net.level != 2 {
        return Err("not a polygonal net".into());
    }
    let first = sources
        .iter()
        .position(|&s| !net.blocks[s].is_empty())
        .ok_or("no patches")?;
    if surface.faces.len() - first != net.patches.len() * 4 {
        return Err(format!(
            "{} pieces, {} patches",
            surface.faces.len() - first,
            net.patches.len()
        ));
    }
    let scale = mesh
        .vertices
        .iter()
        .map(|v| v.abs().max_element())
        .fold(1.0, f64::max);
    let near = |a: DVec3, b: DVec3| (a - b).abs().max_element() <= 2e-6 * scale;
    // The stored shading normal of each surface point: the unit normals
    // of the pieces around it, summed (gpu_scene.rs `piece_point_normal`).
    let mut stored = vec![DVec3::ZERO; surface.vertices.len()];
    for face in &surface.faces[first..] {
        let v = &face.vertices;
        let n = newell([0, 1, 2, 3].map(|c| surface.vertices[v[c] as usize]));
        for &i in v {
            stored[i as usize] += n;
        }
    }
    for (k, face) in surface.faces[first..].iter().enumerate() {
        let (p, corner) = (k / 4, k % 4);
        if net.owner[p] as usize != sources[first + k] {
            return Err(format!("piece {k}: owner {}", net.owner[p]));
        }
        if !net.blocks[sources[first + k]].contains(&(p as u32)) {
            return Err(format!("piece {k}: patch {p} outside its polygon's block"));
        }
        for (c, &id) in cell(&net, p, corner).iter().enumerate() {
            let v = face.vertices[c] as usize;
            if !near(surface.vertices[v], control(&net, id)) {
                return Err(format!(
                    "piece {k} corner {c}: {} vs {}",
                    surface.vertices[v],
                    control(&net, id)
                ));
            }
            let (want, got) = (stored[v].normalize_or_zero(), v3(net.normals[id as usize]));
            if (want - got).length() > 1e-5 {
                return Err(format!("piece {k} corner {c}: normal {got} vs {want}"));
            }
        }
    }
    // The 3 × 3 samples are the controls themselves.
    for p in 0..net.patches.len() {
        for (a, row) in net.grid(p).iter().enumerate() {
            for (b, &control) in row.iter().enumerate() {
                let at = net.evaluate(p, a as f64 / 2.0, b as f64 / 2.0);
                if !near(at, control) {
                    return Err(format!("patch {p} sample ({a}, {b})"));
                }
            }
        }
    }
    // The wire: one record per traced cage edge, its four segments the
    // surface's traced sides on that edge.
    let mut segments: std::collections::BTreeMap<(u32, u32), Vec<(DVec3, DVec3)>> =
        Default::default();
    for (face, sides) in surface.faces[first..].iter().zip(&traced[first..]) {
        let v = &face.vertices;
        for (i, side) in sides.iter().enumerate() {
            if let Some(edge) = side {
                segments.entry(*edge).or_default().push((
                    surface.vertices[v[i] as usize],
                    surface.vertices[v[(i + 1) % v.len()] as usize],
                ));
            }
        }
    }
    if net.wire.len() != segments.len() || net.wire_edges.len() != net.wire.len() {
        return Err(format!(
            "{} wire records, {} traced cage edges",
            net.wire.len(),
            segments.len()
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (r, (w, edge)) in net.wire.iter().zip(net.wire_edges.iter()).enumerate() {
        if !seen.insert(*edge) {
            return Err(format!("cage edge {edge:?} recorded twice"));
        }
        let on_edge = segments
            .get(edge)
            .ok_or(format!("record {r}: no such edge"))?;
        // Each polygon on the edge traces its four segments.
        if on_edge.len() != 4 * w[5] as usize && w[5] < 2 {
            return Err(format!(
                "record {r}: {} uses, {} segments",
                w[5],
                on_edge.len()
            ));
        }
        for s in 0..4 {
            let (a, b) = (control(&net, w[s]), control(&net, w[s + 1]));
            if !on_edge
                .iter()
                .any(|&(p, q)| (near(a, p) && near(b, q)) || (near(a, q) && near(b, p)))
            {
                return Err(format!("record {r} segment {s} isn't traced"));
            }
        }
    }
    Ok(())
}

#[test]
fn catmull_clark_patches_are_the_stored_surface() {
    // Open, with a pentagon and a triangle, under each boundary rule.
    for rule in [
        BoundaryRule::Crease,
        BoundaryRule::Smooth,
        BoundaryRule::CreaseEdges,
    ] {
        let mesh = catmull_clark(bumpy_grid(4));
        same_as_stored(&mesh, rule).unwrap_or_else(|e| panic!("{rule:?}: {e}"));
    }
    // Closed.
    let sphere = catmull_clark(quad_sphere(4));
    same_as_stored(&sphere, BoundaryRule::Crease).unwrap();
    let net = polygonal(&sphere, BoundaryRule::Crease);
    assert!(net.closed);
    assert!(!polygonal(&catmull_clark(bumpy_grid(3)), BoundaryRule::Crease).closed);
}

#[test]
fn catmull_clark_patches_follow_creases() {
    let mut mesh = catmull_clark(bumpy_grid(5));
    let at = |x: u32, y: u32| y * 6 + x;
    for (a, b, w) in [
        (at(1, 1), at(2, 1), 0.05),
        (at(2, 1), at(3, 1), 0.15),
        (at(3, 1), at(4, 1), 1.0),
        (at(2, 2), at(2, 3), -0.5),
        (at(3, 3), at(3, 4), 0.5),
        (at(3, 3), at(4, 3), 0.5),
        (at(3, 3), at(3, 2), 0.5),
    ] {
        mesh.attributes.creases.push(MeshCrease {
            a: a.min(b),
            b: a.max(b),
            weight: w,
        });
    }
    same_as_stored(&mesh, BoundaryRule::Crease).unwrap();
}

#[test]
fn face_polygons_stay_out_of_catmull_clark_patches() {
    let mut mesh = catmull_clark(bumpy_grid(3));
    mesh.attributes.representations[4] = PolygonRepresentation::Face;
    same_as_stored(&mesh, BoundaryRule::Crease).unwrap();
    let net = polygonal(&mesh, BoundaryRule::Crease);
    assert!(net.blocks[4].is_empty());
    assert_eq!(patch_count(&mesh), net.patches.len() as u64);
    assert_eq!(net.triangles(), 8 * net.patches.len() as u64);
}

#[test]
fn which_meshes_draw_as_which_patches() {
    let two = SubdivisionSettings::default();
    let subdivision = bumpy_grid(2);
    assert_eq!(scheme(&subdivision, &two), Some(Scheme::Curved));
    let smooth = catmull_clark(bumpy_grid(2));
    assert_eq!(scheme(&smooth, &two), Some(Scheme::Polygonal));
    // Other Catmull-Clark levels keep the stored surface.
    for level in [0, 1, 3] {
        let other = SubdivisionSettings {
            catmull_clark_level: level,
            ..Default::default()
        };
        assert_eq!(scheme(&smooth, &other), None, "level {level}");
        assert!(PatchState::for_settings(&smooth, &other).is_none());
    }
    // The Subdivision level doesn't matter to a Catmull-Clark mesh.
    let other = SubdivisionSettings {
        subdivision_level: 0,
        ..Default::default()
    };
    assert_eq!(scheme(&smooth, &other), Some(Scheme::Polygonal));
    assert_eq!(scheme(&subdivision, &other), None);
    // Both kinds in one mesh: touching, the region is all Catmull-Clark
    // (SDV-14); apart, the mesh keeps the stored surface.
    let mut touching = bumpy_grid(2);
    touching.attributes.representations[0] = PolygonRepresentation::CatmullClark;
    assert_eq!(scheme(&touching, &two), Some(Scheme::Polygonal));
    same_as_stored(&touching, BoundaryRule::Crease).unwrap();
    let mut apart = bumpy_grid(3);
    for f in [1, 4, 7] {
        apart.attributes.representations[f] = PolygonRepresentation::Face;
    }
    // The pentagon and triangle hang off the first column.
    let last = apart.faces.len() - 1;
    apart.attributes.representations[last] = PolygonRepresentation::Face;
    apart.attributes.representations[last - 1] = PolygonRepresentation::Face;
    for f in [2, 5, 8] {
        apart.attributes.representations[f] = PolygonRepresentation::CatmullClark;
    }
    assert_eq!(scheme(&apart, &two), None);
    // No smooth polygons at all.
    let mut plain = bumpy_grid(2);
    plain.attributes.representations.clear();
    assert_eq!(scheme(&plain, &two), None);
}

/// A changed Catmull-Clark mesh gets a whole new net, the one a fresh
/// build gives.
#[test]
fn a_moved_catmull_clark_mesh_is_built_again() {
    let mut mesh = catmull_clark(bumpy_grid(4));
    let settings = settings(BoundaryRule::Smooth);
    let (mut state, net) = PatchState::for_settings(&mesh, &settings).unwrap();
    assert!(state.made(&net));
    // Nothing moved: the very net.
    let same = state.update(&net, &mesh, &[]);
    assert_eq!(same.topology, net.topology);
    mesh.vertices[7] += DVec3::new(0.2, -0.1, 0.3);
    let updated = state.update(&net, &mesh, &[7]);
    assert!(state.made(&updated) && !state.made(&net));
    assert_ne!(updated.topology, net.topology);
    let (_, fresh) = PatchState::for_settings(&mesh, &settings).unwrap();
    assert!(updated.controls == fresh.controls && updated.normals == fresh.normals);
    assert!(updated.controls != net.controls);
    assert!(updated.wire_sides == fresh.wire_sides);
    same_as_stored(&mesh, BoundaryRule::Smooth).unwrap();
}

/// Culling: each cluster's sphere holds its patches' points and its cone
/// the normal of every triangle drawn from them.
#[test]
fn catmull_clark_clusters_hold_their_points_and_triangles() {
    let net = polygonal(&catmull_clark(quad_sphere(6)), BoundaryRule::Crease);
    let per = fill_per_cluster(net.level) as usize;
    assert_eq!(net.fill_clusters.len(), net.patches.len().div_ceil(per));
    let mut tight = 0;
    for p in 0..net.patches.len() {
        let c = &net.fill_clusters[p / per];
        let (centre, axis) = (v3(c.centre), v3(c.axis));
        tight += usize::from(c.cos > 0.0);
        for k in 0..4 {
            let ids = cell(&net, p, k);
            let at = ids.map(|i| control(&net, i));
            for q in at {
                assert!(q.distance(centre) <= c.radius as f64 + 1e-9);
            }
            // The stored fan: (0, 1, 2) and (0, 2, 3).
            for t in [[0, 1, 2], [0, 2, 3]] {
                let n = (at[t[1]] - at[t[0]]).cross(at[t[2]] - at[t[0]]);
                if c.cos > 0.0 && n.length() > 1e-12 {
                    assert!(n.normalize().dot(axis) >= c.cos as f64 - 1e-3, "patch {p}");
                }
            }
        }
    }
    assert!(tight > 0, "no cluster could ever be culled");
    // The normals point out of the sphere.
    for i in 0..net.controls.len() {
        let (at, n) = (v3(net.controls[i]), v3(net.normals[i]));
        assert!(at.normalize().dot(n) > 0.9, "control {i}");
    }
}

/// The memory the nets take: a thirtieth of the stored surface's.
#[test]
fn catmull_clark_patches_are_far_lighter_than_the_stored_surface() {
    let mesh = catmull_clark(quad_sphere(20));
    let net = polygonal(&mesh, BoundaryRule::Crease);
    let stored = crate::subdivision::display_pieces(&mesh, &SubdivisionSettings::default())
        * crate::subdivision::STORED_BYTES_PER_PIECE;
    assert!(net.bytes() * 2 * 20 < stored, "{} vs {stored}", net.bytes());
    let (surface, _) = display_surface(&mesh, &SubdivisionSettings::default()).unwrap();
    assert_eq!(surface.faces.len(), net.patches.len() * 4);
}
