//! What Element Move does to a mesh's normal map and morph map while it
//! moves points (EMV-30, EMV-43, EMV-44, `element-move-2026-12-26`).
//!
//! Measured on points that move all the way and on one relative morph.
//! Points that move only partly (Range, an added falloff), absolute morphs
//! and several morphs aren't, so with those both options act as None.
use crate::editor::transform_options::{HandsOnOptions, MorphMode, NormalMaps};
use crate::{ActiveFalloff, Mesh, TweakOptions, TweakPlan};
use glam::DVec3;

/// Why Normal and Morph wait with Range or an added falloff on.
pub const PARTLY: &str = "Works with Range at 0 and no added falloff so far";

/// Whether some points can move only partly.
pub fn moves_partly(options: &TweakOptions, falloff: Option<&ActiveFalloff>) -> bool {
    falloff.is_some() || (options.connect.uses_range() && options.range > 0.)
}

/// Why Normal has nothing to work on in `mesh`, if so.
pub fn normal_refusal(mesh: &Mesh) -> Option<&'static str> {
    crate::vertex_normals::shown_map_name(mesh)
        .is_none()
        .then_some("The mesh has no vertex normal map")
}

/// The one relative morph Morph works on.
fn morph_name(mesh: &Mesh) -> Option<&String> {
    let morphs = &mesh.attributes.relative_morphs;
    let name = morphs.keys().next().filter(|_| morphs.len() == 1)?;
    (!mesh.attributes.absolute_morphs.contains(name)).then_some(name)
}

/// Why Morph has nothing to work on in `mesh`, if so.
pub fn morph_refusal(mesh: &Mesh) -> Option<&'static str> {
    if mesh.attributes.relative_morphs.is_empty() {
        return Some("The mesh has no morph map");
    }
    morph_name(mesh)
        .is_none()
        .then_some("Works on a mesh with one relative morph so far")
}

/// Applies Normal and Morph to `mesh`, whose points `plan` has just moved
/// from `base`.
pub(crate) fn carry_maps(mesh: &mut Mesh, base: &Mesh, plan: &TweakPlan, options: &HandsOnOptions) {
    if plan.moves.iter().any(|m| m.1 != 1.) {
        return;
    }
    let moved: Vec<(u32, DVec3)> = plan
        .moves
        .iter()
        .map(|&(v, _)| {
            let at = v as usize;
            (v, mesh.vertices[at] - base.vertices[at])
        })
        .collect();
    if options.normal_maps != NormalMaps::None {
        // EMV-30: Morph steps aside while Normal is on.
        turn_normals(mesh, base, &moved);
        if options.normal_maps == NormalMaps::Edit && normal_refusal(base).is_none() {
            for &(v, _) in &moved {
                mesh.vertices[v as usize] = base.vertices[v as usize];
            }
        }
        return;
    }
    let Some(name) = morph_name(base).filter(|_| options.morph != MorphMode::None) else {
        return;
    };
    if let Some(morph) = mesh.attributes.relative_morphs.get_mut(name) {
        for (v, by) in moved {
            let offset = morph.entry(v).or_insert(DVec3::ZERO);
            match options.morph {
                MorphMode::Transform => *offset += by,
                _ => *offset -= by,
            }
            if *offset == DVec3::ZERO {
                morph.remove(&v);
            }
        }
    }
}

/// EMV-43: each stored normal at a moved point becomes itself plus the
/// point's offset, at length 1. Neighbours' normals stay.
fn turn_normals(mesh: &mut Mesh, base: &Mesh, moved: &[(u32, DVec3)]) {
    let Some(name) = crate::vertex_normals::shown_map_name(base) else {
        return;
    };
    let Some(rows) = mesh.attributes.corner_normals.get_mut(name) else {
        return;
    };
    let faces = base.point_faces();
    for &(v, by) in moved {
        for &f in faces.of(v) {
            let points = &base.faces[f as usize].vertices;
            let Some(row) = rows.get_mut(f as usize) else {
                continue;
            };
            for (corner, normal) in row.iter_mut().enumerate() {
                if points.get(corner) == Some(&v)
                    && let Some(turned) = normal.get().and_then(|n| (n + by).try_normalize())
                {
                    *normal = turned.into();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::normal_rows::NormalRow;
    use crate::{TweakElement, TweakGrab};

    fn cube() -> Mesh {
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap()
    }

    /// Point 0 moved by `by` with these options.
    fn moved(base: &Mesh, by: DVec3, options: HandsOnOptions) -> Mesh {
        let grab = TweakGrab {
            item: 1,
            element: TweakElement::Vertex(0),
        };
        let world = glam::DMat4::IDENTITY;
        let plan =
            crate::tweak_plan(base, world, grab, Default::default(), Default::default()).unwrap();
        let mut mesh = base.clone();
        crate::tweak_apply(&mut mesh, base, &plan, by).unwrap();
        carry_maps(&mut mesh, base, &plan, &options);
        mesh
    }

    fn close(a: DVec3, b: DVec3) -> bool {
        a.distance(b) < 1e-3
    }

    /// EMV-43, the measured cases.
    #[test]
    fn emv43_normals_take_the_offset() {
        let third = DVec3::splat(0.577);
        let long = DVec3::new(0.302, 0.034, 0.);
        for (old, by, new) in [
            (third, DVec3::X * 0.2, DVec3::new(0.690, 0.512, 0.512)),
            (DVec3::Y, DVec3::X * 0.2, DVec3::new(0.196, 0.981, 0.)),
            (
                DVec3::new(-0.589, 0.589, 0.553),
                long,
                DVec3::new(-0.326, 0.707, 0.627),
            ),
        ] {
            let mut base = cube();
            let rows = base.faces.iter().map(|_| NormalRow::filled(4, old));
            let map = ("Vertex Normal".to_string(), rows.collect());
            base.attributes.corner_normals = [map].into();
            for (mode, moves, turns) in [
                (NormalMaps::None, true, false),
                (NormalMaps::Update, true, true),
                (NormalMaps::Edit, false, true),
            ] {
                let options = HandsOnOptions {
                    normal_maps: mode,
                    ..Default::default()
                };
                let mesh = moved(&base, by, options);
                let went = mesh.vertices[0] - base.vertices[0];
                assert!(
                    close(went, if moves { by } else { DVec3::ZERO }),
                    "{mode:?}"
                );
                for (f, face) in mesh.faces.iter().enumerate() {
                    for (c, &v) in face.vertices.iter().enumerate() {
                        let n = crate::vertex_normals::custom_corner_normal(&mesh, f, c).unwrap();
                        let want = if v == 0 && turns { new } else { old };
                        assert!(close(n, want), "{mode:?} {n} {want}");
                    }
                }
            }
        }
    }

    /// EMV-43: with no normal map every choice just moves the point.
    #[test]
    fn emv43_without_a_normal_map_the_point_moves() {
        let options = HandsOnOptions {
            normal_maps: NormalMaps::Edit,
            ..Default::default()
        };
        let mesh = moved(&cube(), DVec3::X, options);
        assert_eq!(mesh.vertices[0], cube().vertices[0] + DVec3::X);
    }

    /// EMV-44, the measured case.
    #[test]
    fn emv44_the_morph_follows_or_stays() {
        let mut base = cube();
        let offset = DVec3::new(0., 0.2, 0.);
        let morph = ("Smile".to_string(), [(0, offset)].into());
        base.attributes.relative_morphs = [morph].into();
        let by = DVec3::new(0.39, 0.044, 0.);
        for (mode, want) in [
            (MorphMode::None, offset),
            (MorphMode::Transform, DVec3::new(0.39, 0.244, 0.)),
            (MorphMode::Keep, DVec3::new(-0.39, 0.156, 0.)),
        ] {
            let options = HandsOnOptions {
                morph: mode,
                ..Default::default()
            };
            let mesh = moved(&base, by, options);
            assert!(close(mesh.vertices[0], base.vertices[0] + by));
            assert!(close(mesh.attributes.relative_morphs["Smile"][&0], want));
        }
    }
}
