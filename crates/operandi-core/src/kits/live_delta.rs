//! What changed between two render snapshots, for a live session (helper
//! protocol 2, live mode; `kit_live`). A live renderer gets the whole
//! scene once and then only edits: the meshes whose geometry changed, the
//! ones that only moved, and the lights or world when they changed.
//! Anything that changes the scene's shape (meshes added or removed,
//! materials, copies, renderer settings) sends the whole scene again,
//! which is always correct, only slower.
use crate::render_snapshot::{Mesh, Snapshot};

/// The edit that takes a live renderer from one snapshot to the next.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Nothing a renderer draws changed.
    None,
    /// Send the whole scene.
    Scene,
    /// Send only these parts.
    Update(Update),
}

/// The changed parts of a snapshot whose shape stayed the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update {
    /// `meshes[]` indexes whose geometry (or anything besides the
    /// transform) changed: each is sent whole.
    pub meshes: Vec<usize>,
    /// `meshes[]` indexes that only moved, with their new transform.
    pub transforms: Vec<(usize, [f32; 12])>,
    /// Some light changed: every light is sent.
    pub lights: bool,
    /// The world changed.
    pub world: bool,
}

/// The edit from `old` (what the renderer has) to `new`.
pub fn diff(old: &Snapshot, new: &Snapshot) -> Edit {
    if !same_shape(old, new) {
        return Edit::Scene;
    }
    // A mesh with copies is drawn as a prototype; editing it needs the
    // whole scene (the copies follow it).
    let prototypes: std::collections::BTreeSet<usize> =
        new.instances.iter().map(|i| i.prototype).collect();
    let mut update = Update::default();
    for (k, (a, b)) in old.meshes.iter().zip(&new.meshes).enumerate() {
        if same_geometry(a, b) {
            if a.transform != b.transform {
                if prototypes.contains(&k) {
                    return Edit::Scene;
                }
                update.transforms.push((k, b.transform));
            }
        } else {
            if prototypes.contains(&k) {
                return Edit::Scene;
            }
            update.meshes.push(k);
        }
    }
    update.lights = old.lights != new.lights;
    // A cylinder or mesh light stands in for a mesh: changing such lights
    // changes which meshes draw.
    if update.lights
        && old
            .lights
            .iter()
            .chain(&new.lights)
            .any(|l| l.mesh.is_some())
    {
        return Edit::Scene;
    }
    update.world = old.world != new.world;
    if update == Update::default() {
        Edit::None
    } else {
        Edit::Update(update)
    }
}

/// The snapshot an [`Update`] sends: only the changed meshes (in
/// `update.meshes` order), every light, the world, and no materials (the
/// meshes' `material` still index the scene's own).
pub fn update_snapshot(new: &Snapshot, update: &Update) -> Snapshot {
    Snapshot {
        format: new.format.clone(),
        version: new.version,
        operandi_version: new.operandi_version.clone(),
        units: new.units.clone(),
        up: new.up.clone(),
        handedness: new.handedness.clone(),
        frame: new.frame,
        time: new.time,
        render: new.render.clone(),
        camera: new.camera.clone(),
        lights: new.lights.clone(),
        world: new.world.clone(),
        meshes: update
            .meshes
            .iter()
            .map(|&k| new.meshes[k].clone())
            .collect(),
        instances: Vec::new(),
        materials: Vec::new(),
        images: Vec::new(),
        notes: Vec::new(),
    }
}

/// Everything a renderer reads to place and size meshes, materials and
/// copies is the same: an [`Update`] can carry the difference.
fn same_shape(old: &Snapshot, new: &Snapshot) -> bool {
    old.meshes.len() == new.meshes.len()
        && old
            .meshes
            .iter()
            .zip(&new.meshes)
            .all(|(a, b)| a.id == b.id && a.name == b.name && a.material == b.material)
        && old.instances == new.instances
        && old.materials == new.materials
        && old.images == new.images
        && old.render.renderer_settings == new.render.renderer_settings
        && old.render.transparent_film == new.render.transparent_film
}

/// The same mesh apart from where it is.
fn same_geometry(a: &Mesh, b: &Mesh) -> bool {
    a.positions == b.positions
        && a.triangles == b.triangles
        && a.corner_normals == b.corner_normals
        && a.uvs == b.uvs
        && a.attributes == b.attributes
        && a.smooth == b.smooth
        && a.visibility == b.visibility
        && a.light_set == b.light_set
        && a.object_id == b.object_id
        && a.segment_color == b.segment_color
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_snapshot::{F32s, Instances, Light, Material, U32s};

    fn mesh(id: u64, x: f32) -> Mesh {
        Mesh {
            id,
            name: format!("Mesh {id}"),
            positions: F32s(vec![[x, 0., 0.], [1., 0., 0.], [0., 1., 0.]]),
            triangles: U32s(vec![[0, 1, 2]]),
            smooth: U32s(vec![[1]]),
            transform: crate::render_snapshot::IDENTITY,
            ..Default::default()
        }
    }

    fn scene() -> Snapshot {
        Snapshot {
            meshes: vec![mesh(1, 0.), mesh(2, 0.), mesh(3, 0.)],
            materials: vec![Material {
                id: "m0".into(),
                ..Default::default()
            }],
            lights: vec![Light {
                id: 9,
                kind: "distant".into(),
                intensity: 3.,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn the_same_scene_needs_nothing() {
        assert_eq!(diff(&scene(), &scene()), Edit::None);
    }

    #[test]
    fn a_moved_mesh_sends_only_its_transform() {
        let mut new = scene();
        new.meshes[1].transform[3] = 2.5;
        let Edit::Update(u) = diff(&scene(), &new) else {
            panic!("expected an update")
        };
        assert!(u.meshes.is_empty());
        assert_eq!(u.transforms, vec![(1, new.meshes[1].transform)]);
        assert!(!u.lights && !u.world);
    }

    #[test]
    fn an_edited_mesh_is_sent_alone_and_whole() {
        let mut new = scene();
        new.meshes[2] = mesh(3, 0.25);
        new.meshes[2].transform[7] = 1.;
        let Edit::Update(u) = diff(&scene(), &new) else {
            panic!("expected an update")
        };
        assert_eq!(u.meshes, vec![2]);
        // Its transform travels with the mesh.
        assert!(u.transforms.is_empty());
        let sent = update_snapshot(&new, &u);
        assert_eq!(sent.meshes.len(), 1);
        assert_eq!(sent.meshes[0].positions, new.meshes[2].positions);
        assert!(sent.materials.is_empty(), "materials stay the scene's");
        assert_eq!(sent.lights, new.lights);
    }

    #[test]
    fn lights_and_world_are_sent_when_they_change() {
        let mut new = scene();
        new.lights[0].intensity = 5.;
        new.world.dome_radiance = [0.1, 0.2, 0.3];
        let Edit::Update(u) = diff(&scene(), &new) else {
            panic!("expected an update")
        };
        assert!(u.lights && u.world);
        assert!(u.meshes.is_empty() && u.transforms.is_empty());
    }

    #[test]
    fn a_changed_shape_sends_the_whole_scene() {
        let added = {
            let mut s = scene();
            s.meshes.push(mesh(4, 0.));
            s
        };
        let renamed = {
            let mut s = scene();
            s.meshes[0].name = "Other".into();
            s
        };
        let material = {
            let mut s = scene();
            s.materials[0].name = "Red".into();
            s
        };
        let rebound = {
            let mut s = scene();
            s.meshes[0].material = 1;
            s
        };
        let setting = {
            let mut s = scene();
            s.render
                .renderer_settings
                .insert("x".into(), crate::render_settings::SettingValue::Bool(true));
            s
        };
        for (what, new) in [
            ("added", added),
            ("renamed", renamed),
            ("material", material),
            ("rebound", rebound),
            ("setting", setting),
        ] {
            assert_eq!(diff(&scene(), &new), Edit::Scene, "{what}");
        }
    }

    #[test]
    fn a_prototype_or_a_mesh_light_change_sends_the_whole_scene() {
        let mut old = scene();
        old.instances = vec![Instances {
            prototype: 0,
            transforms: F32s(vec![crate::render_snapshot::IDENTITY]),
            ids: vec![7],
            names: vec!["Copy".into()],
        }];
        let mut moved = old.clone();
        moved.meshes[0].transform[3] = 1.;
        assert_eq!(diff(&old, &moved), Edit::Scene);
        let mut lit = scene();
        lit.lights[0].mesh = Some(2);
        let mut brighter = lit.clone();
        brighter.lights[0].intensity = 9.;
        assert_eq!(diff(&lit, &brighter), Edit::Scene);
    }
}
