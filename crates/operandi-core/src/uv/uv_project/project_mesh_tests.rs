use super::*;

// Keep the original implementation as the reference for the split.
fn project_mesh_before(scene: &Scene, faces: &[u32], o: &ProjectOptions) -> Result<Mesh> {
    o.validate()?;
    let item = scene.active().ok_or("Select a mesh")?;
    let mesh = &item.mesh;
    let map = crate::uv_tools::target_uv_map(mesh, o.uv_map.as_deref());
    let corners = |f: u32| -> Vec<DVec3> {
        mesh.faces[f as usize]
            .vertices
            .iter()
            .map(|&v| mesh.vertices[v as usize])
            .collect()
    };
    // The shape's frame: Manual's own, or the selection's bounds.
    let (centre, size, turn) = if o.manual {
        (o.center, o.size, rotation(o.rotation))
    } else {
        let (lo, hi) = bounds(faces.iter().flat_map(|&f| corners(f)));
        (
            (lo + hi) * 0.5,
            (hi - lo).max(DVec3::splat(1e-9)),
            DMat3::IDENTITY,
        )
    };
    let local = |p: DVec3| turn.transpose() * (p - centre);
    let seam = o.seam_angle.to_radians();
    let tau = std::f64::consts::TAU;
    let mut rows: Vec<Vec<DVec2>> = Vec::with_capacity(faces.len());
    match o.kind {
        ProjectionKind::Planar => {
            for &f in faces {
                rows.push(
                    corners(f)
                        .into_iter()
                        .map(|p| planar(local(p), o.axis))
                        .collect(),
                );
            }
            if o.manual {
                // Size spans the tile; Center lands on its middle.
                let s = planar(size, o.axis).abs();
                for p in rows.iter_mut().flatten() {
                    *p = *p / s.max(DVec2::splat(1e-12)) + DVec2::splat(0.5);
                }
            } else {
                fit_keep_aspect(&mut rows);
            }
        }
        ProjectionKind::Cylindrical | ProjectionKind::Spherical => {
            let (a, up, b) = axis_frame(o.axis);
            let height = size.dot(up).abs().max(1e-12);
            for &f in faces {
                let pts: Vec<DVec3> = corners(f).into_iter().map(local).collect();
                // Corners on the axis take the polygon's own direction.
                let mid = pts.iter().sum::<DVec3>() / pts.len().max(1) as f64;
                let angle_of = |p: DVec3| {
                    let q = if (p - up * p.dot(up)).length() < 1e-9 {
                        mid
                    } else {
                        p
                    };
                    let ang = q.dot(b).atan2(q.dot(a)) - seam;
                    (ang / tau).rem_euclid(1.)
                };
                let mut row: Vec<DVec2> = pts
                    .iter()
                    .map(|&p| {
                        let v = if o.kind == ProjectionKind::Cylindrical {
                            p.dot(up) / height + 0.5
                        } else {
                            let r = p.length().max(1e-12);
                            (p.dot(up) / r).clamp(-1., 1.).asin() / std::f64::consts::PI + 0.5
                        };
                        DVec2::new(angle_of(p), v)
                    })
                    .collect();
                unwrap_seam(&mut row);
                rows.push(row);
            }
        }
        ProjectionKind::Cubic => {
            // Each polygon along the direction it faces most, laid out so it
            // reads the right way round from outside (UVT-14).
            for &f in faces {
                let pts: Vec<DVec3> = corners(f).into_iter().map(local).collect();
                let n = turn.transpose() * mesh.normal(f as usize);
                let k = n.abs().max_position();
                let positive = n[k] >= 0.;
                let row = pts
                    .iter()
                    .map(|&p| match (k, positive) {
                        (0, true) => DVec2::new(-p.z, p.y),
                        (0, false) => DVec2::new(p.z, p.y),
                        (1, true) => DVec2::new(p.x, -p.z),
                        (1, false) => DVec2::new(p.x, p.z),
                        (_, true) => DVec2::new(p.x, p.y),
                        (_, false) => DVec2::new(-p.x, p.y),
                    })
                    .collect();
                rows.push(row);
            }
            if o.manual {
                let s = size.max_element().max(1e-12);
                for p in rows.iter_mut().flatten() {
                    *p = *p / s + DVec2::splat(0.5);
                }
            } else {
                fit_keep_aspect(&mut rows);
            }
        }
        ProjectionKind::Barycentric => {
            for &f in faces {
                rows.push(barycentric(mesh.faces[f as usize].vertices.len()));
            }
        }
        ProjectionKind::Atlas | ProjectionKind::Atlas2 => {
            let o2 = crate::uv_charts::AtlasChartOptions {
                fewer: o.kind == ProjectionKind::Atlas2,
                ..o.atlas
            };
            let charted = crate::uv_charts::atlas_uvs(mesh, faces, &o2)?;
            // Pack the charts alone (other polygons aren't obstacles: they
            // keep their UVs and may overlap), at one scale.
            let mut temp = Mesh {
                vertices: mesh.vertices.clone(),
                faces: mesh.faces.clone(),
                ..Default::default()
            };
            let mut temp_rows: Vec<Vec<Option<DVec2>>> = mesh
                .faces
                .iter()
                .map(|f| vec![None; f.vertices.len()])
                .collect();
            for (&f, row) in faces.iter().zip(&charted) {
                temp_rows[f as usize] = row.iter().map(|&p| Some(p)).collect();
            }
            temp.uv_maps.insert("Atlas".into(), temp_rows);
            let packed = crate::uv_tools::pack_mesh(
                &temp,
                "Atlas",
                &[],
                &[],
                &crate::uv_tools::PackOptions {
                    stretch: false,
                    orient: o.kind == ProjectionKind::Atlas2,
                    gaps: o2.relative_gap,
                    // UVA-P04: charts pack by their boxes, so the live tool
                    // stays quick (the shape packer's search is many
                    // times slower on hundreds of charts).
                    bounding_box: true,
                    ..Default::default()
                },
            )?;
            let packed = &packed.uv_maps["Atlas"];
            for &f in faces {
                rows.push(
                    packed[f as usize]
                        .iter()
                        .map(|p| p.unwrap_or_default())
                        .collect(),
                );
            }
        }
    }
    let out = write_rows(mesh, &map, faces, &rows)?;
    out.validate()?;
    Ok(out)
}

fn face(vertices: &[u32]) -> crate::Face {
    crate::Face {
        vertices: vertices.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn quad() -> Mesh {
    Mesh {
        vertices: vec![
            DVec3::ZERO,
            2. * DVec3::X,
            2. * DVec3::X + DVec3::Z,
            DVec3::Z,
        ],
        faces: vec![face(&[0, 3, 2, 1])].into(),
        ..Default::default()
    }
}

fn triangle_and_pentagon() -> Mesh {
    Mesh {
        vertices: vec![
            DVec3::ZERO,
            DVec3::X,
            DVec3::Y,
            DVec3::new(2., 0., 1.),
            DVec3::new(4., 0., 1.),
            DVec3::new(4., 1., 1.),
            DVec3::new(3., 2., 1.),
            DVec3::new(2., 1., 1.),
        ],
        faces: vec![face(&[0, 1, 2]), face(&[3, 4, 5, 6, 7])].into(),
        ..Default::default()
    }
}

fn tube() -> Mesh {
    const SIDES: u32 = 8;
    let mut mesh = Mesh::default();
    for y in [0., 1.] {
        for i in 0..SIDES {
            let angle = std::f64::consts::TAU * f64::from(i) / f64::from(SIDES);
            mesh.vertices.push(DVec3::new(angle.cos(), y, angle.sin()));
        }
    }
    for i in 0..SIDES {
        let j = (i + 1) % SIDES;
        mesh.faces.push(face(&[i, j, j + SIDES, i + SIDES]));
    }
    mesh
}

fn assert_same_projection(scene: &Scene, faces: &[u32], options: &ProjectOptions) {
    let before = project_mesh_before(scene, faces, options).unwrap();
    let after = project_mesh(scene, faces, options).unwrap();
    assert_eq!(after, before, "{options:?}");
    for (map, rows) in after.uv_maps.iter() {
        for (face, (row, original)) in rows.iter().zip(&before.uv_maps[map]).enumerate() {
            for (corner, (uv, original_uv)) in row.iter().zip(original).enumerate() {
                let bits = |p: DVec2| p.to_array().map(f64::to_bits);
                assert_eq!(
                    uv.map(bits),
                    original_uv.map(bits),
                    "{options:?}, map {map}, face {face}, corner {corner}"
                );
            }
        }
    }
}

#[test]
fn project_mesh_matches_original_bit_for_bit() {
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    for mut mesh in [cube, quad(), triangle_and_pentagon(), tube()] {
        let mut editor = crate::Editor::default();
        editor.dispatch(crate::Command::NewMesh).unwrap();
        let faces: Vec<u32> = (0..mesh.faces.len() as u32).collect();
        let item = editor.scene.active_mut().unwrap();
        item.transform.translation = DVec3::new(1., -2., 3.);
        item.mesh = mesh.clone().into();
        for kind in ProjectionKind::ALL {
            for manual in [false, true] {
                for axis in [Axis3::X, Axis3::Y, Axis3::Z] {
                    assert_same_projection(
                        &editor.scene,
                        &faces,
                        &ProjectOptions {
                            kind,
                            manual,
                            axis,
                            ..Default::default()
                        },
                    );
                }
            }
        }

        // Compare partial writes into a named map with existing corner UVs.
        mesh.uv_maps.insert(
            "Existing".into(),
            mesh.faces
                .iter()
                .map(|f| vec![Some(DVec2::new(-0., 0.25)); f.vertices.len()])
                .collect(),
        );
        editor.scene.active_mut().unwrap().mesh = mesh.into();
        let selected: Vec<_> = faces.iter().rev().step_by(2).copied().collect();
        for kind in ProjectionKind::ALL {
            let options = ProjectOptions {
                uv_map: Some("Existing".into()),
                kind,
                manual: true,
                size: DVec3::new(2., 3., 4.),
                center: DVec3::new(0.2, -0.3, 0.4),
                rotation: DVec3::new(15., -30., 45.),
                seam_angle: 37.,
                ..Default::default()
            };
            if kind.is_atlas() {
                for segment_by_material in [false, true] {
                    for segment_by_part in [false, true] {
                        for orientation in [false, true] {
                            let mut options = options.clone();
                            options.atlas.segment_by_material = segment_by_material;
                            options.atlas.segment_by_part = segment_by_part;
                            options.atlas.orientation = orientation;
                            options.atlas.segments = 2;
                            options.atlas.iterations = 2;
                            options.atlas.relative_gap = 0.1;
                            assert_same_projection(&editor.scene, &selected, &options);
                        }
                    }
                }
            } else {
                assert_same_projection(&editor.scene, &selected, &options);
            }
        }
    }
}
